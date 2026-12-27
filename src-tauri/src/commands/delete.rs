use crate::core::delete::{self, DeleteItemResult, DeleteProgress};
use tauri::{AppHandle, Emitter};

#[tauri::command]
pub async fn delete_items(app: AppHandle, paths: Vec<String>) -> Result<Vec<DeleteItemResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
    delete::delete_items(
        &paths,
        &delete::blocklist::Blocklist::windows_default(),
        |progress: DeleteProgress| {
            let _ = app.emit("delete:progress", progress);
        },
    )
    }).await.map_err(|e| e.to_string())
}