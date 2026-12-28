// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // M0.1: relançamento elevado (--elevated-job <ficheiro>) executa o job
    // em modo headless ANTES de inicializar o Tauri/WebView2.
    if let Some(code) = cleanarator_lib::run_elevated_worker_cli_from_env() {
        std::process::exit(code);
    }
    // M3.1: worker elevado de compactação de vhdx (--compact-vhdx <ficheiro>).
    if let Some(code) = cleanarator_lib::run_compact_worker_cli_from_env() {
        std::process::exit(code);
    }
    // M5.2: worker headless da limpeza agendada (--auto --profile <id>).
    if let Some(code) = cleanarator_lib::run_auto_worker_cli_from_env() {
        std::process::exit(code);
    }
    // M6.1: worker elevado de ponto de restauro (`--restore-point <ficheiro>`).
    if let Some(code) = cleanarator_lib::run_restore_point_worker_cli_from_env() {
        std::process::exit(code);
    }
    cleanarator_lib::run()
}
