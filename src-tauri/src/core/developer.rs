// A pesquisa por projetos nunca sai das raízes indicadas. As caches globais
// têm uma análise separada, limitada a subpastas conhecidas do perfil.
use crate::core::delete::blocklist::Blocklist;
use crate::core::docker::DockerReport;
use crate::core::parallel::map_ordered;
use crate::core::scan::{ScanError, tree_stats};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DevArtifactType {
    RustTarget,
    CargoArchives,
    CargoSources,
    PipCache,
    GradleCache,
    NugetCache,
    PythonBytecode,
    NextCache,
    PythonToolCache,
    AngularCache,
    TurboCache,
    ParcelCache,
    DotnetObj,
    GradleBuild,
    CypressCache,
    ElectronCache,
    NpxCache,
    NodeModules,
    NpmCache,
    PnpmStore,
    YarnCache,
    DockerImage,
    DockerVolume,
    DockerBuildCache,
    // M3.2: caches extra (tabela tipada `CACHE_LOCATIONS`).
    GoBuildCache,
    GoModCache,
    ComposerCache,
    MavenRepository,
    CondaPackages,
    HuggingFaceCache,
    OllamaModels,
    NugetPackages,
    PlaywrightBrowsers,
    PuppeteerCache,
    UnityLibrary,
    // WP3: caches globais adicionais de ferramentas comuns.
    BunCache,
    DenoCache,
    UvCache,
    PoetryCache,
    VsCodeCachedData,
    VcpkgCache,
    ConanCache,
    CmakeCache,
    NodeGypCache,
    DockerBuildxCache,
    AndroidBuildCache,
}

/// Impacto de limpar um artefacto (M3.2).
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum CacheImpact {
    /// Reconstruível sem rede (recompila/regera localmente).
    Safe,
    /// Volta a ter de ser descarregado da rede.
    Redownload,
    /// Grande/caro de voltar a descarregar — nunca removido automaticamente
    /// (ex.: modelos de IA).
    ManualOnly,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DevNotRemovableReason {
    /// Volume Docker: apagar pode perder dados; exige confirmação manual.
    ManualConfirmation,
    UnverifiedTarget,
    /// A blocklist recusa (caminho protegido do Windows).
    Protected,
    /// Excluído pelo utilizador nas definições (M0.3).
    Excluded,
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
    /// Entrada de build cache: removida via `docker buildx prune --filter id=`,
    /// só quando selecionada e confirmada (nunca `docker system prune -a`).
    DockerBuildCache,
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
    /// M3.2: impacto de limpar (Safe / Redownload / ManualOnly).
    pub impact: CacheImpact,
    /// M3.2: a ferramenta deve estar fechada antes de limpar.
    pub requires_close: bool,
    /// M3.3: última modificação (ms epoch) do conteúdo do artefacto.
    pub last_modified_ms: Option<u64>,
    /// M3.2: remoção exige administrador (tabela de caches).
    pub requires_admin: bool,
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
    pub docker: Option<DockerReport>,
}

pub fn global_caches(blocklist: &Blocklist) -> Result<Vec<DevRootReport>, ScanError> {
    let home = std::env::var_os("USERPROFILE").ok_or(ScanError::InvalidPath)?;
    let local = std::env::var_os("LOCALAPPDATA").ok_or(ScanError::InvalidPath)?;
    let cargo = std::env::var_os("CARGO_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(&home).join(".cargo"));
    let roaming = std::env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(&home).join("AppData\\Roaming"));
    Ok(measure_caches(
        Path::new(&home),
        Path::new(&local),
        &roaming,
        &cargo,
        blocklist,
    ))
}

/// Base de uma localização de cache (M3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    /// `CARGO_HOME` (injetável nos testes via `measure_caches`).
    CargoHome,
    Home,
    LocalAppData,
    /// `%APPDATA%` (Roaming) — M5.1: caches de aplicações Electron
    /// (Discord, Slack, Teams, VS Code, Adobe) vivem aqui.
    RoamingAppData,
    /// Variável de ambiente, ou caminho relativo à home se ausente.
    EnvOrHome(&'static str, &'static str),
    /// Variável de ambiente, ou caminho relativo a `%LOCALAPPDATA%` se ausente.
    EnvOrLocalAppData(&'static str, &'static str),
}

/// Tabela declarativa das caches globais conhecidas (M3.2). Acrescentar uma
/// ferramenta nova é acrescentar uma linha — sem lógica nova por cache.
#[derive(Clone, Copy, Debug)]
pub struct CacheLocation {
    /// Identificador estável da linha (documentação/testes/diagnóstico).
    #[allow(dead_code)]
    pub id: &'static str,
    /// Nome da ferramenta (agrupamento na UI usa o tipo; aqui fica declarativo).
    #[allow(dead_code)]
    pub tool: &'static str,
    pub base: Base,
    pub rel: &'static str,
    pub kind: DevArtifactType,
    pub impact: CacheImpact,
    pub requires_close: bool,
    pub requires_admin: bool,
}

