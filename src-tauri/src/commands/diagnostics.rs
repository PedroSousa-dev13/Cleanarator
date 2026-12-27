// Camada fina de diagnóstico (M0.5): exporta ZIP pedido pelo utilizador.
// A exportação é só de leitura sobre os logs e devolve erros tipados por código.

use crate::core::diagnostics::{self, DiagnosticExportInfo, DiagnosticsError};

#[tauri::command]
pub fn export_diagnostics(path: String) -> Result<DiagnosticExportInfo, DiagnosticsError> {
    diagnostics::export_diagnostics(&path)
}
