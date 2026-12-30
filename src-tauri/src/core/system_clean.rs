// Análise das categorias de temporários/caches do sistema (FR-05, etapa 5).
// Só leitura: nada aqui apaga. A remoção passa sempre pelo diálogo de
// confirmação e pelo `core::delete` (blocklist incluída).
//
// As raiz das categorias são injetáveis (`SystemCleanRoots`) para que os
// testes usem pastas sintéticas em `std::env::temp_dir()`; em runtime vêm de
// `from_environment()` (variáveis de ambiente do Windows).

use crate::core::delete::blocklist::Blocklist;
use crate::core::parallel::map_ordered;
use crate::core::scan::{scan_directory, ItemKind, ScanError};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum CleanCategoryId {
    UserTemp,
    SystemTemp,
    WindowsUpdateTemp,
    BrowserCache,
    RecycleBin,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CleanItem {
    pub path: String,
    pub kind: ItemKind,
    pub size_bytes: u64,
    /// true quando a blocklist recusa apagar este caminho (caminho protegido).
    /// O item aparece no diálogo como não apagável, com motivo — nunca some.
    pub protected: bool,
    /// true quando a remoção real exige administrador (M0.1). Não impede
    /// selecionar: a UI oferece execução elevada agrupada.
    pub requires_admin: bool,
    /// true quando o utilizador excluiu este caminho nas definições (M0.3).
    pub excluded: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CategoryReport {
    pub id: CleanCategoryId,
    /// true quando os itens desta categoria exigem administrador para apagar.
    pub requires_admin: bool,
    /// Pastas efetivamente analisadas (as que existem).
    pub locations: Vec<String>,
    pub items: Vec<CleanItem>,
    /// Nº total de ficheiros (recursivo) nas localizações legíveis.
    pub file_count: u64,
    pub total_bytes: u64,
    /// Motivo de inacessibilidade quando uma raiz não pôde ser lida
    /// (ex.: sem permissão). `None` quando a leitura correu bem.
    pub error: Option<ScanError>,
}

/// Raiz das categorias; injetável para testes com pastas sintéticas.
#[derive(Clone, Debug)]
pub struct SystemCleanRoots {
    pub user_temp: Option<PathBuf>,
    pub system_temp: Option<PathBuf>,
    pub windows_update_temp: Option<PathBuf>,
    /// Uma entrada por pasta `Cache`/`Code Cache` encontrada (Chrome/Edge/Brave).
    pub browser_caches: Vec<PathBuf>,
    /// A raiz `$Recycle.Bin` do(s) volume(s); os itens são as entradas dentro
    /// de cada pasta SID.
    pub recycle_bins: Vec<PathBuf>,
}

impl SystemCleanRoots {
    /// Locais reais a partir das variáveis de ambiente do Windows.
    /// Variável em falta ⇒ categoria sem localizações (relatório vazio, nunca erro global).
    pub fn from_environment() -> Self {
        let env = |key: &str| {
            std::env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
        };
        let system_root = env("SystemRoot").unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());

        let browser_caches = env("LOCALAPPDATA")
            .map(|base| browser_cache_dirs(&base))
            .unwrap_or_default();

        Self {
            user_temp: env("TEMP").or_else(|| env("TMP")),
            system_temp: Some(system_root.join("Temp")),
            windows_update_temp: Some(system_root.join(r"SoftwareDistribution\Download")),
            browser_caches,
            recycle_bins: vec![PathBuf::from(format!(r"{system_drive}\$Recycle.Bin"))],
        }
    }
}

/// Pastas `Cache`/`Code Cache` do Chrome, Edge e Brave, por perfil
/// (`Default` + `Profile N`). Só devolve pastas que existem.
fn browser_cache_dirs(local_appdata: &Path) -> Vec<PathBuf> {
    const BROWSERS: [&str; 3] = [
        r"Google\Chrome\User Data",
        r"Microsoft\Edge\User Data",
        r"BraveSoftware\Brave-Browser\User Data",
    ];
    let mut dirs = Vec::new();
    for browser in BROWSERS {
        let user_data = local_appdata.join(browser);
        if crate::core::scan::plain_metadata(&user_data).is_err() { continue; }
        for profile in profile_dirs(&user_data) {
            for cache in ["Cache", "Code Cache"] {
                let dir = user_data.join(&profile).join(cache);
                if crate::core::scan::plain_metadata(&dir).is_ok_and(|m| m.is_dir()) {
                    dirs.push(dir);
                }
            }
        }
    }
    let profiles = local_appdata.join(r"Mozilla\Firefox\Profiles");
    if crate::core::scan::plain_metadata(&profiles).is_ok() {
        if let Ok(entries) = fs::read_dir(profiles) {
            for profile in entries.flatten() {
                let cache = profile.path().join(r"cache2\entries");
                if crate::core::scan::plain_metadata(&cache).is_ok() { dirs.push(cache); }
            }
        }
    }
    dirs
}

fn profile_dirs(user_data: &Path) -> Vec<String> {
    let mut profiles = vec!["Default".to_string()];
    if let Ok(entries) = fs::read_dir(user_data) {
        for entry in entries.flatten() {
            let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_dir && (name == "Default" || name.starts_with("Profile ")) && !profiles.contains(&name)
            {
                profiles.push(name);
            }
        }
    }
    profiles
}

/// Analisa as cinco categorias. Nunca apaga nada; nunca falha globalmente —
/// cada categoria reporta o seu próprio erro, se houver.
pub fn analyze_system_clean(
    roots: &SystemCleanRoots,
    blocklist: &Blocklist,
) -> Vec<CategoryReport> {
    // WP2.1: as cinco categorias são independentes; medir em paralelo com
    // ordem fixa (UserTemp, SystemTemp, WindowsUpdateTemp, BrowserCache,
    // RecycleBin) preserva a ordem do relatório e o contrato da UI.
    map_ordered(5, |index| match index {
        0 => analyze_paths(CleanCategoryId::UserTemp, roots.user_temp.iter(), blocklist),
        1 => analyze_paths(CleanCategoryId::SystemTemp, roots.system_temp.iter(), blocklist),
        2 => analyze_paths(
            CleanCategoryId::WindowsUpdateTemp,
            roots.windows_update_temp.iter(),
            blocklist,
        ),
        3 => analyze_paths(
            CleanCategoryId::BrowserCache,
            roots.browser_caches.iter(),
            blocklist,
        ),
        _ => analyze_recycle_bins(&roots.recycle_bins, blocklist),
    })
}

/// Categorias cujas raiz são as pastas a varrer diretamente (itens = entradas
/// diretas de cada raiz existente).
fn analyze_paths<'a>(
    id: CleanCategoryId,
    locations: impl Iterator<Item = &'a PathBuf>,
    blocklist: &Blocklist,
) -> CategoryReport {
    let mut report = CategoryReport::empty(id);
    for location in locations {
        absorb_location(&mut report, location, blocklist);
    }
    report
}

