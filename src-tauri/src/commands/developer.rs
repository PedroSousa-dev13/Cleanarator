// Camada fina da vertente developer (FR-08/09/10): valida as pastas raiz,
// chama o núcleo e corre a análise fora da thread principal. A remoção de
// pastas reutiliza o comando `delete_items` existente (blocklist revalidada);
// o único caminho Docker é `delete_docker_images` — só ids confirmados,
// nunca volumes.

use crate::core::delete::DeleteItemResult;
use crate::core::delete::blocklist::Blocklist;
use crate::core::developer::{self, DeveloperScanReport};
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
        return Err("Nenhuma pasta raiz foi indicada.".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let blocklist = Blocklist::windows_default();
        let root_reports = developer::analyze_developer_roots(&roots, &blocklist);
        let docker_report = (!projects_only.unwrap_or(false))
            .then(|| docker::collect_docker(&mut docker::run_docker_cli));
        DeveloperScanReport {
            roots: root_reports,
            docker: docker_report,
        }
    })
    .await
    .map_err(|e| format!("A análise falhou: {e}"))
}

#[tauri::command]
pub async fn analyze_global_caches() -> Result<Vec<developer::DevRootReport>, ()> {
    tauri::async_runtime::spawn_blocking(|| developer::global_caches(&Blocklist::windows_default()))
        .await
        .map_err(|_| ())?
        .map_err(|_| ())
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
pub async fn delete_docker_images(ids: Vec<String>) -> Result<Vec<DeleteItemResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        docker::delete_docker_images(&mut docker::run_docker_cli, &ids)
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
        assert!(message.contains("pasta"), "motivo esperado: {error}");
    }
}
