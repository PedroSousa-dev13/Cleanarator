// Deteção e remoção de resíduos de desinstalação (FR-03, FR-04; M1.1/M1.2/M2.1).
// Deteta pastas com o nome do programa ou do fabricante em locais típicos,
// a própria pasta de instalação (`InstallLocation`), atalhos `.lnk` no Menu
// Iniciar/Ambiente de Trabalho e chaves de desinstalação órfãs no registo.
// A remoção de pastas reutiliza o núcleo `core::delete` (camada de comandos);
// aqui está a remoção de alvos de registo tipados (`RegistryTarget`), com as
// mesmas regras: nunca sem lista explícita, allowlist por item, cópia `.reg`
// obrigatória e motivo tipado por item.

use crate::core::delete::blocklist::Blocklist;
use crate::core::delete::{
    DeleteItemResult, DeleteMode, DeleteReason, DeleteStatus, make_result,
};
use crate::core::install_guard;
use crate::core::settings::ExclusionList;
use crate::core::scan::entry_size;
use serde::{Deserialize, Serialize};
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
    InstallLocationFolder,
    PublisherFolder,
    LocalAppDataProgramsFolder,
    ProgramDataFolder,
    LocalLowFolder,
    CommonFilesFolder,
    StartMenuShortcut,
    DesktopShortcut,
    RegistryUninstallKey,
}

/// Alvo de registo tipado (M2.1): chave ou valor. A allowlist é validada
/// item a item no Rust — nunca se apaga uma chave/valor fora dela.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RegistryTarget {
    Key { path: String },
    Value { key: String, name: String },
}

impl RegistryTarget {
    /// Caminho de apresentação (e chave de deduplicação na UI).
    pub fn display_path(&self) -> String {
        match self {
            RegistryTarget::Key { path } => path.clone(),
            RegistryTarget::Value { key, name } => format!("{key}\\{name}"),
        }
    }

}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Residual {
    pub path: String,
    pub residual_type: ResidualType,
    /// Tamanho ocupado (bytes); 0 para entradas de registo.
    pub size_bytes: u64,
    /// M0.1: true quando a remoção real exige administrador (Program Files,
    /// ProgramData ou chaves HKLM). A UI marca isto antes de o utilizador confirmar.
    pub requires_admin: bool,
    /// M1.1: false quando o item é só para consulta (pasta `InstallLocation`
    /// enquanto o programa ainda está instalado).
    pub removable: bool,
    /// M2.1: alvo tipado para entradas de registo (chave/valor); None para pastas/atalhos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registry: Option<RegistryTarget>,
}

/// Identidade do programa usada na deteção (M1.1): nome, editora e pasta de
/// instalação normalizada.
#[derive(Clone, Debug, Default)]
pub struct ProgramIdentity {
    pub name: String,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
}

/// Pastas raiz onde procurar — injectável nos testes (pastas sintéticas em
/// `std::env::temp_dir()`), por omissão os locais reais do Windows.
#[derive(Clone, Debug)]
pub struct ResidualRoots {
    pub program_files: PathBuf,
    pub program_files_x86: PathBuf,
    pub local_appdata: PathBuf,
    pub roaming_appdata: PathBuf,
    pub program_data: PathBuf,
    pub local_appdata_programs: PathBuf,
    pub local_low: PathBuf,
    pub common_files: PathBuf,
    pub common_files_x86: PathBuf,
    pub start_menu: PathBuf,
    pub start_menu_all: PathBuf,
    pub desktop: PathBuf,
}

fn join_if(base: PathBuf, rel: &str) -> PathBuf {
    if base.as_os_str().is_empty() {
        PathBuf::new()
    } else {
        base.join(rel)
    }
}

impl ResidualRoots {
    /// Locais reais do Windows; variável em falta vira caminho vazio
    /// (raiz ilegível, ignorada na deteção — nunca um erro global).
    pub fn from_environment() -> Self {
        let env = |key: &str| PathBuf::from(std::env::var(key).unwrap_or_default());
        let program_files = env("ProgramFiles");
        let program_files_x86 = env("ProgramFiles(x86)");
        let local_appdata = env("LOCALAPPDATA");
        let roaming_appdata = env("APPDATA");
        let program_data = env("ProgramData");
        let profile = env("USERPROFILE");
        Self {
            local_appdata_programs: join_if(local_appdata.clone(), "Programs"),
            local_low: join_if(profile.clone(), r"AppData\LocalLow"),
            desktop: join_if(profile, "Desktop"),
            common_files: join_if(program_files.clone(), "Common Files"),
            common_files_x86: join_if(program_files_x86.clone(), "Common Files"),
            start_menu: join_if(roaming_appdata.clone(), r"Microsoft\Windows\Start Menu\Programs"),
            start_menu_all: join_if(program_data.clone(), r"Microsoft\Windows\Start Menu\Programs"),
            program_files,
            program_files_x86,
            local_appdata,
            roaming_appdata,
            program_data,
        }
    }
}

/// Editores demasiado genéricos/partilhados: a pasta com o nome do editor
/// (ex.: `ProgramData\Microsoft`, `AppData\Local\Google`) nunca é proposta
/// como resíduo de um programa só.
const GENERIC_PUBLISHERS: &[&str] = &[
    "microsoft",
    "google",
    "apple",
    "mozilla",
    "adobe",
    "nvidia",
    "intel",
    "amd",
    "realtek",
    "windows",
    "commonfiles",
];

const GENERIC_PUBLISHER_TOKENS: &[&str] = &[
    "inc", "ltd", "llc", "gmbh", "corp", "corporation", "company", "technologies",
    "technology", "software", "foundation", "project", "labs", "team", "the", "and",
    "limited", "sro", "ab", "bv", "sa", "group", "studios", "studio", "interactive",
];

/// Deteta resíduos de um programa: pastas-filhas diretas das raízes com nome
/// igual (normalizado) ao do programa, mais chaves de desinstalação órfãs.
/// Mantém a assinatura histórica (sem identidade nem guarda de ascendentes).
#[cfg(test)]
pub fn detect_residuals(program_name: &str, roots: &ResidualRoots) -> Vec<Residual> {
    let identity = ProgramIdentity {
        name: program_name.to_string(),
        publisher: None,
        install_location: None,
    };
    detect_residuals_for(&identity, roots, &[], false)
}

