// Vertente developer (FR-08/09/10): detetar artefactos de build APENAS nas
// pastas raiz escolhidas pelo utilizador — nunca o disco inteiro nem locais
// globais fora dessas pastas. Só leitura: nada aqui apaga. A remoção passa
// sempre pelo diálogo de confirmação e pelo `core::delete` (blocklist
// incluída); imagens Docker órfãs têm caminho próprio em `core::docker`.

use crate::core::delete::blocklist::Blocklist;
use crate::core::docker::DockerReport;
use crate::core::scan::{entry_size, ScanError};
use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DevArtifactType {
    RustTarget,
    NodeModules,
    NpmCache,
    PnpmStore,
    YarnCache,
    DockerImage,
    DockerVolume,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DevNotRemovableReason {
    /// Volume Docker: apagar pode perder dados; exige confirmação manual.
    ManualConfirmation,
    /// A blocklist recusa (caminho protegido do Windows).
    Protected,
}

/// Como um artefacto pode ser removido. Itens não apagáveis nunca chegam ao
/// executor — a UI mostra o motivo e não os inclui na lista confirmada.
#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum DevRemoval {
    /// Ficheiro/sistema de ficheiros: apagado via `delete_items` (blocklist
    /// revalidada no momento da remoção).
    Filesystem,
    /// Imagem Docker órfã: removida via `docker rmi`, só quando selecionada
    /// e confirmada.
    DockerImage,
    /// Não é apagado pela app; reportado com motivo.
    NotRemovable { reason: DevNotRemovableReason },
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DevArtifact {
    pub artifact_type: DevArtifactType,
    /// Caminho no sistema de ficheiros, ou id do nome Docker (imagem/volume).
    pub path: String,
    pub size_bytes: u64,
    /// true quando a blocklist recusa apagar este caminho (caminho protegido).
    pub protected: bool,
    pub removal: DevRemoval,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DevRootReport {
    pub path: String,
    pub artifacts: Vec<DevArtifact>,
    /// Motivo de inacessibilidade quando a raiz não pôde ser lida
    /// (ex.: sem permissão). `None` quando a leitura correu bem.
    pub error: Option<ScanError>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DeveloperScanReport {
    pub roots: Vec<DevRootReport>,
    pub docker: DockerReport,
}

/// Profundidade máxima de descida em cada raiz à procura de artefactos.
/// Mais fundo é ruído, não artefacto de build típico.
const MAX_DEPTH: usize = 8;

/// Nomes de pasta reconhecidos dentro das raiz (comparação sem maiúsculas).
/// Os exemplos globais (`%LOCALAPPDATA%/npm-cache`, `.pnpm-store`,
/// `%LOCALAPPDATA%/Yarn/Cache`) só contam quando existem DENTRO das raiz
/// escolhidas — nunca se varre o global do utilizador fora delas.
const NPM_CACHE_NAME: &str = "npm-cache";
const PNPM_STORE_NAME: &str = ".pnpm-store";
const YARN_DIR_NAME: &str = "yarn";
const YARN_CACHE_NAME: &str = "cache";

/// Analisa as pastas raiz escolhidas pelo utilizador (FR-08) e mede cada
/// artefacto (FR-09). Nunca apaga nada; uma raiz ilegível regista o motivo
/// em vez de falhar a operação inteira.
pub fn analyze_developer_roots(roots: &[String], blocklist: &Blocklist) -> Vec<DevRootReport> {
    roots
        .iter()
        .map(|root| analyze_root(root, blocklist))
        .collect()
}

fn analyze_root(root: &str, blocklist: &Blocklist) -> DevRootReport {
    let mut report = DevRootReport {
        path: root.to_string(),
        artifacts: Vec::new(),
        error: None,
    };
    let path = Path::new(root);
    match crate::core::scan::plain_metadata(path) {
        Err(err) => {
            report.error = Some(map_io_error(&err));
            return report;
        }
        Ok(meta) if !meta.is_dir() => {
            report.error = Some(ScanError::NotADirectory);
            return report;
        }
        Ok(_) => {}
    }
    walk(path, 1, blocklist, &mut report.artifacts);
    report
}

/// Descida em profundidade: um artefacto detetado é uma folha (não se desce
/// ao conteúdo de `target`/`node_modules`/caches). Links simbólicos são
/// ignorados — sem ciclos nem reparse points. Pastas ilegíveis são saltadas:
/// a varredura não falha por uma subpasta.
fn walk(dir: &Path, depth: usize, blocklist: &Blocklist, found: &mut Vec<DevArtifact>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.metadata() else {
            continue;
        };
        if !file_type.is_dir() || crate::core::scan::is_link(&file_type) || entry.path().to_str().is_none() {
            continue;
        }
        let child = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        match artifact_type(&name, &child) {
            Some(artifact_type) => found.push(build_artifact(artifact_type, &child, blocklist)),
            None => walk(&child, depth + 1, blocklist, found),
        }
    }
}

/// Classifica uma pasta pelo nome: `target` (Rust/Cargo), `node_modules` e
/// as caches npm/pnpm/yarn. `Cache` só conta como cache Yarn quando está
/// dentro de uma pasta `Yarn`.
fn artifact_type(name: &str, child: &Path) -> Option<DevArtifactType> {
    match name {
        "target" => Some(DevArtifactType::RustTarget),
        "node_modules" => Some(DevArtifactType::NodeModules),
        NPM_CACHE_NAME => Some(DevArtifactType::NpmCache),
        PNPM_STORE_NAME => Some(DevArtifactType::PnpmStore),
        YARN_CACHE_NAME
            if parent_dir_name(child) == Some(YARN_DIR_NAME.to_string()) =>
        {
            Some(DevArtifactType::YarnCache)
        }
        _ => None,
    }
}

fn parent_dir_name(child: &Path) -> Option<String> {
    child
        .parent()
        .and_then(|parent| parent.file_name())
        .map(|name| name.to_string_lossy().to_lowercase())
}

fn build_artifact(
    artifact_type: DevArtifactType,
    path: &Path,
    blocklist: &Blocklist,
) -> DevArtifact {
    let path = path.to_string_lossy().into_owned();
    let protected = blocklist.is_blocked(&path);
    let removal = if protected {
        DevRemoval::NotRemovable {
            reason: DevNotRemovableReason::Protected,
        }
    } else {
        DevRemoval::Filesystem
    };
    DevArtifact {
        artifact_type,
        size_bytes: entry_size(path_as_path(&path), true),
        protected,
        path,
        removal,
    }
}

fn path_as_path(path: &str) -> &Path {
    Path::new(path)
}

fn map_io_error(err: &std::io::Error) -> ScanError {
    match err.kind() {
        std::io::ErrorKind::NotFound => ScanError::NotFound,
        std::io::ErrorKind::PermissionDenied => ScanError::AccessDenied,
        _ => match err.raw_os_error() {
            Some(5) => ScanError::AccessDenied,
            _ => ScanError::Io,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::delete::blocklist::Blocklist;
    use crate::core::delete::{delete_items, DeleteStatus};
    use std::fs;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir()
            .join(format!("cleanarator-dev-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn as_path(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    fn write_file(path: &Path, content: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// Constrói uma árvore sintética com um artefacto de cada tipo dentro da
    /// raiz, mais um decoy FORA da raiz que nunca pode ser detetado.
    fn build_synthetic_tree(base: &Path) -> PathBuf {
        let root = base.join("project");

        // target/ (Rust): 5 + 2 = 7 bytes, com ficheiros aninhados.
        write_file(&root.join("target").join("debug").join("app.exe"), b"12345");
        write_file(&root.join("target").join("x.bin"), b"12");

        // node_modules a profundidade 3 (dentro de packages/app).
        write_file(
            &root.join("packages")
                .join("app")
                .join("node_modules")
                .join("pkg")
                .join("i.js"),
            b"1234567890",
        ); // 10

        // Caches npm/pnpm/yarn DENTRO da raiz.
        write_file(&root.join("npm-cache").join("f"), b"abc"); // 3
        write_file(&root.join(".pnpm-store").join("f"), b"abcd"); // 4
        write_file(&root.join("Yarn").join("Cache").join("f"), b"abcde"); // 5

        // Decoy fora da raiz: a deteção nunca pode o encontrar.
        write_file(&base.join("outside").join("target").join("x"), b"9999999999");

        root
    }

    fn find<'a>(report: &'a DevRootReport, artifact_type: DevArtifactType) -> &'a DevArtifact {
        report
            .artifacts
            .iter()
            .find(|artifact| artifact.artifact_type == artifact_type)
            .unwrap_or_else(|| panic!("artefacto {artifact_type:?} não detetado"))
    }

    #[test]
    fn detects_artifacts_only_inside_chosen_roots() {
        let base = tmp("detect");
        let root = build_synthetic_tree(&base);

        let reports = analyze_developer_roots(
            &[as_path(&root)],
            &Blocklist::windows_default(),
        );
        assert_eq!(reports.len(), 1);
        let report = &reports[0];
        assert_eq!(report.error, None);
        assert_eq!(report.artifacts.len(), 5);

        // Cada artefacto traz tipo, caminho e espaço (FR-08/FR-09).
        assert_eq!(find(report, DevArtifactType::RustTarget).size_bytes, 7);
        assert_eq!(
            find(report, DevArtifactType::NodeModules).size_bytes,
            10
        );
        assert_eq!(find(report, DevArtifactType::NpmCache).size_bytes, 3);
        assert_eq!(find(report, DevArtifactType::PnpmStore).size_bytes, 4);
        assert_eq!(find(report, DevArtifactType::YarnCache).size_bytes, 5);

        // O decoy fora da raiz nunca é detetado (nunca varre além das pastas
        // escolhidas).
        assert!(report
            .artifacts
            .iter()
            .all(|artifact| !artifact.path.contains("outside")));
        // Pastas dentro de um artefacto não são descidas (nó folha).
        assert!(!report
            .artifacts
            .iter()
            .any(|artifact| artifact.path.contains("debug")
                || artifact.path.contains("pkg")));

        // Tudo apagável via filesystem, nada protegido.
        assert!(report
            .artifacts
            .iter()
            .all(|artifact| artifact.removal == DevRemoval::Filesystem && !artifact.protected));

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn only_roots_passed_are_scanned() {
        let base = tmp("roots-only");
        let root_a = base.join("a");
        let root_b = base.join("b");
        // Artefactos em ambas as raiz.
        write_file(&root_a.join("target").join("x"), b"11");
        write_file(&root_b.join("node_modules").join("x"), b"22");
        // Artefacto numthird folder que NÃO foi escolhido.
        write_file(&base.join("c").join("target").join("x"), b"33");

        let reports = analyze_developer_roots(
            &[as_path(&root_a), as_path(&root_b)],
            &Blocklist::windows_default(),
        );
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].artifacts.len(), 1);
        assert!(reports[0].artifacts[0].path.contains('a'));
        assert_eq!(reports[1].artifacts.len(), 1);
        assert!(reports[1].artifacts[0].path.contains('b'));
        // A pasta `c` fora da lista não aparece em lado nenhum.
        assert!(reports
            .iter()
            .flat_map(|report| &report.artifacts)
            .all(|artifact| !artifact.path.contains("\\c\\")
                && !artifact.path.contains("/c/")));

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn depth_limit_is_respected() {
        let base = tmp("depth");
        let root = base.join("r");

        // target exatamente no limite (profundidade MAX_DEPTH): detetado.
        let mut edge = root.clone();
        for i in 0..(MAX_DEPTH - 1) {
            edge = edge.join(format!("e{i}"));
        }
        write_file(&edge.join("target").join("x"), b"edge");

        // target para lá do limite (MAX_DEPTH + 1): NÃO detetado.
        let mut deep = root.clone();
        for i in 0..MAX_DEPTH {
            deep = deep.join(format!("d{i}"));
        }
        write_file(&deep.join("target").join("x"), b"deep");

        let reports = analyze_developer_roots(&[as_path(&root)], &Blocklist::windows_default());
        let paths: Vec<&str> = reports[0]
            .artifacts
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect();
        assert_eq!(paths.len(), 1, "apenas o target no limite é detetado: {paths:?}");
        assert!(paths[0].contains("e0"), "alvo no limite em falta: {paths:?}");
        assert!(!paths[0].contains("d0"), "alvo para lá do limite não deveria ser detetado: {paths:?}");

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn missing_or_invalid_root_reports_reason_not_global_failure() {
        let base = tmp("invalid-root");
        let file = base.join("file.txt");
        fs::write(&file, b"x").unwrap();

        let reports = analyze_developer_roots(
            &[as_path(&base.join("nope")), as_path(&file)],
            &Blocklist::windows_default(),
        );
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].error, Some(ScanError::NotFound));
        assert_eq!(reports[1].error, Some(ScanError::NotADirectory));
        assert!(reports[0].artifacts.is_empty());

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn artifacts_under_blocklisted_root_are_not_removable() {
        let base = tmp("protected-root");
        let root = build_synthetic_tree(&base);
        let blocklist = Blocklist::from_entries(&[&as_path(&root)]);

        let reports = analyze_developer_roots(&[as_path(&root)], &blocklist);
        assert!(!reports[0].artifacts.is_empty());
        assert!(reports[0]
            .artifacts
            .iter()
            .all(|artifact| artifact.protected
                && artifact.removal
                    == DevRemoval::NotRemovable {
                        reason: DevNotRemovableReason::Protected
                    }));

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn deletes_only_the_selected_artifact() {
        let base = tmp("delete-selected");
        let root = build_synthetic_tree(&base);
        let reports = analyze_developer_roots(&[as_path(&root)], &Blocklist::windows_default());
        let report = &reports[0];

        // Confirma apenas o `target`; o resto fica intacto (FR-10).
        let target = find(report, DevArtifactType::RustTarget);
        let results = delete_items(&[target.path.clone()], &Blocklist::windows_default(), |_| {});
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].freed_bytes, 7);
        assert!(!Path::new(&target.path).exists());

        assert!(Path::new(&find(report, DevArtifactType::NodeModules).path).exists());
        assert!(Path::new(&find(report, DevArtifactType::NpmCache).path).exists());
        assert!(Path::new(&find(report, DevArtifactType::PnpmStore).path).exists());
        assert!(Path::new(&find(report, DevArtifactType::YarnCache).path).exists());

        fs::remove_dir_all(&base).ok();
    }
}