use crate::core::inventory::{read_installed_programs, InstalledProgram, InventoryError};

#[tauri::command]
pub async fn list_installed_programs() -> Result<Vec<InstalledProgram>, InventoryError> {
    tauri::async_runtime::spawn_blocking(read_installed_programs)
        .await
        .map_err(|_| InventoryError::Io)?
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Corre o comando pelo IPC do Tauri e devolve a resposta já desserializada.
    fn invoke_list() -> Result<Vec<serde_json::Value>, serde_json::Value> {
        use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};

        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![list_installed_programs])
            .build(mock_context(noop_assets()))
            .expect("app de teste");
        let webview =
            tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();

        get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: "list_installed_programs".into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "http://tauri.localhost".parse().unwrap(),
                body: tauri::ipc::InvokeBody::default(),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|body| body.deserialize::<Vec<serde_json::Value>>().unwrap())
    }

    #[test]
    fn command_returns_real_programs_in_the_shape_the_ui_expects() {
        let programs = invoke_list().expect("comando devolveu erro");

        assert!(!programs.is_empty(), "nenhum programa devolvido");
        println!(
            "comando list_installed_programs devolveu {} programas",
            programs.len()
        );
        for program in programs.iter().take(3) {
            println!(
                "  {} | editora={} | versão={} | data={}",
                program["name"].as_str().unwrap_or("?"),
                program["publisher"].as_str().unwrap_or("não disponível"),
                program["version"].as_str().unwrap_or("não disponível"),
                program["installDate"].as_str().unwrap_or("não disponível"),
            );
        }
        for program in &programs {
            // camelCase do núcleo Rust, como os bindings tipados esperam.
            let name = program.get("name").and_then(|v| v.as_str());
            assert!(name.is_some_and(|n| !n.trim().is_empty()));
            assert!(program.get("publisher").is_some_and(|v| v.is_string() || v.is_null()));
            assert!(program.get("version").is_some_and(|v| v.is_string() || v.is_null()));
            assert!(
                program
                    .get("installDate")
                    .is_some_and(|v| v.is_string() || v.is_null())
            );
        }
    }
}