/// Lixeira: a raiz `$Recycle.Bin` contém uma pasta por SID; os itens são as
/// entradas dentro de cada SID (os ficheiros apagados de facto).
fn analyze_recycle_bins(roots: &[PathBuf], blocklist: &Blocklist) -> CategoryReport {
    let mut report = CategoryReport::empty(CleanCategoryId::RecycleBin);
    for root in roots {
        if crate::core::scan::plain_metadata(root).is_err() {
            continue; // lixeira inexistente/inacessível de raiz: tratada como vazia
        }
        match fs::read_dir(root) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let sid_dir = entry.path();
                    let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
                    if is_dir {
                        absorb_location(&mut report, &sid_dir, blocklist);
                    }
                }
            }
            Err(err) => {
                if report.error.is_none() {
                    report.error = Some(map_io_error(&err));
                }
            }
        }
    }
    report
}

impl CategoryReport {
    fn empty(id: CleanCategoryId) -> Self {
        Self {
            id,
            requires_admin: category_requires_admin(id),
            locations: Vec::new(),
            items: Vec::new(),
            file_count: 0,
            total_bytes: 0,
            error: None,
        }
    }
}

pub fn category_requires_admin(id: CleanCategoryId) -> bool {
    use crate::core::elevation::ActionId;
    crate::core::elevation::needs_admin(match id {
        CleanCategoryId::UserTemp => ActionId::UserTemp,
        CleanCategoryId::SystemTemp => ActionId::SystemTemp,
        CleanCategoryId::WindowsUpdateTemp => ActionId::WindowsUpdateTemp,
        CleanCategoryId::BrowserCache => ActionId::BrowserCache,
        CleanCategoryId::RecycleBin => ActionId::RecycleBin,
    })
}

