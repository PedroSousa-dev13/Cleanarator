mod commands;
mod core;

/// Ponto de entrada headless do worker elevado (M0.1): quando a linha de
/// comando contÃ©m `--elevated-job <ficheiro>`, executa o job sem Tauri/WebView
/// e devolve o cÃ³digo de saÃ­da a usar em `std::process::exit`.
pub fn run_elevated_worker_cli_from_env() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    core::elevation::parse_worker_cli(&args)
}

/// M3.1: worker headless de compactação de vhdx (`--compact-vhdx <ficheiro>`).
pub fn run_compact_worker_cli_from_env() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    core::vhdx::parse_compact_worker_cli(&args)
}

/// M5.2: worker headless da limpeza agendada (`--auto --profile <id>`).
pub fn run_auto_worker_cli_from_env() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    core::scheduler::parse_auto_worker_cli(&args)
}

/// M6.1: worker headless de ponto de restauro (`--restore-point <ficheiro>`).
pub fn run_restore_point_worker_cli_from_env() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    core::restore_point::parse_restore_point_worker_cli(&args)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // DiÃ¡logo nativo de escolha de pasta (FR-08, vertente developer).
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::app_cleanup::analyze_app_cleanup,
            commands::app_cleanup::list_app_processes,
            commands::scan::scan_items,
            commands::scan::disk_capacity,
            commands::scan::analyze_disk,
            commands::scan::open_disk_folder,
            commands::scan::cancel_disk_scan,
            commands::scan::list_disk_scans,
            commands::scan::compare_disk_scans,
            commands::system_clean::analyze_system_clean,
            commands::developer::analyze_global_caches,
            commands::developer::analyze_docker,
            commands::developer::list_vhdx_disks,
            commands::developer::compact_vhdx,
            commands::developer::enable_vhdx_sparse,
            commands::developer::analyze_developer_caches,
            commands::developer::suggest_developer_roots,
            commands::developer::delete_docker_images,
            commands::developer::delete_docker_build_cache,
            commands::delete::delete_items,
            commands::settings::load_settings,
            commands::settings::save_settings,
            commands::diagnostics::export_diagnostics,
            commands::elevation::get_action_capabilities,
            commands::elevation::run_elevated_delete,
            commands::restore_point::get_restore_point_status,
            commands::restore_point::create_restore_point,
            commands::inventory::list_installed_programs,
            commands::report::export_report_csv,
            commands::scheduler::get_schedule_info,
            commands::scheduler::save_schedule,
            commands::scheduler::remove_schedule,
            commands::scheduler::run_schedule_now,
            commands::uninstall::uninstall_program,
            commands::uninstall::detect_residuals,
            commands::uninstall::delete_registry_residuals,
            commands::uninstall::begin_uninstall_snapshot,
            commands::uninstall::list_running_under,
            commands::uninstall::complete_uninstall_analysis,
            commands::uninstall::run_traced_install,
            commands::uninstall::get_program_icon,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}


