// Camada fina para elevação por ação (M0.1): devolve a tabela de capacidades
// para a UI marcar "Requer administrador" e executa UM lote elevado (um único
// UAC) por confirmação. O núcleo revalida blocklist, allowlist e modo.

use crate::core::delete::{DeleteMode, DeleteProgress};
use crate::core::elevation::{
    self, ActionCapability, ElevatedRunResult, ElevationStatus,
};
use crate::core::residuals::RegistryTarget;
use crate::core::restore_point::RestorePointRequest;
use tauri::{AppHandle, Emitter};

#[tauri::command]
pub fn get_action_capabilities() -> Vec<ActionCapability> {
    elevation::action_capabilities()
}

#[tauri::command]
pub async fn run_elevated_delete<R: tauri::Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    registry_targets: Vec<RegistryTarget>,
    mode: DeleteMode,
    // M6.1: ponto de restauro a criar antes das remoções (mesmo job elevado →
    // um único UAC). Opcional: `null` quando a UI não o pede.
    restore_point: Option<RestorePointRequest>,
) -> Result<ElevatedRunResult, String> {
    let total = paths.len() + registry_targets.len();
    let _ = app.emit(
        "delete:progress",
        DeleteProgress { done: 0, total, path: String::new() },
    );
    let out = tauri::async_runtime::spawn_blocking(move || {
        let job = elevation::new_job(paths, registry_targets, mode, restore_point);
        let result = elevation::run_elevated(job, mode);
        if mode != DeleteMode::Simulate && !result.results.is_empty() {
            super::scan::update_disk_index(&result.results);
            let warning = match result.status {
                ElevationStatus::Completed => None,
                other => Some(format!("{other:?}")),
            };
            // Código legível ASCII a partir da variante (ex.: "UacDeclined").
            crate::core::diagnostics::log_operation_best_effort(
                "elevatedCleanup",
                mode,
                &result.results,
                warning.map(|w| w.to_lowercase()),
            );
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = app.emit(
        "delete:progress",
        DeleteProgress { done: total, total, path: String::new() },
    );
    debug_assert!(
        !matches!(out.status, ElevationStatus::Completed) || out.results.len() == total
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};

    #[test]
    fn capabilities_command_exposes_admin_flags_over_ipc() {
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![get_action_capabilities])
            .build(mock_context(noop_assets()))
            .expect("app de teste");
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();

        let value = get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: "get_action_capabilities".into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "http://tauri.localhost".parse().unwrap(),
                body: serde_json::json!({}).into(),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .expect("ipc ok")
        .deserialize::<serde_json::Value>()
        .unwrap();

        let arr = value.as_array().unwrap();
        assert_eq!(arr.len(), 9);
        assert!(arr.iter().any(|c| c["action"] == "systemTemp" && c["requiresAdmin"] == true));
        assert!(arr.iter().any(|c| c["action"] == "userTemp" && c["requiresAdmin"] == false));
    }

    /// Nunca abre UAC real em testes: modo Simulate é recusado no núcleo antes
    /// de lançar qualquer processo e devolve `invalidJob`.
    #[test]
    fn elevated_command_refuses_simulate_without_uac() {
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![run_elevated_delete])
            .build(mock_context(noop_assets()))
            .expect("app de teste");
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();

        let value = get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: "run_elevated_delete".into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "http://tauri.localhost".parse().unwrap(),
                body: serde_json::json!({
                    "paths": [r"C:\Temp\nunca-tocado.txt"],
                    "registryTargets": [],
                    "mode": "simulate",
                })
                .into(),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .expect("ipc ok")
        .deserialize::<serde_json::Value>()
        .unwrap();

        assert_eq!(value["status"], "invalidJob");
        assert_eq!(value["results"][0]["status"], "failed");
    }
}
