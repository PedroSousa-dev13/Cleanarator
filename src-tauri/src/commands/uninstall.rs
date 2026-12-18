// Camada fina para desinstalação e resíduos (FR-02/03/04): valida, chama o
// núcleo e devolve resultados tipados. A remoção de pastas reutiliza o
// comando `delete_items` existente (blocklist + motivos por item); aqui só
// há a remoção de chaves de registo, com as mesmas garantias.

use crate::core::delete::DeleteItemResult;
use crate::core::residuals::{self, Residual};
use crate::core::uninstall::{self, UninstallResult, DEFAULT_TIMEOUT_SECS};

/// Executa o desinstalador oficial e aguarda o fim (FR-02).
/// `uninstall_string` é a linha `UninstallString`/`QuietUninstallString`
/// escolhida pela interface; o núcleo nunca apaga nada por conta própria.
#[tauri::command]
pub fn uninstall_program(uninstall_string: String) -> UninstallResult {
    uninstall::run_official_uninstaller(&uninstall_string, DEFAULT_TIMEOUT_SECS)
}

/// Deteta resíduos típicos de um programa (FR-03): pastas em Program Files
/// e AppData com o nome do programa, e chaves de desinstalação órfãs.
/// Só leitura — a remoção é um passo separado e explícito (FR-04).
#[tauri::command]
pub fn detect_residuals(program_name: String) -> Vec<Residual> {
    let name = program_name.trim();
    if name.is_empty() {
        return Vec::new();
    }
    residuals::detect_residuals(name, &residuals::ResidualRoots::from_environment())
}

/// Apaga APENAS as chaves de registo da lista confirmada pela interface
/// (FR-04). Caminhos fora das raiz de desinstalação são devolvidos como
/// `Protected`; cada item devolve sempre um estado com motivo.
#[tauri::command]
pub fn delete_registry_residuals(keys: Vec<String>) -> Vec<DeleteItemResult> {
    residuals::delete_registry_residuals(&keys)
}