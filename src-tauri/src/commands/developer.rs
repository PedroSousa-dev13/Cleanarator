// Camada fina da vertente developer (FR-08/09/10): valida as pastas raiz,
// chama o núcleo e corre a análise fora da thread principal. A remoção de
// pastas reutiliza o comando `delete_items` existente (blocklist revalidada);
// o único caminho Docker é `delete_docker_images` — só ids confirmados,
// nunca volumes.

use crate::core::delete::{DeleteItemResult, DeleteMode};
use crate::core::delete::blocklist::Blocklist;
use crate::core::developer::{
    self, DevNotRemovableReason, DevRemoval, DevRootReport, DeveloperScanReport,
};
use crate::core::settings::{self, ExclusionList};

fn apply_exclusions(roots: &mut [DevRootReport], exclusions: &ExclusionList) {
    if exclusions.is_empty() {
        return;
    }
    for root in roots {
        for artifact in &mut root.artifacts {
            if exclusions.protects_path(&artifact.path) {
                artifact.removal = DevRemoval::NotRemovable {
                    reason: DevNotRemovableReason::Excluded,
                };
            }
        }
    }
}
use crate::core::docker;

/// Analisa as pastas raiz escolhidas pelo utilizador e mede os artefactos de
/// build (FR-08/FR-09). Só leitura: nunca apaga nem modifica nada. A análise
/// corre fora da thread principal para não bloquear a interface (NFR-01).
#[tauri::command]
pub async fn analyze_developer_caches(
    roots: Vec<String>,
    projects_only: Option<bool>,
) -> Result<DeveloperScanReport, String> {
    let roots: Vec<String> = roots
        .into_iter()
        .map(|root| root.trim().to_string())
        .filter(|root| !root.is_empty())
        .collect();
    if roots.is_empty() {
        // Nunca se varre o disco inteiro por defeito: sem pastas, sem análise.
        // Código de erro estável — o texto PT-PT vive em messages.ts.
        return Err("noRoots".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let blocklist = Blocklist::windows_default();
        let mut root_reports = developer::analyze_developer_roots(&roots, &blocklist);
        let current = settings::load_current().settings;
        apply_exclusions(&mut root_reports, &ExclusionList::from_settings(&current));
        let docker_report = (!projects_only.unwrap_or(false))
            .then(|| docker::collect_docker(&mut docker::run_docker_cli));
        DeveloperScanReport {
            roots: root_reports,
            docker: docker_report,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// WP3: sugestões opcionais de pastas de projetos existentes. A UI nunca as
/// adiciona automaticamente — só o clique explícito do utilizador chama
/// `addRoots`.
#[tauri::command]
pub async fn suggest_developer_roots(roots: Vec<String>) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || developer::suggest_developer_roots(&roots))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn analyze_global_caches() -> Result<Vec<developer::DevRootReport>, ()> {
    tauri::async_runtime::spawn_blocking(|| {
        let current = settings::load_current().settings;
        match developer::global_caches(&Blocklist::windows_default()) {
            Ok(mut roots) => {
                apply_exclusions(&mut roots, &ExclusionList::from_settings(&current));
                Ok(roots)
            }
            Err(_) => Err(()),
        }
    })
        .await
        .map_err(|_| ())?
        .map_err(|_| ())
}

/// M3.1: discos virtuais WSL/Docker Desktop encontrados (só leitura).
#[tauri::command]
pub async fn list_vhdx_disks() -> Vec<crate::core::vhdx::VhdxDisk> {
    tauri::async_runtime::spawn_blocking(crate::core::vhdx::discover_vhdx)
        .await
        .unwrap_or_default()
}

/// M3.1: compacta um vhdx (nunca apaga) num relançamento elevado. O disco é
/// revalidado contra a descoberta real antes de lançar o worker.
#[tauri::command]
pub async fn compact_vhdx(disk: crate::core::vhdx::VhdxDisk) -> crate::core::vhdx::CompactRunResult {
    tauri::async_runtime::spawn_blocking(move || {
        let discovered = crate::core::vhdx::discover_vhdx();
        match discovered
            .into_iter()
            .find(|candidate| candidate.path.eq_ignore_ascii_case(&disk.path))
        {
            Some(real) => crate::core::vhdx::run_compact(real),
            None => crate::core::vhdx::CompactRunResult {
                status: crate::core::vhdx::CompactStatus::InvalidDisk,
                disk_id: disk.id,
                path: disk.path,
                strategy: crate::core::vhdx::CompactStrategy::Diskpart,
                before_bytes: disk.size_bytes,
                after_bytes: disk.size_bytes,
                saved_bytes: 0,
                steps: Vec::new(),
            },
        }
    })
    .await
    .unwrap_or_else(|_| crate::core::vhdx::CompactRunResult {
        status: crate::core::vhdx::CompactStatus::WorkerFailed,
        disk_id: String::new(),
        path: String::new(),
        strategy: crate::core::vhdx::CompactStrategy::Diskpart,
        before_bytes: 0,
        after_bytes: 0,
        saved_bytes: 0,
        steps: Vec::new(),
    })
}

/// WP4: ativa `--set-sparse true` sem UAC (WSL 2.4+). O disco é revalidado
/// contra a descoberta real; nunca apaga nem compacta o `.vhdx`.
#[tauri::command]
pub async fn enable_vhdx_sparse(disk: crate::core::vhdx::VhdxDisk) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        let discovered = crate::core::vhdx::discover_vhdx();
        match discovered
            .into_iter()
            .find(|candidate| candidate.path.eq_ignore_ascii_case(&disk.path))
        {
            Some(real) => {
                crate::core::vhdx::enable_sparse_for(&real, &mut crate::core::vhdx::SystemRunner).0
            }
            None => false,
        }
    })
    .await
    .unwrap_or(false)
}