const fn cache(
    id: &'static str,
    tool: &'static str,
    base: Base,
    rel: &'static str,
    kind: DevArtifactType,
    impact: CacheImpact,
    requires_close: bool,
) -> CacheLocation {
    CacheLocation {
        id,
        tool,
        base,
        rel,
        kind,
        impact,
        requires_close,
        requires_admin: false,
    }
}

/// Caches globais do perfil do utilizador. Nunca inclui ferramentas,
/// configuração nem credenciais (ex.: `bin`, `config.toml`, `credentials.toml`).
pub const CACHE_LOCATIONS: &[CacheLocation] = &[
    cache("cargo-archives", "Rust / Cargo", Base::CargoHome, "registry/cache", DevArtifactType::CargoArchives, CacheImpact::Redownload, false),
    cache("cargo-sources", "Rust / Cargo", Base::CargoHome, "registry/src", DevArtifactType::CargoSources, CacheImpact::Redownload, false),
    cache("npx-cache", "npm", Base::LocalAppData, "npm-cache/_npx", DevArtifactType::NpxCache, CacheImpact::Redownload, true),
    cache("electron-cache", "Electron", Base::LocalAppData, "electron/Cache", DevArtifactType::ElectronCache, CacheImpact::Redownload, true),
    cache("electron-builder", "Electron", Base::LocalAppData, "electron-builder/Cache", DevArtifactType::ElectronCache, CacheImpact::Redownload, true),
    cache("cypress-cache", "Cypress", Base::LocalAppData, "Cypress/Cache", DevArtifactType::CypressCache, CacheImpact::Redownload, true),
    cache("vscode-roaming-cache", "VS Code", Base::RoamingAppData, "Code/Cache", DevArtifactType::VsCodeCachedData, CacheImpact::Safe, true),
    cache("vscode-roaming-code", "VS Code", Base::RoamingAppData, "Code/Code Cache", DevArtifactType::VsCodeCachedData, CacheImpact::Safe, true),
    cache("vscode-gpu", "VS Code", Base::RoamingAppData, "Code/GPUCache", DevArtifactType::VsCodeCachedData, CacheImpact::Safe, true),
    cache("npm-cache", "npm", Base::LocalAppData, "npm-cache/_cacache", DevArtifactType::NpmCache, CacheImpact::Redownload, false),
    cache("pnpm-store", "pnpm", Base::LocalAppData, "pnpm/store", DevArtifactType::PnpmStore, CacheImpact::Redownload, false),
    cache("yarn-cache", "Yarn", Base::LocalAppData, "Yarn/Cache", DevArtifactType::YarnCache, CacheImpact::Redownload, false),
    cache("pip-cache", "Python / pip", Base::LocalAppData, "pip/Cache", DevArtifactType::PipCache, CacheImpact::Redownload, false),
    cache("gradle-cache", "Java / Gradle", Base::Home, ".gradle/caches", DevArtifactType::GradleCache, CacheImpact::Redownload, false),
    cache("nuget-http", ".NET / NuGet", Base::LocalAppData, "NuGet/v3-cache", DevArtifactType::NugetCache, CacheImpact::Redownload, false),
    // M3.2 — novas ferramentas.
    cache("go-build", "Go", Base::EnvOrLocalAppData("GOCACHE", "go-build"), "", DevArtifactType::GoBuildCache, CacheImpact::Safe, false),
    cache("go-mod", "Go", Base::EnvOrHome("GOMODCACHE", "go/pkg/mod"), "", DevArtifactType::GoModCache, CacheImpact::Redownload, false),
    cache("composer-cache", "PHP / Composer", Base::LocalAppData, "Composer/cache", DevArtifactType::ComposerCache, CacheImpact::Redownload, false),
    cache("maven-repo", "Java / Maven", Base::Home, ".m2/repository", DevArtifactType::MavenRepository, CacheImpact::Redownload, false),
    cache("conda-pkgs-miniconda", "conda", Base::Home, "miniconda3/pkgs", DevArtifactType::CondaPackages, CacheImpact::Redownload, false),
    cache("conda-pkgs-anaconda", "conda", Base::Home, "anaconda3/pkgs", DevArtifactType::CondaPackages, CacheImpact::Redownload, false),
    cache("conda-pkgs-miniforge", "conda", Base::Home, "miniforge3/pkgs", DevArtifactType::CondaPackages, CacheImpact::Redownload, false),
    cache("hf-hub", "Hugging Face", Base::Home, ".cache/huggingface/hub", DevArtifactType::HuggingFaceCache, CacheImpact::ManualOnly, false),
    cache("ollama-models", "Ollama", Base::EnvOrHome("OLLAMA_MODELS", ".ollama/models"), "", DevArtifactType::OllamaModels, CacheImpact::ManualOnly, true),
    cache("nuget-packages", ".NET / NuGet", Base::EnvOrHome("NUGET_PACKAGES", ".nuget/packages"), "", DevArtifactType::NugetPackages, CacheImpact::Redownload, false),
    cache("playwright-browsers", "Playwright", Base::LocalAppData, "ms-playwright", DevArtifactType::PlaywrightBrowsers, CacheImpact::Redownload, false),
    cache("puppeteer-cache", "Puppeteer", Base::Home, ".cache/puppeteer", DevArtifactType::PuppeteerCache, CacheImpact::Redownload, false),
    // WP3 — caches regeneráveis de ferramentas comuns (nunca bin/config/credenciais/modelos).
    cache("bun-cache", "Bun", Base::EnvOrLocalAppData("BUN_INSTALL_CACHE_DIR", "bun\\install\\cache"), "", DevArtifactType::BunCache, CacheImpact::Redownload, false),
    cache("deno-cache", "Deno", Base::EnvOrLocalAppData("DENO_DIR", "deno\\cache"), "", DevArtifactType::DenoCache, CacheImpact::Redownload, false),
    cache("uv-cache", "Python / uv", Base::EnvOrLocalAppData("UV_CACHE_DIR", "uv\\cache"), "", DevArtifactType::UvCache, CacheImpact::Redownload, false),
    cache("poetry-cache", "Python / Poetry", Base::RoamingAppData, "pypoetry\\Cache", DevArtifactType::PoetryCache, CacheImpact::Redownload, false),
    cache("vscode-cachedata", "VS Code", Base::RoamingAppData, "Code\\CachedData", DevArtifactType::VsCodeCachedData, CacheImpact::Safe, true),
    cache("vscode-codecache", "VS Code", Base::LocalAppData, "Code\\Cache", DevArtifactType::VsCodeCachedData, CacheImpact::Safe, true),
    cache("vcpkg-cache", "C++ / vcpkg", Base::EnvOrLocalAppData("VCPKG_DEFAULT_BINARY_CACHE", "vcpkg"), "", DevArtifactType::VcpkgCache, CacheImpact::Redownload, false),
    cache("conan-cache-v1", "C++ / Conan", Base::LocalAppData, "Conan", DevArtifactType::ConanCache, CacheImpact::Redownload, false),
    cache("conan-cache-v2", "C++ / Conan", Base::Home, ".conan2\\p", DevArtifactType::ConanCache, CacheImpact::Redownload, false),
    cache("cmake-cache", "C++ / CMake", Base::EnvOrLocalAppData("CMAKE_CACHE_DIR", "CMake\\Cache"), "", DevArtifactType::CmakeCache, CacheImpact::Safe, false),
    cache("node-gyp-cache", "Node.js / node-gyp", Base::LocalAppData, "node-gyp", DevArtifactType::NodeGypCache, CacheImpact::Redownload, false),
    cache("docker-buildx", "Docker / buildx", Base::LocalAppData, "Docker\\buildx", DevArtifactType::DockerBuildxCache, CacheImpact::Safe, true),
    cache("android-build-cache", "Android", Base::EnvOrLocalAppData("ANDROID_BUILD_CACHE", "Android\\build-cache"), "", DevArtifactType::AndroidBuildCache, CacheImpact::Safe, false),
];

