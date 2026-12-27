// Deteção e remoção de resíduos de desinstalação (FR-03, FR-04).
// Deteta pastas com o nome do programa em locais típicos (Program Files,
// AppData\Local, AppData\Roaming) e chaves de desinstalação órfãs no registo.
// A remoção de pastas reutiliza o núcleo `core::delete` (camada de comandos);
// aqui só há uma remoção para chaves de registo, com as mesmas regras:
// nunca sem lista explícita, sempre com motivo por item.

use crate::core::delete::{DeleteItemResult, DeleteStatus};
use crate::core::scan::entry_size;
use serde::Serialize;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use crate::core::inventory;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
#[serde(rename_all = "camelCase")]
pub enum ResidualType {
    ProgramFilesFolder,
    ProgramFiles86Folder,
    LocalAppDataFolder,
    RoamingAppDataFolder,
    RegistryUninstallKey,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Residual {
    pub path: String,
    pub residual_type: ResidualType,
    /// Tamanho ocupado (bytes); 0 para chaves de registo.
    pub size_bytes: u64,
}

/// Pastas raiz onde procurar — injectável nos testes (pastas sintéticas em
/// `std::env::temp_dir()`), por omissão os locais reais do Windows.
#[derive(Clone, Debug)]
pub struct ResidualRoots {
    pub program_files: PathBuf,
    pub program_files_x86: PathBuf,
    pub local_appdata: PathBuf,
    pub roaming_appdata: PathBuf,
}

impl ResidualRoots {
    /// Locais reais do Windows; variável em falta vira caminho vazio
    /// (raiz ilegível, ignorada na deteção — nunca um erro global).
    pub fn from_environment() -> Self {
        let env = |key: &str| PathBuf::from(std::env::var(key).unwrap_or_default());
        Self {
            program_files: env("ProgramFiles"),
            program_files_x86: env("ProgramFiles(x86)"),
            local_appdata: env("LOCALAPPDATA"),
            roaming_appdata: env("APPDATA"),
        }
    }
}

/// Deteta resíduos de um programa: pastas-filhas diretas das raiz com nome
/// igual (normalizado) ao do programa, mais chaves de desinstalação órfãs.
/// Uma raiz ilegível não invalida as restantes.
pub fn detect_residuals(program_name: &str, roots: &ResidualRoots) -> Vec<Residual> {
    let mut found: Vec<Residual> = Vec::new();

    let folders = [
        (&roots.program_files, ResidualType::ProgramFilesFolder),
        (&roots.program_files_x86, ResidualType::ProgramFiles86Folder),
        (&roots.local_appdata, ResidualType::LocalAppDataFolder),
        (&roots.roaming_appdata, ResidualType::RoamingAppDataFolder),
    ];
    for (root, residual_type) in folders {
        found.extend(match_matching_children(root, program_name, residual_type));
    }

    found.extend(find_orphan_registry_keys(program_name));

    found.sort_by(|a, b| {
        a.residual_type
            .cmp(&b.residual_type)
            .then(a.path.cmp(&b.path))
    });
    found
}

fn match_matching_children(
    root: &Path,
    program_name: &str,
    residual_type: ResidualType,
) -> Vec<Residual> {
    if crate::core::scan::plain_metadata(root).is_err() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let target = normalize_key(program_name);
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_dir() || crate::core::scan::is_link(&meta) || entry.path().to_str().is_none() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if normalize_key(&name) != target {
            continue;
        }
        let path = entry.path();
        found.push(Residual {
            path: path.to_string_lossy().into_owned(),
            residual_type,
            size_bytes: entry_size(&path, true),
        });
    }
    found
}