/// Deteta resíduos usando a identidade completa (M1.1/M1.2):
/// - pastas com o nome do programa em todas as raízes (filhos diretos);
/// - atalhos `.lnk` no Menu Iniciar e Ambiente de Trabalho;
/// - pasta `InstallLocation` (só consulta enquanto `installed`);
/// - pasta do fabricante em LocalAppData/Roaming/ProgramData;
/// - chaves de desinstalação órfãs.
/// Pasta igual/ascendente da `InstallLocation` de outro programa instalado
/// (`other_installed`) é sempre excluída da proposta.
pub fn detect_residuals_for(
    identity: &ProgramIdentity,
    roots: &ResidualRoots,
    other_installed: &[(String, String)],
    installed: bool,
) -> Vec<Residual> {
    let blocklist = Blocklist::windows_default();
    let mut found: Vec<Residual> = Vec::new();
    let name = identity.name.trim();
    if name.is_empty() {
        return found;
    }

    let folders: [(&PathBuf, ResidualType, bool); 8] = [
        (&roots.program_files, ResidualType::ProgramFilesFolder, true),
        (&roots.program_files_x86, ResidualType::ProgramFiles86Folder, true),
        (&roots.local_appdata, ResidualType::LocalAppDataFolder, false),
        (&roots.roaming_appdata, ResidualType::RoamingAppDataFolder, false),
        (&roots.program_data, ResidualType::ProgramDataFolder, true),
        (&roots.local_appdata_programs, ResidualType::LocalAppDataProgramsFolder, false),
        (&roots.local_low, ResidualType::LocalLowFolder, false),
        (&roots.common_files, ResidualType::CommonFilesFolder, true),
    ];
    for (root, residual_type, requires_admin) in folders {
        found.extend(match_matching_children(
            root,
            name,
            residual_type,
            requires_admin,
            ChildMatch::Directories,
            &blocklist,
        ));
    }
    // Common Files (x86) também é raiz de pastas por nome do programa.
    found.extend(match_matching_children(
        &roots.common_files_x86,
        name,
        ResidualType::CommonFilesFolder,
        true,
        ChildMatch::Directories,
        &blocklist,
    ));

    let shortcuts: [(&PathBuf, ResidualType, bool); 3] = [
        (&roots.start_menu, ResidualType::StartMenuShortcut, false),
        (&roots.start_menu_all, ResidualType::StartMenuShortcut, true),
        (&roots.desktop, ResidualType::DesktopShortcut, false),
    ];
    for (root, residual_type, requires_admin) in shortcuts {
        found.extend(match_matching_children(
            root,
            name,
            residual_type,
            requires_admin,
            ChildMatch::Shortcuts,
            &blocklist,
        ));
    }

    // M1.1: pasta de instalação explícita do registo.
    if let Some(location) = identity.install_location.as_deref() {
        if let Some(residual) = install_location_residual(location, roots, installed, &blocklist) {
            found.push(residual);
        }
    }

    // M1.1: pasta do fabricante (apenas editores não genéricos).
    if let Some(publisher) = identity.publisher.as_deref() {
        for (root, requires_admin) in [
            (&roots.local_appdata, false),
            (&roots.roaming_appdata, false),
            (&roots.program_data, true),
        ] {
            found.extend(match_publisher_children(
                root,
                publisher,
                requires_admin,
                &blocklist,
            ));
        }
    }

    found.extend(find_orphan_registry_keys(name));

    // M1.2: guarda de ascendência — nunca propor pasta que cubra a pasta de
    // instalação de outro programa instalado.
    found.retain(|residual| {
        residual.registry.is_some()
            || install_guard::find_protecting_program(&residual.path, other_installed).is_none()
    });

    // Deduplica por caminho (ex.: `Program Files\App` é ao mesmo tempo pasta
    // com o nome do programa e `InstallLocation`): mantém `InstallLocationFolder`.
    let mut by_path: std::collections::BTreeMap<String, Residual> = std::collections::BTreeMap::new();
    for residual in found {
        let key = residual.path.to_ascii_lowercase();
        match by_path.get(&key) {
            Some(existing) if existing.residual_type == ResidualType::InstallLocationFolder => {}
            _ => {
                by_path.insert(key, residual);
            }
        }
    }
    let mut found: Vec<Residual> = by_path.into_values().collect();

    found.sort_by(|a, b| {
        a.residual_type
            .cmp(&b.residual_type)
            .then(a.path.cmp(&b.path))
    });
    found
}

enum ChildMatch {
    Directories,
    Shortcuts,
}

fn match_matching_children(
    root: &Path,
    program_name: &str,
    residual_type: ResidualType,
    requires_admin: bool,
    mode: ChildMatch,
    blocklist: &Blocklist,
) -> Vec<Residual> {
    if root.as_os_str().is_empty() || crate::core::scan::plain_metadata(root).is_err() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let target = normalize_key(program_name);
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if crate::core::scan::is_link(&meta) || entry.path().to_str().is_none() {
            continue;
        }
        let path = entry.path();
        let matches = match mode {
            ChildMatch::Directories => {
                if !meta.is_dir() {
                    continue;
                }
                normalize_key(&entry.file_name().to_string_lossy()) == target
            }
            ChildMatch::Shortcuts => {
                if !meta.is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                let is_lnk = Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
                if !is_lnk {
                    continue;
                }
                normalize_key(
                    Path::new(&name)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default()
                        .as_str(),
                ) == target
            }
        };
        if !matches {
            continue;
        }
        let path_str = path.to_string_lossy().into_owned();
        if blocklist.is_blocked(&path_str) {
            continue;
        }
        let size_bytes = match mode {
            ChildMatch::Directories => entry_size(&path, true),
            ChildMatch::Shortcuts => meta.len(),
        };
        found.push(Residual {
            path: path_str,
            residual_type,
            size_bytes,
            requires_admin,
            removable: true,
            registry: None,
        });
    }
    found
}