fn resolve_base(
    base: Base,
    home: &Path,
    local: &Path,
    roaming: &Path,
    cargo: &Path,
) -> Option<PathBuf> {
    match base {
        Base::CargoHome => Some(cargo.to_path_buf()),
        Base::Home => Some(home.to_path_buf()),
        Base::LocalAppData => Some(local.to_path_buf()),
        // M5.1: `%APPDATA%`, ou `AppData\Roaming` relativo à home se ausente.
        Base::RoamingAppData => Some(roaming.to_path_buf()),
        Base::EnvOrHome(var, rel) => std::env::var_os(var)
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| Some(home.join(rel))),
        Base::EnvOrLocalAppData(var, rel) => std::env::var_os(var)
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| Some(local.join(rel))),
    }
}

fn measure_caches(
    home: &Path,
    local: &Path,
    roaming: &Path,
    cargo: &Path,
    blocklist: &Blocklist,
) -> Vec<DevRootReport> {
    // WP2.1: resolver os caminhos pela ordem da tabela e medir cada cache em
    // paralelo, preservando a ordem das linhas existentes e o mesmo critério
    // de omissão (NotFound / base inválida).
    let mut prepared = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for location in CACHE_LOCATIONS {
        let Some(base) = resolve_base(location.base, home, local, roaming, cargo) else {
            continue;
        };
        if !base.is_absolute() || base.parent().is_none() {
            continue;
        }
        let dir = if location.rel.is_empty() {
            base
        } else {
            base.join(location.rel.replace('/', "\\"))
        };
        let Some(path) = dir.to_str().map(str::to_owned) else {
            continue;
        };
        if dir != home && dir != local && dir != roaming && dir != cargo && seen.insert(path.to_lowercase()) {
            prepared.push((location, dir, path));
        }
    }
    map_ordered(prepared.len(), |index| {
        let (location, dir, path) = &prepared[index];
        let mut report = DevRootReport {
            path: path.clone(),
            artifacts: vec![],
            error: None,
        };
        match crate::core::scan::plain_metadata(dir).and_then(|_| fs::read_dir(dir)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                report.error = Some(map_io_error(&e));
                Some(report)
            }
            Ok(_) => {
                report
                    .artifacts
                    .push(build_cache_artifact(location, dir, blocklist));
                Some(report)
            }
        }
    })
    .into_iter()
    .flatten()
    .collect()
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
    // WP2.1: cada raiz escolhida é independente; paralelizar mantendo a ordem.
    map_ordered(roots.len(), |index| analyze_root(&roots[index], blocklist))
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
    if let Err(e) = fs::read_dir(path) {
        report.error = Some(map_io_error(&e));
    } else {
        walk(path, 1, blocklist, &mut report.artifacts);
    }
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
        if !file_type.is_dir()
            || crate::core::scan::is_link(&file_type)
            || entry.path().to_str().is_none()
        {
            continue;
        }
        let child = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if matches!(name.as_str(), ".git" | ".venv" | ".cargo" | ".rustup") {
            continue;
        }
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
        ".pytest_cache" | ".mypy_cache" | ".ruff_cache"
            if marker(child, "CACHEDIR.TAG") || child.parent().is_some_and(|parent| {
                ["pyproject.toml", "requirements.txt", "setup.py", "pytest.ini", "mypy.ini", "ruff.toml"]
                    .iter().any(|file| marker(parent, file))
            }) => Some(DevArtifactType::PythonToolCache),
        ".parcel-cache" if marker(child.parent()?, "package.json") => Some(DevArtifactType::ParcelCache),
        "cache" if parent_dir_name(child).as_deref() == Some(".angular")
            && marker(child.parent()?.parent()?, "angular.json") => Some(DevArtifactType::AngularCache),
        "cache" if parent_dir_name(child).as_deref() == Some(".turbo")
            && marker(child.parent()?.parent()?, "turbo.json") => Some(DevArtifactType::TurboCache),
        "obj" if marker(child, "project.assets.json") && dotnet_project(child.parent()?) => {
            Some(DevArtifactType::DotnetObj)
        }
        "build" if (marker(child.parent()?, "build.gradle") || marker(child.parent()?, "build.gradle.kts"))
            && ["classes", "intermediates", "outputs"].iter().any(|dir| {
                crate::core::scan::plain_metadata(&child.join(dir)).is_ok_and(|m| m.is_dir())
            }) => Some(DevArtifactType::GradleBuild),
        "target" => Some(DevArtifactType::RustTarget),
        "__pycache__" => Some(DevArtifactType::PythonBytecode),
        "cache" if parent_dir_name(child).as_deref() == Some(".next") => {
            Some(DevArtifactType::NextCache)
        }
        "library" if is_unity_like(child) => Some(DevArtifactType::UnityLibrary),
        "node_modules" => Some(DevArtifactType::NodeModules),
        NPM_CACHE_NAME => Some(DevArtifactType::NpmCache),
        PNPM_STORE_NAME => Some(DevArtifactType::PnpmStore),
        YARN_CACHE_NAME if parent_dir_name(child) == Some(YARN_DIR_NAME.to_string()) => {
            Some(DevArtifactType::YarnCache)
        }
        _ => None,
    }
}

