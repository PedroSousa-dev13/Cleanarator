// M0.3 — Definições persistentes e exclusões do utilizador.
//
// Ficheiro em `%APPDATA%\Cleanarator\settings.json` com `schema_version` e
// migrações. Um ficheiro corrompido ou de esquema futuro nunca rebenta o
// arranque: é posto em quarentena `.bak` (sem apagar `.bak` anteriores) e a app
// arranca com defaults. Exclusões são aplicadas no Rust antes de qualquer
// remoção — mesmo que cheguem na lista confirmada pela UI.

use crate::core::atomic_write::write_atomic;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
pub const MAX_HISTORY_ITEMS: usize = 20;
pub const MAX_LIST_ITEMS: usize = 500;
/// M6.1: limiares de «lote grande» (opt-in, por defeito desligado).
pub const DEFAULT_RESTORE_MIN_ITEMS: u32 = 50;
pub const DEFAULT_RESTORE_MIN_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB
const MAX_RESTORE_MIN_ITEMS: u32 = 10_000;
const MAX_RESTORE_MIN_BYTES: u64 = 1024 * 1024 * 1024 * 1024; // 1 TiB

fn default_true() -> bool {
    true
}

fn default_restore_min_items() -> u32 {
    DEFAULT_RESTORE_MIN_ITEMS
}

fn default_restore_min_bytes() -> u64 {
    DEFAULT_RESTORE_MIN_BYTES
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(rename = "schema_version", default = "current_schema")]
    pub schema_version: u32,
    /// Marca que a migração inicial de `localStorage` já foi feita no cliente.
    #[serde(default)]
    pub migrated_legacy: bool,
    #[serde(default)]
    pub light_theme: bool,
    #[serde(default = "default_true")]
    pub auto_scan: bool,
    #[serde(default)]
    pub developer_roots: Vec<String>,
    #[serde(default)]
    pub exclusions: Vec<String>,
    #[serde(default)]
    pub remember_history: bool,
    /// Entradas do histórico já no formato JSON da UI (máx. 20).
    #[serde(default)]
    pub history: Vec<serde_json::Value>,
    /// M6.1: opt-in — criar ponto de restauro antes de operações grandes.
    /// Por defeito DESLIGADO (predefinição conservadora); campos aditivos com
    /// `serde(default)`, por isso o `schema_version` permanece 1 (ficheiros
    /// antigos migram sem quebra — ver testes).
    #[serde(default)]
    pub restore_points: bool,
    /// M6.1: limiar de itens — lote grande quando `itens > restore_min_items`.
    #[serde(default = "default_restore_min_items")]
    pub restore_min_items: u32,
    /// M6.1: limiar de bytes — lote grande quando `bytes > restore_min_bytes`.
    #[serde(default = "default_restore_min_bytes")]
    pub restore_min_bytes: u64,
}

fn current_schema() -> u32 {
    CURRENT_SCHEMA_VERSION
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            migrated_legacy: false,
            light_theme: false,
            auto_scan: true,
            developer_roots: Vec::new(),
            exclusions: Vec::new(),
            remember_history: false,
            history: Vec::new(),
            restore_points: false,
            restore_min_items: DEFAULT_RESTORE_MIN_ITEMS,
            restore_min_bytes: DEFAULT_RESTORE_MIN_BYTES,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum SettingsWarning {
    CorruptedReset,
    UnknownSchemaReset,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SettingsLoadResult {
    pub settings: Settings,
    pub warning: Option<SettingsWarning>,
}

pub fn settings_file_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|base| PathBuf::from(base).join(r"Cleanarator\settings.json"))
}

/// Caminhos pessoais / raízes developer limpos, sem entradas vazias nem duplicados
/// (insensível a maiúsculas) e dentro dos limites do esquema.
pub fn sanitize_list(input: Vec<String>, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in input {
        let trimmed = raw.trim().trim_matches('"').trim().to_string();
        if trimmed.is_empty() || trimmed.contains('\0') {
            continue;
        }
        if !out.iter().any(|existing| existing.eq_ignore_ascii_case(&trimmed)) {
            out.push(trimmed);
        }
        if out.len() >= max {
            break;
        }
    }
    out
}