fn install_location_residual(
    location: &str,
    roots: &ResidualRoots,
    installed: bool,
    blocklist: &Blocklist,
) -> Option<Residual> {
    let path = Path::new(location);
    if !path.is_absolute() || blocklist.is_blocked(location) {
        return None;
    }
    let meta = crate::core::scan::plain_metadata(path).ok()?;
    if !meta.is_dir() || crate::core::scan::is_link(&meta) {
        return None;
    }
    // Nunca propor uma raiz inteira (ex.: `C:\Program Files`) como resíduo.
    if is_root_itself(location, roots) {
        return None;
    }
    let requires_admin = location_requires_admin(location, roots);
    Some(Residual {
        path: location.to_string(),
        residual_type: ResidualType::InstallLocationFolder,
        size_bytes: entry_size(path, true),
        requires_admin,
        // M1.1: enquanto o programa está instalado, a pasta é só para consulta.
        removable: !installed,
        registry: None,
    })
}

fn is_root_itself(location: &str, roots: &ResidualRoots) -> bool {
    let target = install_guard::normalize_components(location);
    if target.len() <= 2 {
        return true;
    }
    let all = [
        &roots.program_files,
        &roots.program_files_x86,
        &roots.local_appdata,
        &roots.roaming_appdata,
        &roots.program_data,
        &roots.local_appdata_programs,
        &roots.local_low,
        &roots.common_files,
        &roots.common_files_x86,
        &roots.start_menu,
        &roots.start_menu_all,
        &roots.desktop,
    ];
    all.iter().any(|root| {
        !root.as_os_str().is_empty()
            && install_guard::normalize_components(&root.to_string_lossy()) == target
    })
}

fn location_requires_admin(path: &str, roots: &ResidualRoots) -> bool {
    let admin_roots = [
        &roots.program_files,
        &roots.program_files_x86,
        &roots.program_data,
        &roots.common_files,
        &roots.common_files_x86,
        &roots.start_menu_all,
    ];
    admin_roots.iter().any(|root| {
        !root.as_os_str().is_empty()
            && install_guard::is_same_or_ancestor(&root.to_string_lossy(), path)
    })
}

fn is_generic_publisher(token: &str) -> bool {
    GENERIC_PUBLISHERS.contains(&token) || GENERIC_PUBLISHER_TOKENS.contains(&token)
}

/// Tokens do editor usados para casar a pasta do fabricante. Vazio para
/// editores genéricos/partilhados (ex.: `Microsoft Corporation`, `Google LLC`)
/// ou nomes demasiado curtos — nesses casos não se propõe pasta do fabricante.
pub fn publisher_match_keys(publisher: &str) -> Vec<String> {
    let full = normalize_key(publisher);
    if full.len() < 3 || GENERIC_PUBLISHERS.contains(&full.as_str()) {
        return Vec::new();
    }
    let mut specific: Vec<String> = Vec::new();
    for token in publisher.split(|c: char| !c.is_alphanumeric()) {
        let norm = normalize_key(token);
        if norm.len() >= 3 && !is_generic_publisher(&norm) && !specific.contains(&norm) {
            specific.push(norm);
        }
    }
    // Só-tokens-genéricos (ex.: "Microsoft Corporation", "Foo Inc.") → nada.
    if specific.is_empty() {
        return Vec::new();
    }
    let mut keys = vec![full];
    for token in specific {
        if !keys.contains(&token) {
            keys.push(token);
        }
    }
    keys
}

fn publisher_matches_folder(keys: &[String], child_norm: &str) -> bool {
    keys.iter().any(|key| {
        child_norm == key || (key.len() >= 4 && child_norm.starts_with(key.as_str()))
    })
}