fn marker(parent: &Path, file: &str) -> bool {
    crate::core::scan::plain_metadata(&parent.join(file)).is_ok_and(|m| m.is_file())
}

fn dotnet_project(parent: &Path) -> bool {
    let Ok(entries) = fs::read_dir(parent) else { return false };
    entries.flatten().any(|entry| {
        let path = entry.path();
        path.extension().and_then(|e| e.to_str()).is_some_and(|ext|
            matches!(ext.to_ascii_lowercase().as_str(), "csproj" | "fsproj" | "vbproj")
        ) && entry.metadata().is_ok_and(|m| m.is_file() && !crate::core::scan::is_link(&m))
    })
}

fn parent_dir_name(child: &Path) -> Option<String> {
    child
        .parent()
        .and_then(|parent| parent.file_name())
        .map(|name| name.to_string_lossy().to_lowercase())
}

/// Pasta `Library` só é considerada Unity quando o pai parece um projeto
/// Unity (`Assets` ou `ProjectSettings`), evitando ruído de outras `Library`.
fn is_unity_like(child: &Path) -> bool {
    child
        .parent()
        .is_some_and(|parent| parent.join("Assets").is_dir() || parent.join("ProjectSettings").is_dir())
}

/// Impacto e `requires_close` por tipo de artefacto de projeto.
fn project_meta(artifact_type: DevArtifactType) -> (CacheImpact, bool) {
    use DevArtifactType::*;
    match artifact_type {
        RustTarget | NextCache | PythonBytecode | PythonToolCache => (CacheImpact::Safe, false),
        AngularCache | TurboCache | ParcelCache | DotnetObj | GradleBuild => (CacheImpact::Safe, true),
        UnityLibrary => (CacheImpact::Redownload, true),
        _ => (CacheImpact::Redownload, false),
    }
}