pub fn sanitize_settings(mut settings: Settings) -> Settings {
    settings.schema_version = CURRENT_SCHEMA_VERSION;
    settings.developer_roots = sanitize_list(settings.developer_roots, MAX_LIST_ITEMS);
    settings.exclusions = sanitize_list(settings.exclusions, MAX_LIST_ITEMS)
        .into_iter()
        .filter(|item| is_valid_exclusion(item))
        .collect();
    if settings.history.len() > MAX_HISTORY_ITEMS {
        settings.history.truncate(MAX_HISTORY_ITEMS);
    }
    // M6.1: limiares de ponto de restauro dentro de limites sanos.
    settings.restore_min_items = settings.restore_min_items.clamp(1, MAX_RESTORE_MIN_ITEMS);
    settings.restore_min_bytes = settings.restore_min_bytes.min(MAX_RESTORE_MIN_BYTES);
    settings
}

pub fn save_to_path(path: &Path, settings: &Settings) -> io::Result<Settings> {
    if !path.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "settings path must be absolute"));
    }
    let clean = sanitize_settings(settings.clone());
    let bytes = serde_json::to_vec_pretty(&clean).map_err(io::Error::other)?;
    write_atomic(path, &bytes)?;
    Ok(clean)
}

pub fn load_from_path(path: &Path) -> SettingsLoadResult {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => return SettingsLoadResult { settings: Settings::default(), warning: None },
    };

    let value: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(serde_json::Value::Object(map)) => serde_json::Value::Object(map),
        _ => {
            quarantine(path);
            return SettingsLoadResult {
                settings: Settings::default(),
                warning: Some(SettingsWarning::CorruptedReset),
            };
        }
    };

    if let Some(raw_version) = value.get("schema_version") {
        let version = raw_version.as_u64();
        if version.is_none() || version.unwrap_or(0) > CURRENT_SCHEMA_VERSION as u64 {
            quarantine(path);
            return SettingsLoadResult {
                settings: Settings::default(),
                warning: Some(SettingsWarning::UnknownSchemaReset),
            };
        }
    }

    // Versão 0 (sem schema_version) ou 1: desserializa preservando campos
    // conhecidos e preenchendo omissos com defaults (migração não destrutiva).
    match serde_json::from_value::<Settings>(value) {
        Ok(settings) => SettingsLoadResult {
            settings: sanitize_settings(settings),
            warning: None,
        },
        Err(_) => {
            quarantine(path);
            SettingsLoadResult {
                settings: Settings::default(),
                warning: Some(SettingsWarning::CorruptedReset),
            }
        }
    }
}

/// Lê do caminho real; se faltarem variáveis de ambiente devolve defaults em
/// memória sem rebentar o arranque.
pub fn load_current() -> SettingsLoadResult {
    match settings_file_path() {
        Some(path) => load_from_path(&path),
        None => SettingsLoadResult {
            settings: Settings::default(),
            warning: None,
        },
    }
}

pub fn save_current(settings: &Settings) -> io::Result<Settings> {
    let path = settings_file_path().ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "APPDATA missing")
    })?;
    save_to_path(&path, settings)
}

