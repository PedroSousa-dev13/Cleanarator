// Inventário de programas instalados (FR-01). Só leitura: chaves de
// desinstalação do registo do Windows (HKLM e HKCU, vistas de 64 e 32 bits),
// devolvendo nome, editora, versão e data de instalação. Campos ausentes
// ficam `None` — a interface mostra "não disponível".

use serde::Serialize;
use std::io;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstalledProgram {
    pub name: String,
    pub publisher: Option<String>,
    pub version: Option<String>,
    pub size_bytes: Option<u64>,
    /// ISO `YYYY-MM-DD`, quando o registo tiver data legível.
    pub install_date: Option<String>,
    /// Comando oficial de desinstalação — lido já para a etapa 4.
    pub uninstall_string: Option<String>,
    /// Desinstalação silenciosa, quando o registo a tiver (etapa 4).
    pub quiet_uninstall_string: Option<String>,
    /// M1.1: pasta de instalação normalizada (aspas/%VAR% removidos),
    /// só quando o registo a tiver e for um caminho absoluto válido.
    pub install_location: Option<String>,
    /// M1.1: caminho do ícone normalizado (`DisplayIcon` sem `,0`).
    pub display_icon: Option<String>,
}

/// Valores crus de uma chave `Uninstall`, tal como o registo os devolve.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RawEntry {
    pub display_name: Option<String>,
    pub publisher: Option<String>,
    pub version: Option<String>,
    pub size_bytes: Option<u64>,
    pub install_date: Option<String>,
    pub system_component: bool,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
    pub install_location: Option<String>,
    pub display_icon: Option<String>,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum InventoryError {
    AccessDenied,
    Io,
}

pub const UNINSTALL_PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
pub const UNINSTALL_PATH_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

/// Lê as chaves de desinstalação da máquina (64 e 32 bits) e do utilizador.
/// Uma raiz ilegível não invalida as restantes; só quando nenhuma raiz é
/// legível é devolvido erro com motivo.
pub fn read_installed_programs() -> Result<Vec<InstalledProgram>, InventoryError> {
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let roots: [(&RegKey, &str); 3] = [
        (&machine, UNINSTALL_PATH),
        (&machine, UNINSTALL_PATH_32),
        (&user, UNINSTALL_PATH),
    ];

    let mut raw: Vec<RawEntry> = Vec::new();
    let mut failures: Vec<io::Error> = Vec::new();
    let mut readable = 0usize;

    for (hive, path) in roots {
        match hive.open_subkey(path) {
            Ok(key) => {
                readable += 1;
                read_entries(&key, &mut raw);
            }
            // Raiz inexistente neste SO: não é falha.
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => failures.push(err),
        }
    }

    if readable == 0 {
        return Err(classify_failure(&failures));
    }
    Ok(programs_from_raw(&raw))
}

fn read_entries(key: &RegKey, out: &mut Vec<RawEntry>) {
    for name in key.enum_keys().flatten() {
        if let Ok(entry) = key.open_subkey(&name) {
            out.push(read_entry(&entry));
        }
    }
}

fn read_entry(key: &RegKey) -> RawEntry {
    let text = |value: &str| key.get_value::<String, _>(value).ok();
    RawEntry {
        display_name: text("DisplayName"),
        publisher: text("Publisher"),
        version: text("DisplayVersion"),
        size_bytes: key.get_value::<u32, _>("EstimatedSize").ok().map(|kb| u64::from(kb) * 1024),
        install_date: text("InstallDate"),
        system_component: key.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1,
        uninstall_string: text("UninstallString"),
        quiet_uninstall_string: text("QuietUninstallString"),
        install_location: text("InstallLocation"),
        display_icon: text("DisplayIcon"),
    }
}

/// Regra de visibilidade das "Apps & Features" do Windows: entra quem tem nome
/// visível e não está escondido como componente de sistema (`SystemComponent`).
pub fn entry_to_program(raw: &RawEntry) -> Option<InstalledProgram> {
    let name = clean(raw.display_name.as_deref())?;
    if raw.system_component {
        return None;
    }
    Some(InstalledProgram {
        name,
        size_bytes: raw.size_bytes,
        publisher: clean(raw.publisher.as_deref()),
        version: clean(raw.version.as_deref()),
        install_date: normalize_install_date(raw.install_date.as_deref()),
        uninstall_string: clean(raw.uninstall_string.as_deref()),
        quiet_uninstall_string: clean(raw.quiet_uninstall_string.as_deref()),
        install_location: normalize_install_location(raw.install_location.as_deref()),
        display_icon: normalize_display_icon(raw.display_icon.as_deref()),
    })
}