fn build_artifact(
    artifact_type: DevArtifactType,
    path: &Path,
    blocklist: &Blocklist,
) -> DevArtifact {
    let unknown_target = artifact_type == DevArtifactType::RustTarget
        && !path
            .parent()
            .is_some_and(|p| p.join("Cargo.toml").is_file())
        && !path.join(".rustc_info.json").is_file();
    let unknown_unity = artifact_type == DevArtifactType::UnityLibrary
        && !path
            .parent()
            .is_some_and(|p| p.join("ProjectSettings").join("ProjectVersion.txt").is_file());
    let (size_bytes, last_modified_ms) = tree_stats(path, true);
    let path = path.to_string_lossy().into_owned();
    let protected = blocklist.is_blocked(&path);
    let removal = if protected {
        DevRemoval::NotRemovable {
            reason: DevNotRemovableReason::Protected,
        }
    } else if unknown_target || unknown_unity {
        DevRemoval::NotRemovable {
            reason: DevNotRemovableReason::UnverifiedTarget,
        }
    } else {
        DevRemoval::Filesystem
    };
    let (impact, requires_close) = project_meta(artifact_type);
    DevArtifact {
        artifact_type,
        size_bytes,
        protected,
        path,
        removal,
        impact,
        requires_close,
        last_modified_ms,
        requires_admin: false,
    }
}

