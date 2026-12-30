// Camada fina de agendamento (M5.2): regista/remove a tarefa no Programador
// de Tarefas, consulta o estado e lança "Executar agora" sem elevação.
// Erros são códigos estáveis mapeados em messages.ts (nunca texto de sistema).

use crate::core::scheduler::{
    self, ScheduleInfo, ScheduleRemoveResult, ScheduleRunResult, ScheduleSaveResult,
};
use crate::core::settings::ScheduleProfile;

#[tauri::command]
pub fn get_schedule_info() -> ScheduleInfo {
    scheduler::get_schedule_info()
}

#[tauri::command]
pub fn save_schedule(profile: ScheduleProfile) -> ScheduleSaveResult {
    scheduler::save_schedule(profile)
}

#[tauri::command]
pub fn remove_schedule() -> ScheduleRemoveResult {
    scheduler::remove_schedule()
}

#[tauri::command]
pub async fn run_schedule_now(expected: ScheduleProfile) -> ScheduleRunResult {
    tauri::async_runtime::spawn_blocking(move || scheduler::run_schedule_now(&expected))
        .await
        .unwrap_or(ScheduleRunResult {
            status: scheduler::ScheduleRunStatus::WorkerFailed,
            report: None,
        })
}
