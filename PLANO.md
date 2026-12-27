# Plano mestre — Cleanarator até 1.0

Documento único de planeamento do produto: fundações em falta, modelo de resíduos
inspirado no Revo Uninstaller, análise de disco tipo WizTree, limpeza tipo
BleachBit e a vertente Developer.

Planeamento em onda — os milestones próximos têm detalhe técnico, os distantes
têm direção. Estado de referência: `main` em `0.2.0-beta.3`.

**Próximo passo:** M0.1 (elevação por ação) e M0.2 (Reciclagem e simulação).

## Estado de partida (verificado no código, 0.2.0-beta.3)

| Área | Realidade hoje |
| --- | --- |
| Resíduos | 4 pastas (`Program Files`, `Program Files (x86)`, `LOCALAPPDATA`, `APPDATA`) em filhos diretos + 3 chaves de desinstalação, por semelhança de nome |
| Remoção | `remove_dir_all` / `remove_file` — permanente, sem Reciclagem, sem desfazer |
| Elevação | Sem `requestedExecutionLevel`; `systemTemp` e `windowsUpdateTemp` falham sem admin |
| Definições | Tema e histórico em `localStorage`; pastas do Developer não persistem |
| CI | `publish-beta` exige tag protegida; `protected_tags` está vazio → nunca dispara |
| Distribuição | NSIS por compilação cruzada, sem assinatura, sem auto-update |
| Validação | 68 testes em Wine; **nunca correu num Windows real** |

## Invariantes — válidos em todos os milestones

1. `core/delete/blocklist.rs` **não é alargada**. Proteções aplicam-se em cada
   remoção real, não só na análise.
2. Nada é apagado sem confirmação explícita (D-04). Validação e remoção vivem no
   Rust; a UI envia apenas a lista confirmada.
3. Antes de remover uma chave **ou valor** de registo, `reg export` para
   `%LOCALAPPDATA%\Cleanarator\Registo`. Se falhar, não se apaga.
4. Cada item devolve sempre um estado com motivo; falhas nunca são silenciadas.
5. Processos só são **listados**, nunca mortos pela app.
6. Nenhum conjunto de ficheiros pessoais é apagado por heurística sem âncora
   (nome, fabricante ou pasta de instalação).
7. Texto PT-PT só em `src/i18n/messages.ts`. Sem strings inline.
8. Cada comando IPC novo tem implementação equivalente na demonstração
   (`src/api/demo.ts`), senão a demo quebra.

## Mapa: tudo o que foi pedido

| Funcionalidade | Milestone |
| --- | --- |
| Elevação / ações que exigem administrador | M0.1 |
| Reciclagem em vez de apagar | M0.2 |
| Modo de simulação (dry run) | M0.2 |
| Definições persistentes + exclusões | M0.3 |
| Pastas Developer memorizadas | M0.3 |
| Auto-update | M0.4 |
| Diagnóstico exportável | M0.5 |
| Identidade do programa (`InstallLocation`, `DisplayIcon`) | M1.1 |
| Raízes extra (`LOCALAPPDATA\Programs`, `ProgramData`, `LocalLow`, `Common Files`, atalhos) | M1.2 |
| Fotografia e comparação do registo e pastas | M2.1 |
| Forced Uninstall | M2.2 |
| Monitorização de instalação (traced install) | M2.3 |
| Desinstalação em lote | M2.4 |
| Ícones das aplicações | M2.4 |
| WSL2 e Docker Desktop (`ext4.vhdx`) | M3.1 |
| Caches extra (Go, Composer, Maven, conda, modelos IA, .NET, Playwright) | M3.2 |
| "Idade do projeto" nos artefactos | M3.3 |
| Varrimento rápido do disco | M4.1 |
| Comparar dois scans de disco | M4.2 |
| Categorias por tipo de ficheiro | M4.3 |
| Limpeza por aplicação | M5.1 |
| Agendamento | M5.2 |
| Ponto de restauro | M6.1 |
| Assinatura + MSI + CI protegida | M6.2 |
| Validação em Windows real | transversal + M6.3 |

## M0 — Fundações de confiança

Nada disto é espetacular, mas tudo o resto depende. Sem elevação, metade das
limpezas falham; sem Reciclagem, cada nova capacidade de apagar aumenta o risco.

### M0.1 Elevação por ação (L)
- Decisão: a app corre como utilizador normal. Ações que exigem admin são
  marcadas e executadas por relançamento elevado do próprio executável com um
  *job* em ficheiro — não um manifest `requireAdministrator`, que forçaria UAC
  no arranque e estragaria a experiência toda.
