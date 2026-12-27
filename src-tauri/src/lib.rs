mod commands;
mod core;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // Diálogo nativo de escolha de pasta (FR-08, vertente developer).
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::scan::scan_items,
            commands::scan::disk_capacity,
            commands::scan::analyze_disk,
            commands::scan::cancel_disk_scan,
            commands::system_clean::analyze_system_clean,
            commands::developer::analyze_global_caches,
            commands::developer::analyze_docker,
            commands::developer::analyze_developer_caches,
            commands::developer::delete_docker_images,
            commands::delete::delete_items,
            commands::inventory::list_installed_programs,
            commands::report::export_report_csv,
            commands::uninstall::uninstall_program,
            commands::uninstall::detect_residuals,
            commands::uninstall::delete_registry_residuals,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}