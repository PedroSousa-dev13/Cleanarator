// Relatório da última operação de limpeza (FR-15, etapa 7). O payload chega
// da interface já com os textos PT-PT mapeados (i18n numa só fonte —
// `messages.ts`); o núcleo só constrói e escreve o CSV: puro e testável,
// sem tipos do Tauri (P-01).
//
// Formato escolhido: CSV — abre em folha de cálculo sem dependências. BOM
// UTF-8 (acentos PT-PT no Excel), CRLF, delimitador `;` (convenção pt-PT).

use serde::Deserialize;
use std::fs;
use std::io;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ReportExportItem {
    /// Categoria do item em PT-PT (ex.: «%TEMP% do utilizador», «node_modules»).
    pub category: String,
    pub path: String,
    /// Estado em PT-PT (mapeado da UI a partir de `DeleteStatus`).
    pub status: String,
    pub freed_bytes: u64,
    /// Motivo adicional do executor (ex.: stderr da CLI Docker), quando existir.
    pub reason: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ReportExport {
    /// Origem da operação (ex.: «Limpeza do Sistema»).
    pub source: String,
    /// Data/hora da operação já formatada em PT-PT pela interface.
    pub finished_at: String,
    pub items: Vec<ReportExportItem>,
}

const HEADER: &str = "Data;Operação;Categoria;Item;Estado;Bytes libertados;Motivo";

/// Constrói o CSV do relatório: uma linha por item, com o cabeçalho fixo.
/// Tabela pura — totais e agregações ficam para a interface/folha de cálculo.
pub fn build_report_csv(report: &ReportExport) -> String {
    let mut csv = String::from("\u{FEFF}"); // BOM: o Excel deteta UTF-8 pelos acentos.
    csv.push_str(HEADER);
    for item in &report.items {
        csv.push_str("\r\n");
        let bytes = item.freed_bytes.to_string();
        let reason = item.reason.as_deref().unwrap_or("");
        let fields = [
            report.finished_at.as_str(),
            report.source.as_str(),
            item.category.as_str(),
            item.path.as_str(),
            item.status.as_str(),
            bytes.as_str(),
            reason,
        ];
        for (index, field) in fields.iter().enumerate() {
            if index > 0 {
                csv.push(';');
            }
            csv.push_str(&csv_field(field));
        }
    }
    csv
}

/// Campo CSV: entre aspas quando contém `;`, aspas, CR ou LF; aspas duplicadas.
fn csv_field(value: &str) -> String {
    if value.contains([';', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Escreve o CSV em `path` (cria ou sobrescreve). O caminho vem do diálogo
/// nativo de gravação — a escolha é do utilizador; só o ficheiro é tocado.
pub fn write_report_csv(path: &str, csv: &str) -> io::Result<()> {
    fs::write(path, csv.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::delete::blocklist::Blocklist;
    use crate::core::delete::{self, DeleteStatus};

    fn tmp(name: &str) -> std::path::PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("cleanarator-report-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn item(category: &str, path: &str, status: &str, freed: u64, reason: Option<&str>) -> ReportExportItem {
        ReportExportItem {
            category: category.to_string(),
            path: path.to_string(),
            status: status.to_string(),
            freed_bytes: freed,
            reason: reason.map(str::to_string),
        }
    }

    #[test]
    fn csv_has_bom_ptpt_header_and_one_row_per_item() {
        let report = ReportExport {
            source: "Limpeza do Sistema".to_string(),
            finished_at: "18/12/2026, 14:30".to_string(),
            items: vec![
                item("%TEMP% do utilizador", r"C:\Users\a\AppData\Local\Temp\loose.tmp", "Apagado.", 15, None),
                item("node_modules", r"C:\proj\node_modules", "Apagado.", 1024, None),
            ],
        };
        let csv = build_report_csv(&report);
        assert!(csv.starts_with('\u{FEFF}'), "BOM UTF-8 no início");
        let mut lines = csv.strip_prefix('\u{FEFF}').unwrap().split("\r\n");
        assert_eq!(lines.next(), Some(HEADER));
        assert_eq!(
            lines.next(),
            Some("18/12/2026, 14:30;Limpeza do Sistema;%TEMP% do utilizador;C:\\Users\\a\\AppData\\Local\\Temp\\loose.tmp;Apagado.;15;"),
        );
        assert_eq!(
            lines.next(),
            Some("18/12/2026, 14:30;Limpeza do Sistema;node_modules;C:\\proj\\node_modules;Apagado.;1024;"),
        );
        assert_eq!(lines.next(), None, "sem linha extra no fim");
    }

    #[test]
    fn csv_quotes_fields_with_separator_quotes_or_newlines() {
        let report = ReportExport {
            source: "Limpeza \"A\";B".to_string(),
            finished_at: "18/12/2026, 14:30".to_string(),
            items: vec![item(
                "cat",
                "C:\\temp;a\"b\nc.txt",
                "Falhou.",
                0,
                Some("erro\rde duas linhas"),
            )],
        };
        let csv = build_report_csv(&report);
        // Campo com `;`, `"` e quebra de linha vai entre aspas, aspas duplicadas.
        assert!(csv.contains("\"Limpeza \"\"A\"\";B\""), "fonte entre aspas: {csv}");
        assert!(csv.contains("\"C:\\temp;a\"\"b\nc.txt\""), "caminho entre aspas: {csv}");
        assert!(csv.contains("\"erro\rde duas linhas\""), "motivo entre aspas: {csv}");
    }

    #[test]
    fn csv_lists_failures_with_reason_and_successes_without() {
        let report = ReportExport {
            source: "Limpeza Developer".to_string(),
            finished_at: "18/12/2026, 15:00".to_string(),
            items: vec![
                item("node_modules", r"C:\proj\node_modules", "Apagado.", 10, None),
                item("Cache npm", r"C:\Users\a\AppData\Local\npm-cache", "Em uso por outro programa.", 0, Some("partilha.exe bloqueia")),
            ],
        };
        let csv = build_report_csv(&report);
        assert!(csv.contains("Apagado.;10;"), "sucesso sem motivo");
        assert!(
            csv.contains("Em uso por outro programa.;0;partilha.exe bloqueia"),
            "falha com motivo — nunca silenciada: {csv}",
        );
    }

    #[test]
    fn csv_with_no_items_keeps_the_header() {
        let report = ReportExport {
            source: "Limpeza do Sistema".to_string(),
            finished_at: "18/12/2026, 14:30".to_string(),
            items: Vec::new(),
        };
        assert_eq!(build_report_csv(&report), format!("\u{FEFF}{HEADER}"));
    }

    #[test]
    fn write_report_csv_roundtrips_in_temp_dir() {
        let dir = tmp("write");
        let path = dir.join("relatorio.csv");
        let report = ReportExport {
            source: "Limpeza do Sistema".to_string(),
            finished_at: "18/12/2026, 14:30".to_string(),
            items: vec![item("Lixeira", r"C:\$Recycle.Bin\S-1\file", "Apagado.", 3, None)],
        };
        write_report_csv(&path.to_string_lossy(), &build_report_csv(&report)).unwrap();
        let read_back = fs::read_to_string(&path).unwrap();
        assert_eq!(read_back, build_report_csv(&report));
        fs::remove_dir_all(&dir).ok();
    }

    /// Operação sintética de eliminação em `temp_dir` (nada real é tocado):
    /// o relatório exportado reflete o que o executor apagou/falhou — total,
    /// categoria e motivo da falha (FR-15).
    #[test]
    fn csv_reflects_a_synthetic_delete_operation() {
        let dir = tmp("delete-op");
        let ok_file = dir.join("cache.tmp");
        fs::write(&ok_file, b"12345").unwrap(); // 5 bytes a libertar
        let missing = dir.join("ja-nao-existe.tmp");

        let paths = vec![
            ok_file.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
        ];
        let results = delete::delete_items(
            &paths,
            delete::DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &crate::core::settings::ExclusionList::default(),
            |_| {},
        );
        assert_eq!(results.len(), 2);

        // Mapeamento que a interface faz: estado PT-PT + motivo por item.
        let items: Vec<ReportExportItem> = results
            .iter()
            .map(|result| ReportExportItem {
                category: "Temporários".to_string(),
                path: result.path.clone(),
                status: match result.status {
                    DeleteStatus::Deleted => "Apagado.".to_string(),
                    DeleteStatus::NotFound => "Já não existe.".to_string(),
                    _ => "Não foi possível apagar.".to_string(),
                },
                freed_bytes: result.freed_bytes,
                reason: result.detail.clone(),
            })
            .collect();
        let report = ReportExport {
            source: "Limpeza do Sistema".to_string(),
            finished_at: "18/12/2026, 16:00".to_string(),
            items,
        };

        let out = dir.join("relatorio.csv");
        write_report_csv(&out.to_string_lossy(), &build_report_csv(&report)).unwrap();
        let csv = fs::read_to_string(&out).unwrap();
        let deleted = results.iter().find(|r| r.status == DeleteStatus::Deleted).unwrap();
        let failed = results.iter().find(|r| r.status == DeleteStatus::NotFound).unwrap();
        assert!(csv.contains(&format!("Apagado.;{};", deleted.freed_bytes)), "apagado com bytes: {csv}");
        assert_eq!(deleted.freed_bytes, 5);
        assert!(csv.contains(&format!("{};Já não existe.;0;", failed.path)), "falha com motivo: {csv}");

        fs::remove_dir_all(&dir).ok();
    }
}