- Novo `core/elevation.rs`: `needs_admin(action)`, `run_elevated(job)`,
  resultado em `%LOCALAPPDATA%\Cleanarator\Jobs\<id>.json` escrito por rename
  atómico; o processo pai espera com timeout.
- Tabela de capacidades por ação para a UI poder marcar "requer administrador"
  antes de o utilizador clicar, não depois do erro.
- UI: distinção "Requer administrador" na categoria/seleção + explicação.
- Testes em Wine: serialização do job, leitura do resultado, timeout, recusa
  do UAC (utilizador cancela → estado próprio, não erro genérico).
- **Nota:** UAC e `ShellExecuteW` não são testáveis em Wine. Gate manual.

### M0.2 Reciclagem e simulação (L)
- `DeleteMode { Recycle, Permanent, Simulate }` em todo o fluxo de remoção.
- Reciclagem via `SHFileOperationW` com `FOF_ALLOWUNDO`; `DeleteStatus::Recycled`.
- Semântica corrigida: reciclado **não** é espaço libertado. O relatório passa a
  dizer "movido para a Reciclagem (o espaço só é libertado ao esvaziar)".
- Volumes sem lixeira, unidades de rede e ficheiros demasiado grandes para a
  Reciclagem: fallback **explícito por item**, nunca silencioso.
- Chaves de registo não vão para a Reciclagem — mantém-se a cópia `.reg`.
- `Simulate` corre validação, blocklist e medição completas sem mutar nada.
- Predefinição: Reciclagem para ficheiros; permanente exige confirmação extra.
- Testes: simulação deixa a árvore intacta; estado `Recycled` chega à UI;
  fallback por item aparece no relatório com motivo.

### M0.3 Definições persistentes e exclusões (M)
- `core/settings.rs` + `src/state/settings.ts`; JSON em
  `%APPDATA%\Cleanarator\settings.json` com `schema_version` e migrações.
- Ficheiro corrompido nunca rebenta o arranque: quarentena em `.bak` e defaults.
- **Exclusões aplicadas no Rust**, antes de qualquer remoção — não apenas na UI.
  Um item excluído que chegue na lista confirmada é recusado com motivo.
- Pastas do Developer e raízes do histórico passam para aqui (migração do
  `localStorage`).
- Testes: ficheiro corrompido, esquema desconhecido, exclusão bloqueia remoção.

### M0.4 Auto-update (M)
- Plugin updater do Tauri, par de chaves minisign, endpoint `latest.json` como
  asset da release no GitLab. Canal `beta` separado do `stable`.
- Proteção contra downgrade; falha de rede não bloqueia o arranque.
- **Bloqueio externo:** a chave privada tem de ser criada pelo proprietário e
  guardada como variável protegida no CI. Sem isso, o job fica em pausa.

### M0.5 Diagnóstico exportável (S)
- Log append-only `%LOCALAPPDATA%\Cleanarator\logs\<ano-mês>.jsonl` com resumo de
  operação, contagens e erros. Rotação a 30 dias.
- Botão "Exportar diagnóstico" → zip com log, versão e build do Windows.
- Objetivo prático: quando alguém reportar uma falha na beta, ter dados.

**Gate M0:** `tsc`, `npm run build`, testes em Wine, fluxos Chromium na demo,
revisão de que nenhuma escrita em disco ocorre em modo `Simulate`.

## M1 — Revo: identidade e raízes

### M1.1 Identidade do programa (M)
- `inventory.rs`: ler `InstallLocation` e `DisplayIcon`;
  `InstalledProgram.install_location: Option<String>`.
- Detalhes que falham se ignorados: `DisplayIcon` traz `,0` no fim;
  `InstallLocation` pode trazer aspas e `%ProgramFiles%`.
- `residuals.rs`: `ResidualType::InstallLocationFolder` e pasta do fabricante.
- Rejeitar caminhos relativos, vazios ou sob a blocklist.
- Enquanto o programa está instalado, a pasta continua **só para consulta**.

### M1.2 Raízes extra (M)
- `ResidualRoots` ganha `LOCALAPPDATA\Programs`, `PROGRAMDATA`, `LocalLow`,
  `Common Files`, Menu Iniciar e Ambiente de Trabalho (só `.lnk`).
- Filhos diretos apenas, nunca recursivo.
- Guarda nova: **não apagar pasta ascendente do `InstallLocation` de outro
  programa instalado**. É o que protege `ProgramData` e pastas partilhadas.

## M2 — Revo: fotografia, comparação, forced e traced

### M2.1 Fotografia e comparação (XL) — o núcleo
- Novo `core/snapshot.rs` com âmbito injetável (`SnapshotScope`) para ser
  testável em Wine.