/// Chaves de desinstalação cujo `DisplayName` (ou o nome da própria subchave)
/// corresponde ao programa — residuais de registo após a desinstalação.
pub fn find_orphan_registry_keys(program_name: &str) -> Vec<Residual> {
    let target = normalize_key(program_name);
    let mut found = Vec::new();

    let roots = [
        ("HKLM", HKEY_LOCAL_MACHINE, inventory::UNINSTALL_PATH),
        ("HKLM", HKEY_LOCAL_MACHINE, inventory::UNINSTALL_PATH_32),
        ("HKCU", HKEY_CURRENT_USER, inventory::UNINSTALL_PATH),
    ];

    for (hive_label, hive, path) in roots {
        let Ok(uninstall) = RegKey::predef(hive).open_subkey(path) else {
            continue;
        };
        for name in uninstall.enum_keys().flatten() {
            let display_name: Option<String> = uninstall
                .open_subkey(&name)
                .ok()
                .and_then(|k| k.get_value::<String, _>("DisplayName").ok());
            let matches = display_name
                .as_deref()
                .is_some_and(|d| normalize_key(d) == target)
                || normalize_key(&name) == target;
            if matches {
                found.push(Residual {
                    path: format!("{hive_label}\\{path}\\{name}"),
                    residual_type: ResidualType::RegistryUninstallKey,
                    size_bytes: 0,
                });
            }
        }
    }

    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// Normaliza para comparação: minúsculas, só alfanuméricos.
/// "Visual Studio Code", "visual-studio-code" e "VISUALSTUDIOCODE" casam.
pub fn normalize_key(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Apaga APENAS as chaves de desinstalação da lista explícita. Cada caminho
/// tem de ser uma subchave folha de uma das raiz de desinstalação; qualquer
/// outra coisa (raiz, caminho profundo, hive desconhecido) é `Protected`.
/// Nunca apaga nada fora da lista; cada item devolve sempre um estado.
pub fn delete_registry_residuals(keys: &[String]) -> Vec<DeleteItemResult> {
    keys.iter()
        .map(|key| delete_one_registry_key(key))
        .collect()
}

fn delete_one_registry_key(key_path: &str) -> DeleteItemResult {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return outcome(key_path, DeleteStatus::Failed);
    };
    delete_with_backup(key_path, &PathBuf::from(local).join(r"Cleanarator\Registo"))
}

fn reg_exe() -> io::Result<PathBuf> {
    let root = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(root).join(r"System32\reg.exe"))
}

fn export_key(key: &str, folder: &Path) -> io::Result<PathBuf> {
    if !folder.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    fs::create_dir_all(folder)?;
    crate::core::scan::plain_metadata(folder)?;
    let id = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let file = folder.join(format!("{id}-{}.reg", std::process::id()));
    if file.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let output = Command::new(reg_exe()?)
        .arg("export")
        .arg(key)
        .arg(&file)
        .creation_flags(0x08000000)
        .output()?;
    if !output.status.success() || crate::core::scan::plain_metadata(&file)?.len() < 64 {
        return Err(io::Error::other("reg export"));
    }
    Ok(file)
}

