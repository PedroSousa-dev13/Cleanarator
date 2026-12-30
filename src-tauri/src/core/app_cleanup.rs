// M5.1 — Limpeza por aplicação (BleachBit): regras declarativas e tipadas.
//
// Cada `AppRule` descreve uma aplicação: as pastas de cache conhecidas, o
// nível de risco e se exige fechar a app. A análise só reporta pastas que
// EXISTEM — nenhuma heurística fora das regras. Nada aqui apaga: a remoção
// reutiliza `core::delete` (blocklist + exclusões + `DeleteMode`), com
// confirmação explícita do utilizador (D-04).
//
// As raiz são injetáveis (`AppCleanupRoots`) para os testes usarem pastas
// sintéticas em `std::env::temp_dir()`; em runtime vêm de `from_environment()`.

use crate::core::delete::blocklist::Blocklist;
use crate::core::developer::Base;
use crate::core::settings::ExclusionList;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// Nível de risco de uma pasta de limpeza por aplicação (M5.1).
///
/// Decisão: risco dedicado em vez de reutilizar `CacheImpact` do Developer —
/// `ManualOnly` («nunca apagável automaticamente») não é a semântica destas
/// regras; a divisão relevante é «cache pura» vs «pode conter dados para além
/// de cache» (ex.: `Storage` do Spotify, `logs` do VS Code).
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum AppRuleRisk {
    /// Cache puro: a app reconstrói ou volta a descarregar.
    Cache,
    /// Pode conter dados para além de cache (estado, conteúdo offline):
    /// rever antes de apagar.
    Review,
}

/// Âmbito de varrimento de uma regra (M5.1). A enumeração de perfis é lógica
/// declarada na regra, não heurística solta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppRuleScope {
    /// Caminhos fixos sob a base (`rel` relativo à base resolvida).
    Fixed,
    /// Browsers Chromium: `paths` são relativos a cada perfil de `User Data`
    /// (`Default` + `Profile N`); `root_rel` é relativo à base
    /// (ex.: `Google\Chrome\User Data`).
    Chromium { root_rel: &'static str },
    /// Firefox: `paths` são relativos a cada pasta de `Profiles\*`; `root_rel`
    /// é relativo à base (ex.: `Mozilla\Firefox\Profiles`).
    Firefox { root_rel: &'static str },
}

/// Uma pasta de cache declarada por uma regra.
#[derive(Clone, Copy, Debug)]
pub struct AppPathRule {
    pub base: Base,
    /// Caminho relativo à base, separado por `/` (vazio = a própria base).
    pub rel: &'static str,
    pub risk: AppRuleRisk,
}

/// Uma regra de limpeza por aplicação (M5.1). Acrescentar uma aplicação é
/// acrescentar uma entrada — sem lógica nova por app (o plano original dizia
/// «uma regra por PR»; o framework + este conjunto inicial ficam aqui e cada
/// app pode ser extraída para PRs separados no futuro).
#[derive(Clone, Copy, Debug)]
pub struct AppRule {
    /// Identificador estável (documentação/testes/demo/diagnóstico).
    pub app_id: &'static str,
    /// Nome de marca para apresentação (não é texto PT-PT; a UI mostra tal
    /// como vem — precedente: `VhdxDisk.label`).
    pub display_name: &'static str,
    /// A app deve estar fechada antes de limpar (bloqueia ficheiros em uso).
    pub requires_close: bool,
    /// Nomes de executáveis (correspondência sem maiúsculas) para LISTAR como
    /// em execução — nunca para matar (invariante 5).
    pub processes: &'static [&'static str],
    pub scope: AppRuleScope,
    pub paths: &'static [AppPathRule],
}

const fn path_rule(base: Base, rel: &'static str, risk: AppRuleRisk) -> AppPathRule {
    AppPathRule { base, rel, risk }
}

