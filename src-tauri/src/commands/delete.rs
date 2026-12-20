use crate::core::delete::{self, DeleteItemResult, DeleteProgress};
use tauri::{AppHandle, Emitter};

#[tauri::command]
pub fn delete_items(app: AppHandle, paths: Vec<String>) -> Vec<DeleteItemResult> {
    delete::delete_items(
        &paths,
        &delete::blocklist::Blocklist::windows_default(),
        |progress: DeleteProgress| {
            let _ = app.emit("delete:progress", progress);
        },
    )
}