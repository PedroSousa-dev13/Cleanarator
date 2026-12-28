// Camada fina e auditável: valida argumentos, chama o núcleo, devolve erros
// com motivo e emite eventos de progresso quando aplicável (P-01).
pub mod app_cleanup;
pub mod delete;
pub mod developer;
pub mod diagnostics;
pub mod elevation;
pub mod inventory;
pub mod report;
pub mod restore_point;
pub mod scan;
pub mod scheduler;
pub mod settings;
pub mod system_clean;
pub mod uninstall;
