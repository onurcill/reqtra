use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::{debug, warn};

use crate::error::{StorageError, StorageResult};

/// Events emitted by the file watcher, translated to domain language.
#[derive(Debug, Clone)]
pub enum FileChangeEvent {
    /// A collection file was created or modified.
    FileChanged { path: PathBuf },
    /// A collection file was deleted.
    FileDeleted { path: PathBuf },
    /// A directory was created.
    DirCreated { path: PathBuf },
    /// A directory was deleted.
    DirDeleted { path: PathBuf },
    /// Git HEAD changed (branch switch, commit, rebase).
    GitHeadChanged,
}

/// Watches the collection directory for file changes.
///
/// Design per architecture.md:
/// - Runs on a dedicated thread (notify crate manages this)
/// - Debounces events with a 300ms rolling window
/// - Filters out irrelevant files (.apiclient/cache/, .local/, .git/objects/)
/// - Detects Git operations via .git/index.lock
/// - Sends events via channel to the async runtime
pub struct FileWatcher {
    _watcher: RecommendedWatcher,
    receiver: mpsc::Receiver<FileChangeEvent>,
}

impl FileWatcher {
    /// Creates and starts a file watcher for the given collection root.
    pub fn start(collection_root: &Path) -> StorageResult<Self> {
        let (tx, rx) = mpsc::channel();
        let root = collection_root.to_path_buf();

        // Accumulate raw events, debounce, then translate
        let (raw_tx, raw_rx) = mpsc::channel::<Event>();

        let mut watcher = RecommendedWatcher::new(
            move |result: Result<Event, notify::Error>| {
                if let Ok(event) = result {
                    let _ = raw_tx.send(event);
                }
            },
            Config::default()
                .with_poll_interval(Duration::from_secs(2)),
        )
        .map_err(|e| StorageError::Watcher(e.to_string()))?;

        watcher
            .watch(collection_root, RecursiveMode::Recursive)
            .map_err(|e| StorageError::Watcher(e.to_string()))?;

        // Debounce thread: collects events for 300ms, then flushes
        let debounce_root = root.clone();
        std::thread::spawn(move || {
            Self::debounce_loop(raw_rx, tx, &debounce_root);
        });

        Ok(Self {
            _watcher: watcher,
            receiver: rx,
        })
    }

    /// Non-blocking receive of the next file change event.
    pub fn try_recv(&self) -> Option<FileChangeEvent> {
        self.receiver.try_recv().ok()
    }

    /// Blocking receive with timeout.
    pub fn recv_timeout(&self, timeout: Duration) -> Option<FileChangeEvent> {
        self.receiver.recv_timeout(timeout).ok()
    }

    /// Drain all pending events.
    pub fn drain(&self) -> Vec<FileChangeEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.receiver.try_recv() {
            events.push(event);
        }
        events
    }

    fn debounce_loop(
        raw_rx: mpsc::Receiver<Event>,
        tx: mpsc::Sender<FileChangeEvent>,
        root: &Path,
    ) {
        let debounce_duration = Duration::from_millis(300);

        loop {
            // Wait for first event
            let first = match raw_rx.recv() {
                Ok(e) => e,
                Err(_) => return, // Channel closed
            };

            let mut batch = vec![first];

            // Collect more events within the debounce window
            loop {
                match raw_rx.recv_timeout(debounce_duration) {
                    Ok(event) => batch.push(event),
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }

            // Process and deduplicate the batch
            let events = Self::process_batch(&batch, root);
            for event in events {
                if tx.send(event).is_err() {
                    return;
                }
            }
        }
    }

    fn process_batch(batch: &[Event], root: &Path) -> Vec<FileChangeEvent> {
        let mut seen = std::collections::HashSet::new();
        let mut events = Vec::new();

        for raw_event in batch {
            for path in &raw_event.paths {
                // Deduplicate by path
                let path_str = path.to_string_lossy().to_string();
                if seen.contains(&path_str) {
                    continue;
                }
                seen.insert(path_str);

                // Filter irrelevant paths
                if Self::should_ignore(path, root) {
                    continue;
                }

                // Detect Git HEAD changes
                if Self::is_git_head(path, root) {
                    events.push(FileChangeEvent::GitHeadChanged);
                    continue;
                }

                // Skip Git internal files
                if Self::is_git_internal(path, root) {
                    continue;
                }

                // Translate to domain events
                match raw_event.kind {
                    EventKind::Create(_) => {
                        if path.is_dir() {
                            events.push(FileChangeEvent::DirCreated {
                                path: path.clone(),
                            });
                        } else {
                            events.push(FileChangeEvent::FileChanged {
                                path: path.clone(),
                            });
                        }
                    }
                    EventKind::Modify(_) => {
                        events.push(FileChangeEvent::FileChanged {
                            path: path.clone(),
                        });
                    }
                    EventKind::Remove(_) => {
                        events.push(FileChangeEvent::FileDeleted {
                            path: path.clone(),
                        });
                    }
                    _ => {}
                }
            }
        }

        events
    }

    fn should_ignore(path: &Path, root: &Path) -> bool {
        let relative = match path.strip_prefix(root) {
            Ok(r) => r.to_string_lossy(),
            Err(_) => return true,
        };

        // Ignore cache, local overrides, and temp files
        relative.starts_with(".apiclient/cache")
            || relative.starts_with(".local/")
            || relative.ends_with(".tmp")
            || relative.ends_with(".swp")
            || relative.ends_with("~")
    }

    fn is_git_head(path: &Path, root: &Path) -> bool {
        let relative = match path.strip_prefix(root) {
            Ok(r) => r.to_string_lossy(),
            Err(_) => return false,
        };
        relative == ".git/HEAD" || relative == ".git/refs/heads"
    }

    fn is_git_internal(path: &Path, root: &Path) -> bool {
        let relative = match path.strip_prefix(root) {
            Ok(r) => r.to_string_lossy(),
            Err(_) => return false,
        };
        relative.starts_with(".git/")
    }
}