#[tauri::command]
pub async fn analyze_docker() -> Result<docker::DockerReport, ()> {
    tauri::async_runtime::spawn_blocking(|| docker::collect_docker(&mut docker::run_docker_cli))
        .await
        .map_err(|_| ())
}

/// Apaga imagens Docker órfãs APENAS pelos ids da lista confirmada pela
/// interface (FR-10), via `docker rmi`. Volumes nunca são apagados aqui.
/// Cada id devolve sempre um resultado com motivo.
#[tauri::command]
pub async fn delete_docker_images(
    ids: Vec<String>,
    mode: DeleteMode,
) -> Result<Vec<DeleteItemResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let results = docker::delete_docker_images(&mut docker::run_docker_cli, &ids, mode);
        if mode != DeleteMode::Simulate && !results.is_empty() {
            crate::core::diagnostics::log_operation_best_effort(
                "dockerCleanup",
                mode,
                &results,
                None,
            );
        }
        results
    })
    .await
    .map_err(|e| e.to_string())
}

/// WP4: apaga entradas confirmadas do build cache por id (`docker buildx prune
/// --filter id=`). Volumes e `docker system prune -a` nunca são invocados.
#[tauri::command]
pub async fn delete_docker_build_cache(
    ids: Vec<String>,
    mode: DeleteMode,
) -> Result<Vec<DeleteItemResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let results = docker::delete_docker_build_cache(&mut docker::run_docker_cli, &ids, mode);
        if mode != DeleteMode::Simulate && !results.is_empty() {
            crate::core::diagnostics::log_operation_best_effort(
                "dockerBuildCacheCleanup",
                mode,
                &results,
                None,
            );
        }
        results
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-devcmd-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Corre o comando pelo IPC do Tauri e devolve a resposta já desserializada.
    fn invoke_analyze(roots: Vec<String>) -> Result<serde_json::Value, serde_json::Value> {
        use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};

        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![analyze_developer_caches])
            .build(mock_context(noop_assets()))
            .expect("app de teste");
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();

        get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: "analyze_developer_caches".into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "http://tauri.localhost".parse().unwrap(),
                body: serde_json::json!({ "roots": roots }).into(),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|body| body.deserialize::<serde_json::Value>().unwrap())
    }

    #[test]
    fn command_reports_artifacts_only_in_chosen_roots_in_the_ui_shape() {
        let base = tmp("ipc");
        let root = base.join("projeto");
        // Artefactos sintéticos dentro da raiz (nada real é tocado).
        fs::create_dir_all(root.join("target").join("debug")).unwrap();
        fs::write(root.join("target").join("debug").join("app.exe"), b"12345").unwrap();
        fs::create_dir_all(root.join("node_modules").join("pkg")).unwrap();
        fs::write(
            root.join("node_modules").join("pkg").join("i.js"),
            b"1234567890",
        )
        .unwrap();
        // Decoy fora da raiz: nunca pode ser detetado.
        fs::create_dir_all(base.join("fora").join("node_modules")).unwrap();
        fs::write(base.join("fora").join("node_modules").join("x"), b"99999").unwrap();

        let response = invoke_analyze(vec![root.to_string_lossy().into_owned()])
            .expect("comando devolveu erro");

        // Forma camelCase que os bindings tipados da UI esperam.
        let roots = response["roots"].as_array().expect("roots");
        assert_eq!(roots.len(), 1);
        assert_eq!(
            roots[0]["path"].as_str(),
            Some(root.to_string_lossy().as_ref())
        );
        assert!(roots[0]["error"].is_null());
        let artifacts = roots[0]["artifacts"].as_array().expect("artifacts");
        assert_eq!(artifacts.len(), 2);
        for artifact in artifacts {
            assert!(artifact["artifactType"].as_str().is_some());
            assert!(artifact["path"].as_str().is_some());
            assert!(artifact["sizeBytes"].as_u64().is_some());
            assert!(artifact["removal"]["code"].as_str().is_some());
        }
        let size_of = |artifact_type: &str| {
            artifacts
                .iter()
                .find(|artifact| artifact["artifactType"].as_str() == Some(artifact_type))
                .and_then(|artifact| artifact["sizeBytes"].as_u64())
        };
        assert_eq!(size_of("rustTarget"), Some(5));
        assert_eq!(size_of("nodeModules"), Some(10));
        assert!(
            artifacts
                .iter()
                .all(|artifact| !artifact["path"].as_str().unwrap().contains("fora")),
            "decoy fora da raiz não pode ser detetado"
        );

        // Docker: disponível com listas, ou indisponível com motivo — nunca rebenta.
        let docker_report = &response["docker"];
        if docker_report["available"].as_bool() == Some(true) {
            assert!(docker_report["danglingImages"].as_array().is_some());
            assert!(docker_report["unusedVolumes"].as_array().is_some());
        } else {
            assert!(docker_report["reason"].as_str().is_some());
        }

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn command_without_roots_refuses_instead_of_scanning_everything() {
        let error = invoke_analyze(vec!["  ".to_string()]).expect_err("sem pastas tem de falhar");
        let message = error.as_str().unwrap_or_default();
        assert_eq!(message, "noRoots", "código tipado esperado: {error}");
    }
}
