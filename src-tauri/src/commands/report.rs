// Camada fina da exportação do relatório (FR-15, etapa 7): valida o caminho
// — escolhido pelo utilizador no diálogo nativo de gravação —, chama o núcleo
// e escreve o CSV. Só o ficheiro de relatório é tocado; nunca há apagamento.

use crate::core::report::{self, ReportExport};
use serde::Serialize;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum ExportErrorCode {
    InvalidPath,
    Io,
}

/// Exporta o relatório da última operação de limpeza para `path` em CSV.
#[tauri::command]
pub fn export_report_csv(report: ReportExport, path: String) -> Result<(), ExportErrorCode> {
    let path = path.trim();
    if path.is_empty() {
        return Err(ExportErrorCode::InvalidPath);
    }
    let csv = report::build_report_csv(&report);
    report::write_report_csv(path, &csv).map_err(|_| ExportErrorCode::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("cleanarator-reportcmd-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_report_json() -> serde_json::Value {
        serde_json::json!({
            "source": "Limpeza do Sistema",
            "finishedAt": "18/12/2026, 14:30",
            "items": [
                {
                    "category": "%TEMP% do utilizador",
                    "path": "C:\\Users\\a\\AppData\\Local\\Temp;a\"b.txt",
                    "status": "Apagado.",
                    "freedBytes": 15,
                    "reason": null
                },
                {
                    "category": "node_modules",
                    "path": "C:\\proj\\node_modules",
                    "status": "Em uso por outro programa.",
                    "freedBytes": 0,
                    "reason": "partilha.exe bloqueia"
                }
            ]
        })
    }

    #[test]
    fn command_writes_the_csv_to_the_chosen_path() {
        let dir = tmp("write");
        let path = dir.join("relatorio.csv");
        let report: ReportExport = serde_json::from_value(sample_report_json()).unwrap();

        export_report_csv(report, path.to_string_lossy().into_owned()).unwrap();

        let csv = fs::read_to_string(&path).unwrap();
        assert!(csv.starts_with("\u{FEFF}Data;Operação;Categoria;Item;Estado;Bytes libertados;Motivo"));
        assert!(csv.contains("\"C:\\Users\\a\\AppData\\Local\\Temp;a\"\"b.txt\""), "campo com ; e \" entre aspas");
        assert!(csv.contains("Apagado.;15;"), "sucesso com bytes");
        assert!(
            csv.contains("Em uso por outro programa.;0;partilha.exe bloqueia"),
            "falha com motivo — nunca silenciada",
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn command_refuses_an_empty_path() {
        let report: ReportExport = serde_json::from_value(sample_report_json()).unwrap();
        assert_eq!(export_report_csv(report, "   ".to_string()), Err(ExportErrorCode::InvalidPath));
    }

    /// Corre o comando pelo IPC do Tauri (como a interface o chama) e devolve
    /// a resposta já desserializada — apanha descompasso de nomes camelCase.
    #[test]
    fn command_over_ipc_writes_the_report() {
        use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};

        let dir = tmp("ipc");
        let path = dir.join("relatorio.csv");
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![export_report_csv])
            .build(mock_context(noop_assets()))
            .expect("app de teste");
        let webview =
            tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();

        let body = serde_json::json!({ "report": sample_report_json(), "path": path.to_string_lossy() });
        let response = get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: "export_report_csv".into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "http://tauri.localhost".parse().unwrap(),
                body: body.into(),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        );
        assert!(response.is_ok(), "comando IPC falhou: {response:?}");

        let csv = fs::read_to_string(&path).unwrap();
        assert!(csv.contains("%TEMP% do utilizador"));
        assert!(csv.contains("Apagado.;15;"));
        fs::remove_dir_all(&dir).ok();
    }
}