fn delete_with_backup(key_path: &str, folder: &Path) -> DeleteItemResult {
    let (hive_label, rest) = match key_path.split_once('\\') {
        Some(split) => split,
        None => return outcome(key_path, DeleteStatus::Protected),
    };
    let hive = match hive_label.to_ascii_uppercase().as_str() {
        "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        _ => return outcome(key_path, DeleteStatus::Protected),
    };

    // Só subchaves folha directas de uma raiz de desinstalação conhecida
    // (comparação insensível a maiúsculas, como o registo trata caminhos).
    let rest_lower = rest.to_ascii_lowercase();
    let prefix_len = if rest_lower.starts_with(&inventory::UNINSTALL_PATH_32.to_ascii_lowercase()) {
        inventory::UNINSTALL_PATH_32.len()
    } else if rest_lower.starts_with(&inventory::UNINSTALL_PATH.to_ascii_lowercase()) {
        inventory::UNINSTALL_PATH.len()
    } else {
        return outcome(key_path, DeleteStatus::Protected);
    };
    let tail = &rest[prefix_len..];
    let Some(tail) = tail.strip_prefix('\\') else {
        return outcome(key_path, DeleteStatus::Protected);
    };
    if tail.trim().is_empty() || tail.contains(['\\', '\0']) {
        return outcome(key_path, DeleteStatus::Protected);
    }

    let root_path = &rest[..prefix_len];
    let parent = match RegKey::predef(hive).open_subkey_with_flags(
        root_path,
        winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
    ) {
        Ok(parent) => parent,
        Err(err) => return outcome(key_path, classify_io_error(&err)),
    };
    let candidate = match parent.open_subkey(tail) {
        Ok(key) => key,
        Err(err) => return outcome(key_path, classify_io_error(&err)),
    };
    let protected = || {
        candidate.enum_keys().next().is_some() ||
        ["UninstallString", "QuietUninstallString", "SystemComponent", "WindowsInstaller"].iter()
            .any(|name| !matches!(candidate.get_raw_value(name), Err(e) if e.kind() == io::ErrorKind::NotFound))
    };
    if protected() {
        return outcome(key_path, DeleteStatus::Protected);
    }
    let Ok(backup) = export_key(key_path, folder) else {
        let mut result = outcome(key_path, DeleteStatus::Failed);
        result.detail =
            Some("Não foi possível guardar a cópia do registo. A chave foi mantida.".into());
        return result;
    };
    if protected() {
        return outcome(key_path, DeleteStatus::Protected);
    }
    match parent.delete_subkey(tail) {
        Ok(()) => DeleteItemResult {
            detail: Some(format!("Cópia: {}", backup.display())),
            ..outcome(key_path, DeleteStatus::Deleted)
        },
        Err(err) => outcome(key_path, classify_io_error(&err)),
    }
}

fn classify_io_error(err: &std::io::Error) -> DeleteStatus {
    match err.kind() {
        std::io::ErrorKind::NotFound => DeleteStatus::NotFound,
        std::io::ErrorKind::PermissionDenied => DeleteStatus::PermissionDenied,
        _ => match err.raw_os_error() {
            Some(5) => DeleteStatus::PermissionDenied, // ERROR_ACCESS_DENIED
            _ => DeleteStatus::Failed,
        },
    }
}

