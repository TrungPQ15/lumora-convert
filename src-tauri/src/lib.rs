//! Lumora Convert desktop shell: opens the window and exposes the engine to
//! the Leptos interface through Tauri commands.

mod commands;

use tauri::{Manager, WindowEvent};

use commands::Session;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Session::new())
        .on_window_event(|window, event| {
            // Closing in the middle of a batch first stops it, so no half
            // written file and no LibreOffice process stay behind. The batch
            // closes the window when it ends.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.state::<Session>().stop_and_close()
            {
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::capabilities,
            commands::inspect,
            commands::pick_files,
            commands::pick_folder,
            commands::convert,
            commands::cancel,
            commands::open_result,
            commands::reveal_result,
            commands::open_sponsor_page,
        ])
        .run(tauri::generate_context!())
        .expect("Lumora Convert failed to start");
}
