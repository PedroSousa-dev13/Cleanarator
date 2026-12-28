use crate::core::delete::{self, DeleteItemResult, DeleteMode, DeleteProgress, DeleteReason, DeleteStatus, make_result};
use crate::core::install_guard;
use crate::core::{diagnostics, settings};
use std::collections::HashSet;
use tauri::{AppHandle, Emitter};

#[tauri::command]
pub async fn delete_items(
    app: AppHandle,
    paths: Vec<String>,
    mode: DeleteMode,
) -> Result<Vec<DeleteItemResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Exclusões lidas do disco no momento da remoção — nunca confiam na UI.
        let current_settings = settings::load_current().settings;
        let exclusions = settings::ExclusionList::from_settings(&current_settings);
        // M1.2: guarda de ascendência — nunca apagar pasta igual/ascendente da
        // InstallLocation de outro programa instalado (ProgramData, Common
        // Files, pastas partilhadas). Aplica-se a qualquer remoção de ficheiros.
        let installed = install_guard::installed_program_locations();
        let guarded: HashSet<String> = paths
            .iter()
            .filter(|p| install_guard::find_protecting_program(p, &installed).is_some())
            .cloned()
            .collect();
        let allowed: Vec<String> = paths
            .iter()
            .filter(|p| !guarded.contains(*p))
            .cloned()
            .collect();
        let allowed_results = delete::delete_items(
            &allowed,
            mode,
            &delete::blocklist::Blocklist::windows_default(),
            &exclusions,
            |progress: DeleteProgress| {
                let _ = app.emit("delete:progress", progress);
            },
        );
        // `allowed` preserva a ordem e as repetições de `paths`; `delete_items`
        // devolve exatamente um resultado por entrada, na mesma ordem. Um
        // HashMap por caminho colapsaria caminhos repetidos e falsificaria
        // resultados; o iterador mantém a correspondência 1:1.
        let mut allowed_iter = allowed_results.into_iter();
        let results: Vec<DeleteItemResult> = paths
            .iter()
            .map(|path| {
                if guarded.contains(path) {
                    make_result(
                        path,
                        DeleteStatus::Protected,
                        0,
                        0,
                        Some(DeleteReason::AncestorOfInstalledProgram),
                        None,
                    )
                } else {
                    allowed_iter.next().unwrap_or_else(|| {
                        make_result(path, DeleteStatus::Failed, 0, 0, None, None)
                    })
                }
            })
            .collect();
        // Gate M0: modo Simulate não escreve absolutamente nada em disco
        // (nem logs .jsonl). Só operações reais geram log de diagnóstico.
        if mode != DeleteMode::Simulate && !results.is_empty() {
            diagnostics::log_operation_best_effort("cleanup", mode, &results, None);
        }
        results
    })
    .await
    .map_err(|e| e.to_string())
}
