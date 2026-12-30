// Camada fina: a análise é só leitura e corre fora da thread principal.
// A remoção reutiliza o comando `delete_items` existente (blocklist e
// exclusões revalidadas no Rust). M0.1: categorias admin vêm com `requiresAdmin`.

use crate::core::delete::blocklist::Blocklist;
use crate::core::settings::{self, ExclusionList};
use crate::core::system_clean::{self, CategoryReport, SystemCleanRoots};

/// Mede as cinco categorias de temporários/caches do sistema (FR-05).
/// Só leitura: nunca apaga nem modifica nada.
#[tauri::command]
pub async fn analyze_system_clean() -> Result<Vec<CategoryReport>, String> {
    let blocklist = Blocklist::windows_default();
    tauri::async_runtime::spawn_blocking(move || {
        let roots = SystemCleanRoots::from_environment();
        let mut reports = system_clean::analyze_system_clean(&roots, &blocklist);
        let current = settings::load_current().settings;
        if !current.exclusions.is_empty() {
            let exclusions = ExclusionList::from_settings(&current);
            for report in &mut reports {
                for item in &mut report.items {
                    item.excluded = exclusions.protects_path(&item.path);
                }
            }
        }
        reports
    })
    .await
    .map_err(|e| e.to_string())
}