fn quarantine(path: &Path) {
    if !path.is_absolute() {
        return;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings".into());
    // Nunca sobrescrever um .bak anterior (fs::rename no Windows pode substituir
    // destinos existentes). Procuramos um nome livre incremental.
    for index in 0u32..1000 {
        let candidate = if index == 0 {
            parent.join(format!("{stem}.bak"))
        } else {
            parent.join(format!("{stem}.{index}.bak"))
        };
        if fs::symlink_metadata(&candidate).is_ok() {
            continue;
        }
        if fs::rename(path, &candidate).is_ok() {
            return;
        }
    }
}

// ---------- Exclusões (M0.3) ----------

fn strip_quotes(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(t).trim()
}

/// Normaliza segmentos de caminho ou chave de registo (minúsculas, `\` separador,
/// hives abreviadas HKCU/HKLM). Comparação por componentes — nunca substring.
pub fn exclusion_components(raw: &str) -> Vec<String> {
    let mut cleaned = strip_quotes(raw).replace('/', "\\").to_ascii_lowercase();
    for (full, short) in [
        ("hkey_current_user\\", "hkcu\\"),
        ("hkey_local_machine\\", "hklm\\"),
    ] {
        if cleaned.starts_with(full) {
            cleaned = format!("{short}{}", &cleaned[full.len()..]);
            break;
        }
    }
    cleaned
        .split('\\')
        .map(|seg| seg.trim())
        .filter(|seg| !seg.is_empty())
        .map(str::to_string)
        .collect()
}

/// Valida exclusão introduzida nas Definições: caminho absoluto de ficheiro/pasta
/// (ex.: `C:\...` ou `\\servidor\partilha\...`) ou subchave HKCU/HKLM — nunca
/// caminho relativo nem hive inteira sem subchave.
pub fn is_valid_exclusion(raw: &str) -> bool {
    let raw_clean = strip_quotes(raw);
    if raw_clean.is_empty() || raw_clean.contains('\0') {
        return false;
    }
    let comps = exclusion_components(raw_clean);
    let Some(first) = comps.first() else { return false };
    if matches!(first.as_str(), "hkcu" | "hklm") {
        return comps.len() >= 2 && !comps[1].is_empty();
    }
    Path::new(raw_clean).is_absolute() && comps.len() >= 2
}

#[derive(Clone, Debug, Default)]
pub struct ExclusionList {
    entries: Vec<Vec<String>>,
}

impl ExclusionList {
    pub fn from_settings(settings: &Settings) -> Self {
        Self::new(&settings.exclusions)
    }

    pub fn new(items: &[String]) -> Self {
        let entries = items
            .iter()
            .map(|item| exclusion_components(item))
            .filter(|comps| !comps.is_empty())
            .collect();
        Self { entries }
    }

    pub fn union(a: &ExclusionList, b: &ExclusionList) -> ExclusionList {
        let mut entries = a.entries.clone();
        for e in &b.entries {
            if !entries.contains(e) {
                entries.push(e.clone());
            }
        }
        ExclusionList { entries }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn is_excluded(&self, path_or_key: &str) -> bool {
        let target = exclusion_components(path_or_key);
        if target.is_empty() {
            return false;
        }
        self.entries.iter().any(|prefix| {
            !prefix.is_empty()
                && target.len() >= prefix.len()
                && prefix.iter().zip(&target).all(|(a, b)| a == b)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-settings-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_returns_defaults_without_writing() {
        let dir = tmp_dir("missing");
        let path = dir.join("settings.json");
        let res = load_from_path(&path);
        assert_eq!(res.warning, None);
        assert_eq!(res.settings, Settings::default());
        assert!(!path.exists(), "load em falta não escreve ficheiro");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_and_load_roundtrips_atomic_and_sanitized() {
        let dir = tmp_dir("roundtrip");
        let path = dir.join("sub").join("settings.json");
        let mut s = Settings::default();
        s.migrated_legacy = true;
        s.light_theme = true;
        s.auto_scan = false;
        s.developer_roots = vec!["  D:\\Projetos  ".into(), "d:\\projetos".into(), "".into(), "E:\\Outro".into()];
        s.exclusions = vec![r"C:\Windows\Temp\special".into()];
        s.remember_history = true;
        s.history = (0..25).map(|i| serde_json::json!({ "n": i })).collect();

        let saved = save_to_path(&path, &s).unwrap();
        assert_eq!(saved.developer_roots.len(), 2, "dedupe case-insensitive");
        assert_eq!(saved.history.len(), MAX_HISTORY_ITEMS, "histórico limitado a 20");

        let loaded = load_from_path(&path);
        assert_eq!(loaded.warning, None);
        assert_eq!(loaded.settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert!(loaded.settings.light_theme);
        assert!(!loaded.settings.auto_scan);
        assert_eq!(loaded.settings.developer_roots, vec!["D:\\Projetos", "E:\\Outro"]);

        // Segunda gravação sobre ficheiro existente substitui atomicamente.
        let mut s2 = saved.clone();
        s2.auto_scan = true;
        save_to_path(&path, &s2).unwrap();
        assert!(load_from_path(&path).settings.auto_scan);
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "sem ficheiros .tmp residuais");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn corrupted_file_is_quarantined_in_bak_and_defaults_used() {
        let dir = tmp_dir("corrupt");
        let path = dir.join("settings.json");
        fs::write(&path, b"{ not json at all").unwrap();

        let res = load_from_path(&path);
        assert_eq!(res.warning, Some(SettingsWarning::CorruptedReset));
        assert_eq!(res.settings, Settings::default());
        assert!(!path.exists(), "ficheiro corrompido saiu da origem (quarentena)");
        assert_eq!(fs::read(dir.join("settings.json.bak")).unwrap(), b"{ not json at all");

        // Um segundo ficheiro corrompido NÃO apaga o primeiro .bak.
        save_to_path(&path, &Settings::default()).unwrap();
        fs::write(&path, b"broken again").unwrap();
        let res2 = load_from_path(&path);
        assert_eq!(res2.warning, Some(SettingsWarning::CorruptedReset));
        assert!(fs::read(dir.join("settings.json.bak")).is_ok());
        let alt_baks: Vec<_> = fs::read_dir(&dir).unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
            .collect();
        assert_eq!(alt_baks.len(), 2, "dois .bak preservados, nenhum perdido: {alt_baks:?}");
        assert!(
            alt_baks.iter().any(|e| fs::read(e.path()).ok().as_deref() == Some(b"{ not json at all".as_slice())),
            "primeiro backup original continua com o conteúdo intacto"
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unknown_future_schema_is_quarantined_not_overwritten() {
        let dir = tmp_dir("future-schema");
        let path = dir.join("settings.json");
        fs::write(&path, r#"{"schema_version": 99, "exclusions": ["C:\\Secret"]}"#).unwrap();

        let res = load_from_path(&path);
        assert_eq!(res.warning, Some(SettingsWarning::UnknownSchemaReset));
        assert_eq!(res.settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert!(!path.exists());
        assert!(fs::read_to_string(dir.join("settings.json.bak")).unwrap().contains("schema_version"));

        // Esquema com tipo inválido também cai em UnknownSchemaReset.
        fs::write(&path, r#"{"schema_version": "banana"}"#).unwrap();
        assert_eq!(load_from_path(&path).warning, Some(SettingsWarning::UnknownSchemaReset));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn partial_or_unversioned_schema_migrates_preserving_fields() {
        let dir = tmp_dir("migrate-v0");
        let path = dir.join("settings.json");
        // Sem schema_version (versão 0): só alguns campos preenchidos.
        fs::write(&path, r#"{"developerRoots": ["F:\\Projetos"], "exclusions": ["D:\\Keep"]}"#).unwrap();
        let res = load_from_path(&path);
        assert_eq!(res.warning, None);
        assert_eq!(res.settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(res.settings.developer_roots, vec!["F:\\Projetos"]);
        assert_eq!(res.settings.exclusions, vec!["D:\\Keep"]);
        assert!(res.settings.auto_scan, "campo omitido recebe default true");
        assert!(path.exists(), "migração simples não mete em quarentena");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exclusions_match_by_component_not_substring_and_hives() {
        let list = ExclusionList::new(&[
            r"C:\Temp\Foo".to_string(),
            r"HKCU\Software\MyApp".to_string(),
        ]);
        assert!(list.is_excluded(r"C:\Temp\Foo"));
        assert!(list.is_excluded(r"c:\temp\foo\sub\file.dll"));
        assert!(list.is_excluded(r"C:/temp/foo/bar.txt"));
        assert!(!list.is_excluded(r"C:\Temp\Foo2\a.txt"), "Foo não pode excluir Foo2");
        assert!(list.is_excluded(r"HKCU\Software\MyApp\Uninstall"));
        assert!(!list.is_excluded(r"HKCU\Software\MyApp2"));
        assert!(list.is_excluded(r"hkey_current_user\software\myapp\sub"), "alias de hive normalizado");
        assert!(ExclusionList::new(&[r"HKLM\SOFTWARE\Vendor".into()]).is_excluded(r"hklm\software\vendor\x"));

        // União só acrescenta proteção.
        let u = ExclusionList::union(&list, &ExclusionList::new(&["D:\\Extra".into()]));
        assert!(u.is_excluded(r"D:\Extra\a"));
        assert!(u.is_excluded(r"C:\Temp\Foo\a"));
    }

    #[test]
    fn restore_point_fields_migrate_additively_and_clamp() {
        let dir = tmp_dir("restore-m6");
        let path = dir.join("settings.json");
        // Ficheiro antigo (pré-M6.1): sem os campos novos → defaults, sem quebra.
        fs::write(
            &path,
            r#"{"schema_version": 1, "developerRoots": ["F:\\P"], "exclusions": ["D:\\Keep"]}"#,
        )
        .unwrap();
        let res = load_from_path(&path);
        assert_eq!(res.warning, None);
        assert!(!res.settings.restore_points, "opt-in desligado por defeito");
        assert_eq!(res.settings.restore_min_items, DEFAULT_RESTORE_MIN_ITEMS);
        assert_eq!(res.settings.restore_min_bytes, DEFAULT_RESTORE_MIN_BYTES);
        assert_eq!(res.settings.developer_roots, vec!["F:\\P"], "campos existentes preservados");
        assert_eq!(res.settings.exclusions, vec!["D:\\Keep"]);
        assert!(path.exists(), "migração aditiva não mete em quarentena");

        // Roundtrip com valores próprios + clamp dos limiares.
        let mut s = Settings::default();
        s.restore_points = true;
        s.restore_min_items = 0; // clamp para 1
        s.restore_min_bytes = 5 * 1024 * 1024 * 1024 * 1024; // clamp para 1 TiB
        let saved = save_to_path(&path, &s).unwrap();
        assert!(saved.restore_points);
        assert_eq!(saved.restore_min_items, 1);
        assert_eq!(saved.restore_min_bytes, MAX_RESTORE_MIN_BYTES);
        let loaded = load_from_path(&path);
        assert_eq!(loaded.warning, None);
        assert!(loaded.settings.restore_points);
        assert_eq!(loaded.settings.restore_min_items, 1);
        assert_eq!(loaded.settings.restore_min_bytes, MAX_RESTORE_MIN_BYTES);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn valid_exclusion_validation_rejects_relative_and_bare_hives() {
        assert!(is_valid_exclusion(r"C:\Temp\a"));
        assert!(is_valid_exclusion(r"\\nas\share\cache"));
        assert!(is_valid_exclusion(r"HKCU\Software\MyApp"));
        assert!(is_valid_exclusion(r#""C:\Temp\quoted""#));
        assert!(!is_valid_exclusion(r"relativo\pasta"));
        assert!(!is_valid_exclusion("HKCU"));
        assert!(!is_valid_exclusion("   "));
        assert!(!is_valid_exclusion(r"C:\"), "raiz inteira não é exclusão específica");
    }
}
