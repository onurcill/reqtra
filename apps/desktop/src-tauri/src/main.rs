//! API Client — Desktop Application Entry Point
//!
//! This is the Tauri backend. It:
//! 1. Initializes the Tokio runtime
//! 2. Registers all IPC command handlers
//! 3. Manages AppState (shared across commands via Tauri's State)
//! 4. Sets up file watcher → Tauri event bridge
//!
//! Architecture invariant: This file is the ONLY place `tauri::` imports appear
//! in the application layer. All business logic lives in the `crates/` workspace members.

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod commands;
mod error;
mod state;
mod watcher_bridge;

use tracing_subscriber::EnvFilter;

use state::AppState;

fn main() {
    // Initialize structured logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("apiclient=info,warn")),
        )
        .init();

    tracing::info!("API Client v{} starting", env!("CARGO_PKG_VERSION"));

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            // Collection management
            commands::collection::open_collection,
            commands::collection::init_collection,
            commands::collection::list_entries,
            commands::collection::refresh_entries,
            commands::collection::close_collection,
            // Request execution
            commands::request::load_request,
            commands::request::load_grpc_request,
            commands::request::save_request,
            commands::request::delete_request,
            commands::request::execute_request,
            commands::grpc::list_proto_files,
            commands::grpc::introspect_proto_file,
            commands::grpc::save_grpc_request,
            commands::grpc::execute_grpc_request,
            commands::import::detect_import_format,
            commands::import::import_collection,
            // Environment
            commands::environment::list_environments,
            commands::environment::set_active_environment,
            commands::environment::get_active_environment,
            commands::environment::save_environment,
            commands::environment::delete_environment,
            // Git
            commands::git::git_status,
            commands::git::current_branch,
            commands::git::file_at_commit,
            commands::git::semantic_diff,
        ])
        .setup(|app| {
            tracing::info!("Tauri setup complete");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