fn match_publisher_children(
    root: &Path,
    publisher: &str,
    requires_admin: bool,
    blocklist: &Blocklist,
) -> Vec<Residual> {
    let keys = publisher_match_keys(publisher);
    if keys.is_empty() || root.as_os_str().is_empty() || crate::core::scan::plain_metadata(root).is_err() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_dir() || crate::core::scan::is_link(&meta) || entry.path().to_str().is_none() {
            continue;
        }
        let name = normalize_key(&entry.file_name().to_string_lossy());
        if !publisher_matches_folder(&keys, &name) {
            continue;
        }
        let path = entry.path();
        let path_str = path.to_string_lossy().into_owned();
        if blocklist.is_blocked(&path_str) {
            continue;
        }
        found.push(Residual {
            path: path_str,
            residual_type: ResidualType::PublisherFolder,
            size_bytes: entry_size(&path, true),
            requires_admin,
            removable: true,
            registry: None,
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
                let key_path = format!("{hive_label}\\{path}\\{name}");
                found.push(Residual {
                    path: key_path.clone(),
                    residual_type: ResidualType::RegistryUninstallKey,
                    size_bytes: 0,
                    requires_admin: hive_label == "HKLM",
                    removable: true,
                    registry: Some(RegistryTarget::Key { path: key_path }),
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

// ---------- Classificação e remoção de alvos de registo (M2.1) ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegistryTargetKind {
    UninstallKey,
    RunValue,
    ServiceKey,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RegistryTargetClass {
    pub kind: RegistryTargetKind,
    pub requires_admin: bool,
    pub manual_only: bool,
}

const SERVICES_ROOT: &str = r"SYSTEM\CurrentControlSet\Services";

fn run_key_allowed(hive_label: &str, rest_lower: &str) -> bool {
    const RUN: &str = r"software\microsoft\windows\currentversion\run";
    const RUN_ONCE: &str = r"software\microsoft\windows\currentversion\runonce";
    const WOW_RUN: &str = r"software\wow6432node\microsoft\windows\currentversion\run";
    const WOW_RUN_ONCE: &str = r"software\wow6432node\microsoft\windows\currentversion\runonce";
    if rest_lower == RUN || rest_lower == RUN_ONCE {
        return true;
    }
    if hive_label.eq_ignore_ascii_case("HKLM") && (rest_lower == WOW_RUN || rest_lower == WOW_RUN_ONCE) {
        return true;
    }
    false
}

fn split_hive(path: &str) -> Option<(&'static str, &str)> {
    let (hive_label, rest) = path.split_once('\\')?;
    let hive = match hive_label.to_ascii_uppercase().as_str() {
        "HKLM" | "HKEY_LOCAL_MACHINE" => "HKLM",
        "HKCU" | "HKEY_CURRENT_USER" => "HKCU",
        _ => return None,
    };
    Some((hive, rest))
}

fn valid_leaf(tail: &str) -> bool {
    !tail.trim().is_empty() && !tail.contains(['\\', '\0']) && tail.len() <= 256
}

fn valid_value_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 512
        && !trimmed.contains(['\\', '\0'])
        && !trimmed.chars().any(|c| c.is_control())
}

/// Classifica um alvo de registo contra a allowlist. `None` = `Protected`.
/// - `Key`: folha direta de uma raiz `Uninstall` (HKCU/HKLM) ou
///   `HKLM\SYSTEM\CurrentControlSet\Services\<token>` (manual, exige admin).
/// - `Value`: apenas valores de `Run`/`RunOnce` (HKCU/HKLM/WOW6432Node).
pub fn classify_registry_target(target: &RegistryTarget) -> Option<RegistryTargetClass> {
    match target {
        RegistryTarget::Key { path } => {
            let (hive, rest) = split_hive(path)?;
            let rest_lower = rest.to_ascii_lowercase();
            for root in [inventory::UNINSTALL_PATH_32, inventory::UNINSTALL_PATH] {
                let root_lower = root.to_ascii_lowercase();
                if let Some(after) = rest_lower.strip_prefix(&root_lower) {
                    if let Some(tail) = after.strip_prefix('\\') {
                        if valid_leaf(tail) && !tail.contains('\\') {
                            return Some(RegistryTargetClass {
                                kind: RegistryTargetKind::UninstallKey,
                                requires_admin: hive == "HKLM",
                                manual_only: false,
                            });
                        }
                    }
                }
            }
            let services_lower = SERVICES_ROOT.to_ascii_lowercase();
            if hive == "HKLM" {
                if let Some(after) = rest_lower.strip_prefix(&services_lower) {
                    if let Some(tail) = after.strip_prefix('\\') {
                        if valid_leaf(tail) {
                            return Some(RegistryTargetClass {
                                kind: RegistryTargetKind::ServiceKey,
                                requires_admin: true,
                                manual_only: true,
                            });
                        }
                    }
                }
            }
            None
        }
        RegistryTarget::Value { key, name } => {
            if !valid_value_name(name) {
                return None;
            }
            let (hive, rest) = split_hive(key)?;
            if !run_key_allowed(hive, &rest.to_ascii_lowercase()) {
                return None;
            }
            Some(RegistryTargetClass {
                kind: RegistryTargetKind::RunValue,
                requires_admin: hive == "HKLM",
                manual_only: false,
            })
        }
    }
}

/// Apaga APENAS os alvos de registo da lista explícita. Cada alvo tem de
/// passar a allowlist (`classify_registry_target`); qualquer outra coisa é
/// `Protected`. Nunca apaga nada fora da lista; cada item devolve estado.
pub fn delete_registry_residuals(
    targets: &[RegistryTarget],
    mode: DeleteMode,
    exclusions: &ExclusionList,
) -> Vec<DeleteItemResult> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        if mode == DeleteMode::Simulate {
            return targets
                .iter()
                .map(|t| delete_target(t, Path::new(""), mode, exclusions, &export_key))
                .collect();
        }
        return targets
            .iter()
            .map(|t| {
                make_result(
                    &t.display_path(),
                    DeleteStatus::Failed,
                    0,
                    0,
                    Some(DeleteReason::RegistryBackupFailed),
                    None,
                )
            })
            .collect();
    };
    delete_registry_residuals_with_dir(
        targets,
        mode,
        &PathBuf::from(local).join(r"Cleanarator\Registo"),
        exclusions,
    )
}

pub fn delete_registry_residuals_with_dir(
    targets: &[RegistryTarget],
    mode: DeleteMode,
    folder: &Path,
    exclusions: &ExclusionList,
) -> Vec<DeleteItemResult> {
    delete_registry_targets_with_exporter(targets, mode, folder, exclusions, &export_key)
}

/// Variante injetável do exportador `.reg` (usada nos testes sem `reg.exe`).
pub fn delete_registry_targets_with_exporter(
    targets: &[RegistryTarget],
    mode: DeleteMode,
    folder: &Path,
    exclusions: &ExclusionList,
    exporter: &dyn Fn(&str, &Path) -> io::Result<PathBuf>,
) -> Vec<DeleteItemResult> {
    targets
        .iter()
        .map(|target| delete_target(target, folder, mode, exclusions, exporter))
        .collect()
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

fn reg_exe() -> io::Result<PathBuf> {
    let root = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(root).join(r"System32\reg.exe"))
}

fn delete_target(
    target: &RegistryTarget,
    folder: &Path,
    mode: DeleteMode,
    exclusions: &ExclusionList,
    exporter: &dyn Fn(&str, &Path) -> io::Result<PathBuf>,
) -> DeleteItemResult {
    let display = target.display_path();
    let excluded = exclusions.is_excluded(&display)
        || match target {
            RegistryTarget::Value { key, .. } => exclusions.is_excluded(key),
            RegistryTarget::Key { .. } => false,
        };
    if excluded {
        return make_result(
            &display,
            DeleteStatus::Protected,
            0,
            0,
            Some(DeleteReason::ExcludedByUser),
            None,
        );
    }
    let Some(class) = classify_registry_target(target) else {
        return make_result(&display, DeleteStatus::Protected, 0, 0, None, None);
    };
    match (class.kind, target) {
        (RegistryTargetKind::UninstallKey, RegistryTarget::Key { path }) => {
            delete_uninstall_key(path, folder, mode)
        }
        (RegistryTargetKind::ServiceKey, RegistryTarget::Key { path }) => {
            delete_service_key(path, folder, mode, exporter)
        }
        (RegistryTargetKind::RunValue, RegistryTarget::Value { key, name }) => {
            delete_run_value(key, name, folder, mode, exporter)
        }
        _ => make_result(&display, DeleteStatus::Protected, 0, 0, None, None),
    }
}

fn delete_uninstall_key(key_path: &str, folder: &Path, mode: DeleteMode) -> DeleteItemResult {
    let Some((hive_label, rest)) = key_path.split_once('\\') else {
        return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None);
    };
    let hive = match hive_label.to_ascii_uppercase().as_str() {
        "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        _ => return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None),
    };

    // Só subchaves folha directas de uma raiz de desinstalação conhecida
    // (comparação insensível a maiúsculas, como o registo trata caminhos).
    let rest_lower = rest.to_ascii_lowercase();
    let prefix_len = if rest_lower.starts_with(&inventory::UNINSTALL_PATH_32.to_ascii_lowercase()) {
        inventory::UNINSTALL_PATH_32.len()
    } else if rest_lower.starts_with(&inventory::UNINSTALL_PATH.to_ascii_lowercase()) {
        inventory::UNINSTALL_PATH.len()
    } else {
        return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None);
    };
    let tail = &rest[prefix_len..];
    let Some(tail) = tail.strip_prefix('\\') else {
        return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None);
    };
    if tail.trim().is_empty() || tail.contains(['\\', '\0']) {
        return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None);
    }

    let root_path = &rest[..prefix_len];
    // Em Simulate não precisamos de KEY_WRITE: só validamos leitura e guardas.
    let open_flags = match mode {
        DeleteMode::Simulate => winreg::enums::KEY_READ,
        _ => winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
    };
    let parent = match RegKey::predef(hive).open_subkey_with_flags(root_path, open_flags) {
        Ok(parent) => parent,
        Err(err) => return make_result(key_path, classify_io_error(&err), 0, 0, None, None),
    };
    let candidate = match parent.open_subkey(tail) {
        Ok(key) => key,
        Err(err) => return make_result(key_path, classify_io_error(&err), 0, 0, None, None),
    };
    let protected = || {
        candidate.enum_keys().next().is_some()
            || ["UninstallString", "QuietUninstallString", "SystemComponent", "WindowsInstaller"]
                .iter()
                .any(|name| {
                    !matches!(candidate.get_raw_value(name), Err(e) if e.kind() == io::ErrorKind::NotFound)
                })
    };
    if protected() {
        return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None);
    }

    // M0.2: Simular valida tudo mas nunca exporta `.reg` nem toca no registo.
    if mode == DeleteMode::Simulate {
        return make_result(key_path, DeleteStatus::Simulated, 0, 0, None, None);
    }

    let Ok(backup) = export_key(key_path, folder) else {
        return make_result(
            key_path,
            DeleteStatus::Failed,
            0,
            0,
            Some(DeleteReason::RegistryBackupFailed),
            None,
        );
    };
    if protected() {
        return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None);
    }
    match parent.delete_subkey(tail) {
        Ok(()) => make_result(
            key_path,
            DeleteStatus::Deleted,
            0,
            0,
            Some(DeleteReason::RegistryBackupSaved),
            Some(backup.display().to_string()),
        ),
        Err(err) => make_result(key_path, classify_io_error(&err), 0, 0, None, None),
    }
}

