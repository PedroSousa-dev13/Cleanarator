// Camada fina: a análise é só leitura e corre fora da thread principal.
// A remoção reutiliza o comando `delete_items` existente (blocklist
// revalidada, motivo por item) — não há aqui nenhum caminho de apagamento.

use crate::core::delete::blocklist::Blocklist;
use crate::core::system_clean::{self, CategoryReport, SystemCleanRoots};

/// Mede as cinco categorias de temporários/caches do sistema (FR-05).
/// Só leitura: nunca apaga nem modifica nada.
#[tauri::command]
pub async fn analyze_system_clean() -> Result<Vec<CategoryReport>, String> {
    let blocklist = Blocklist::windows_default();
    // A varredura pode demorar em pastas temporárias grandes; fora da
    // thread principal para não bloquear a interface (NFR-01).
    tauri::async_runtime::spawn_blocking(move || {
        let roots = SystemCleanRoots::from_environment();
        let mut reports = system_clean::analyze_system_clean(&roots, &blocklist);
        for report in &mut reports {
            use system_clean::CleanCategoryId::{SystemTemp, WindowsUpdateTemp};
            if matches!(report.id, SystemTemp | WindowsUpdateTemp) {
                for item in &mut report.items {
                    item.protected = true;
                }
            }
        }
        reports
    })
    .await
    .map_err(|e| format!("a análise falhou: {e}"))
}
