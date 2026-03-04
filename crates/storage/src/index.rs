use std::path::{Path, PathBuf};

use apiclient_core::models::collection::{CollectionEntry, CollectionEntryType};
use rusqlite::{params, Connection, OptionalExtension};
use tracing::debug;

use crate::error::{StorageError, StorageResult};

/// SQLite-backed index cache for the collection tree.
///
/// Purpose: Avoid parsing every .jsonc file on startup for large collections.
/// On startup, compare file mtimes against cached mtimes. Only re-parse changed files.
///
/// Location: `.apiclient/cache/index.db` (gitignored)
pub struct IndexCache {
    conn: Connection,
}

impl IndexCache {
    /// Opens or creates the index database.
    pub fn open(collection_root: &Path) -> StorageResult<Self> {
        let cache_dir = collection_root.join(".apiclient/cache");
        std::fs::create_dir_all(&cache_dir)?;
        let db_path = cache_dir.join("index.db");
        let conn = Connection::open(&db_path)?;
        let cache = Self { conn };
        cache.init_schema()?;
        Ok(cache)
    }

    /// Opens an in-memory database (for testing).
    pub fn in_memory() -> StorageResult<Self> {
        let conn = Connection::open_in_memory()?;
        let cache = Self { conn };
        cache.init_schema()?;
        Ok(cache)
    }

    fn init_schema(&self) -> StorageResult<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS entries (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                entry_type TEXT NOT NULL,
                path TEXT NOT NULL UNIQUE,
                modified_at INTEGER NOT NULL,
				method TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_entries_path ON entries(path);
            CREATE INDEX IF NOT EXISTS idx_entries_type ON entries(entry_type);",
        )?;
        Ok(())
    }

    /// Upserts a collection entry into the cache.
    pub fn upsert(&self, entry: &CollectionEntry) -> StorageResult<()> {
        self.conn.execute(
            "INSERT INTO entries (id, name, entry_type, path, modified_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                entry_type = excluded.entry_type,
                path = excluded.path,
                modified_at = excluded.modified_at,
				method = excluded.method",	
            params![
                entry.id,
                entry.name,
                serde_json::to_string(&entry.entry_type).unwrap(),
                entry.path,
                entry.modified_at,
				entry.method,
            ],
        )?;
        Ok(())
    }

    /// Bulk upsert (within a transaction for performance).
    pub fn upsert_batch(&mut self, entries: &[CollectionEntry]) -> StorageResult<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO entries (id, name, entry_type, path, modified_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    entry_type = excluded.entry_type,
                    path = excluded.path,
                    modified_at = excluded.modified_at,
					method = excluded.method",
            )?;
            for entry in entries {
                stmt.execute(params![
                    entry.id,
                    entry.name,
                    serde_json::to_string(&entry.entry_type).unwrap(),
                    entry.path,
                    entry.modified_at,
					entry.method,
                ])?;
            }
        }
        tx.commit()?;
        debug!("Cached {} entries", entries.len());
        Ok(())
    }

    /// Retrieves all cached entries.
    pub fn get_all(&self) -> StorageResult<Vec<CollectionEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, entry_type, path, modified_at FROM entries ORDER BY path",
        )?;
        let entries = stmt
            .query_map([], |row| {
                let type_str: String = row.get(2)?;
                Ok(CollectionEntry {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    entry_type: serde_json::from_str(&type_str).unwrap_or(CollectionEntryType::Folder),
                    path: row.get(3)?,
                    modified_at: row.get(4)?,
					method: row.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(entries)
    }

    /// Gets the cached mtime for a file path. Used to check if re-parsing is needed.
    pub fn get_mtime(&self, path: &str) -> StorageResult<Option<i64>> {
        let mtime = self.conn.query_row(
            "SELECT modified_at FROM entries WHERE path = ?1",
            params![path],
            |row| row.get(0),
        ).optional()?;
        Ok(mtime)
    }

    /// Removes an entry by path (for deleted files).
    pub fn remove_by_path(&self, path: &str) -> StorageResult<()> {
        self.conn.execute("DELETE FROM entries WHERE path = ?1", params![path])?;
        Ok(())
    }

    /// Clears the entire cache (for full re-scan).
    pub fn clear(&self) -> StorageResult<()> {
        self.conn.execute("DELETE FROM entries", [])?;
        Ok(())
    }

    /// Returns the count of cached entries.
    pub fn count(&self) -> StorageResult<usize> {
        let count: i64 = self.conn.query_row("SELECT COUNT(*) FROM entries", [], |row| row.get(0))?;
        Ok(count as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crud_operations() {
        let mut cache = IndexCache::in_memory().unwrap();

        let entry = CollectionEntry {
            id: "req_abc123".into(),
            name: "Create Payment".into(),
            entry_type: CollectionEntryType::RestRequest,
            path: "requests/payments/create-payment.request.jsonc".into(),
            modified_at: 1700000000,
			method: Some("POST".into()),
        };

        cache.upsert(&entry).unwrap();
        assert_eq!(cache.count().unwrap(), 1);

        let entries = cache.get_all().unwrap();
        assert_eq!(entries[0].id, "req_abc123");
        assert_eq!(entries[0].name, "Create Payment");

        cache.remove_by_path("requests/payments/create-payment.request.jsonc").unwrap();
        assert_eq!(cache.count().unwrap(), 0);
    }

    #[test]
    fn test_batch_upsert() {
        let mut cache = IndexCache::in_memory().unwrap();

        let entries: Vec<CollectionEntry> = (0..100)
            .map(|i| CollectionEntry {
                id: format!("req_{:06x}", i),
                name: format!("Request {}", i),
                entry_type: CollectionEntryType::RestRequest,
                path: format!("requests/r{}.request.jsonc", i),
                modified_at: 1700000000 + i,
            })
            .collect();

        cache.upsert_batch(&entries).unwrap();
        assert_eq!(cache.count().unwrap(), 100);
    }
}