fn delete_service_key(
    key_path: &str,
    folder: &Path,
    mode: DeleteMode,
    exporter: &dyn Fn(&str, &Path) -> io::Result<PathBuf>,
) -> DeleteItemResult {
    let Some((_, rest)) = key_path.split_once('\\') else {
        return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None);
    };
    let Some(leaf) = rest.rsplit('\\').next() else {
        return make_result(key_path, DeleteStatus::Protected, 0, 0, None, None);
    };
    let open_flags = match mode {
        DeleteMode::Simulate => winreg::enums::KEY_READ,
        _ => winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
    };
    let parent = match RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(SERVICES_ROOT, open_flags)
    {
        Ok(parent) => parent,
        Err(err) => return make_result(key_path, classify_io_error(&err), 0, 0, None, None),
    };
    match parent.open_subkey(leaf) {
        Ok(_) => {}
        Err(err) => return make_result(key_path, classify_io_error(&err), 0, 0, None, None),
    }
    if mode == DeleteMode::Simulate {
        return make_result(key_path, DeleteStatus::Simulated, 0, 0, None, None);
    }
    let Ok(backup) = exporter(key_path, folder) else {
        return make_result(
            key_path,
            DeleteStatus::Failed,
            0,
            0,
            Some(DeleteReason::RegistryBackupFailed),
            None,
        );
    };
    if parent.open_subkey(leaf).is_err() {
        return make_result(key_path, DeleteStatus::NotFound, 0, 0, None, None);
    }
    match parent.delete_subkey_all(leaf) {
        Ok(()) => make_result(
            key_path,
            DeleteStatus::Deleted,
            0,
            0,
            Some(DeleteReason::RegistryBackupSaved),
            Some(backup.display().to_string()),
        ),
        Err(err) => make_result(key_path, classify_io_error(&err), 0, 0, None, None),
    }
}