/// Varre um local: adiciona itens, ficheiros e bytes ao relatório.
/// Uma raiz inexistente é ignorada; uma raiz ilegível regista o motivo.
fn absorb_location(report: &mut CategoryReport, location: &Path, blocklist: &Blocklist) {
    let category_admin = report.requires_admin;
    let system_root = std::env::var_os("SystemRoot").map(PathBuf::from);
    match scan_directory(location) {
        Ok(items) => {
            report.locations.push(location.to_string_lossy().into_owned());
            for item in items {
                report.file_count += count_files(Path::new(&item.path));
                report.total_bytes += item.size_bytes;
                let item_admin = category_admin
                    || system_root.as_deref().is_some_and(|root| {
                        crate::core::elevation::path_requires_admin(&item.path, root)
                    });
                report.items.push(CleanItem {
                    protected: blocklist.is_blocked(&item.path),
                    path: item.path,
                    kind: item.kind,
                    size_bytes: item.size_bytes,
                    requires_admin: item_admin,
                    excluded: false,
                });
            }
        }
        Err(ScanError::NotFound) => {}
        Err(err) => {
            if report.error.is_none() {
                report.error = Some(err);
            }
        }
    }
}

/// Conta ficheiros recursivamente, sem seguir links simbólicos.
/// Entradas ilegíveis são ignoradas — a contagem nunca falha.
fn count_files(path: &Path) -> u64 {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(_) => return 0,
    };
    if crate::core::scan::is_link(&meta) { return 0; }
    if !meta.is_dir() {
        return 1;
    }
    let mut count = 0;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            count += count_files(&entry.path());
        }
    }
    count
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
    #[test]
    #[ignore = "read-only smoke test of the current Windows user's real cleanup locations"]
    fn windows_cleanup_read_only_smoke() {
        let roots = super::SystemCleanRoots::from_environment();
        let blocklist = super::Blocklist::windows_default();
        let reports = super::analyze_system_clean(&roots, &blocklist);
        assert_eq!(reports.len(), 5);
        for report in reports {
            println!(
                "{:?}: locations={}, items={}, protected={}, error={:?}",
                report.id,
                report.locations.len(),
                report.items.len(),
                report.items.iter().filter(|item| item.protected).count(),
                report.error,
            );
        }
    }

    use super::*;
    use crate::core::delete::blocklist::Blocklist;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("cleanarator-sys-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn synthetic_roots(base: &Path) -> SystemCleanRoots {
        SystemCleanRoots {
            user_temp: Some(base.join("user-temp")),
            system_temp: Some(base.join("system-temp")),
            windows_update_temp: Some(base.join("wu-temp")),
            browser_caches: vec![base.join("browser-cache").join("Default").join("Cache")],
            recycle_bins: vec![base.join("recycle")],
        }
    }

    fn build_synthetic_tree(base: &Path) {
        // %TEMP% do utilizador: 1 ficheiro solto + 1 pasta com 2 ficheiros.
        let ut = base.join("user-temp");
        fs::create_dir_all(ut.join("sub")).unwrap();
        fs::write(ut.join("loose.tmp"), b"abc").unwrap(); // 3
        fs::write(ut.join("sub").join("a.bin"), b"12345").unwrap(); // 5
        fs::write(ut.join("sub").join("b.bin"), b"1234567").unwrap(); // 7

        // Temp do sistema (sintética): 1 ficheiro.
        let st = base.join("system-temp");
        fs::create_dir_all(&st).unwrap();
        fs::write(st.join("sys.tmp"), b"0123456789").unwrap(); // 10

        // Temp do Windows Update (sintética): vazia.
        fs::create_dir_all(base.join("wu-temp")).unwrap();

        // Cache de navegador (sintética): pasta com 2 ficheiros.
        let cache = base.join("browser-cache").join("Default").join("Cache");
        fs::create_dir_all(cache.join("js")).unwrap();
        fs::write(cache.join("index"), b"xx").unwrap(); // 2
        fs::write(cache.join("js").join("app.js"), b"yyyy").unwrap(); // 4

        // Lixeira (sintética): SID com 2 itens.
        let sid = base.join("recycle").join("S-1-5-21-000");
        fs::create_dir_all(&sid).unwrap();
        fs::write(sid.join("$RABC123.tmp"), b"123").unwrap(); // 3
        fs::create_dir_all(sid.join("$RDIR456")).unwrap();
        fs::write(sid.join("$RDIR456").join("inner.bin"), b"123456").unwrap(); // 6
    }

    #[test]
    fn measures_each_category_with_counts_and_bytes() {
        let base = tmp("measure");
        build_synthetic_tree(&base);
        let roots = synthetic_roots(&base);

        let reports = analyze_system_clean(&roots, &Blocklist::windows_default());
        assert_eq!(reports.len(), 5);
        let by_id = |id| reports.iter().find(|r| r.id == id).unwrap();

        let user = by_id(CleanCategoryId::UserTemp);
        assert_eq!(user.error, None);
        assert_eq!(user.items.len(), 2); // loose.tmp + sub/
        assert_eq!(user.file_count, 3);
        assert_eq!(user.total_bytes, 15);

        let system = by_id(CleanCategoryId::SystemTemp);
        assert_eq!(system.items.len(), 1);
        assert_eq!(system.file_count, 1);
        assert_eq!(system.total_bytes, 10);

        let wu = by_id(CleanCategoryId::WindowsUpdateTemp);
        assert_eq!(wu.error, None);
        assert_eq!(wu.items.len(), 0);
        assert_eq!(wu.file_count, 0);
        assert_eq!(wu.total_bytes, 0);

        let browser = by_id(CleanCategoryId::BrowserCache);
        assert_eq!(browser.items.len(), 2); // index + js/
        assert_eq!(browser.file_count, 2);
        assert_eq!(browser.total_bytes, 6);

        let bin = by_id(CleanCategoryId::RecycleBin);
        assert_eq!(bin.error, None);
        assert_eq!(bin.items.len(), 2); // $RABC123.tmp + $RDIR456/
        assert_eq!(bin.file_count, 2);
        assert_eq!(bin.total_bytes, 9);

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn missing_roots_produce_empty_reports_not_errors() {
        let base = tmp("missing");
        let roots = SystemCleanRoots {
            user_temp: Some(base.join("nope")),
            system_temp: None,
            windows_update_temp: None,
            browser_caches: vec![base.join("no-cache")],
            recycle_bins: vec![base.join("no-recycle")],
        };
        let reports = analyze_system_clean(&roots, &Blocklist::windows_default());
        assert_eq!(reports.len(), 5);
        for report in &reports {
            assert_eq!(report.error, None);
            assert!(report.items.is_empty());
            assert_eq!(report.file_count, 0);
        }
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn file_as_root_is_reported_as_error_not_panic() {
        let base = tmp("fileroot");
        let file_root = base.join("not-a-dir.tmp");
        fs::write(&file_root, b"x").unwrap();
        let roots = SystemCleanRoots {
            user_temp: Some(file_root),
            system_temp: None,
            windows_update_temp: None,
            browser_caches: vec![],
            recycle_bins: vec![],
        };
        let reports = analyze_system_clean(&roots, &Blocklist::windows_default());
        let user = reports
            .iter()
            .find(|r| r.id == CleanCategoryId::UserTemp)
            .unwrap();
        assert_eq!(user.error, Some(ScanError::NotADirectory));
        assert!(user.items.is_empty());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn items_under_blocklisted_root_are_marked_protected() {
        let base = tmp("protected");
        build_synthetic_tree(&base);
        let roots = synthetic_roots(&base);
        // Blocklist personalizada: protege a raiz temporária sintética do utilizador.
        let user_temp = base.join("user-temp").to_string_lossy().into_owned();
        let blocklist = Blocklist::from_entries(&[user_temp.as_str()]);

        let reports = analyze_system_clean(&roots, &blocklist);
        let user = reports
            .iter()
            .find(|r| r.id == CleanCategoryId::UserTemp)
            .unwrap();
        assert!(user.items.iter().all(|item| item.protected));
        // Outras categorias continuam desmarcadas.
        let browser = reports
            .iter()
            .find(|r| r.id == CleanCategoryId::BrowserCache)
            .unwrap();
        assert!(browser.items.iter().all(|item| !item.protected));
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn deleting_confirmed_synthetic_items_leaves_rest_intact() {
        use crate::core::delete::{delete_items, DeleteStatus};

        let base = tmp("delete");
        build_synthetic_tree(&base);
        let roots = synthetic_roots(&base);
        let reports = analyze_system_clean(&roots, &Blocklist::windows_default());
        let user = reports
            .iter()
            .find(|r| r.id == CleanCategoryId::UserTemp)
            .unwrap();

        // Confirma apenas o item solto; a pasta `sub` fica intacta.
        let loose: Vec<String> = user
            .items
            .iter()
            .filter(|i| i.path.ends_with("loose.tmp"))
            .map(|i| i.path.clone())
            .collect();
        assert_eq!(loose.len(), 1);

        let results = delete_items(
            &loose,
            crate::core::delete::DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &crate::core::settings::ExclusionList::default(),
            |_| {},
        );
        assert!(results.iter().all(|r| r.status == DeleteStatus::Deleted));
        assert!(!base.join("user-temp").join("loose.tmp").exists());
        assert!(base.join("user-temp").join("sub").join("a.bin").exists());
        fs::remove_dir_all(&base).ok();
    }
}

