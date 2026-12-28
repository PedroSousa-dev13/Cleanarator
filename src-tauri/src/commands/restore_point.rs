// Camada fina do ponto de restauro (M6.1). `get_restore_point_status` é só
// leitura (proteção detetada + definições + limiares). `create_restore_point`
// aplica o opt-in das definições e deixa o núcleo verificar a Proteção do
// Sistema ANTES de queimar um UAC — proteção desativada devolve estado tipado
// próprio em vez de falhar em silêncio.
//
// O caminho de CRIAÇÃO nunca é testado por IPC neste ambiente: lançaria UAC
// real (o worker elevado corre `Checkpoint-Computer`). Só o comando de estado
// tem teste IPC — deteção é leitura de registo, sem efeitos.

use crate::core::restore_point::{self, RestorePointFailure, RestorePointStatus, RestorePointStatusReport};
use crate::core::settings;

#[tauri::command]
pub fn get_restore_point_status() -> RestorePointStatusReport {
    restore_point::status_report()
}

/// Cria o ponto de restauro num relançamento elevado (um único UAC). devolve
/// sempre um estado tipado: `Skipped` (opt-in desligado), `ProtectionDisabled`
/// (a dizê-lo em vez de falhar em silêncio) ou `Failed(motivo)`.
#[tauri::command]
pub async fn create_restore_point(description: String) -> RestorePointStatus {
    // Opt-in conservador: funcionalidade desligada → nada é criado nem lançado.
    if !settings::load_current().settings.restore_points {
        return RestorePointStatus::Skipped;
    }
    tauri::async_runtime::spawn_blocking(move || restore_point::create_restore_point(&description))
        .await
        .unwrap_or(RestorePointStatus::Failed(RestorePointFailure::WorkerFailed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};

    /// Só a FORMA do relatório de estado (deteção é leitura de registo — sem
    /// lançamentos nem escritas). O caminho de criação não tem teste IPC de
    /// propósito: abriria UAC real (ver comentário no topo do ficheiro).
    #[test]
    fn status_command_reports_typed_shape_without_touching_the_system() {
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![get_restore_point_status])
            .build(mock_context(noop_assets()))
            .expect("app de teste");
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();

        let value = get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: "get_restore_point_status".into(),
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

        let protection = value["protection"].as_str().unwrap_or_default();
        assert!(
            ["enabled", "disabled", "unknown"].contains(&protection),
            "estado tipado esperado: {value}"
        );
        assert_eq!(value["requiresAdmin"], serde_json::json!(true));
        assert!(value["featureEnabled"].is_boolean());
        assert!(value["minItems"].as_u64().unwrap_or(0) >= 1);
        assert!(value["minBytes"].as_u64().unwrap_or(0) > 0);
        // sessionIntervalMinutes é opcional (null quando ilegível).
        assert!(value["sessionIntervalMinutes"].is_null() || value["sessionIntervalMinutes"].is_u64());
    }
}