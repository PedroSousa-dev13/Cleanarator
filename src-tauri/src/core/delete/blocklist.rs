// Caminhos protegidos do Windows (D-04 / NFR-02 / FR-11 / FR-12).
// Comparação por componentes normalizados: minúsculas, `/`→`\`, sem segmentos vazios.

#[derive(Clone, Debug)]
enum Rule {
    /// Bloqueia o caminho exato e tudo abaixo dele.
    Tree(Vec<String>),
    /// Bloqueia quando os componentes de `prefix` casam e o componente seguinte
    /// começa com `wildcard` (ex.: `Program Files\Windows*`).
    Glob { prefix: Vec<String>, wildcard: String },
    /// Bloqueia o prefixo e até `extra` níveis abaixo dele, mas nada mais
    /// fundo. Usado na lixeira: a raiz e as pastas por SID são protegidas;
    /// os itens lá dentro (o que a limpeza apaga) não.
    TreeMaxDepth { tree: Vec<String>, extra: usize },
}

#[derive(Clone, Debug)]
pub struct Blocklist {
    rules: Vec<Rule>,
}

const PROTECTED_ENTRIES: &[&str] = &[
    r"C:\Windows",
    r"C:\Windows\System32",
    r"C:\Program Files\Windows*",
    r"C:\Program Files (x86)\Windows*",
    r"C:\Boot",
    r"C:\EFI",
    r"C:\Recovery",
    r"C:\System Volume Information",
];

impl Blocklist {
    pub fn windows_default() -> Self {
        let mut list = Blocklist::from_entries(PROTECTED_ENTRIES);
        if let Some(root) = std::env::var_os("SystemRoot") {
            list.rules.push(Rule::Tree(normalize(&root.to_string_lossy())));
        }
        list.rules.push(Rule::TreeMaxDepth {
            // Raiz da lixeira e pastas por SID bloqueadas; itens dentro
            // delas (o que a limpeza do sistema apaga) ficam apagáveis.
            tree: normalize(r"C:\$Recycle.Bin"),
            extra: 1,
        });
        list
    }

    pub fn from_entries(entries: &[&str]) -> Self {
        Blocklist {
            rules: entries
                .iter()
                .filter(|e| !e.trim().is_empty())
                .map(|e| parse_entry(e))
                .collect(),
        }
    }

    pub fn is_blocked(&self, path: &str) -> bool {
        let comps = normalize(path);
        if is_drive_root(&comps) {
            return true;
        }
        self.rules.iter().any(|rule| rule.blocks(&comps))
    }
}

impl Rule {
    fn blocks(&self, comps: &[String]) -> bool {
        match self {
            Rule::Tree(tree) => !tree.is_empty() && starts_with(comps, tree),
            Rule::Glob { prefix, wildcard } => {
                starts_with(comps, prefix)
                    && comps
                        .get(prefix.len())
                        .map(|c| c.starts_with(wildcard))
                        .unwrap_or(false)
            }
            Rule::TreeMaxDepth { tree, extra } => {
                starts_with(comps, tree) && comps.len() <= tree.len() + extra
            }
        }
    }
}

fn parse_entry(entry: &str) -> Rule {
    let comps = normalize(entry);
    if let Some(wildcard) = comps.last().and_then(|c| c.strip_suffix('*')) {
        Rule::Glob {
            prefix: comps[..comps.len() - 1].to_vec(),
            wildcard: wildcard.to_string(),
        }
    } else {
        Rule::Tree(comps)
    }
}

fn normalize(path: &str) -> Vec<String> {
    path.replace('/', "\\")
        .split('\\')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect()
}

fn is_drive_root(comps: &[String]) -> bool {
    matches!(comps, [single] if single.len() == 2 && single.ends_with(':'))
}

fn starts_with(comps: &[String], prefix: &[String]) -> bool {
    comps.len() >= prefix.len() && prefix.iter().zip(comps).all(|(a, b)| a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocked(path: &str) -> bool {
        Blocklist::windows_default().is_blocked(path)
    }

    #[test]
    fn blocks_windows_core_and_descendants() {
        assert!(blocked(r"C:\Windows"));
        assert!(blocked(r"C:\Windows\System32"));
        assert!(blocked(r"C:\Windows\System32\config\SAM"));
        assert!(blocked("C:/Windows/System32/drivers/etc/hosts"));
        assert!(blocked(r"c:\windows")); // insensível a maiúsculas
    }

    #[test]
    fn does_not_block_similar_names_outside_trees() {
        assert!(!blocked(r"C:\Users\me\Windows"));
        assert!(!blocked(r"C:\Users\me\Documents"));
    }

    #[test]
    fn blocks_program_files_windows_family() {
        assert!(blocked(r"C:\Program Files\Windows Defender"));
        assert!(blocked(r"C:\Program Files\Windows NT\Something"));
        assert!(blocked(r"C:\Program Files (x86)\Windows Defender\file"));
        assert!(!blocked(r"C:\Program Files\MyWindowsTool"));
        assert!(!blocked(r"C:\Program Files (x86)\Notepad++"));
    }

    #[test]
    fn blocks_root_recycle_bin_only() {
        assert!(blocked(r"C:\$Recycle.Bin"));
        assert!(blocked(r"c:/$recycle.bin/S-1-5-21-000"));
        assert!(!blocked(r"C:\Users\me\AppData\Local\Temp"));
        // Os itens dentro de uma pasta SID são o alvo da limpeza — apagáveis.
        assert!(!blocked(r"C:\$Recycle.Bin\S-1-5-21-000\$RABC123.tmp"));
        assert!(!blocked(r"c:\$recycle.bin\S-1-5-21-000\$RDIR456\inner.bin"));
    }

    #[test]
    fn blocks_drive_roots() {
        assert!(blocked(r"C:\"));
        assert!(blocked("C:"));
        assert!(blocked(r"D:\"));
        assert!(!blocked(r"C:\Users"));
    }

    #[test]
    fn custom_entries_tree_and_glob() {
        let list = Blocklist::from_entries(&[r"D:\Protected", r"D:\Cache\b*"]);
        assert!(list.is_blocked(r"D:\Protected\inner"));
        assert!(!list.is_blocked(r"D:\Other"));
        assert!(list.is_blocked(r"d:\cache\build"));
        assert!(!list.is_blocked(r"d:\cache\other"));
    }
}