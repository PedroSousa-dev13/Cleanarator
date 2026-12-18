// Camada fina da vertente developer (FR-08/09/10): valida as pastas raiz,
// chama o núcleo e corre a análise fora da thread principal. A remoção de
// pastas reutiliza o comando `delete_items` existente (blocklist revalidada);
// o único caminho Docker é `delete_docker_images` — só ids confirmados,
// nunca volumes.

use crate::core::delete::blocklist::Blocklist;
use crate::core::delete::DeleteItemResult;
use crate::core::developer::{self, DeveloperScanReport};
use crate::core::docker;

/// Analisa as pastas raiz escolhidas pelo utilizador e mede os artefactos de
/// build (FR-08/FR-09). Só leitura: nunca apaga nem modifica nada. A análise
/// corre fora da thread principal para não bloquear a interface (NFR-01).
#[tauri::command]
pub async fn analyze_developer_caches(roots: Vec<String>) -> Result<DeveloperScanReport, String> {
    let roots: Vec<String> = roots
        .into_iter()
        .map(|root| root.trim().to_string())
        .filter(|root| !root.is_empty())
        .collect();
    if roots.is_empty() {
        // Nunca se varre o disco inteiro por defeito: sem pastas, sem análise.
        return Err("Nenhuma pasta raiz foi indicada.".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let blocklist = Blocklist::windows_default();
        let root_reports = developer::analyze_developer_roots(&roots, &blocklist);
        let docker_report = docker::collect_docker(&mut docker::run_docker_cli);
        DeveloperScanReport {
            roots: root_reports,
            docker: docker_report,
        }
    })
    .await
    .map_err(|e| format!("A análise falhou: {e}"))
}

/// Apaga imagens Docker órfãs APENAS pelos ids da lista confirmada pela
/// interface (FR-10), via `docker rmi`. Volumes nunca são apagados aqui.
/// Cada id devolve sempre um resultado com motivo.
#[tauri::command]
pub fn delete_docker_images(ids: Vec<String>) -> Vec<DeleteItemResult> {
    docker::delete_docker_images(&mut docker::run_docker_cli, &ids)
}