/// Artefacto de cache global a partir da linha da tabela `CACHE_LOCATIONS`.
fn build_cache_artifact(
    location: &CacheLocation,
    path: &Path,
    blocklist: &Blocklist,
) -> DevArtifact {
    let (size_bytes, last_modified_ms) = tree_stats(path, true);
    let path = path.to_string_lossy().into_owned();
    let protected = blocklist.is_blocked(&path);
    let removal = if protected {
        DevRemoval::NotRemovable {
            reason: DevNotRemovableReason::Protected,
        }
    } else if location.impact == CacheImpact::ManualOnly {
        DevRemoval::NotRemovable {
            reason: DevNotRemovableReason::ManualConfirmation,
        }
    } else {
        DevRemoval::Filesystem
    };
    DevArtifact {
        artifact_type: location.kind,
        size_bytes,
        protected,
        path,
        removal,
        impact: location.impact,
        requires_close: location.requires_close,
        last_modified_ms,
        requires_admin: location.requires_admin,
    }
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

/// WP3: sugestões opcionais de raízes de projetos. Nunca são pré-selecionadas:
/// a UI apresenta-as para o utilizador adicionar com clique explícito. Só
/// devolve pastas que existem no disco e que não estão já cobertas por `roots`.
pub fn suggest_developer_roots_in(home: &Path, roots: &[String]) -> Vec<String> {
    let normalized = |text: &str| {
        let lower = text.trim().to_ascii_lowercase().replace('/', "\\");
        format!("{}\\", lower.trim_end_matches('\\'))
    };
    let existing: Vec<String> = roots.iter().map(|r| normalized(r)).collect();
    let candidates = [
        home.join("Projects"),
        home.join("Projetos"),
        home.join("code"),
        home.join("GitHub"),
        home.join("GitLab"),
        home.join("Documents\\Projetos"),
        home.join("Documents\\GitLab"),
        home.join("Documents\\Repos"),
        home.join("AndroidStudioProjects"),
        home.join("IdeaProjects"),
        home.join("PyCharmProjects"),
        home.join("RiderProjects"),
        home.join("source"),
        home.join("source\\repos"),
        home.join("Documents\\GitHub"),
        home.join("Documents\\Projects"),
        home.join("git"),
        home.join("repos"),
        home.join("dev"),
        home.join("workspace"),
        PathBuf::from("C:\\Projetos"),
        PathBuf::from("D:\\Projetos"),
    ];
    let mut out: Vec<String> = candidates
        .iter()
        .filter(|path| crate::core::scan::plain_metadata(path).is_ok_and(|m| m.is_dir()))
        .map(|path| path.to_string_lossy().into_owned())
        .filter(|path| {
            let key = normalized(path);
            !existing.iter().any(|root| {
                key.starts_with(root.as_str()) || root.starts_with(key.as_str())
            })
        })
        .collect();
    out.sort_by_key(|path| path.to_ascii_lowercase());
    out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    out
}

pub fn suggest_developer_roots(roots: &[String]) -> Vec<String> {
    let Some(home) = std::env::var_os("USERPROFILE") else {
        return Vec::new();
    };
    suggest_developer_roots_in(Path::new(&home), roots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::delete::blocklist::Blocklist;
    use crate::core::delete::{DeleteStatus, delete_items};
    use std::fs;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("cleanarator-dev-{name}-{}-{n}", std::process::id()));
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

    #[test]
    fn cache_scan_limits_cargo_to_registry_and_skips_unrelated_data() {
        let base = tmp("profiles");
        let local = base.join("AppData/Local");
        let roaming = base.join("AppData/Roaming");
        let cargo = base.join("custom-cargo");
        for leaf in [
            "bin/app",
            "credentials.toml",
            "config.toml",
            "git/checkouts/x",
            "registry/index/x",
        ] {
            write_file(&cargo.join(leaf), b"keep");
        }
        write_file(&cargo.join("registry/cache/test.crate"), b"12345");
        write_file(&cargo.join("registry/src/dep/lib.rs"), b"123");
        write_file(&local.join("pip/Cache/pkg"), b"12");
        write_file(&local.join("npm-cache/_cacache/pkg"), b"1");
        write_file(&local.join("npm-cache/unrelated"), b"keep");
        let blocks = Blocklist::from_entries(&[&as_path(&cargo.join("registry/src"))]);
        let items: Vec<_> = measure_caches(&base, &local, &roaming, &cargo, &blocks)
            .into_iter()
            .flat_map(|r| r.artifacts)
            .collect();
        assert_eq!(items.len(), 4);
        assert_eq!(items.iter().map(|x| x.size_bytes).sum::<u64>(), 11);
        assert!(
            items
                .iter()
                .any(|x| x.artifact_type == DevArtifactType::CargoSources && x.protected)
        );
        assert!(items.iter().all(|x| Path::new(&x.path).exists()));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn target_name_alone_does_not_allow_cleanup() {
        let base = tmp("unknown-target");
        write_file(&base.join("target/notes.txt"), b"keep");
        let report = analyze_root(&as_path(&base), &Blocklist::windows_default());
        assert_eq!(
            report.artifacts[0].removal,
            DevRemoval::NotRemovable {
                reason: DevNotRemovableReason::UnverifiedTarget,
            }
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn guarded_project_caches_ignore_generic_and_unverified_directories() {
        let home = tmp("project-caches");
        for file in [
            "api/pyproject.toml", "api/.pytest_cache/data", "api/.mypy_cache/data", "api/.ruff_cache/data",
            "web/angular.json", "web/.angular/cache/data", "web/turbo.json", "web/.turbo/cache/data",
            "web/package.json", "web/.parcel-cache/data", "app/App.csproj", "app/obj/project.assets.json",
            "android/build.gradle.kts", "android/build/intermediates/class",
            "other/.pytest_cache/data", "other/.angular/cache/data", "other/.turbo/cache/data",
            "other/.parcel-cache/data", "other/obj/project.assets.json", "other/build/classes/notes",
            "android/bin/file", "app/bin/notes", "app/dist/file", "web/.turbo/config.json",
        ] {
            write_file(&home.join(file), b"x");
        }
        let report = analyze_root(&as_path(&home), &Blocklist::windows_default());
        assert_eq!(report.artifacts.len(), 8);
        assert!(report.artifacts.iter().all(|a| a.size_bytes == 1 && a.impact == CacheImpact::Safe
            && !Path::new(&a.path).starts_with(home.join("other"))));
        assert_eq!(find(&report, DevArtifactType::DotnetObj).removal, DevRemoval::Filesystem);
        assert!(find(&report, DevArtifactType::GradleBuild).requires_close);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn new_global_caches_exclude_editor_preferences_and_user_data() {
        let home = tmp("more-global");
        let local = home.join("local");
        let roaming = home.join("roaming");
        for file in ["npm-cache/_npx/pkg", "Cypress/Cache/data", "electron/Cache/data",
            "electron-builder/Cache/data", "Cypress/Projects/data", "electron/settings.json"] {
            write_file(&local.join(file), b"1");
        }
        for file in ["Cache/data", "Code Cache/data", "GPUCache/data", "User/settings.json", "User/keybindings.json"] {
            write_file(&roaming.join("Code").join(file), b"1");
        }
        let caches = measure_caches(&home, &local, &roaming, &home.join(".cargo"), &Blocklist::windows_default());
        let items: Vec<_> = caches.iter().flat_map(|report| &report.artifacts).collect();
        assert_eq!(items.len(), 7);
        assert!(items.iter().all(|a| a.requires_close && a.size_bytes == 1));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn project_caches_require_recognized_locations() {
        let base = tmp("projects");
        for leaf in [
            "api/__pycache__/x",
            "web/.next/cache/y",
            "other/cache/z",
            ".git/target/f",
            ".cargo/registry/src/dep/target/f",
        ] {
            write_file(&base.join(leaf), b"abc");
        }
        let report = analyze_root(&as_path(&base), &Blocklist::windows_default());
        assert_eq!(report.artifacts.len(), 2);
        assert_eq!(find(&report, DevArtifactType::NextCache).size_bytes, 3);
        assert_eq!(find(&report, DevArtifactType::PythonBytecode).size_bytes, 3);
        fs::remove_dir_all(base).unwrap();
    }

    /// Constrói uma árvore sintética com um artefacto de cada tipo dentro da
    /// raiz, mais um decoy FORA da raiz que nunca pode ser detetado.
    fn build_synthetic_tree(base: &Path) -> PathBuf {
        let root = base.join("project");

        write_file(&root.join("Cargo.toml"), b"[package]");
        // target/ (Rust): 5 + 2 = 7 bytes, com ficheiros aninhados.
        write_file(&root.join("target").join("debug").join("app.exe"), b"12345");
        write_file(&root.join("target").join("x.bin"), b"12");

        // node_modules a profundidade 3 (dentro de packages/app).
        write_file(
            &root
                .join("packages")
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
        write_file(
            &base.join("outside").join("target").join("x"),
            b"9999999999",
        );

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

        let reports = analyze_developer_roots(&[as_path(&root)], &Blocklist::windows_default());
        assert_eq!(reports.len(), 1);
        let report = &reports[0];
        assert_eq!(report.error, None);
        assert_eq!(report.artifacts.len(), 5);

        // Cada artefacto traz tipo, caminho e espaço (FR-08/FR-09).
        assert_eq!(find(report, DevArtifactType::RustTarget).size_bytes, 7);
        assert_eq!(find(report, DevArtifactType::NodeModules).size_bytes, 10);
        assert_eq!(find(report, DevArtifactType::NpmCache).size_bytes, 3);
        assert_eq!(find(report, DevArtifactType::PnpmStore).size_bytes, 4);
        assert_eq!(find(report, DevArtifactType::YarnCache).size_bytes, 5);

        // O decoy fora da raiz nunca é detetado (nunca varre além das pastas
        // escolhidas).
        assert!(
            report
                .artifacts
                .iter()
                .all(|artifact| !artifact.path.contains("outside"))
        );
        // Pastas dentro de um artefacto não são descidas (nó folha).
        assert!(
            !report
                .artifacts
                .iter()
                .any(|artifact| artifact.path.contains("debug") || artifact.path.contains("pkg"))
        );

        // Tudo apagável via filesystem, nada protegido.
        assert!(
            report
                .artifacts
                .iter()
                .all(|artifact| artifact.removal == DevRemoval::Filesystem && !artifact.protected)
        );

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
        assert!(
            reports
                .iter()
                .flat_map(|report| &report.artifacts)
                .all(|artifact| !artifact.path.contains("\\c\\") && !artifact.path.contains("/c/"))
        );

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
        assert_eq!(
            paths.len(),
            1,
            "apenas o target no limite é detetado: {paths:?}"
        );
        assert!(
            paths[0].contains("e0"),
            "alvo no limite em falta: {paths:?}"
        );
        assert!(
            !paths[0].contains("d0"),
            "alvo para lá do limite não deveria ser detetado: {paths:?}"
        );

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
        assert!(
            reports[0]
                .artifacts
                .iter()
                .all(|artifact| artifact.protected
                    && artifact.removal
                        == DevRemoval::NotRemovable {
                            reason: DevNotRemovableReason::Protected
                        })
        );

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
        let results = delete_items(
            &[target.path.clone()],
            crate::core::delete::DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &crate::core::settings::ExclusionList::default(),
            |_| {},
        );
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

    #[test]
    fn extra_caches_follow_typed_table_with_impacts_and_manual_only() {
        let base = tmp("extra-caches");
        let home = base.join("home");
        let local = base.join("local");
        let roaming = base.join("roaming");
        let cargo = base.join("cargo");
        for (root, rel, bytes) in [
            (&local, "go-build/aa", 11u64),
            (&home, "go/pkg/mod/bb", 13),
            (&local, "Composer/cache/cc", 17),
            (&home, ".m2/repository/dd", 19),
            (&home, "miniconda3/pkgs/ee", 23),
            (&home, ".cache/huggingface/hub/ff", 29),
            (&home, ".ollama/models/gg", 31),
            (&home, ".nuget/packages/hh", 37),
            (&local, "ms-playwright/ii", 41),
            (&home, ".cache/puppeteer/jj", 43),
        ] {
            write_file(&root.join(rel), &vec![0u8; bytes as usize]);
        }
        // Credenciais/config nunca entram na tabela.
        write_file(&home.join(".ollama/id_ed25519"), b"secret");

        let reports = measure_caches(&home, &local, &roaming, &cargo, &Blocklist::windows_default());
        let items: Vec<DevArtifact> = reports.into_iter().flat_map(|r| r.artifacts).collect();
        let kind = |k: DevArtifactType| items.iter().find(|a| a.artifact_type == k).cloned();
        assert_eq!(kind(DevArtifactType::GoBuildCache).unwrap().size_bytes, 11);
        assert_eq!(kind(DevArtifactType::GoModCache).unwrap().size_bytes, 13);
        assert_eq!(kind(DevArtifactType::ComposerCache).unwrap().size_bytes, 17);
        assert_eq!(kind(DevArtifactType::MavenRepository).unwrap().size_bytes, 19);
        assert_eq!(kind(DevArtifactType::CondaPackages).unwrap().size_bytes, 23);
        assert_eq!(kind(DevArtifactType::HuggingFaceCache).unwrap().size_bytes, 29);
        assert_eq!(kind(DevArtifactType::OllamaModels).unwrap().size_bytes, 31);
        assert_eq!(kind(DevArtifactType::NugetPackages).unwrap().size_bytes, 37);
        assert_eq!(kind(DevArtifactType::PlaywrightBrowsers).unwrap().size_bytes, 41);
        assert_eq!(kind(DevArtifactType::PuppeteerCache).unwrap().size_bytes, 43);

        // Impactos: Go build é Safe; modelos de IA são ManualOnly → não apagáveis.
        assert_eq!(kind(DevArtifactType::GoBuildCache).unwrap().impact, CacheImpact::Safe);
        let hf = kind(DevArtifactType::HuggingFaceCache).unwrap();
        assert_eq!(hf.impact, CacheImpact::ManualOnly);
        assert_eq!(
            hf.removal,
            DevRemoval::NotRemovable {
                reason: DevNotRemovableReason::ManualConfirmation
            }
        );
        let ollama = kind(DevArtifactType::OllamaModels).unwrap();
        assert!(ollama.requires_close, "Ollama deve ser fechado antes de limpar");
        assert_eq!(ollama.impact, CacheImpact::ManualOnly);
        // Nenhuma entrada pode ser a chave privada do Ollama.
        assert!(items.iter().all(|a| !a.path.contains("id_ed25519")));
        // Idade do artefacto preenchida (M3.3).
        assert!(items.iter().all(|a| a.last_modified_ms.is_some()));
        // Tabela declarativa tem ids únicos.
        let mut ids: Vec<&str> = CACHE_LOCATIONS.iter().map(|c| c.id).collect();
        let total = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), total, "ids duplicados em CACHE_LOCATIONS");
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn unity_library_requires_project_guard() {
        let base = tmp("unity");
        // Projeto Unity válido: Assets + ProjectSettings/ProjectVersion.txt.
        write_file(&base.join("game/Assets/scene"), b"x");
        write_file(&base.join("game/ProjectSettings/ProjectVersion.txt"), b"m_EditorVersion: 6000.0");
        write_file(&base.join("game/Library/cache"), b"123456");
        // Pasta Library sem guarda: não é classificada como Unity.
        write_file(&base.join("other/Library/file"), b"123");
        let report = analyze_root(&as_path(&base), &Blocklist::windows_default());
        let unity: Vec<&DevArtifact> = report
            .artifacts
            .iter()
            .filter(|a| a.artifact_type == DevArtifactType::UnityLibrary)
            .collect();
        assert_eq!(unity.len(), 1);
        assert_eq!(unity[0].size_bytes, 6);
        assert_eq!(unity[0].removal, DevRemoval::Filesystem);
        assert!(unity[0].requires_close);
        // Sem ProjectVersion.txt o Library é UnverifiedTarget.
        write_file(&base.join("game2/Assets/x"), b"x");
        fs::create_dir_all(base.join("game2/ProjectSettings")).unwrap();
        write_file(&base.join("game2/Library/cache"), b"1");
        let report2 = analyze_root(&as_path(&base.join("game2")), &Blocklist::windows_default());
        let lib = report2
            .artifacts
            .iter()
            .find(|a| a.artifact_type == DevArtifactType::UnityLibrary)
            .unwrap();
        assert_eq!(
            lib.removal,
            DevRemoval::NotRemovable {
                reason: DevNotRemovableReason::UnverifiedTarget
            }
        );
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn cache_locations_only_point_to_regenerable_caches() {
        const FORBIDDEN: &[&str] = &[
            "credentials",
            "config.toml",
            "id_ed25519",
            "id_rsa",
            "settings.json",
            "user\\",
            "\\bin",
            "models",
            "..",
        ];
        let mut ids = Vec::new();
        let mut paths = Vec::new();
        for entry in CACHE_LOCATIONS {
            assert!(!ids.contains(&entry.id), "id duplicado: {}", entry.id);
            ids.push(entry.id);
            assert!(
                entry.impact != CacheImpact::ManualOnly
                    || matches!(
                        entry.kind,
                        DevArtifactType::HuggingFaceCache | DevArtifactType::OllamaModels
                    ),
                "{} só pode ser ManualOnly se for modelo de IA",
                entry.id
            );
            assert!(
                !entry.rel.contains("..") && !entry.rel.starts_with('\\'),
                "caminho relativo inválido em {}",
                entry.id
            );
            let lower = entry.rel.to_ascii_lowercase();
            for part in FORBIDDEN {
                assert!(
                    !lower.contains(part),
                    "segmento proibido '{part}' em {} ({})",
                    entry.id,
                    entry.rel
                );
            }
            let key = format!("{:?}|{}", entry.base, lower);
            assert!(
                !paths.contains(&key),
                "localização duplicada em {}: {}",
                entry.id,
                key
            );
            paths.push(key);
        }
        assert!(CACHE_LOCATIONS.len() >= 30, "tabela de caches global incompleta");
    }

    #[test]
    fn project_root_suggestions_are_optional_and_exclude_existing_roots() {
        let home = tmp("suggest-home");
        fs::create_dir_all(home.join("Documents\\GitHub")).unwrap();
        fs::create_dir_all(home.join("source")).unwrap();
        fs::create_dir_all(home.join("AndroidStudioProjects")).unwrap();
        fs::create_dir_all(home.join("repos")).unwrap();
        let all = suggest_developer_roots_in(&home, &[]);
        assert!(all.contains(&home.join("Documents\\GitHub").to_string_lossy().into_owned()));
        assert!(all.contains(&home.join("source").to_string_lossy().into_owned()));
        assert!(all.contains(&as_path(&home.join("AndroidStudioProjects"))));
        assert!(all.contains(&home.join("repos").to_string_lossy().into_owned()));
        assert_eq!(
            all,
            suggest_developer_roots_in(&home, &["  ".to_string()]),
            "raiz vazia não altera sugestões"
        );
        let remaining = suggest_developer_roots_in(
            &home,
            &[home.join("source").to_string_lossy().into_owned()],
        );
        assert!(!remaining.contains(&home.join("source").to_string_lossy().into_owned()));
        assert!(!remaining.iter().any(|p| p.contains("source\\repos")));
        assert!(remaining.contains(&home.join("repos").to_string_lossy().into_owned()));
        fs::remove_dir_all(&home).ok();
    }
}