/// As três caches típicas de um perfil Chromium: `Cache`, `Code Cache` e
/// `GPUCache` (M5.1: mais profundidade do que a categoria «Cache do navegador»
/// de `system_clean`). Const própria porque slices literais dentro de funções
/// não são promovidos a `'static`.
const CHROMIUM_CACHE_PATHS: &[AppPathRule] = &[
    path_rule(Base::LocalAppData, "Cache", AppRuleRisk::Cache),
    path_rule(Base::LocalAppData, "Code Cache", AppRuleRisk::Cache),
    path_rule(Base::LocalAppData, "GPUCache", AppRuleRisk::Cache),
];

/// Regra Chromium com perfis (`Default` + `Profile N`).
const fn chromium_rule(
    app_id: &'static str,
    display_name: &'static str,
    root_rel: &'static str,
    processes: &'static [&'static str],
) -> AppRule {
    AppRule {
        app_id,
        display_name,
        requires_close: true,
        processes,
        scope: AppRuleScope::Chromium { root_rel },
        paths: CHROMIUM_CACHE_PATHS,
    }
}

/// Tabela declarativa das aplicações conhecidas (M5.1). Nunca inclui pastas de
/// configuração, credenciais ou dados de utilizador — só caches e conteúdo
/// regenerável; o duvidoso leva `AppRuleRisk::Review`.
pub const APP_RULES: &[AppRule] = &[
    AppRule {
        app_id: "discord",
        display_name: "Discord",
        requires_close: true,
        processes: &["Discord.exe"],
        scope: AppRuleScope::Fixed,
        paths: &[
            path_rule(Base::RoamingAppData, "discord/Cache", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "discord/Code Cache", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "discord/GPUCache", AppRuleRisk::Cache),
        ],
    },
    // Teams (clássico, Electron): caches em `%APPDATA%\Microsoft\Teams`. Se as
    // pastas não existirem (ex.: novo Teams), a regra não reporta nada.
    AppRule {
        app_id: "teams",
        display_name: "Microsoft Teams",
        requires_close: true,
        processes: &["Teams.exe", "ms-teams.exe"],
        scope: AppRuleScope::Fixed,
        paths: &[
            path_rule(Base::RoamingAppData, "Microsoft/Teams/Cache", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "Microsoft/Teams/Code Cache", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "Microsoft/Teams/GPUCache", AppRuleRisk::Cache),
        ],
    },
    AppRule {
        app_id: "slack",
        display_name: "Slack",
        requires_close: true,
        processes: &["Slack.exe"],
        scope: AppRuleScope::Fixed,
        paths: &[
            path_rule(Base::RoamingAppData, "Slack/Cache", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "Slack/Code Cache", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "Slack/GPUCache", AppRuleRisk::Cache),
        ],
    },
    // Spotify: `Storage` pode conter estado para além de cache → Review.
    AppRule {
        app_id: "spotify",
        display_name: "Spotify",
        requires_close: true,
        processes: &["Spotify.exe"],
        scope: AppRuleScope::Fixed,
        paths: &[
            path_rule(Base::RoamingAppData, "Spotify/Storage", AppRuleRisk::Review),
            path_rule(Base::LocalAppData, "Spotify/Storage", AppRuleRisk::Review),
        ],
    },
    // Steam: cache do CEF e shader cache (reconstruíveis).
    AppRule {
        app_id: "steam",
        display_name: "Steam",
        requires_close: true,
        processes: &["steam.exe"],
        scope: AppRuleScope::Fixed,
        paths: &[
            path_rule(Base::LocalAppData, "Steam/htmlcache", AppRuleRisk::Cache),
            path_rule(Base::LocalAppData, "Steam/appcache/shadercache", AppRuleRisk::Cache),
        ],
    },
    // Adobe: Media Cache comum (Premiere/After Effects/etc.) — regenerável,
    // mas reaprender/re-renderizar pode ser caro; sem executável único.
    AppRule {
        app_id: "adobe",
        display_name: "Adobe",
        requires_close: true,
        processes: &[],
        scope: AppRuleScope::Fixed,
        paths: &[
            path_rule(Base::RoamingAppData, "Adobe/Common/Media Cache", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "Adobe/Common/Media Cache Files", AppRuleRisk::Cache),
        ],
    },
    // VS Code (spec M5.1): `Cache`, `CachedData` e `logs`.
    AppRule {
        app_id: "vscode",
        display_name: "Visual Studio Code",
        requires_close: true,
        processes: &["Code.exe"],
        scope: AppRuleScope::Fixed,
        paths: &[
            path_rule(Base::RoamingAppData, "Code/Cache", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "Code/CachedData", AppRuleRisk::Cache),
            path_rule(Base::RoamingAppData, "Code/logs", AppRuleRisk::Review),
        ],
    },
    chromium_rule(
        "chrome",
        "Google Chrome",
        r"Google\Chrome\User Data",
        &["chrome.exe"],
    ),
    chromium_rule(
        "edge",
        "Microsoft Edge",
        r"Microsoft\Edge\User Data",
        &["msedge.exe"],
    ),
    chromium_rule(
        "brave",
        "Brave",
        r"BraveSoftware\Brave-Browser\User Data",
        &["brave.exe"],
    ),
    chromium_rule(
        "chromium",
        "Chromium",
        r"Chromium\User Data",
        &["chrome.exe"],
    ),
    AppRule {
        app_id: "firefox",
        display_name: "Mozilla Firefox",
        requires_close: true,
        processes: &["firefox.exe"],
        scope: AppRuleScope::Firefox {
            root_rel: r"Mozilla\Firefox\Profiles",
        },
        paths: &[path_rule(Base::LocalAppData, "cache2", AppRuleRisk::Cache)],
    },
];

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppCleanupItem {
    pub app_id: String,
    pub path: String,
    pub size_bytes: u64,
    /// Última modificação (ms epoch) do conteúdo, quando conhecida (M3.3).
    pub last_modified_ms: Option<u64>,
    pub risk: AppRuleRisk,
    pub requires_close: bool,
    /// true quando a blocklist recusa apagar este caminho (caminho protegido).
    pub protected: bool,
    /// true quando o utilizador excluiu este caminho nas definições (M0.3).
    pub excluded: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppCleanupGroup {
    pub app_id: String,
    pub display_name: String,
    pub requires_close: bool,
    pub items: Vec<AppCleanupItem>,
    pub total_bytes: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppCleanupReport {
    /// Só aplicações com pelo menos uma pasta existente.
    pub apps: Vec<AppCleanupGroup>,
    pub total_bytes: u64,
}

/// Raiz das localizações de app; injetável para testes com pastas sintéticas
/// (mesmo padrão de `SystemCleanRoots`).
#[derive(Clone, Debug)]
pub struct AppCleanupRoots {
    pub home: Option<PathBuf>,
    pub local_appdata: Option<PathBuf>,
    pub roaming_appdata: Option<PathBuf>,
}

impl AppCleanupRoots {
    /// Locais reais a partir das variáveis de ambiente do Windows.
    /// Variável em falta ⇒ sem base para essas regras (sem itens, nunca erro
    /// global).
    pub fn from_environment() -> Self {
        let env = |key: &str| {
            std::env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
        };
        Self {
            home: env("USERPROFILE"),
            local_appdata: env("LOCALAPPDATA"),
            roaming_appdata: env("APPDATA"),
        }
    }
}

/// Resolve a base de uma regra contra as raiz injetadas. As variantes com
/// ambiente (`CargoHome`, `EnvOr*`) não são usadas em `APP_RULES`; resolvem-se
/// por ambiente por exaustividade (semântica igual à de `developer::resolve_base`).
fn resolve_rule_base(base: Base, roots: &AppCleanupRoots) -> Option<PathBuf> {
    match base {
        Base::Home => roots.home.clone(),
        Base::LocalAppData => roots.local_appdata.clone(),
        Base::RoamingAppData => roots.roaming_appdata.clone(),
        Base::CargoHome => std::env::var_os("CARGO_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| roots.home.as_ref().map(|home| home.join(".cargo"))),
        Base::EnvOrHome(var, rel) => std::env::var_os(var)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| roots.home.as_ref().map(|home| home.join(rel))),
        Base::EnvOrLocalAppData(var, rel) => std::env::var_os(var)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| roots.local_appdata.as_ref().map(|local| local.join(rel))),
    }
}

/// Une a base com um `rel` separado por `/` (vazio = a própria base), como
/// `developer::measure_caches`.
fn join_rel(base: &Path, rel: &str) -> PathBuf {
    if rel.is_empty() {
        base.to_path_buf()
    } else {
        base.join(rel.replace('/', "\\"))
    }
}

/// Diretoria final de uma regra: só com base absoluta e com pai (mesma guarda
/// de `developer::measure_caches`) — uma base relativa nunca é resolvida contra
/// o diretório atual.
fn resolve_dir(base: &Path, rel: &str) -> Option<PathBuf> {
    if !base.is_absolute() || base.parent().is_none() {
        return None;
    }
    Some(join_rel(base, rel))
}

/// Analisa as regras declarativas e mede as pastas existentes. Nunca apaga
/// nada; nunca falha globalmente — uma raiz em falta trata-se como sem itens.
pub fn analyze_app_cleanup(
    roots: &AppCleanupRoots,
    blocklist: &Blocklist,
    exclusions: &ExclusionList,
) -> AppCleanupReport {
    let mut apps = Vec::new();
    for rule in APP_RULES {
        let items = rule_items(rule, roots, blocklist, exclusions);
        if items.is_empty() {
            continue;
        }
        let total_bytes = items.iter().map(|item| item.size_bytes).sum();
        apps.push(AppCleanupGroup {
            app_id: rule.app_id.to_string(),
            display_name: rule.display_name.to_string(),
            requires_close: rule.requires_close,
            total_bytes,
            items,
        });
    }
    let total_bytes = apps.iter().map(|app| app.total_bytes).sum();
    AppCleanupReport { apps, total_bytes }
}

fn rule_items(
    rule: &AppRule,
    roots: &AppCleanupRoots,
    blocklist: &Blocklist,
    exclusions: &ExclusionList,
) -> Vec<AppCleanupItem> {
    // A base da regra é a da primeira entrada (em âmbitos com perfis, todas
    // partilham a mesma base — disciplina da tabela declarativa).
    let Some(first) = rule.paths.first() else {
        return Vec::new();
    };
    let Some(base) = resolve_rule_base(first.base, roots) else {
        return Vec::new();
    };
    match rule.scope {
        // Cada entrada resolve a sua própria base (ex.: Spotify tem Roaming e
        // Local na mesma regra).
        AppRuleScope::Fixed => rule
            .paths
            .iter()
            .filter_map(|path_rule| {
                let path_base = resolve_rule_base(path_rule.base, roots)?;
                let dir = resolve_dir(&path_base, path_rule.rel)?;
                build_item(rule, path_rule, &dir, blocklist, exclusions)
            })
            .collect(),
        AppRuleScope::Chromium { root_rel } => {
            let Some(user_data) = resolve_dir(&base, root_rel) else {
                return Vec::new();
            };
            if crate::core::scan::plain_metadata(&user_data).is_err() {
                return Vec::new();
            }
            let mut items = Vec::new();
            for profile in chromium_profile_dirs(&user_data) {
                for path_rule in rule.paths {
                    let Some(dir) = resolve_dir(&user_data.join(&profile), &path_rule.rel) else {
                        continue;
                    };
                    if let Some(item) = build_item(rule, path_rule, &dir, blocklist, exclusions) {
                        items.push(item);
                    }
                }
            }
            items
        }
        AppRuleScope::Firefox { root_rel } => {
            let Some(profiles_root) = resolve_dir(&base, root_rel) else {
                return Vec::new();
            };
            let Ok(entries) = fs::read_dir(&profiles_root) else {
                return Vec::new();
            };
            let mut items = Vec::new();
            for entry in entries.flatten() {
                let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
                if !is_dir {
                    continue;
                }
                for path_rule in rule.paths {
                    let Some(dir) = resolve_dir(&entry.path(), &path_rule.rel) else {
                        continue;
                    };
                    if let Some(item) = build_item(rule, path_rule, &dir, blocklist, exclusions) {
                        items.push(item);
                    }
                }
            }
            items
        }
    }
}

/// Só reporta pastas que EXISTEM — nunca inventa caminhos fora das regras.
fn build_item(
    rule: &AppRule,
    path_rule: &AppPathRule,
    dir: &Path,
    blocklist: &Blocklist,
    exclusions: &ExclusionList,
) -> Option<AppCleanupItem> {
    if !crate::core::scan::plain_metadata(dir).is_ok_and(|meta| meta.is_dir()) {
        return None;
    }
    let path = dir.to_string_lossy().into_owned();
    let (size_bytes, last_modified_ms) = crate::core::scan::tree_stats(dir, true);
    Some(AppCleanupItem {
        app_id: rule.app_id.to_string(),
        path: path.clone(),
        size_bytes,
        last_modified_ms,
        risk: path_rule.risk,
        requires_close: rule.requires_close,
        protected: blocklist.is_blocked(&path),
        excluded: exclusions.protects_path(&path),
    })
}

/// Perfis Chromium: `Default` + `Profile N` (mesma regra da categoria de
/// sistema, mantida local para não tocar em `system_clean.rs`).
fn chromium_profile_dirs(user_data: &Path) -> Vec<String> {
    let mut profiles = vec!["Default".to_string()];
    if let Ok(entries) = fs::read_dir(user_data) {
        for entry in entries.flatten() {
            let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_dir
                && (name == "Default" || name.starts_with("Profile "))
                && !profiles.contains(&name)
            {
                profiles.push(name);
            }
        }
    }
    profiles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::delete::{DeleteMode, DeleteReason, DeleteStatus, delete_items};
    use std::fs;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("cleanarator-app-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(path: &Path, content: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn synthetic_roots(base: &Path) -> AppCleanupRoots {
        AppCleanupRoots {
            home: Some(base.join("home")),
            local_appdata: Some(base.join("local")),
            roaming_appdata: Some(base.join("roaming")),
        }
    }

    /// A regra só reporta pastas existentes, com tamanho, idade, risco e
    /// `requires_close` corretos (fixtures em `temp_dir` — nunca dados reais).
    #[test]
    fn rules_only_report_existing_folders_with_size_age_and_risk() {
        let base = tmp("report");
        let roots = synthetic_roots(&base);
        // Discord: só `Cache` existe; `Code Cache`/`GPUCache` não.
        write_file(&base.join(r"roaming\discord\Cache\f1"), b"12345");
        write_file(&base.join(r"roaming\discord\Cache\sub\f2"), b"123");
        // Spotify `Storage` (Review) em Roaming.
        write_file(&base.join(r"roaming\Spotify\Storage\blobs\x"), b"1234567");
        // Steam `htmlcache` em Local.
        write_file(&base.join(r"local\Steam\htmlcache\c"), b"12");

        let report = analyze_app_cleanup(
            &roots,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
        );
        assert!(
            report.apps.iter().all(|app| !app.items.is_empty()),
            "só apps com pastas existentes"
        );

        let discord = report.apps.iter().find(|app| app.app_id == "discord").unwrap();
        assert_eq!(discord.display_name, "Discord");
        assert!(discord.requires_close);
        assert_eq!(discord.items.len(), 1, "só a pasta existente é reportada");
        let cache = &discord.items[0];
        // Fixture: `b"12345"` (5 bytes) + `sub/b"123"` (3 bytes).
        assert_eq!(cache.size_bytes, 5 + 3);
        assert_eq!(cache.risk, AppRuleRisk::Cache);
        assert!(cache.requires_close);
        assert!(cache.last_modified_ms.is_some());
        assert!(!cache.protected && !cache.excluded);
        assert_eq!(
            cache.path,
            base.join("roaming")
                .join("discord")
                .join("Cache")
                .to_string_lossy()
                .into_owned()
        );
        assert_eq!(discord.total_bytes, cache.size_bytes);

        let spotify = report.apps.iter().find(|app| app.app_id == "spotify").unwrap();
        assert_eq!(spotify.items[0].risk, AppRuleRisk::Review);
        assert_eq!(spotify.items.len(), 1, "só Roaming existe no fixture");

        let steam = report.apps.iter().find(|app| app.app_id == "steam").unwrap();
        assert_eq!(steam.items.len(), 1);
        assert_eq!(steam.items[0].size_bytes, 2);

        assert_eq!(
            report.total_bytes,
            report.apps.iter().map(|app| app.total_bytes).sum::<u64>()
        );
        fs::remove_dir_all(&base).ok();
    }

    /// Perfis Chromium (`Default` + `Profile N`) e Firefox (`Profiles\*`) são
    /// enumerados; perfis sem as pastas não são reportados.
    #[test]
    fn chromium_and_firefox_profiles_are_enumerated() {
        let base = tmp("profiles");
        let roots = synthetic_roots(&base);
        // Chrome: Default tem Cache + GPUCache; Profile 1 só Code Cache.
        write_file(&base.join(r"local\Google\Chrome\User Data\Default\Cache\a"), b"12345");
        write_file(&base.join(r"local\Google\Chrome\User Data\Default\GPUCache\g"), b"12");
        write_file(&base.join(r"local\Google\Chrome\User Data\Profile 1\Code Cache\c"), b"1234");
        // Firefox: cache2 num perfil; outro perfil sem cache2.
        write_file(
            &base.join(r"local\Mozilla\Firefox\Profiles\abc123.default\cache2\entries\e"),
            b"123",
        );
        fs::create_dir_all(base.join(r"local\Mozilla\Firefox\Profiles\def456.default")).unwrap();

        let report = analyze_app_cleanup(
            &roots,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
        );
        let chrome = report.apps.iter().find(|app| app.app_id == "chrome").unwrap();
        assert_eq!(chrome.items.len(), 3, "2 no Default + 1 no Profile 1");
        assert!(chrome.items.iter().all(|item| item.risk == AppRuleRisk::Cache));
        let firefox = report.apps.iter().find(|app| app.app_id == "firefox").unwrap();
        assert_eq!(firefox.items.len(), 1);
        assert_eq!(firefox.items[0].size_bytes, 3);
        // Nenhum outro browser aparece (pastas inexistentes não são inventadas).
        assert!(
            report
                .apps
                .iter()
                .all(|app| app.app_id == "chrome" || app.app_id == "firefox")
        );
        fs::remove_dir_all(&base).ok();
    }

    /// Blocklist marca `protected`; exclusões do utilizador marcam `excluded`.
    #[test]
    fn blocklist_marks_protected_and_user_exclusions_mark_excluded() {
        let base = tmp("protect");
        let roots = synthetic_roots(&base);
        write_file(&base.join(r"roaming\discord\Cache\a"), b"12345");
        write_file(&base.join(r"roaming\Slack\Cache\b"), b"1234");
        let discord_cache = base.join(r"roaming\discord\Cache");
        let slack_cache = base.join(r"roaming\Slack\Cache");
        let blocklist = Blocklist::from_entries(&[&discord_cache.to_string_lossy()]);
        let exclusions = ExclusionList::new(&[slack_cache.to_string_lossy().into_owned()]);

        let report = analyze_app_cleanup(&roots, &blocklist, &exclusions);
        let discord = report.apps.iter().find(|app| app.app_id == "discord").unwrap();
        assert!(discord.items[0].protected);
        assert!(!discord.items[0].excluded);
        let slack = report.apps.iter().find(|app| app.app_id == "slack").unwrap();
        assert!(!slack.items[0].protected);
        assert!(slack.items[0].excluded);
        fs::remove_dir_all(&base).ok();
    }

    /// Exclusão do utilizador bloqueia a remoção mesmo quando chega na lista
    /// confirmada; `Simulate` não muta a árvore (remoção via `core::delete`,
    /// o único caminho da app).
    #[test]
    fn user_exclusions_block_deletion_and_simulate_does_not_mutate() {
        let base = tmp("delete");
        let roots = synthetic_roots(&base);
        write_file(&base.join(r"roaming\discord\Cache\a"), b"12345");
        write_file(&base.join(r"roaming\discord\Cache\sub\b"), b"123");
        let report = analyze_app_cleanup(
            &roots,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
        );
        let discord = report.apps.iter().find(|app| app.app_id == "discord").unwrap();
        let path = discord.items[0].path.clone();

        // Simulação: valida e mede sem alterar nada.
        let simulated = delete_items(
            &[path.clone()],
            DeleteMode::Simulate,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            |_| {},
        );
        assert_eq!(simulated[0].status, DeleteStatus::Simulated);
        assert!(Path::new(&path).is_dir(), "Simulate não pode mutar");

        // Exclusão do utilizador: recusada com motivo, mesmo na lista confirmada.
        let exclusions = ExclusionList::new(&[path.clone()]);
        let refused = delete_items(
            &[path.clone()],
            DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &exclusions,
            |_| {},
        );
        assert_eq!(refused[0].status, DeleteStatus::Protected);
        assert_eq!(refused[0].reason, Some(DeleteReason::ExcludedByUser));
        assert!(Path::new(&path).is_dir(), "excluído nunca é apagado");

        fs::remove_dir_all(&base).ok();
    }

    /// Forma camelCase do relatório na serialização (contrato IPC da UI).
    #[test]
    fn report_serializes_with_camel_case_contract() {
        let base = tmp("shape");
        let roots = synthetic_roots(&base);
        write_file(&base.join(r"roaming\discord\Cache\a"), b"123");
        let report = analyze_app_cleanup(
            &roots,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
        );
        let value = serde_json::to_value(&report).unwrap();
        let app = &value["apps"][0];
        assert_eq!(app["appId"].as_str(), Some("discord"));
        assert_eq!(app["displayName"].as_str(), Some("Discord"));
        assert_eq!(app["requiresClose"].as_bool(), Some(true));
        assert!(app["totalBytes"].as_u64().is_some());
        let item = &app["items"][0];
        assert_eq!(item["appId"].as_str(), Some("discord"));
        assert_eq!(item["risk"].as_str(), Some("cache"));
        assert!(item["sizeBytes"].as_u64().is_some());
        assert!(item["lastModifiedMs"].is_u64() || item["lastModifiedMs"].is_null());
        assert_eq!(item["requiresClose"].as_bool(), Some(true));
        assert_eq!(item["protected"].as_bool(), Some(false));
        assert_eq!(item["excluded"].as_bool(), Some(false));
        assert!(value["totalBytes"].as_u64().is_some());
        fs::remove_dir_all(&base).ok();
    }

    /// Integridade da tabela declarativa: ids únicos, paths não vazios, sem
    /// travessia de diretoria e todas as apps exigem fecho antes de limpar.
    #[test]
    fn app_rules_table_is_internally_consistent() {
        let mut ids: Vec<&str> = APP_RULES.iter().map(|rule| rule.app_id).collect();
        let total = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), total, "app_id duplicado em APP_RULES");
        assert!(total >= 12, "conjunto inicial da spec M5.1");
        for rule in APP_RULES {
            assert!(!rule.app_id.is_empty());
            assert!(!rule.display_name.is_empty());
            assert!(rule.requires_close, "{}/{}", rule.app_id, rule.display_name);
            assert!(!rule.paths.is_empty(), "{}/{} sem paths", rule.app_id, rule.display_name);
            for path_rule in rule.paths {
                assert!(!path_rule.rel.is_empty());
                assert!(
                    !path_rule.rel.contains(".."),
                    "caminho relativo com travessia: {}",
                    path_rule.rel
                );
            }
        }
    }
}