fn delete_run_value(
    key_path: &str,
    value_name: &str,
    folder: &Path,
    mode: DeleteMode,
    exporter: &dyn Fn(&str, &Path) -> io::Result<PathBuf>,
) -> DeleteItemResult {
    let display = format!("{key_path}\\{value_name}");
    let Some((hive_label, rest)) = key_path.split_once('\\') else {
        return make_result(&display, DeleteStatus::Protected, 0, 0, None, None);
    };
    let hive = match hive_label.to_ascii_uppercase().as_str() {
        "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        _ => return make_result(&display, DeleteStatus::Protected, 0, 0, None, None),
    };
    let open_flags = match mode {
        DeleteMode::Simulate => winreg::enums::KEY_READ,
        _ => winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
    };
    let key = match RegKey::predef(hive).open_subkey_with_flags(rest, open_flags) {
        Ok(key) => key,
        Err(err) => return make_result(&display, classify_io_error(&err), 0, 0, None, None),
    };
    if let Err(err) = key.get_raw_value(value_name) {
        return make_result(&display, classify_io_error(&err), 0, 0, None, None);
    }
    if mode == DeleteMode::Simulate {
        return make_result(&display, DeleteStatus::Simulated, 0, 0, None, None);
    }
    let Ok(backup) = exporter(key_path, folder) else {
        return make_result(
            &display,
            DeleteStatus::Failed,
            0,
            0,
            Some(DeleteReason::RegistryBackupFailed),
            None,
        );
    };
    // Revalida depois da cópia (o registo pode ter mudado entretanto).
    if let Err(err) = key.get_raw_value(value_name) {
        return make_result(&display, classify_io_error(&err), 0, 0, None, None);
    }
    match key.delete_value(value_name) {
        Ok(()) => make_result(
            &display,
            DeleteStatus::Deleted,
            0,
            0,
            Some(DeleteReason::RegistryBackupSaved),
            Some(backup.display().to_string()),
        ),
        Err(err) => make_result(&display, classify_io_error(&err), 0, 0, None, None),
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

    /// Raiz sintética: todas as pastas raiz dentro de `std::env::temp_dir()`.
    fn synthetic_roots(dir: &Path) -> ResidualRoots {
        let names = [
            "pf", "pf86", "local", "roaming", "programdata", "localprograms", "locallow",
            "common", "common86", "startmenu", "startmenuall", "desktop",
        ];
        for r in names {
            fs::create_dir_all(dir.join(r)).unwrap();
        }
        ResidualRoots {
            program_files: dir.join("pf"),
            program_files_x86: dir.join("pf86"),
            local_appdata: dir.join("local"),
            roaming_appdata: dir.join("roaming"),
            program_data: dir.join("programdata"),
            local_appdata_programs: dir.join("localprograms"),
            local_low: dir.join("locallow"),
            common_files: dir.join("common"),
            common_files_x86: dir.join("common86"),
            start_menu: dir.join("startmenu"),
            start_menu_all: dir.join("startmenuall"),
            desktop: dir.join("desktop"),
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
        assert!(
            !found
                .iter()
                .any(|r| r.residual_type != ResidualType::RegistryUninstallKey)
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn detects_extra_roots_shortcuts_publisher_and_install_location() {
        let dir = tmp("m11");
        let roots = synthetic_roots(&dir);

        // Raízes extra: LOCALAPPDATA\Programs, ProgramData, LocalLow, Common Files
        fs::create_dir_all(roots.local_appdata_programs.join("TestApp")).unwrap();
        fs::create_dir_all(roots.program_data.join("TestApp")).unwrap();
        fs::create_dir_all(roots.local_low.join("TestApp")).unwrap();
        fs::create_dir_all(roots.common_files.join("TestApp")).unwrap();
        fs::create_dir_all(roots.common_files_x86.join("TestApp")).unwrap();
        // Atalhos .lnk (só .lnk; um .txt com o mesmo nome não conta)
        fs::write(roots.start_menu.join("Test App.lnk"), b"lnk").unwrap();
        fs::write(roots.start_menu_all.join("TestApp.lnk"), b"lnk").unwrap();
        fs::write(roots.desktop.join("Test App.lnk"), b"lnk").unwrap();
        fs::write(roots.desktop.join("Test App.txt"), b"no").unwrap();
        // Pasta do fabricante
        fs::create_dir_all(roots.local_appdata.join("Acme")).unwrap();
        fs::create_dir_all(roots.roaming_appdata.join("Acme Software")).unwrap();
        // Pasta InstallLocation fora das raízes
        let custom = dir.join("custom-install");
        fs::create_dir_all(custom.join("bin")).unwrap();
        fs::write(custom.join("bin").join("app.exe"), b"1234").unwrap();

        let ident = ProgramIdentity {
            name: "Test App".into(),
            publisher: Some("Acme Software, Inc.".into()),
            install_location: Some(custom.to_string_lossy().into_owned()),
        };
        let found = detect_residuals_for(&ident, &roots, &[], true);
        let has = |t: ResidualType, suffix: &str| {
            found.iter().any(|r| r.residual_type == t && r.path.ends_with(suffix))
        };
        assert!(has(ResidualType::LocalAppDataProgramsFolder, "localprograms\\TestApp"));
        assert!(has(ResidualType::ProgramDataFolder, "programdata\\TestApp"));
        assert!(has(ResidualType::LocalLowFolder, "locallow\\TestApp"));
        assert!(has(ResidualType::CommonFilesFolder, "common\\TestApp"));
        assert!(has(ResidualType::CommonFilesFolder, "common86\\TestApp"));
        assert!(has(ResidualType::StartMenuShortcut, "Test App.lnk"));
        assert!(has(ResidualType::StartMenuShortcut, "TestApp.lnk"));
        assert!(has(ResidualType::DesktopShortcut, "Test App.lnk"));
        assert!(!found.iter().any(|r| r.path.ends_with("Test App.txt")));
        assert!(has(ResidualType::PublisherFolder, "local\\Acme"));
        assert!(has(ResidualType::PublisherFolder, "roaming\\Acme Software"));
        assert!(has(ResidualType::InstallLocationFolder, "custom-install"));
        // ProgramData e Start Menu (todos) exigem admin; LocalAppData não.
        assert!(found.iter().find(|r| r.residual_type == ResidualType::ProgramDataFolder).unwrap().requires_admin);
        assert!(!found.iter().find(|r| r.residual_type == ResidualType::LocalAppDataProgramsFolder).unwrap().requires_admin);
        assert!(found.iter().filter(|r| r.residual_type == ResidualType::StartMenuShortcut).any(|r| r.requires_admin));
        // Sem caminhos duplicados (a pasta Program Files/TestApp não aparece 2x).
        let mut paths: Vec<String> = found.iter().map(|r| r.path.to_ascii_lowercase()).collect();
        let total = paths.len();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), total, "caminhos residuais duplicados: {found:?}");
        // Instalado → pasta InstallLocation só para consulta; desinstalado → removível.
        assert!(!found.iter().find(|r| r.residual_type == ResidualType::InstallLocationFolder).unwrap().removable);
        let after = detect_residuals_for(&ident, &roots, &[], false);
        assert!(after.iter().find(|r| r.residual_type == ResidualType::InstallLocationFolder).unwrap().removable);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn generic_publishers_are_ignored() {
        assert!(publisher_match_keys("Microsoft Corporation").is_empty());
        assert!(publisher_match_keys("Google LLC").is_empty());
        assert!(publisher_match_keys("Mozilla").is_empty());
        let keys = publisher_match_keys("Acme Software, Inc.");
        assert!(keys.contains(&"acme".to_string()));
        assert!(!keys.contains(&"inc".to_string()));
        assert!(!keys.contains(&"software".to_string()));
        // Pasta "Acme Software" casa por prefixo com o token "acme".
        assert!(publisher_matches_folder(&keys, "acmesoftware"));
        assert!(!publisher_matches_folder(&keys, "othervendor"));
    }

    #[test]
    fn install_location_rejects_relative_blocklisted_and_root_paths() {
        let dir = tmp("m11-reject");
        let roots = synthetic_roots(&dir);
        let blocklist = Blocklist::windows_default();

        // Relativo / inexistente / raiz de raiz → nada.
        assert!(install_location_residual(r"relative\app", &roots, false, &blocklist).is_none());
        assert!(install_location_residual(
            dir.join("ghost").to_string_lossy().as_ref(),
            &roots,
            false,
            &blocklist
        )
        .is_none());
        assert!(install_location_residual(
            roots.program_files.to_string_lossy().as_ref(),
            &roots,
            false,
            &blocklist
        )
        .is_none());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ancestor_of_other_installed_program_is_never_proposed() {
        let dir = tmp("m12-guard");
        let roots = synthetic_roots(&dir);
        // Pasta do fabricante com dois programas; só um é desinstalado.
        fs::create_dir_all(roots.program_data.join("Acme").join("One")).unwrap();
        fs::create_dir_all(roots.program_data.join("Acme").join("Two")).unwrap();
        let other = vec![(
            "Acme Two".to_string(),
            roots.program_data.join("Acme").join("Two").to_string_lossy().into_owned(),
        )];
        let ident = ProgramIdentity {
            name: "Acme One".into(),
            publisher: Some("Acme".into()),
            install_location: Some(roots.program_data.join("Acme").join("One").to_string_lossy().into_owned()),
        };
        let found = detect_residuals_for(&ident, &roots, &other, false);
        // A pasta `ProgramData\Acme` é ascendente da instalação do Acme Two → fora.
        assert!(
            !found.iter().any(|r| r.residual_type == ResidualType::PublisherFolder),
            "pasta partilhada não pode ser proposta: {found:?}"
        );
        // Sem outro programa, a pasta do fabricante aparece.
        let alone = detect_residuals_for(&ident, &roots, &[], false);
        assert!(alone.iter().any(|r| r.residual_type == ResidualType::PublisherFolder));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn registry_deletion_rejects_unknown_hives_and_deep_paths() {
        let targets = [
            RegistryTarget::Key { path: "C:\\Windows\\whatever".into() },
            RegistryTarget::Key { path: r"HKCU\Software\SomeOther\Key".into() },
            RegistryTarget::Key {
                path: r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall".into(),
            },
            RegistryTarget::Key {
                path: r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\A\B".into(),
            },
            RegistryTarget::Value {
                key: r"HKCU\Software\SomeOther".into(),
                name: "X".into(),
            },
            RegistryTarget::Value {
                key: r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run".into(),
                name: r"bad\name".into(),
            },
        ];
        let results = delete_registry_residuals(
            &targets,
            DeleteMode::Permanent,
            &ExclusionList::default(),
        );
        assert!(results.iter().all(|r| r.status == DeleteStatus::Protected));
        assert!(targets.iter().all(|t| classify_registry_target(t).is_none()));
    }

    #[test]
    fn registry_target_allowlist_classifies_keys_values_and_services() {
        let uninstall = RegistryTarget::Key {
            path: r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\App".into(),
        };
        let c = classify_registry_target(&uninstall).unwrap();
        assert_eq!(c.kind, RegistryTargetKind::UninstallKey);
        assert!(!c.requires_admin);
        assert!(!c.manual_only);

        let run = RegistryTarget::Value {
            key: r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run".into(),
            name: "App".into(),
        };
        let c = classify_registry_target(&run).unwrap();
        assert_eq!(c.kind, RegistryTargetKind::RunValue);
        assert!(!c.requires_admin);

        let run_hklm = RegistryTarget::Value {
            key: r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce".into(),
            name: "App".into(),
        };
        let c = classify_registry_target(&run_hklm).unwrap();
        assert_eq!(c.kind, RegistryTargetKind::RunValue);
        assert!(c.requires_admin);

        let service = RegistryTarget::Key {
            path: r"HKLM\SYSTEM\CurrentControlSet\Services\AcmeSvc".into(),
        };
        let c = classify_registry_target(&service).unwrap();
        assert_eq!(c.kind, RegistryTargetKind::ServiceKey);
        assert!(c.requires_admin);
        assert!(c.manual_only);

        // HKCU não tem WOW6432Node em Run; Services só em HKLM.
        assert!(classify_registry_target(&RegistryTarget::Value {
            key: r"HKCU\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run".into(),
            name: "App".into(),
        })
        .is_none());
        assert!(classify_registry_target(&RegistryTarget::Key {
            path: r"HKCU\SYSTEM\CurrentControlSet\Services\AcmeSvc".into(),
        })
        .is_none());
        assert!(classify_registry_target(&RegistryTarget::Key {
            path: r"HKLM\SYSTEM\CurrentControlSet\Services\AcmeSvc\Parameters".into(),
        })
        .is_none());
    }

    #[test]
    fn excluded_registry_key_is_refused_before_touching_registry_or_reg_exe() {
        let target = RegistryTarget::Key {
            path: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\ExcludedApp".into(),
        };
        let excl = ExclusionList::new(&[target.display_path()]);
        for mode in [DeleteMode::Permanent, DeleteMode::Recycle, DeleteMode::Simulate] {
            // folder vazio/inexistente nunca chega a ser usado: bloqueia logo à entrada.
            let out = delete_target(&target, Path::new(""), mode, &excl, &export_key);
            assert_eq!(out.status, DeleteStatus::Protected);
            assert_eq!(out.reason, Some(DeleteReason::ExcludedByUser));
        }
        // Exclusão da chave Run cobre os seus valores.
        let run_key = r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
        let value = RegistryTarget::Value { key: run_key.into(), name: "App".into() };
        let excl = ExclusionList::new(&[run_key.to_string()]);
        let out = delete_target(&value, Path::new(""), DeleteMode::Permanent, &excl, &export_key);
        assert_eq!(out.status, DeleteStatus::Protected);
        assert_eq!(out.reason, Some(DeleteReason::ExcludedByUser));
    }

    #[cfg(windows)]
    #[test]
    fn synthetic_run_value_is_backed_up_and_deleted_with_injected_exporter() {
        use winreg::enums::{KEY_READ, KEY_WRITE};

        const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
        let unique = format!("CleanaratorSyntheticRunValue{}", std::process::id());
        let hive = RegKey::predef(HKEY_CURRENT_USER);
        let (run_key, _) = hive
            .create_subkey_with_flags(RUN, KEY_READ | KEY_WRITE)
            .unwrap();
        run_key.set_value(&unique, &"\"C:\\Apps\\Synthetic\\app.exe\" --minimized").unwrap();
        drop(run_key);

        let key_path = format!(r"HKCU\{RUN}");
        let target = RegistryTarget::Value {
            key: key_path.clone(),
            name: unique.clone(),
        };
        let backup_dir = tmp("run-backup");
        let calls = std::cell::Cell::new(0usize);
        let exporter = |key: &str, folder: &Path| -> io::Result<PathBuf> {
            assert_eq!(key, key_path);
            calls.set(calls.get() + 1);
            let file = folder.join("run-backup.reg");
            fs::write(&file, b"Windows Registry Editor Version 5.00\r\n\r\n")?;
            Ok(file)
        };

        // Simulate: valida e não exporta nem apaga.
        let sim = delete_registry_targets_with_exporter(
            &[target.clone()],
            DeleteMode::Simulate,
            &backup_dir,
            &ExclusionList::default(),
            &exporter,
        );
        assert_eq!(sim[0].status, DeleteStatus::Simulated);
        assert_eq!(calls.get(), 0);
        assert_eq!(fs::read_dir(&backup_dir).unwrap().count(), 0);
        assert!(hive.open_subkey(RUN).unwrap().get_raw_value(&unique).is_ok());

        // Exportador que falha: valor mantido e motivo explícito.
        let failing = |_: &str, _: &Path| -> io::Result<PathBuf> { Err(io::Error::other("boom")) };
        let failed = delete_registry_targets_with_exporter(
            &[target.clone()],
            DeleteMode::Permanent,
            &backup_dir,
            &ExclusionList::default(),
            &failing,
        );
        assert_eq!(failed[0].status, DeleteStatus::Failed);
        assert_eq!(failed[0].reason, Some(DeleteReason::RegistryBackupFailed));
        assert!(hive.open_subkey(RUN).unwrap().get_raw_value(&unique).is_ok());

        // Exportador real (injetado): cópia obrigatória e só depois apaga.
        let results = delete_registry_targets_with_exporter(
            &[target.clone()],
            DeleteMode::Permanent,
            &backup_dir,
            &ExclusionList::default(),
            &exporter,
        );
        assert_eq!(results[0].status, DeleteStatus::Deleted, "{results:?}");
        assert_eq!(results[0].reason, Some(DeleteReason::RegistryBackupSaved));
        assert_eq!(calls.get(), 1);
        assert!(results[0].detail.as_deref().unwrap().ends_with("run-backup.reg"));
        assert!(hive.open_subkey(RUN).unwrap().get_raw_value(&unique).is_err());

        // Valor inexistente → NotFound.
        let missing = delete_registry_targets_with_exporter(
            &[target],
            DeleteMode::Permanent,
            &backup_dir,
            &ExclusionList::default(),
            &exporter,
        );
        assert_eq!(missing[0].status, DeleteStatus::NotFound);
        fs::remove_dir_all(&backup_dir).ok();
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
        let target = RegistryTarget::Key {
            path: format!("HKCU\\{path}"),
        };
        // Com UninstallString/SystemComponent/WindowsInstaller ou subchaves a
        // chave é `Protected` (nunca é residual órfão).
        assert_eq!(
            delete_registry_residuals_with_dir(
                &[target.clone()],
                DeleteMode::Permanent,
                Path::new(""),
                &ExclusionList::default(),
            )[0]
                .status,
            DeleteStatus::Protected
        );
        key.delete_value("UninstallString").unwrap();
        drop(key);
        let blocked = tmp("backup").join("not-a-directory");
        fs::write(&blocked, b"file").unwrap();
        assert_eq!(
            delete_registry_residuals_with_dir(
                &[target.clone()],
                DeleteMode::Permanent,
                &blocked,
                &ExclusionList::default(),
            )[0]
                .status,
            DeleteStatus::Failed
        );
        assert_eq!(
            delete_registry_residuals_with_dir(
                &[target.clone()],
                DeleteMode::Permanent,
                &blocked,
                &ExclusionList::default(),
            )[0]
                .reason,
            Some(DeleteReason::RegistryBackupFailed)
        );
        assert!(hive.open_subkey(&path).is_ok());

        // M0.2: Simulate valida e devolve Simulated SEM escrever cópia nem apagar.
        let sim_backup_dir = tmp("sim-backup-empty");
        let sim = delete_registry_residuals_with_dir(
            &[target.clone()],
            DeleteMode::Simulate,
            &sim_backup_dir,
            &ExclusionList::default(),
        );
        assert_eq!(sim[0].status, DeleteStatus::Simulated);
        assert_eq!(fs::read_dir(&sim_backup_dir).unwrap().count(), 0, "Simulate não escreve .reg");
        assert!(hive.open_subkey(&path).is_ok(), "Simulate não apaga a chave");

        let found = find_orphan_registry_keys(&unique);
        assert!(
            found.iter().any(|r| r.path == format!("HKCU\\{path}")
                && !r.requires_admin
                && r.registry == Some(RegistryTarget::Key { path: format!("HKCU\\{path}") })),
            "chave sintética HKCU não detetada sem requires_admin: {found:?}"
        );

        // Sem UninstallString a chave sintética é apagável (com reg export).
        let results = delete_registry_residuals_with_dir(
            &[target],
            DeleteMode::Permanent,
            tmp("real-backup").as_path(),
            &ExclusionList::default(),
        );
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].reason, Some(DeleteReason::RegistryBackupSaved));
        assert!(hive.open_subkey(&path).is_err(), "a chave ainda existe");
        let backup = results[0].detail.as_deref().unwrap();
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
        fs::remove_dir_all(Path::new(backup).parent().unwrap()).ok();
        fs::remove_dir_all(&sim_backup_dir).ok();
    }
}
