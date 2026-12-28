// Camada fina da limpeza por aplicação (M5.1): valida o id da app, chama o
// núcleo e corre a análise fora da thread principal. A remoção reutiliza o
// comando `delete_items` existente (blocklist e exclusões revalidadas no Rust
// no momento da remoção) — não há caminho de remoção paralelo.

use crate::core::app_cleanup::{self, AppCleanupReport, AppCleanupRoots};
use crate::core::delete::blocklist::Blocklist;
use crate::core::processes::{self, RunningProcess};
use crate::core::settings::{self, ExclusionList};

/// M5.1: mede as pastas de cache das aplicações conhecidas (só as que
/// existem). Só leitura: nunca apaga nem modifica nada.
#[tauri::command]
pub async fn analyze_app_cleanup() -> AppCleanupReport {
    tauri::async_runtime::spawn_blocking(|| {
        let roots = AppCleanupRoots::from_environment();
        let blocklist = Blocklist::windows_default();
        let exclusions = ExclusionList::from_settings(&settings::load_current().settings);
        app_cleanup::analyze_app_cleanup(&roots, &blocklist, &exclusions)
    })
    .await
    .unwrap_or(AppCleanupReport {
        apps: Vec::new(),
        total_bytes: 0,
    })
}

/// M5.1: executáveis em execução de uma aplicação (só lista, nunca mata —
/// invariante 5). Id fora da tabela declarativa → código de erro estável
/// `unknownApp`; o texto PT-PT vive em `src/i18n/messages.ts`.
#[tauri::command]
pub async fn list_app_processes(app_id: String) -> Result<Vec<RunningProcess>, String> {
    let rule = app_cleanup::APP_RULES
        .iter()
        .find(|rule| rule.app_id == app_id)
        .ok_or_else(|| "unknownApp".to_string())?;
    let names = rule.processes;
    tauri::async_runtime::spawn_blocking(move || {
        processes::running_by_name(&processes::list_running_processes(), names)
    })
    .await
    .map_err(|e| e.to_string())
}