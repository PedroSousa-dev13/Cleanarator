// Camada fina para desinstalação, resíduos, fotografias e rastreio
// (FR-02/03/04; M1.1/M1.2/M2.1/M2.2/M2.3/M2.4). Valida argumentos, chama o
// núcleo e devolve resultados tipados. A remoção de pastas reutiliza o
// comando `delete_items` (blocklist + guarda + motivos); aqui ficam os alvos
// de registo tipados e o fluxo snapshot → diff → remoção confirmada.

use crate::core::delete::{DeleteItemResult, DeleteMode};
use crate::core::install_guard;
use crate::core::processes::{self, RunningProcess};
use crate::core::residuals::{self, ProgramIdentity, RegistryTarget, Residual};
use crate::core::snapshot::{self, BeginSnapshotResult, SnapshotError, UninstallAnalysis, UninstallAnalysisError};
use crate::core::trace::{self, TraceInstallError, TracedInstallResult};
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

/// Deteta resíduos típicos de um programa (FR-03; M1.1/M1.2): pastas com o
/// nome do programa nas raízes (incluindo as raízes extra), atalhos `.lnk`,
/// pasta `InstallLocation`, pasta do fabricante e chaves de desinstalação
/// órfãs. `installed = true` marca a pasta `InstallLocation` como só consulta.
/// Só leitura — a remoção é um passo separado e explícito (FR-04).
#[tauri::command]
pub async fn detect_residuals(
    program_name: String,
    publisher: Option<String>,
    install_location: Option<String>,
    installed: bool,
) -> Result<Vec<Residual>, ()> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = program_name.trim();
        if name.is_empty() {
            return Vec::new();
        }
        let other = install_guard::other_program_locations(name);
        let identity = ProgramIdentity {
            name: name.to_string(),
            publisher: publisher.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()),
            install_location: install_location
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty()),
        };
        residuals::detect_residuals_for(
            &identity,
            &residuals::ResidualRoots::from_environment(),
            &other,
            installed,
        )
    })
    .await
    .map_err(|_| ())
}

/// Apaga APENAS os alvos de registo confirmados pela interface (FR-04;
/// M2.1): chaves de desinstalação, valores `Run`/`RunOnce` ou chaves
/// `Services\<token>`. Allowlist revalidada item a item no núcleo.
#[tauri::command]
pub async fn delete_registry_residuals(
    targets: Vec<RegistryTarget>,
    mode: DeleteMode,
) -> Result<Vec<DeleteItemResult>, ()> {
    tauri::async_runtime::spawn_blocking(move || {
        let current = crate::core::settings::load_current().settings;
        let exclusions = crate::core::settings::ExclusionList::from_settings(&current);
        let results = residuals::delete_registry_residuals(&targets, mode, &exclusions);
        if mode != DeleteMode::Simulate && !results.is_empty() {
            crate::core::diagnostics::log_operation_best_effort(
                "registryCleanup",
                mode,
                &results,
                None,
            );
        }
        results
    })
    .await
    .map_err(|_| ())
}

/// M2.1/M2.2: tira e persiste a primeira fotografia (antes da desinstalação).
#[tauri::command]
pub async fn begin_uninstall_snapshot() -> Result<BeginSnapshotResult, SnapshotError> {
    tauri::async_runtime::spawn_blocking(snapshot::begin_uninstall_snapshot)
        .await
        .map_err(|_| SnapshotError::Io)?
}

/// M2.2: executáveis em execução sob a `InstallLocation` — só lista, nunca
/// mata processos. A UI pede ao utilizador para os fechar.
#[tauri::command]
pub async fn list_running_under(install_location: Option<String>) -> Vec<RunningProcess> {
    tauri::async_runtime::spawn_blocking(move || {
        match install_location {
            Some(location) if !location.trim().is_empty() => {
                processes::running_under_install_location(&location)
            }
            _ => Vec::new(),
        }
    })
    .await
    .unwrap_or_default()
}

/// M2.1/M2.2/M2.3: segunda fotografia + diff + filtros (ou perfil rastreado,
/// quando existe). Devolve candidatos agrupados e quantos foram filtrados.
#[tauri::command]
pub async fn complete_uninstall_analysis(
    snapshot_id: String,
    program_name: String,
    publisher: Option<String>,
    install_location: Option<String>,
) -> Result<UninstallAnalysis, UninstallAnalysisError> {
    tauri::async_runtime::spawn_blocking(move || {
        let identity = ProgramIdentity {
            name: program_name.trim().to_string(),
            publisher: publisher.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()),
            install_location: install_location
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty()),
        };
        snapshot::complete_uninstall_analysis(&snapshot_id, &identity)
    })
    .await
    .map_err(|_| UninstallAnalysisError::Io)?
}

/// M2.3: rastreia uma instalação (fotografia → instalador escolhido pelo
/// utilizador → fotografia → perfil em `Traces\<id>.json`).
#[tauri::command]
pub async fn run_traced_install(
    installer_path: String,
    display_name: Option<String>,
) -> Result<TracedInstallResult, TraceInstallError> {
    tauri::async_runtime::spawn_blocking(move || {
        trace::run_traced_install(&installer_path, display_name.as_deref())
    })
    .await
    .map_err(|_| TraceInstallError::Io)?
}

/// M2.4: ícone do programa como data URL PNG (cache em disco). `None` quando
/// não há `DisplayIcon` legível — a UI mostra a inicial do nome.
#[tauri::command]
pub async fn get_program_icon(display_icon: Option<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        display_icon
            .as_deref()
            .and_then(crate::core::icons::get_icon_data_url)
    })
    .await
    .unwrap_or(None)
}