- Persistência em `%LOCALAPPDATA%\Cleanarator\Snapshots\<id>.json`: o
  desinstalador pode demorar minutos ou falhar, a app não é fonte de verdade.
  Retenção 10 ficheiros / 30 dias.
- Âmbito v1: `HKCU\Software`, `HKLM\SOFTWARE`, `HKLM\SOFTWARE\WOW6432Node`.
  **Excluir `Classes`, `Microsoft`, `Policies`, `RegisteredApplications`** —
  são enormes e quase só ruído. Cobertura menor, resultado fiável.
- Pastas: raízes de M1.2 até 3 níveis.
- A diferença sozinha não chega. Três filtros em série:
  1. blocklist de ruído (`\Temp\`, `\Cache\`, `\Crashpad\`, `\logs\`,
     `\Packages\`, `Microsoft\Windows\*`, atualizadores de browsers);
  2. janela temporal da operação;
  3. âncora obrigatória (`affinity()`): nome, fabricante ou caminho sob o
     `InstallLocation`. Sem âncora, o item não entra.
- Lista final agrupada em "provavelmente desta aplicação" e "relacionado —
  verifica antes de apagar". A decisão é sempre do utilizador.
- Registo: `delete_registry_residuals` passa a aceitar `RegistryKey` **e**
  `RegistryValue` (as entradas `Run`/`RunOnce` são valores). Allowlist validada
  item a item; `Services\<token>` marcado manual (exige admin).
- Orçamento: fotografia base ≤ 6 s num perfil normal. Medir antes de alargar.
- Testes: diff correto com chaves criadas/removidas; valores em `Run` com cópia
  `.reg` obrigatória; ruído filtrado; item sem âncora excluído; snapshot relido
  do disco por instância nova; destino fora da allowlist é `Protected`.

### M2.2 Forced Uninstall (L)
- Estados: `snapshot` → `pede para fechar` → `confirmação` → `segunda fotografia`
  → `diff` → `remoção confirmada`.
- Lista executáveis em execução sob o `InstallLocation`. Não mata nada.
- Sem desinstalador oficial, a UI diz "resíduos limpos", **não** "desinstalação
  confirmada".

### M2.3 Traced install (L) — reutiliza M2.1
A mesma máquina: fotografia → corre o instalador escolhido pelo utilizador →
fotografia → diferença guardada como perfil em
`%LOCALAPPDATA%\Cleanarator\Traces\<id>.json`. Mais tarde, a desinstalação usa
esse perfil em vez de adivinhar. É a assinatura do Revo e sai quase de graça
depois de M2.1.

### M2.4 Desinstalação em lote e ícones (M)
- Seleção múltipla com fila de desinstalação e relatório por programa.
- Ícones: extrair via `SHGetFileInfo` a partir do `DisplayIcon`, com cache em
  disco. Sem ícone, inicial do nome.

**Gate M2:** validação manual em Windows real de um desinstalar completo, com
comparação entre o que a app propôs e o que o Revo propõe para o mesmo programa.

## M3 — Developer: o espaço que realmente conta

### M3.1 WSL2 e Docker Desktop (L)
- Localizar `ext4.vhdx` sob `%LOCALAPPDATA%\Packages\*\LocalState\` e o disco do
  Docker Desktop.
- `wsl --shutdown` → compactar por `diskpart` (`attach vdisk readonly`,
  `compact vdisk`, `detach`), com `Optimize-VHD` quando o Hyper-V existe.
- **Nunca apagar o vhdx** — são dados do utilizador. Só compactar, sempre com
  admin e confirmação, mostrando tamanho antes/depois.
- É provavelmente o maior ganho real de espaço para quem desenvolve.

### M3.2 Caches extra (M)
Generalizar `measure_caches` numa tabela tipada, para acrescentar ferramentas
sem escrever lógica nova por cada uma:

```rust
struct CacheLocation {
    id: &'static str, tool: &'static str,
    base: Base,            // Env(CARGO_HOME) | LocalAppData | UserProfile | ...
    rel: &'static str, kind: CacheKind,
    impact: Impact,        // Safe | Redownload | ManualOnly
    requires_close: bool, requires_admin: bool,
}
```

A acrescentar: Go (`go-build`, `GOMODCACHE`), Composer, Maven (`~/.m2` —
`Redownload`), conda `pkgs`, modelos de IA (Hugging Face, Ollama — `ManualOnly`,
são grandes e caros de voltar a descarregar), `.nuget\packages`, browsers do
Playwright/Puppeteer, `Library` do Unity (mesma guarda do `target`).

### M3.3 Idade do projeto (S)
Última modificação do artefacto → "não tocas há 6 meses". Ajuda a decidir sem
abrir cada pasta.

## M4 — WizTree: mapa rápido e comparação

### M4.1 Varrimento rápido (XL, faseado)
Honestamente: ler a MFT em bruto é o que torna o WizTree instantâneo, e é
trabalho substancial (privilégios de admin, NTFS, registos `$MFT`, FRN→pai).
Proposta faseada, para não bloquear tudo numa só tarefa gigante:
- **M4.1a** varrimento paralelo por threads com cache incremental do varrimento
  anterior. Deve resolver a maior parte da diferença sentida (M).
- **M4.1b** backend MFT para NTFS (admin), mantendo o walk como alternativa para
  volumes não-NTFS e sem elevação (XL). A UI indica qual foi usado.

### M4.2 Comparar scans (M)
Guardar resumos de varrimento (`%LOCALAPPDATA%\Cleanarator\Scans\`) com totais
por pasta e top ficheiros; comparar dois e mostrar "o que cresceu".

### M4.3 Tipos de ficheiro (S)
Agregar por extensão: vídeo, imagens, ISOs, arquivos, dumps de memória. Aproveita
o varrimento existente, sem varrer duas vezes.

## M5 — BleachBit: amplitude

### M5.1 Limpeza por aplicação (L)
Regras declarativas e tipadas em Rust (não JSON solto, para serem testáveis):
Discord, Teams, Slack, Spotify, Steam, Adobe, VS Code (`Cache`, `CachedData`,
logs), browsers com mais profundidade (`Cache2`, `Code Cache`, GPU cache).
Cada regra define caminhos, nível de risco e se exige fechar a app.
Uma regra por PR, com fixture sintética — é assim que se chega a muitas.

### M5.2 Agendamento (M)
Tarefa no Programador de Tarefas a chamar `cleanarator.exe --auto --profile X`,
com relatório JSON e opt-in explícito. Mostrar sempre o que foi apagado.

## M6 — 1.0

### M6.1 Ponto de restauro (M)
`Checkpoint-Computer` antes de operações grandes. Requer admin e Proteção do
Sistema ativa; se estiver desativada (comum no Windows moderno), dizê-lo em vez
de falhar em silêncio.

### M6.2 Assinatura, MSI e CI (L + externo)
- Certificado de assinatura de código (**decisão e compra do proprietário**; EV
  reduz o aviso do SmartScreen).
- MSI (WiX) gerado num runner Windows real.
- Criar regra de tag protegida, senão `publish-beta` continua morto; ligar
  `only_allow_merge_if_pipeline_succeeds`.

### M6.3 Validação final (M)
Matriz manual em Windows 11 e 10: instalar, arrancar com WebView2, limpar nas
cinco categorias, desinstalar um programa real, repor uma chave `.reg`,
compactar um vhdx, atualizar pela app e desinstalar o Cleanarator — confirmando
que **não deixa resíduos próprios** (hoje deixaria `%LOCALAPPDATA%\Cleanarator`).

## Transversal

- **Contratos**: tipos novos sempre em `src/api/commands.ts`; demo em paralelo.
- **i18n**: corrigir as strings PT inline que introduzi antes de M1.
- **Acessibilidade**: foco gerido em cada diálogo novo, `aria-live` no progresso.
- **Testes**: cada analisador novo com fixture sintética em Wine; fluxos
  Chromium na demo por milestone.
- **Docs**: README e AGENTS atualizados em cada milestone; changelog por release.

## Riscos globais

1. **Nunca validado em Windows real** — o maior de todos. Mitigação: checklist
   manual no fim de cada milestone, não só em M6.
2. **Compilação cruzada** — NSIS funciona; MSI, assinatura e updater exigem
    Windows.
3. **Elevação mal desenhada** → UAC a cada clique. Mitigação: jobs agrupados.
4. **Reciclagem indisponível** (rede, volumes sem lixeira) → fallback explícito.
5. **MFT é caro** → faseado, com walk paralelo primeiro.
6. **Escopo grande** → onda rolante; cada milestone entrega valor por si.

## O que não vamos fazer (e porquê)

- **Destruição segura (shred) e limpar espaço livre** — lento e, em SSD, não
  garante nada. Fica fora.
- **Duplicados por hash** — caro de implementar e com risco alto de o utilizador
  escolher a cópia errada. Só com comparação lado a lado, e não para já.
- **Miniaturas e ícones da cache** — ganho pequeno, ruído grande na lista.

## Definition of Done (todos os milestones)

`npx tsc --noEmit` · `npm run build` · `cargo test --manifest-path src-tauri/Cargo.toml`
em Wine · fluxos Chromium na demo · textos só em `messages.ts` · demo atualizada ·
blocklist inalterada · README/AGENTS atualizados · checklist manual em Windows ·
commit, MR e release.