/// Normaliza `InstallLocation` do registo (M1.1): remove aspas, expande
/// `%VAR%` e rejeita caminhos relativos, vazios, com `..` ou NUL.
pub fn normalize_install_location(raw: Option<&str>) -> Option<String> {
    normalize_windows_path(raw, &|key| std::env::var(key).ok())
}

/// Normaliza `DisplayIcon` (M1.1): remove o sufixo de índice (`C:\app.exe,0`
/// ou `,-123`) fora de aspas, e depois aplica as mesmas regras do caminho.
pub fn normalize_display_icon(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_index = strip_icon_index(trimmed);
    normalize_windows_path(Some(without_index), &|key| std::env::var(key).ok())
}

/// Remove `,N` / `,-N` no fim, respeitando aspas (`"C:\a,b.exe",0`).
fn strip_icon_index(value: &str) -> &str {
    let trimmed = value.trim();
    let comma = if let Some(rest) = trimmed.strip_prefix('"') {
        match rest.find('"') {
            Some(end) => {
                let after = &rest[end + 1..];
                // +2: posição em `trimmed` (1 da aspa inicial + 1 do fim da aspa em `rest`).
                after.find(',').map(|idx| end + 2 + idx)
            }
            None => None,
        }
    } else {
        trimmed.rfind(',')
    };
    match comma {
        Some(idx) => {
            let suffix = trimmed[idx + 1..].trim();
            let digits = suffix.strip_prefix('-').unwrap_or(suffix);
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                trimmed[..idx].trim()
            } else {
                trimmed
            }
        }
        None => trimmed,
    }
}

fn normalize_windows_path(
    raw: Option<&str>,
    env_lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut value = raw?.trim();
    // Aspas envolventes (podem aparecer repetidas em chaves antigas).
    loop {
        let trimmed = value.trim();
        if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
            value = &trimmed[1..trimmed.len() - 1];
        } else {
            value = trimmed;
            break;
        }
    }
    if value.is_empty() || value.contains('\0') {
        return None;
    }
    let expanded = expand_env_vars(value, env_lookup)?;
    let expanded = expanded.trim();
    if expanded.is_empty() {
        return None;
    }
    let unified = expanded.replace('/', "\\");
    // Colapsa separadores repetidos, preservando o prefixo UNC (`\\`).
    let unc = unified.starts_with("\\\\");
    let mut collapsed = String::with_capacity(unified.len());
    let mut prev_sep = false;
    for (i, ch) in unified.chars().enumerate() {
        if ch == '\\' {
            if prev_sep && !(unc && i == 1) {
                continue;
            }
            prev_sep = true;
        } else {
            prev_sep = false;
        }
        collapsed.push(ch);
    }
    // Rejeita `..` e valida caminho absoluto.
    let path = std::path::Path::new(&collapsed);
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    if !path.is_absolute() {
        return None;
    }
    // Remove separador final, exceto em raízes (`C:\`).
    let mut out = collapsed.trim_end_matches('\\').to_string();
    if out.is_empty() {
        return None;
    }
    if out.len() == 2 && out.as_bytes()[1] == b':' {
        out.push('\\');
    }
    Some(out)
}

/// Expande `%VAR%` (uma a três passagens, para variáveis encadeadas).
/// Devolve `None` se sobrar algum `%` por expandir.
fn expand_env_vars(
    value: &str,
    env_lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut current = value.to_string();
    for _ in 0..3 {
        if !current.contains('%') {
            return Some(current);
        }
        let mut out = String::with_capacity(current.len());
        let mut rest = current.as_str();
        let mut changed = false;
        while let Some(start) = rest.find('%') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            match after.find('%') {
                Some(end) => {
                    let name = &after[..end];
                    let replacement = env_lookup(name).or_else(|| env_lookup(&name.to_uppercase()));
                    match replacement {
                        Some(v) if !name.is_empty() => {
                            out.push_str(&v);
                            changed = true;
                        }
                        Some(_) => out.push('%'),
                        None => return None,
                    }
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('%');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        current = out;
        if !changed {
            return None;
        }
    }
    (!current.contains('%')).then_some(current)
}

/// Mapeia as entradas, remove duplicados exactos (a mesma instalação registada
/// em duas vistas do registo) e ordena por nome.
pub fn programs_from_raw(entries: &[RawEntry]) -> Vec<InstalledProgram> {
    let mut programs: Vec<InstalledProgram> = entries.iter().filter_map(entry_to_program).collect();
    programs.sort_by_key(|a| a.name.to_lowercase());
    programs.dedup();
    programs
}

/// `InstallDate` costuma vir como `AAAAMMDD`; devolvemos ISO (`YYYY-MM-DD`).
/// Datas inválidas contam como campo em falta, nunca como lixo na interface.
pub fn normalize_install_date(raw: Option<&str>) -> Option<String> {
    let value = raw?.trim();
    let (year, month, day) = if value.len() == 8 && value.bytes().all(|b| b.is_ascii_digit()) {
        (&value[..4], &value[4..6], &value[6..8])
    } else {
        let mut parts = value.split('-');
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(year), Some(month), Some(day), None) => (year, month, day),
            _ => return None,
        }
    };

    let ok = year.len() == 4
        && month.len() == 2
        && day.len() == 2
        && year.bytes().all(|b| b.is_ascii_digit())
        && (1..=12).contains(&month.parse::<u32>().unwrap_or(0))
        && (1..=31).contains(&day.parse::<u32>().unwrap_or(0));
    ok.then(|| format!("{year}-{month}-{day}"))
}