fn outcome(path: &str, status: DeleteStatus) -> DeleteItemResult {
    DeleteItemResult {
        path: path.to_string(),
        freed_bytes: 0,
        status,
        detail: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("cleanarator-res-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Raiz sintética: as quatro pastas raiz dentro de `std::env::temp_dir()`.
    fn synthetic_roots(dir: &Path) -> ResidualRoots {
        let roots = ["pf", "pf86", "local", "roaming"];
        for r in roots {
            fs::create_dir_all(dir.join(r)).unwrap();
        }
        ResidualRoots {
            program_files: dir.join("pf"),
            program_files_x86: dir.join("pf86"),
            local_appdata: dir.join("local"),
            roaming_appdata: dir.join("roaming"),
        }
    }

    #[test]
    fn normalizes_names_for_matching() {
        assert_eq!(normalize_key("Visual Studio Code"), "visualstudiocode");
        assert_eq!(
            normalize_key("visual-studio-code"),
            normalize_key("Visual Studio Code")
        );
    }

    #[test]
    fn detects_matching_folders_in_every_root_type() {
        let dir = tmp("folders");
        let roots = synthetic_roots(&dir);
        // Pastas sintéticas com o nome do programa em cada raiz.
        fs::create_dir_all(roots.program_files.join("TestApp")).unwrap();
        fs::create_dir_all(roots.program_files_x86.join("TestApp")).unwrap();
        fs::create_dir_all(roots.local_appdata.join("TestApp")).unwrap();
        fs::create_dir_all(roots.roaming_appdata.join("TestApp")).unwrap();
        fs::write(roots.roaming_appdata.join("TestApp").join("f"), b"123").unwrap();
        // Uma pasta que NÃO corresponde não pode aparecer.
        fs::create_dir_all(roots.program_files.join("OtherApp")).unwrap();

        let found = detect_residuals("Test App", &roots);
        let types: Vec<ResidualType> = found.iter().map(|r| r.residual_type).collect();
        assert!(types.contains(&ResidualType::ProgramFilesFolder));
        assert!(types.contains(&ResidualType::ProgramFiles86Folder));
        assert!(types.contains(&ResidualType::LocalAppDataFolder));
        assert!(types.contains(&ResidualType::RoamingAppDataFolder));
        assert!(!found.iter().any(|r| r.path.contains("OtherApp")));
        assert_eq!(
            found
                .iter()
                .find(|r| r.residual_type == ResidualType::RoamingAppDataFolder)
                .map(|r| r.size_bytes),
            Some(3)
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn no_residuals_when_program_folders_are_absent() {
        let dir = tmp("none");
        let roots = synthetic_roots(&dir);
        fs::create_dir_all(roots.program_files.join("Other")).unwrap();
        let found = detect_residuals("MissingApp", &roots);
        // Sem chaves de registo com esse nome (nome sintético único).
        assert!(
            !found
                .iter()
                .any(|r| r.residual_type != ResidualType::RegistryUninstallKey)
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn registry_deletion_rejects_unknown_hives_and_deep_paths() {
        let results = delete_registry_residuals(&[
            "C:\\Windows\\whatever".to_string(),
            r"HKCU\Software\SomeOther\Key".to_string(),
            r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall".to_string(),
        ]);
        assert!(results.iter().all(|r| r.status == DeleteStatus::Protected));
    }

    /// Teste de aceitação (FR-03/04) sem riscos: cria uma subchave sintética
    /// no HKCU, confirma que a deteção a encontra e que a remoção só apaga a
    /// chave escolhida. Apaga tudo no fim.
    #[cfg(windows)]
    #[test]
    fn synthetic_registry_key_is_detected_and_deletable() {
        use winreg::enums::{KEY_READ, KEY_WRITE};

        const KEY_NAME: &str = "CleanaratorSyntheticResidualTest";
        let unique = format!("{KEY_NAME}{}", std::process::id());
        let path = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{unique}");

        let hive = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hive
            .create_subkey_with_flags(&path, KEY_READ | KEY_WRITE)
            .unwrap();
        key.set_value("DisplayName", &"Cleanarator Synthetic Residual Test")
            .unwrap();
        key.set_value("UninstallString", &"example.exe").unwrap();
        let target = format!("HKCU\\{path}");
        assert_eq!(
            delete_one_registry_key(&target).status,
            DeleteStatus::Protected
        );
        key.delete_value("UninstallString").unwrap();
        drop(key);
        let blocked = tmp("backup").join("not-a-directory");
        fs::write(&blocked, b"file").unwrap();
        assert_eq!(
            delete_with_backup(&target, &blocked).status,
            DeleteStatus::Failed
        );
        assert!(hive.open_subkey(&path).is_ok());

        let found = find_orphan_registry_keys(&unique);
        assert!(
            found.iter().any(|r| r.path == format!("HKCU\\{path}")),
            "chave sintética não detetada: {found:?}"
        );

        let results = delete_registry_residuals(&[format!("HKCU\\{path}")]);
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert!(hive.open_subkey(&path).is_err(), "a chave ainda existe");
        let backup = results[0]
            .detail
            .as_deref()
            .unwrap()
            .strip_prefix("Cópia: ")
            .unwrap();
        assert!(
            Command::new(reg_exe().unwrap())
                .arg("import")
                .arg(backup)
                .output()
                .unwrap()
                .status
                .success()
        );
        let restored = hive.open_subkey(&path).unwrap();
        assert_eq!(
            restored.get_value::<String, _>("DisplayName").unwrap(),
            "Cleanarator Synthetic Residual Test"
        );
        drop(restored);
        hive.delete_subkey(&path).unwrap();
        fs::remove_file(backup).unwrap();
        fs::remove_dir_all(blocked.parent().unwrap()).unwrap();
    }
}
