mod commands;
mod core;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::scan::scan_items,
            commands::system_clean::analyze_system_clean,
            commands::delete::delete_items,
            commands::inventory::list_installed_programs,
            commands::uninstall::uninstall_program,
            commands::uninstall::detect_residuals,
            commands::uninstall::delete_registry_residuals,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}