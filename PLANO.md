# Plano mestre — Cleanarator até 1.0

Documento único de planeamento do produto: fundações em falta, modelo de resíduos
inspirado no Revo Uninstaller, análise de disco tipo WizTree, limpeza tipo
BleachBit e a vertente Developer.

Planeamento em onda — os milestones próximos têm detalhe técnico, os distantes
têm direção. Estado de referência: `main` em `0.2.0-beta.3`. Na branch
`feature/m0-trust-foundations` (27/12/2026) estão implementados **M0.1**, **M0.2**,
**M0.3**, **M0.5**, **M1.1**, **M1.2**, **M2.1**, **M2.2**, **M2.3**, **M2.4**,
**M3.1**, **M3.2**, **M3.3**, **M4.1a**, **M4.1b**, **M4.2** e **M4.3**
(ver notas de estado abaixo), mais a limpeza de strings PT inline pré-M1.

**Próximo passo:** gate manual em Windows real (UAC real a aprovar/recusar, app
instalada, desinstalar completo comparado com o Revo, compactação real de um
`.vhdx` e medição do ganho MFT vs walk) e, em seguida, **M5.2** (agendamento).
**M5.1** (BleachBit: limpeza por aplicação) está implementado na branch
`feature/m5-1-app-cleanup` (28/12/2026, ver nota de estado em M5.1).
**M0.4** (auto-update) continua bloqueado pela chave privada minisign do
proprietário.
Nada de M1/M2 fica por código; o único teste Rust que continua a exigir
`reg.exe` fora da blacklist é o pré-existente de aceitação do registo.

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

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> `core/elevation.rs` com `needs_admin`/`action_capabilities`, job JSON e
> resultado em `%LOCALAPPDATA%\Cleanarator\Jobs\` escritos por rename
> atómico, espera com timeout que **não mata** o processo, e recusa UAC mapeada
> para estado próprio (`uacDeclined` + `DeleteReason::ElevationUacDeclined`).
> Worker headless em `main.rs` (`--elevated-job <ficheiro>`) corre antes do
> Tauri/WebView; elevado revalida blocklist, allowlist de registo e `reg export`,
> e só executa remoções tipadas (nunca comandos arbitrários). `systemTemp` e
> `windowsUpdateTemp` deixam de vir `protected: true` e passam a `requiresAdmin`.
> UI mostra «Requer administrador» e agrupa todo o lote num único UAC.
> Pendente: teste manual real do diálogo UAC (mocks não testam UAC real) e
> execução num PowerShell normal do teste que usa `reg.exe` (bloqueado na
> blacklist de programas do Security Center do ambiente do agente).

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

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado e
> verificado com testes nativos em Windows real (inclui reciclagem real de um
> ficheiro sintético na Reciclagem do Windows, `Simulate` sem qualquer escrita
> em disco nem exportação `.reg`, fallback explícito por item com `DeleteReason`
> e relatório que não conta reciclado como libertado). Strings PT inline das
> vistas/stores movidas para `src/i18n/messages.ts` e `residuals.rs` passou a
> devolver `DeleteReason` tipado (`registryBackupSaved` / `registryBackupFailed`)
> com o caminho puro do `.reg` em `detail` — sem texto PT no Rust.
> **Decisão de implementação:** a Reciclagem usa `IFileOperation` com
> `FOF_ALLOWUNDO` + `FOFX_EARLYFAILURE` numa thread STA dedicada (equivalente
> moderno de `SHFileOperationW` com `FOF_ALLOWUNDO`). Testado em Windows real:
> `SHFileOperationW` direto e `SHQueryRecycleBinW` bloqueavam/degradavam muito
> (dezenas de segundos por chamada numa lixeira com ~16,7 mil itens), enquanto
> `IFileOperation` corre em <0,2 s por item, não abre diálogos modais e devolve
> `HRESULT` explícito para fallback com motivo.

- `DeleteMode { Recycle, Permanent, Simulate }` em todo o fluxo de remoção.
- Reciclagem via `IFileOperation` com `FOF_ALLOWUNDO` (moderno equivalente a
  `SHFileOperationW` com `FOF_ALLOWUNDO`); `DeleteStatus::Recycled`.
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

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> `core/settings.rs` (`schema_version` = 1, `serde(default)` para migrações
> preservando campos presentes, gravação atómica `.tmp` → `MoveFileExW`
> `MOVEFILE_REPLACE_EXISTING`). Corrompido ou `schema_version` futuro vão para
> quarentena `.bak` incremental **sem nunca sobrescrever `.bak` anterior** e
> devolvem aviso tipado (`corruptedReset`/`unknownSchemaReset`) mostrado na UI.
> `src/state/settings.ts` faz migração única de `localStorage` (`light`,
> `automatic`, `cleanarator.history.v1`) com remoção das chaves antigas **só**
> após gravação bem-sucedida em disco. Pastas Developer, tema, análise automática,
> conservação e histórico persistem no JSON. Exclusões por componentes (`foo` não
> exclui `foo2`, hives normalizadas HKCU/HKLM) aplicadas no Rust em `delete_items`,
> `delete_registry_residuals` e no worker elevado (união `job ∪ disco`), recusadas
> como `Protected` com `DeleteReason::ExcludedByUser`; análises marcam `excluded` /
> `DevNotRemovableReason::Excluded` para UI mostrar motivo e impedir seleção.
> Nova aba **Definições → Exclusões** para gerir a lista.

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

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> `core/diagnostics.rs` grava `logs/<ano-mês>.jsonl` (`YYYY-MM.jsonl` UTC)
> append-only com resumo da operação (`deleted`/`recycled`/`simulated`/`failed`,
> bytes libertados vs. reciclados vs. simulados e `reasonCounts` com códigos
> `DeleteReason`) — **sem caminhos pessoais nem conteúdos nos logs**, rotação a
> 30 dias apenas de `*.jsonl` (nunca toca em outros ficheiros). Falha de escrita
> de log nunca falha a limpeza; **`Simulate` não escreve logs** para preservar
> zero escrita em disco. Botão **Exportar diagnóstico…** em **Definições →
> Privacidade** gera ZIP STORE (método 0, CRC-32 IEEE em Rust puro, zero crates
> novas) com `diagnostico.json` (versão da app e ProductName/build/displayVersion
> lidos de HKLM) e os `.jsonl` mensais válidos. ZIP verificado externamente com
> Python `zipfile.testzip()` (CRC e conteúdos exatos).

- Log append-only `%LOCALAPPDATA%\Cleanarator\logs\<ano-mês>.jsonl` com resumo de
  operação, contagens e erros. Rotação a 30 dias.
- Botão "Exportar diagnóstico" → zip com log, versão e build do Windows.
- Objetivo prático: quando alguém reportar uma falha na beta, ter dados.

**Gate M0:** `tsc`, `npm run build`, testes em Wine, fluxos Chromium na demo,
revisão de que nenhuma escrita em disco ocorre em modo `Simulate`.

> **Estado do Gate M0 (27/12/2026, branch local):** `tsc` e `npm run build`
> passam; 103 testes Rust passam nativamente em Windows (zero warnings) e testes
> de `Simulate` provam que nem ficheiros, nem `.reg` nem logs são escritos;
> 27 asserções em fluxos Chromium na demo passaram (17 de M0.1/M0.2 + 10 de
> M0.3/M0.5, zero erros de consola). **Pendentes do gate:** UAC real manual na
> app instalada, correr o teste de `reg.exe` numa consola sem blacklist desse
> binário, e push/MR/release no GitLab.

## M1 — Revo: identidade e raízes

### M1.1 Identidade do programa (M)

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> `inventory.rs` lê `InstallLocation` e `DisplayIcon` e normaliza-os
> (`normalize_install_location`: aspas, expansão `%VAR%`, rejeita relativos/`..`/NUL;
> `normalize_display_icon`: remove sufixo `,0`/`,-N` fora de aspas). `InstalledProgram`
> expõe `install_location` e `display_icon` (camelCase). `residuals.rs` deteta
> `InstallLocationFolder` (só consulta com `removable=false` enquanto instalado) e
> `PublisherFolder` (LocalAppData/Roaming/ProgramData; editores genéricos como
> Microsoft/Google/Mozilla/Adobe são ignorados). Caminhos relativos, vazios ou sob a
> blocklist são rejeitados. Testes: normalização, rejeições, pasta do fabricante,
> consulta enquanto instalado, deduplicação por caminho.

- `inventory.rs`: ler `InstallLocation` e `DisplayIcon`;
  `InstalledProgram.install_location: Option<String>`.
- Detalhes que falham se ignorados: `DisplayIcon` traz `,0` no fim;
  `InstallLocation` pode trazer aspas e `%ProgramFiles%`.
- `residuals.rs`: `ResidualType::InstallLocationFolder` e pasta do fabricante.
- Rejeitar caminhos relativos, vazios ou sob a blocklist.
- Enquanto o programa está instalado, a pasta continua **só para consulta**.

### M1.2 Raízes extra (M)

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> `ResidualRoots` ganhou `program_data`, `local_appdata_programs`, `local_low`,
> `common_files`, `common_files_x86`, `start_menu`, `start_menu_all`, `desktop`;
> novos `ResidualType` (`LocalAppDataProgramsFolder`, `ProgramDataFolder`,
> `LocalLowFolder`, `CommonFilesFolder`, `StartMenuShortcut`, `DesktopShortcut`),
> sempre filhos diretos e atalhos apenas `.lnk`. Novo `core/install_guard.rs`
> (`is_same_or_ancestor` por componentes, `find_protecting_program`): a pasta igual
> ou ascendente da `InstallLocation` de outro programa instalado é excluída na
> deteção e recusada como `Protected` + `DeleteReason::AncestorOfInstalledProgram`
> em `commands/delete.rs` e no worker elevado (`execute_job_with_exclusions`).

- `ResidualRoots` ganha `LOCALAPPDATA\Programs`, `PROGRAMDATA`, `LocalLow`,
  `Common Files`, Menu Iniciar e Ambiente de Trabalho (só `.lnk`).
- Filhos diretos apenas, nunca recursivo.
- Guarda nova: **não apagar pasta ascendente do `InstallLocation` de outro
  programa instalado**. É o que protege `ProgramData` e pastas partilhadas.

## M2 — Revo: fotografia, comparação, forced e traced

### M2.1 Fotografia e comparação (XL) — o núcleo

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> Novo `core/snapshot.rs`: `SnapshotScope` injetável, entradas
> `RegistryKey | RegistryValue | Folder | Shortcut` com `observed_at_ms`, valores
> de registo com `value_data` (≤512 chars) para âncora. Âmbito v1: `HKCU\Software`,
> `HKLM\SOFTWARE`, `HKLM\SOFTWARE\WOW6432Node` excluindo filhos `Classes`,
> `Microsoft`, `Policies`, `RegisteredApplications` (e `WOW6432Node` percorrido como
> raiz própria), mais raízes explícitas `Run`/`RunOnce` (HKCU/HKLM/WOW6432Node) para
> não perder entradas de arranque. Pastas: raízes M1.2 até 3 níveis (dirs + `.lnk`).
> Persistência atómica em `Snapshots\<id>.json`, retenção 10 ficheiros/30 dias (só
> `*.json`). Diff + três filtros em série: ruído (`is_noise_entry`, exceção
> `Run`/`RunOnce`), janela temporal (`DiffFilter`) e âncora obrigatória
> (`anchor_level`: forte → `Probably`, editora → `Related`, sem âncora excluído).
> `RegistryTarget::{Key, Value}` com allowlist item a item (`Uninstall` folha,
> `Run`/`RunOnce`, `HKLM\...\Services\<token>` manual/admin), cópia `.reg`
> obrigatória antes de apagar, `Simulate` sem escrita. `ElevatedJob.registry_targets`
> substitui `registry_keys`; `run_elevated_delete(paths, registryTargets, mode)`.
> Nota: o teste de remoção real de valores `Run` usa um exportador `.reg` injetado
> (sem `reg.exe`); a fotografia/âncora usa chaves sintéticas HKCU e `temp_dir`.
> **Pendente do gate:** medir o orçamento ≤ 6 s num perfil real (não medido em
> Windows real de utilizador; o âmbito é limitado por `MAX_SNAPSHOT_ENTRIES=80k`).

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

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> Novo `core/processes.rs` (ToolHelp + `QueryFullProcessImageNameW`, lógica pura
> `running_under`, nunca mata processos). IPC: `begin_uninstall_snapshot`,
> `list_running_under`, `complete_uninstall_analysis`. UI (`ProgramsScreen.tsx`):
> `confirm` → `snapshot` → (desinstalador oficial, se existir) → `runningApps`
> (lista executáveis com PID e pede para fechar) → `forcedConfirm` (confirmação
> explícita quando não há desinstalador oficial) → `scanning` (segunda fotografia
> + diff + resíduos) → `results` → `DeleteDialog` (remoção confirmada). Sem
> desinstalador oficial a UI diz «resíduos limpos» e nunca «desinstalação
> confirmada». Fluxos Chromium na demo: 25 asserções M1/M2 com zero erros.

- Estados: `snapshot` → `pede para fechar` → `confirmação` → `segunda fotografia`
  → `diff` → `remoção confirmada`.
- Lista executáveis em execução sob o `InstallLocation`. Não mata nada.
- Sem desinstalador oficial, a UI diz "resíduos limpos", **não** "desinstalação
  confirmada".

### M2.3 Traced install (L) — reutiliza M2.1

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> Novo `core/trace.rs`: `TraceProfile` em `Traces\<id>.json` com retenção 10/30d,
> `build_trace_profile`, `find_trace_for`, `candidates_from_trace` (diferença exata,
> sem âncora obrigatória, mas com filtro de ruído/tempo). `run_traced_install` /
> `run_traced_install_with` (fotografia → instalador escolhido pelo utilizador —
> exe/msi/bat/cmd → fotografia → perfil; timeout 600 s). `complete_uninstall_analysis`
> usa o perfil rastreado quando existe (`source: "traced"`). UI: botão «Rastrear
> instalação…» com seletor nativo de ficheiro e aviso de resultado; teste nativo com
> `.bat` sintético que cria uma pasta num âmbito temporário.

A mesma máquina: fotografia → corre o instalador escolhido pelo utilizador →
fotografia → diferença guardada como perfil em
`%LOCALAPPDATA%\Cleanarator\Traces\<id>.json`. Mais tarde, a desinstalação usa
esse perfil em vez de adivinhar. É a assinatura do Revo e sai quase de graça
depois de M2.1.

### M2.4 Desinstalação em lote e ícones (M)

> **Estado (27/12/2026, `feature/m0-trust-foundations`):** implementado.
> `ProgramsScreen.tsx`: seleção múltipla com checkboxes (inclui «selecionar todos
> os visíveis»), botão «Desinstalar selecionados (N)», fila sequencial com estado
> em curso e relatório por programa (também registado no histórico como
> «Desinstalação em lote»). Novo `core/icons.rs`: `SHGetFileInfoW` +
> `GetIconInfo`/`GetDIBits` → PNG RGBA (deflate STORE em Rust puro, sem crates
> novas) → data URL base64; cache em `Icons\<hash>.png`; comando `get_program_icon`;
> sem ícone legível a UI mostra a inicial do nome (cache em memória por caminho).
> `windows-sys` ganhou features `Win32_System_Diagnostics_ToolHelp` e
> `Win32_Graphics_Gdi` (`Cargo.lock` inalterado). Testes: PNG/CRC/estrutura,
> base64 RFC 4648, cache, extração real de `notepad.exe` em Windows.

- Seleção múltipla com fila de desinstalação e relatório por programa.
- Ícones: extrair via `SHGetFileInfo` a partir do `DisplayIcon`, com cache em
  disco. Sem ícone, inicial do nome.

**Gate M2:** validação manual em Windows real de um desinstalar completo, com
comparação entre o que a app propôs e o que o Revo propõe para o mesmo programa.

> **Estado do Gate M2 (27/12/2026, branch local):** código e testes automáticos
> completos — 130 testes Rust nativos (0 falhas, 0 warnings; só falta o teste
> pré-existente de `reg.exe` bloqueado pela Program Blacklist do ambiente) e 52
> asserções Chromium na demo (17 M0.1/M0.2 + 10 M0.3/M0.5 + 25 M1/M2, zero erros de
> consola). **Pendente do gate:** validação manual em Windows real — desinstalar
> completo com UAC real, comparação com o Revo para o mesmo programa e medir a
> fotografia base (≤ 6 s).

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

> **Estado M3 + M4 (27/12/2026, `feature/m0-trust-foundations`):** implementados
> backend e frontend.
>
> - **M3.1:** `core/vhdx.rs` descobre `ext4.vhdx` em `%LOCALAPPDATA%\Packages\*\LocalState\`
>   e discos do Docker Desktop; **nunca apaga** o `.vhdx` — só compacta com
>   `wsl --shutdown` + `Optimize-VHD -Mode Full` (Hyper-V) ou `diskpart`
>   (`attach readonly` → `compact vdisk` → `detach`), por job/resultado atómico e
>   worker headless `--compact-vhdx <job.json>` antes do Tauri/WebView. Nova secção
>   «WSL / Docker» em `DeveloperScreen.tsx` com confirmação, aviso UAC e antes/depois.
> - **M3.2/M3.3:** `CACHE_LOCATIONS` tipada em `core/developer.rs` com `Base`,
>   `CacheImpact` (`Safe`/`Redownload`/`ManualOnly`), `requires_close`,
>   `requires_admin`; 11 novos tipos (Go×2, Composer, Maven, conda, Hugging Face,
>   Ollama, NuGet pacotes, Playwright, Puppeteer, Unity `Library` com guarda de
>   `ProjectVersion.txt`). `ManualOnly` nunca é apagável automaticamente. Idade do
>   artefacto via `scan::tree_stats` → `lastModifiedMs`, mostrada com impacto e
>   aviso de fechar ferramenta nos cartões da UI.
> - **M4.1a:** varrimento paralelo por `std::thread::scope` + cache incremental em
>   `Scans\Cache` assinada por mtime de diretório (fresco) e entradas diretas;
>   `DiskReport.backend/cache_hits/cache_misses`.
> - **M4.1b:** `core/mft.rs` lê `\\.\C:` em bruto quando a raiz é raiz de volume
>   NTFS e há acesso, analisa boot sector/runlist/$MFT/FILE records com fixups e
>   reconstrói a árvore FRN→pai; recai automaticamente para `walk` nos demais
>   casos. A UI indica qual backend foi usado.
> - **M4.2:** `core/scans.rs` guarda `ScanSummary` em `Scans\<id>.json` (20 / 90
>   dias); `list_disk_scans`/`compare_disk_scans` e secção «Comparar scans» com
>   variação total, pastas e ficheiros que cresceram.
> - **M4.3:** `FileTypeCategory` e `DiskReport.by_type` agregados no mesmo
>   varrimento; secção «Tipos de ficheiro» com 10 categorias.
>
> Verificação: `tsc --noEmit` + `npm run build` + `cargo check --all-targets
> --locked` ✅; **149 testes Rust** nativos (0 falhas, 0 warnings; 1 ignorado e 1
> filtrado por `reg.exe` na blacklist) ✅; **85 asserções Chromium na demo**
> (33 M3/M4 + 17 M0.1/M0.2 + 10 M0.3/M0.5 + 25 M1/M2), zero erros de consola ✅.
> `blocklist.rs` e `Cargo.lock` inalterados. **Pendente do gate:** compactação
> real de um `.vhdx` em Windows com admin, e comparação de tempo MFT vs walk num
> volume NTFS real.

## M5 — BleachBit: amplitude

### M5.1 Limpeza por aplicação (L)
Regras declarativas e tipadas em Rust (não JSON solto, para serem testáveis):
Discord, Teams, Slack, Spotify, Steam, Adobe, VS Code (`Cache`, `CachedData`,
logs), browsers com mais profundidade (`Cache2`, `Code Cache`, GPU cache).
Cada regra define caminhos, nível de risco e se exige fechar a app.
Uma regra por PR, com fixture sintética — é assim que se chega a muitas.

> **Estado (28/12/2026, `feature/m5-1-app-cleanup`):** implementado.
> Novo `core/app_cleanup.rs`: tabela `APP_RULES` com 12 regras tipadas
> (Discord, Teams, Slack, Spotify, Steam, Adobe, VS Code e Chrome/Edge/Brave/
> Chromium/Firefox), cada uma com `app_id`, nome de marca, `requires_close`,
> executáveis para listar (nunca matar) e `paths` com base (`developer::Base`
> + nova variante `RoamingAppData`), risco dedicado `AppRuleRisk { Cache,
> Review }` e âmbito `Fixed | Chromium | Firefox` (perfis `Default` +
> `Profile N` / `Profiles\*` enumerados de forma declarada). A análise só
> reporta pastas **existentes** (medição via `scan::tree_stats`, idade
> incluída), marca `protected`/`excluded` e nunca falha globalmente. IPC:
> `analyze_app_cleanup` (só leitura, exclusões do Rust) e
> `list_app_processes` (id validado contra a tabela; `Err("unknownApp")`);
> a remoção reutiliza `delete_items` com `DeleteMode` — nenhum caminho
> paralelo. UI: vista nova «Limpeza por aplicação» (decisão: vista própria em
> vez de secção em `SystemCleanupScreen`, para não interferir na store
> transversal de seleção) com cartões por app, badges de risco/idade, aviso
> «Fecha a app» com executáveis em execução (`processes::running_by_name`,
> só listagem) e o `DeleteDialog` transversal (Reciclagem por predefinição,
> nada pré-selecionado). Demo completa (`appCleanup`/`appProcesses` —
> invariante 8) e textos PT-PT só em `messages.ts`. Testes: 7 novos (fixture
> sintética em `temp_dir`: só pastas existentes, risco/requires_close, perfis
> Chromium/Firefox, blocklist/exclusões, exclusão bloqueia remoção, simulação
> não muta, forma camelCase, integridade da tabela). Verificação: `tsc`,
> `npm run build`, **156 testes Rust** (0 falhas, 0 warnings; 1 ignorado e 1
> filtrado por `reg.exe` na blacklist), `cargo check --all-targets --locked`
> limpo e 24 asserções de texto/DOM via CDP headless na demo (zero erros de
> consola). `blocklist.rs` e `Cargo.lock` inalterados. **Pendente do gate:**
> validação manual em Windows real (caches reais de Discord/Chrome/VS Code e
> fecho real de app antes de limpar).

### M5.2 Agendamento (M)

> **Estado (28/12/2026, `feature/m5-2-scheduling`):** implementado base.
> `core/scheduler.rs` + comando `commands/scheduler.rs` + IPC/frontend.
> Perfil em `settings.json` (aditivo, `schema_version` 1) com opt-in explícito
> (`enabled=false` por defeito). A tarefa `CleanaratorAutoCleanup` é criada/atualizada
> via `schtasks.exe` sem `/RU`/`/RP`/`/RL HIGHEST` (corre como utilizador normal, sem
> elevação/password). Desativar remove a tarefa antes de persistir o estado desligado.
> Worker headless `--auto --profile default` analisa categorias seguras (temporários do
> utilizador, caches de navegadores, reciclagem — sem categorias admin), passa todos os
> itens por `delete_items` (revalida blocklist+exclusões por item) e grava relatório JSON
> atómico em `%LOCALAPPDATA%\Cleanarator\Reports` (retenção 20/90 dias). "Executar agora"
> lança o worker sem elevação e espera com timeout sem matar o processo. UI em Definições
> > Agendamento mostra opt-in, frequência/hora/categorias/modo, estado da tarefa, próxima
> execução (best-effort) e resumo do último relatório (inclui falhas/motivos).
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
- **i18n**: strings PT inline das vistas, diálogos e stores pré-M1 já movidas
  para `src/i18n/messages.ts` (mantêm-se as tabelas centralizadas `navigation.ts`
  e os nomes de marcas em `toolNames`).
- **Acessibilidade**: foco gerido em cada diálogo novo, `aria-live` no progresso.
- **Testes**: cada analisador novo com fixture sintética em Wine; fluxos
  Chromium na demo por milestone.
- **Docs**: README e AGENTS atualizados em cada milestone; changelog por release.

## Riscos globais

1. **App instalada ainda não validada ponta-a-ponta em Windows real** — os
   testes Rust passam a correr nativamente em Windows (além de Wine), mas falta
   o checklist manual da app (instalação, WebView2, UAC real, desinstalação).
   Mitigação: checklist manual no fim de cada milestone, não só em M6.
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
(nativo em Windows e/ou em Wine; o teste que chama `reg.exe` exige `reg.exe` fora
de blacklist de programas) · fluxos Chromium na demo · textos só em `messages.ts`
· demo atualizada · blocklist inalterada · README/AGENTS atualizados · checklist
manual em Windows · commit, MR e release.
