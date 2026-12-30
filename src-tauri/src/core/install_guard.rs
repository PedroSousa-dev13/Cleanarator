// Guarda M1.2: nunca apagar uma pasta que seja igual ou ascendente da pasta
// de instalação (`InstallLocation`) de outro programa instalado. Protege
// `ProgramData`, `Common Files`, `Program Files\Editora` e pastas partilhadas.

use crate::core::inventory;
use crate::core::residuals::normalize_key;
use std::path::Component;

/// Componentes normalizados (minúsculas) para comparação por fronteira de
/// pasta — nunca por substring (`Vendor` não coincide com `Vendor2`).
pub fn normalize_components(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    for comp in std::path::Path::new(path).components() {
        match comp {
            Component::Prefix(p) => {
                out.push(p.as_os_str().to_string_lossy().to_ascii_lowercase())
            }
            Component::RootDir => out.push("\\".into()),
            Component::Normal(s) => {
                out.push(s.to_string_lossy().to_ascii_lowercase())
            }
            _ => {}
        }
    }
    out
}

fn is_root_like(components: &[String]) -> bool {
    // `C:` + `\` (2) ou apenas `\` (1) — nunca considerar raízes de unidade.
    components.len() <= 2
}

/// True quando `candidate` é igual ou ascendente de `location` (por
/// componentes, sem distinguir maiúsculas). Raízes de unidade nunca contam.
pub fn is_same_or_ancestor(candidate: &str, location: &str) -> bool {
    let c = normalize_components(candidate);
    let l = normalize_components(location);
    if c.is_empty() || l.is_empty() || c.len() > l.len() || is_root_like(&c) {
        return false;
    }
    c.iter().zip(l.iter()).all(|(a, b)| a == b)
}

/// Devolve o nome do programa cuja `InstallLocation` é igual ou está sob
/// `path`, se existir. `programs` contém pares `(nome, install_location)`.
pub fn find_protecting_program(
    path: &str,
    programs: &[(String, String)],
) -> Option<String> {
    programs
        .iter()
        .find(|(_, location)| is_same_or_ancestor(path, location))
        .map(|(name, _)| name.clone())
}

/// Indexa uma vez os prefixos protegidos para lotes com milhares de caminhos.
pub fn guarded_paths(paths: &[String], installed: &[(String, String)]) -> std::collections::HashSet<String> {
    let mut protected = std::collections::HashSet::new();
    for (_, location) in installed {
        let mut parts = normalize_components(location);
        while !is_root_like(&parts) {
            protected.insert(parts.clone());
            parts.pop();
        }
    }
    paths.iter()
        .filter(|path| protected.contains(&normalize_components(path)))
        .cloned()
        .collect()
}

/// Pares `(nome, install_location)` de todos os programas instalados com
/// `InstallLocation` legível no registo. Leitura apenas.
pub fn installed_program_locations() -> Vec<(String, String)> {
    inventory::read_installed_programs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.install_location.map(|loc| (p.name, loc)))
        .collect()
}

/// Pares de outros programas (exclui o programa com `own_name`, comparado
/// por chave normalizada) — usado na deteção de resíduos.
pub fn other_program_locations(own_name: &str) -> Vec<(String, String)> {
    let own = normalize_key(own_name);
    installed_program_locations()
        .into_iter()
        .filter(|(name, _)| normalize_key(name) != own)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_guard_matches_component_guard() {
        let installed = vec![("App".into(), r"C:\Program Files\App".into())];
        let paths = [r"C:\", r"c:\program files", r"C:/Program Files/App", r"C:\Program Files\App2", r"C:\Program Files\App\log"].map(String::from);
        let guarded = guarded_paths(&paths, &installed);
        for path in &paths {
            assert_eq!(guarded.contains(path), find_protecting_program(path, &installed).is_some());
        }
    }

    #[test]
    fn ancestor_matching_is_component_wise_not_substring() {
        assert!(is_same_or_ancestor(
            r"C:\ProgramData\Vendor",
            r"C:\ProgramData\Vendor\App"
        ));
        assert!(is_same_or_ancestor(
            r"c:\programdata\vendor",
            r"C:\ProgramData\Vendor\App"
        ));
        assert!(is_same_or_ancestor(
            r"C:\ProgramData\Vendor\App",
            r"C:\ProgramData\Vendor\App"
        ));
        assert!(!is_same_or_ancestor(
            r"C:\ProgramData\Vendor",
            r"C:\ProgramData\Vendor2\App"
        ));
        assert!(!is_same_or_ancestor(
            r"C:\ProgramData\Vendor\App",
            r"C:\ProgramData\Vendor"
        ));
        // Raízes de unidade nunca são "pasta apagável".
        assert!(!is_same_or_ancestor(r"C:\", r"C:\Program Files\App"));
        assert!(!is_same_or_ancestor("", r"C:\Program Files\App"));
    }

    #[test]
    fn protecting_program_is_reported_by_name() {
        let programs = vec![
            ("App A".to_string(), r"C:\ProgramData\Vendor\A".to_string()),
            ("App B".to_string(), r"C:\Program Files\Other\B".to_string()),
        ];
        assert_eq!(
            find_protecting_program(r"C:\ProgramData\Vendor", &programs).as_deref(),
            Some("App A")
        );
        assert_eq!(
            find_protecting_program(r"C:\ProgramData\Vendor\A", &programs).as_deref(),
            Some("App A")
        );
        assert_eq!(find_protecting_program(r"C:\ProgramData\Vendor2", &programs), None);
        assert_eq!(find_protecting_program(r"C:\Program Files\Other", &programs).as_deref(), Some("App B"));
    }
}