fn clean(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn classify_failure(failures: &[io::Error]) -> InventoryError {
    if !failures.is_empty() && failures.iter().all(is_access_denied) {
        InventoryError::AccessDenied
    } else {
        InventoryError::Io
    }
}

fn is_access_denied(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::PermissionDenied || err.raw_os_error() == Some(5) // ERROR_ACCESS_DENIED
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str) -> RawEntry {
        RawEntry {
            display_name: Some(name.to_string()),
            ..RawEntry::default()
        }
    }

    #[test]
    fn maps_every_field_of_a_complete_entry() {
        let raw = RawEntry {
            display_name: Some("BleachBit".into()),
            publisher: Some("BleachBit".into()),
            version: Some("6.0.6".into()),
            install_date: Some("20261217".into()),
            size_bytes: Some(4096),
            system_component: false,
            uninstall_string: Some(r"C:\Program Files\BleachBit\unins000.exe".into()),
            quiet_uninstall_string: None,
            install_location: Some(r"C:\Program Files\BleachBit".into()),
            display_icon: Some(r"C:\Program Files\BleachBit\bleachbit.exe,0".into()),
        };

        let program = entry_to_program(&raw).unwrap();
        assert_eq!(program.name, "BleachBit");
        assert_eq!(program.size_bytes, Some(4096));
        assert_eq!(program.publisher.as_deref(), Some("BleachBit"));
        assert_eq!(program.version.as_deref(), Some("6.0.6"));
        assert_eq!(program.install_date.as_deref(), Some("2026-12-17"));
        assert!(program.uninstall_string.is_some());
        assert_eq!(program.install_location.as_deref(), Some(r"C:\Program Files\BleachBit"));
        assert_eq!(
            program.display_icon.as_deref(),
            Some(r"C:\Program Files\BleachBit\bleachbit.exe")
        );
    }

    fn env(key: &str) -> Option<String> {
        match key {
            "ProgramFiles" => Some(r"C:\Program Files".into()),
            "ProgramFiles(x86)" => Some(r"C:\Program Files (x86)".into()),
            "LOCALAPPDATA" => Some(r"C:\Users\Alex\AppData\Local".into()),
            _ => None,
        }
    }

    #[test]
    fn install_location_strips_quotes_expands_env_and_rejects_relative() {
        let norm = |raw: &str| normalize_windows_path(Some(raw), &env);
        assert_eq!(
            norm(r#""%ProgramFiles%\TestApp""#).as_deref(),
            Some(r"C:\Program Files\TestApp")
        );
        assert_eq!(
            norm(r"C:/Apps/My App/").as_deref(),
            Some(r"C:\Apps\My App")
        );
        assert_eq!(
            norm(r"C:\Apps\\My App\bin").as_deref(),
            Some(r"C:\Apps\My App\bin")
        );
        assert_eq!(norm(r"C:\").as_deref(), Some(r"C:\"));
        // Rejeições: relativo, vazio, variável desconhecida, `..`, NUL.
        assert_eq!(norm(r"Apps\TestApp"), None);
        assert_eq!(norm("   "), None);
        assert_eq!(norm(r"%UNKNOWN_VAR%\App"), None);
        assert_eq!(norm(r"C:\Apps\..\Windows"), None);
        assert_eq!(normalize_windows_path(Some("C:\\App\0"), &env), None);
        assert_eq!(norm(""), None);
    }

    #[test]
    fn display_icon_strips_index_suffix_and_quotes() {
        let icon = |raw: &str| {
            let stripped = strip_icon_index(raw);
            normalize_windows_path(Some(stripped), &env)
        };
        assert_eq!(icon(r"C:\Apps\App\app.exe,0").as_deref(), Some(r"C:\Apps\App\app.exe"));
        assert_eq!(icon(r"C:\Apps\App\app.exe,-123").as_deref(), Some(r"C:\Apps\App\app.exe"));
        assert_eq!(icon(r#""C:\Apps\App\app.exe",0"#).as_deref(), Some(r"C:\Apps\App\app.exe"));
        assert_eq!(icon(r#""C:\Apps\App, com vírgula\app.exe",0"#).as_deref(), Some(r"C:\Apps\App, com vírgula\app.exe"));
        assert_eq!(icon(r"%ProgramFiles%\App\app.ico").as_deref(), Some(r"C:\Program Files\App\app.ico"));
        // Vírgula que não é índice não é comida.
        assert_eq!(icon(r"C:\Apps\App,v2\app.exe").as_deref(), Some(r"C:\Apps\App,v2\app.exe"));
        assert_eq!(normalize_display_icon(Some("   ")), None);
        assert_eq!(normalize_display_icon(Some("app.exe,0")), None, "relativo é rejeitado");
    }

    #[test]
    fn missing_fields_become_unavailable_not_ghost_values() {
        let raw = RawEntry {
            display_name: Some("Docker Desktop".into()),
            version: Some("  ".into()), // valor vazio conta como ausente
            ..RawEntry::default()
        };

        let program = entry_to_program(&raw).unwrap();
        assert_eq!(program.publisher, None);
        assert_eq!(program.version, None);
        assert_eq!(program.install_date, None);
        assert_eq!(program.uninstall_string, None);
    }

    #[test]
    fn entries_without_visible_name_are_dropped() {
        assert_eq!(entry_to_program(&entry("  ")), None);
        assert_eq!(entry_to_program(&RawEntry::default()), None);
    }

    #[test]
    fn system_components_are_hidden_like_apps_and_features() {
        let raw = RawEntry {
            display_name: Some("Microsoft Visual C++ 2013 x64 Runtime".into()),
            system_component: true,
            ..RawEntry::default()
        };
        assert_eq!(entry_to_program(&raw), None);
    }

    #[test]
    fn install_date_is_normalized_to_iso() {
        assert_eq!(
            normalize_install_date(Some("20260320")).as_deref(),
            Some("2026-03-20")
        );
        assert_eq!(
            normalize_install_date(Some("2026-03-20")).as_deref(),
            Some("2026-03-20")
        );
    }

    #[test]
    fn invalid_install_date_counts_as_missing() {
        assert_eq!(normalize_install_date(Some("20261399")), None);
        assert_eq!(normalize_install_date(Some("20/03/2026")), None);
        assert_eq!(normalize_install_date(Some("desconhecida")), None);
        assert_eq!(normalize_install_date(Some("")), None);
        assert_eq!(normalize_install_date(None), None);
    }

    #[test]
    fn programs_are_sorted_and_deduplicated() {
        let duplicate = entry("Zotero");
        let entries = [
            entry("Brave"),
            entry("Android Studio"),
            duplicate.clone(),
            entry("audacity"),
            duplicate,
        ];

        let programs = programs_from_raw(&entries);
        let names: Vec<&str> = programs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Android Studio", "audacity", "Brave", "Zotero"]);
    }

    #[test]
    fn maps_five_hundred_programs_well_below_the_budget() {
        let entries: Vec<RawEntry> = (0..500)
            .map(|i| RawEntry {
                display_name: Some(format!("Programa {i:03}")),
                publisher: Some("Editora de Teste".into()),
                version: Some("1.0.0".into()),
                install_date: Some("20260320".into()),
                size_bytes: None,
                system_component: false,
                uninstall_string: Some("unins000.exe".into()),
                quiet_uninstall_string: None,
                install_location: None,
                display_icon: None,
            })
            .collect();

        let started = std::time::Instant::now();
        let programs = programs_from_raw(&entries);
        let elapsed = started.elapsed();

        assert_eq!(programs.len(), 500);
        assert!(
            elapsed.as_secs_f64() < 30.0,
            "mapeamento mais lento que o NFR-01: {elapsed:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn reads_real_registry_within_acceptance_budget() {
        let started = std::time::Instant::now();
        let programs = read_installed_programs().expect("registo do Windows legível");
        let elapsed = started.elapsed();

        assert!(!programs.is_empty(), "nenhum programa listado");
        assert!(
            programs.iter().all(|p| !p.name.trim().is_empty()),
            "nenhuma linha sem nome"
        );
        assert!(
            elapsed.as_secs_f64() < 30.0,
            "inventário mais lento que o NFR-01: {elapsed:?}"
        );

        println!(
            "inventario real: {} programas em {:?}",
            programs.len(),
            elapsed
        );
        for program in programs.iter().take(8) {
            println!(
                "  {} | editora={} | versão={} | data={}",
                program.name,
                program.publisher.as_deref().unwrap_or("não disponível"),
                program.version.as_deref().unwrap_or("não disponível"),
                program.install_date.as_deref().unwrap_or("não disponível"),
            );
        }
    }
}