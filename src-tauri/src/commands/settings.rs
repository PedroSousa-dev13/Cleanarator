// Camada fina de definições (M0.3): valida/sanitiza, chama o núcleo e devolve
// tipos serializáveis. Erros são códigos estáveis mapeados em messages.ts.

use crate::core::settings::{self, Settings, SettingsLoadResult};

#[tauri::command]
pub fn load_settings() -> SettingsLoadResult {
    settings::load_current()
}

#[tauri::command]
pub fn save_settings(settings: Settings) -> Result<Settings, String> {
    settings::save_current(&settings).map_err(|_| "io".to_string())
}
