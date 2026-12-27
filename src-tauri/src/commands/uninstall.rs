// Camada fina para desinstalação e resíduos (FR-02/03/04): valida, chama o
// núcleo e devolve resultados tipados. A remoção de pastas reutiliza o
// comando `delete_items` existente (blocklist + motivos por item); aqui só
// há a remoção de chaves de registo, com as mesmas garantias.

use crate::core::delete::DeleteItemResult;
use crate::core::residuals::{self, Residual};
use crate::core::uninstall::{self, DEFAULT_TIMEOUT_SECS, UninstallResult};

/// Executa o desinstalador oficial e aguarda o fim (FR-02).
/// `uninstall_string` é a linha `UninstallString`/`QuietUninstallString`
/// escolhida pela interface; o núcleo nunca apaga nada por conta própria.
#[tauri::command]
pub async fn uninstall_program(uninstall_string: String) -> Result<UninstallResult, ()> {
    tauri::async_runtime::spawn_blocking(move || {
        let programs = crate::core::inventory::read_installed_programs().map_err(|_| ())?;
        if !programs.iter().any(|p| {
            p.uninstall_string
                .as_ref()
                .or(p.quiet_uninstall_string.as_ref())
                == Some(&uninstall_string)
        }) {
            return Err(());
        }
        Ok(uninstall::run_official_uninstaller(
            &uninstall_string,
            DEFAULT_TIMEOUT_SECS,
        ))
    })
    .await
    .map_err(|_| ())?
}

/// Deteta resíduos típicos de um programa (FR-03): pastas em Program Files
/// e AppData com o nome do programa, e chaves de desinstalação órfãs.
/// Só leitura — a remoção é um passo separado e explícito (FR-04).
#[tauri::command]
pub async fn detect_residuals(program_name: String) -> Result<Vec<Residual>, ()> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = program_name.trim();
        if name.is_empty() {
            return Vec::new();
        }
        residuals::detect_residuals(name, &residuals::ResidualRoots::from_environment())
    })
    .await
    .map_err(|_| ())
}

/// Apaga APENAS as chaves de registo da lista confirmada pela interface
/// (FR-04). Caminhos fora das raiz de desinstalação são devolvidos como
/// `Protected`; cada item devolve sempre um estado com motivo.
#[tauri::command]
pub async fn delete_registry_residuals(keys: Vec<String>) -> Result<Vec<DeleteItemResult>, ()> {
    tauri::async_runtime::spawn_blocking(move || residuals::delete_registry_residuals(&keys))
        .await
        .map_err(|_| ())
}
