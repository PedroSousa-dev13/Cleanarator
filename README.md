# Cleanarator · 0.2.0-beta.10

O Cleanarator ajuda-te a descobrir o que ocupa espaço no Windows e a escolher o que queres remover. Reúne a desinstalação guiada, a limpeza do sistema, a comparação de caches de desenvolvimento e um mapa interativo do disco com limpeza direta. A interface está em português de Portugal.

**[Descarregar beta.10 para Windows x64 (GitHub)](https://github.com/PedroSousa-dev13/Cleanarator/releases/tag/v0.2.0-beta.10)** · [GitLab](https://gitlab.com/pedrosousa-dev13/pessoal/cleanarator/-/releases/v0.2.0-beta.10) · [Todas as releases](https://github.com/PedroSousa-dev13/Cleanarator/releases)

## Instalar a beta

Na página da release `v0.2.0-beta.10`, em **Assets**, escolhe **um** destes instaladores (mais o `SHA256SUMS.txt`):

- `Cleanarator_0.2.0-beta.10_x64-setup.exe` (NSIS)
- `Cleanarator_0.2.0-beta.10_x64_pt-PT.msi` (MSI)

Os instaladores são compilados nativamente no Windows pela pipeline do GitLab a partir de uma tag protegida, mas **não têm assinatura digital** — o Windows SmartScreen pode mostrar um aviso. Recomenda-se testar primeiro numa máquina virtual.

1. Descarrega o instalador e o `SHA256SUMS.txt`. Não precisas do Node.js nem do Rust. O WebView2 é necessário e a instalação pode precisar de acesso à Internet.
2. Na pasta de transferências, abre o PowerShell e compara o hash com o valor em `SHA256SUMS.txt`:

   ```powershell
   (Get-FileHash .\Cleanarator_0.2.0-beta.10_x64-setup.exe -Algorithm SHA256).Hash.ToLower()
   ```

3. Se não coincidir, não executes o instalador. Se coincidir, abre-o e segue o assistente.

![Painel do Cleanarator](docs/screenshots/overview.png)

_As capturas mostram a demonstração no navegador, com dados fictícios. A aplicação Windows trabalha com os teus ficheiros e programas reais._

## Mapa dos menus

Usa **Ctrl + K** para pesquisar os 24 destinos. Por exemplo, escreve `Cargo`, `wsl` ou `CSV` e prime **Enter** para abrir o primeiro resultado. A pesquisa não inicia uma limpeza.

| Menu | Vistas | O que podes fazer |
| --- | --- | --- |
| Visão geral | Painel | Atualizar a análise do sistema, consultar o espaço livre e abrir operações recentes. |
| Desinstalador | Instalados · Por tamanho · Por data | Pesquisar por nome, editora ou versão e iniciar o desinstalador oficial. Enquanto o programa estiver instalado, os resíduos são apenas para consulta. Suporta seleção múltipla com desinstalação em lote e relatório por programa, ícones reais (com inicial como alternativa), rastreio de instalações e limpeza forçada por fotografia/comparação quando não há desinstalador oficial. |
| Limpeza do sistema | Todas · Temporários · Navegadores · Reciclagem · Windows | Rever categorias e ficheiros. A categoria Reciclagem começa desmarcada e a remoção predefinida move ficheiros para a Reciclagem. Temporários do Windows e Windows Update mostram «Requer administrador» e são removidos num único lote UAC (ou nas definições de armazenamento do Windows). |
| Limpeza por aplicação | Aplicações | Rever as caches conhecidas de Discord, Teams, Slack, Spotify, Steam, Adobe, VS Code, Chrome, Edge, Brave, Chromium e Firefox, com badge de risco e idade de cada pasta. Fecha as apps antes de limpar (o Cleanarator lista os executáveis em execução, nunca os fecha). Nada começa selecionado. |
| Análise de disco | Mapa de pastas · Maiores ficheiros · Tipos de ficheiro · Comparar scans | Explorar os blocos de uma unidade ou pasta, selecionar pastas/ficheiros para limpar com confirmação, localizar os 100 maiores ficheiros, ver a agregação por tipo e comparar dois varrimentos guardados. A análise pode ser cancelada. |
| Developer | Caches globais · Projetos · Docker · WSL / Docker | Comparar o espaço ocupado por ferramenta ou projeto, rever imagens órfãs, build cache e volumes, e compactar discos virtuais WSL2/Docker Desktop sem os apagar. |
| Histórico | Relatório · Detalhes | Consultar falhas, caminhos e espaço libertado por item ou exportar em CSV. |
| Definições | Geral · Privacidade · Exclusões · Agendamento | Escolher o tema, a análise ao iniciar, a conservação do histórico, exportar diagnóstico para suporte, gerir caminhos/chaves excluídos, programar uma limpeza automática segura (opt-in) e ativar opcionalmente a criação de pontos de restauro antes de operações grandes. |

| Desinstalador | Limpeza do sistema | Análise de disco |
| --- | --- | --- |
| [![Programas instalados](docs/screenshots/programs.png)](docs/screenshots/programs.png) | [![Categorias de limpeza](docs/screenshots/cleanup.png)](docs/screenshots/cleanup.png) | [![Mapa de utilização do disco](docs/screenshots/disk.png)](docs/screenshots/disk.png) |

## Developer: onde está o espaço ocupado?

- **Caches globais:** seleciona **Analisar caches globais** para comparar Rust/Cargo, npm, pnpm, Yarn, pip, uv, Poetry, Bun, Deno, Gradle, NuGet, Go, Composer, Maven, conda, VS Code (`CachedData` e `Cache`, nunca `User`), vcpkg, Conan v1/v2, CMake, node-gyp, Docker buildx, Android build-cache, Playwright, Puppeteer, pacotes NuGet e modelos Hugging Face/Ollama (estes dois últimos só para consulta). Cada artefacto mostra o impacto («Reconstruível», «Requer novo download» ou «Remoção manual»), a idade da última modificação e se exige fechar a ferramenta. A análise limita-se a localizações conhecidas e cache regenerável — nunca a `bin`, credenciais ou configurações — e respeita as variáveis de ambiente de cada ferramenta quando existem. Para o Cargo, mede `registry\cache` e `registry\src` em `CARGO_HOME` (por defeito, `%USERPROFILE%\.cargo`), sem incluir os executáveis nem as credenciais.
- **Projetos:** escolhe as pastas de trabalho e seleciona **Analisar projetos**. A pesquisa desce até oito níveis e agrupa por pasta de projeto os artefactos como `target`, `node_modules`, `.next\cache`, `__pycache__` e `Library` do Unity. Uma pasta `target` sem sinais de compilação Cargo fica apenas para consulta. O painel **Sugestões de raízes** deteta pastas de projeto comuns existentes (por exemplo `Documents\GitHub`, `source`, `Projetos`) e só as adiciona com clique explícito em **Adicionar**; nenhuma raiz vem pré-selecionada.
- **Docker:** sem escolher uma pasta, apresenta quatro blocos (`Images`, `Containers`, `Local Volumes`, `Build Cache`) com tamanho ocupado e espaço recuperável via `docker system df` / `docker system df -v`, e lista entradas de build cache via `docker buildx du` (com fallback para `docker builder du`). A limpeza de imagens órfãs e de entradas de build cache confirmadas por ID passa pelo diálogo de confirmação e respeita `Simular` (sem escrita). **Nunca** corre `docker system prune -a` nem `docker volume rm` automáticos: os volumes continuam apenas para consulta e remoção manual.
- **WSL / Docker (M3.1 / WP4):** localiza os ficheiros `ext4.vhdx` das distribuições WSL2 pelo registo `HKCU\...\Lxss` (com `wsl -l -v` para nome/estado da distro e `wsl --version` para detetar `--set-sparse`) e o disco do Docker Desktop. **Nunca apaga o `.vhdx`**: só o compacta, mediante confirmação e um único aviso UAC, com `fstrim -a` dentro da distro quando aplicável, `wsl --shutdown` + `Optimize-VHD -Mode Full` quando o Hyper-V existe, ou `diskpart` em modo `readonly`, e ainda a opção `wsl --manage <distro> --set-sparse true` quando suportada. A UI avisa explicitamente que `wsl --shutdown` para **todas** as distribuições WSL e mostra o tamanho antes/depois e o espaço recuperado.

![Comparação das caches globais com a discriminação dos dados do Cargo](docs/screenshots/developer.png)

Os valores são estimativas, não uma garantia de espaço recuperável. No Developer, nada começa selecionado. Fecha as ferramentas em utilização, expande cada grupo e verifica os caminhos antes de escolher **Rever seleção**. Limpar estas pastas pode obrigar a descarregar dependências ou a recompilar projetos.

## Segurança e recuperação

_Nota: tudo o que está descrito nesta secção (Reciclagem/Simular/Permanente, elevação por ação, exclusões, diagnóstico exportável e M1–M6.1, incluindo limpeza direta no mapa de disco, limpeza por aplicação, agendamento e ponto de restauro opcional) está incluído na beta.10._

Na branch atual, o diálogo de confirmação oferece três modos de remoção:

- **Reciclagem (predefinição):** move os ficheiros para a Reciclagem. O relatório distingue o que foi reciclado do espaço realmente libertado: **o espaço só é libertado ao esvaziar a Reciclagem**. Se um volume não tiver lixeira (ex.: rede) ou o Windows não conseguir reciclar um item, esse item é eliminado permanentemente por fallback explícito, indicado com motivo no relatório. Itens que já estão na Reciclagem (a categoria «Reciclagem») são apagados permanentemente — esvaziar a lixeira é irreversível. Chaves de registo e imagens Docker não vão para a Reciclagem.
- **Simular:** corre toda a validação da blocklist e medição sem apagar, alterar o registo ou escrever ficheiros de cópia.
- **Permanente:** exige marcar uma checkbox de confirmação extra antes de o botão de apagar ficar disponível.

A remoção de grandes lotes (dezenas de milhares de ficheiros) usa lotes de Reciclagem com uma única operação do Shell por lote e remoção Permanente em paralelo com um número limitado de threads: todas as validações de segurança (blocklist, exclusões e guarda de programas instalados) continuam a correr no Rust por item, e o progresso é atualizado sem inundar a interface com eventos.

A aplicação corre como utilizador normal. Ações que exigem administrador (como os temporários do Windows, Windows Update e resíduos em Program Files ou HKLM) são marcadas **antes** da confirmação com «Requer administrador» e executadas num único relançamento elevado agrupado (um só aviso do UAC). Se cancelares o UAC ou o lote exceder o tempo limite, os itens recebem um estado próprio — nunca são tratados como erro genérico nem apagados parcialmente em silêncio. A blocklist de caminhos protegidos aplica-se em todas as remoções, incluindo no processo elevado.

O histórico não é uma cópia de segurança: por predefinição, dura uma sessão. Em **Definições → Privacidade**, podes guardar os últimos 20 relatórios nas definições locais, ou desativar a opção para os apagar.

**Definições persistentes e exclusões (M0.3):** tema, análise automática ao iniciar, conservação/histórico e pastas escolhidas no Developer ficam guardados em `%APPDATA%\Cleanarator\settings.json` (migração única a partir do `localStorage` na primeira execução após atualizar). Se o ficheiro estiver corrompido ou com uma versão de esquema desconhecida, é posto em quarentena `.bak` (sem apagar `.bak` anteriores) e a app arranca com os valores predefinidos. Em **Definições → Exclusões** podes adicionar pastas, ficheiros ou chaves `HKCU`/`HKLM` que **nunca** são removidas: a verificação corre no Rust antes de qualquer remoção (inclusive no processo elevado e em modo Simular), recusando com motivo `Excluído nas definições` qualquer item excluído que chegue na lista confirmada.

**Diagnóstico exportável (M0.5):** operações reais de remoção geram linhas JSONL append-only em `%LOCALAPPDATA%\Cleanarator\logs\<ano-mês>.jsonl` com contagens, bytes e motivos tipados — sem caminhos pessoais nos logs — e rotação automática a 30 dias. Em modo **Simular** não é escrito log. O botão **Exportar diagnóstico…** em **Definições → Privacidade** grava um `.zip` com esses logs, `diagnostico.json` (versão do Cleanarator e build do Windows) pronto a anexar a um pedido de suporte.

Antes de remover uma chave residual do Registo, o Cleanarator exporta-a para `%LOCALAPPDATA%\Cleanarator\Registo`. Se a exportação falhar, mantém a chave. Para a repor, consulta o caminho no Histórico, verifica o conteúdo do `.reg` e usa **Ficheiro → Importar** no Editor de Registo. A cópia é independente do histórico e não repõe programas nem ficheiros.

**Desinstalação com identidade e raízes extra (M1.1/M1.2):** o inventário lê também `InstallLocation` e `DisplayIcon` (limpa aspas, `%VAR%` e o sufixo `,0`). A deteção de resíduos cobre agora `AppData\Local\Programs`, `ProgramData`, `AppData\LocalLow`, `Common Files`, Menu Iniciar e Ambiente de Trabalho (atalhos `.lnk`, filhos diretos), a própria pasta de instalação (só consulta enquanto o programa está instalado) e a pasta do fabricante em LocalAppData/Roaming/ProgramData (editores genéricos/partilhados como Microsoft, Google, Mozilla ou Adobe são ignorados). **Guarda de ascendência:** nunca é apagada uma pasta igual ou ascendente da `InstallLocation` de outro programa instalado — aplicada na deteção, em qualquer remoção de ficheiros e no processo elevado.

**Fotografia, comparação, limpeza forçada e rastreio (M2.1–M2.3):** ao desinstalar, o Cleanarator tira uma fotografia do sistema (registo `HKCU\Software`, `HKLM\SOFTWARE`, `HKLM\SOFTWARE\WOW6432Node` — excluindo `Classes`, `Microsoft`, `Policies`, `RegisteredApplications` — mais `Run`/`RunOnce`; pastas até 3 níveis), corre o desinstalador oficial (ou pede para fechares o programa, listando os executáveis em execução sob a pasta de instalação — nunca fecha processos), tira uma segunda fotografia e compara. Os candidatos passam por três filtros em série: ruído (`Temp`, `Cache`, `Crashpad`, `logs`, `Packages`, `Microsoft\Windows\*`, atualizadores), janela temporal e âncora obrigatória (nome, editora ou `InstallLocation`). O resultado é agrupado em «Provavelmente desta aplicação» e «Relacionado — verifica antes de apagar», e a decisão é sempre tua. Sem desinstalador oficial, o fluxo é a **limpeza forçada** e a UI diz «resíduos limpos», nunca «desinstalação confirmada». O botão **Rastrear instalação…** grava um perfil em `%LOCALAPPDATA%\Cleanarator\Traces\<id>.json` (fotografia → instalador escolhido por ti → fotografia → diferença) que a desinstalação seguinte desse programa usa em vez de adivinhar. As fotografias ficam em `%LOCALAPPDATA%\Cleanarator\Snapshots\<id>.json` (retenção 10 ficheiros / 30 dias). Valores de registo em `Run`/`RunOnce` são removidos sempre com cópia `.reg` obrigatória; `HKLM\SYSTEM\CurrentControlSet\Services\<token>` aparece marcado como remoção manual (exige administrador).

**Desinstalação em lote e ícones (M2.4):** seleciona vários programas com as checkboxes, usa **Desinstalar selecionados (N)** e acompanha a fila sequencial com relatório por programa (também guardado no Histórico como «Desinstalação em lote»). Os ícones são extraídos de `DisplayIcon` via `SHGetFileInfo` e guardados em cache em `%LOCALAPPDATA%\Cleanarator\Icons`; quando não há ícone legível, a tabela mostra a inicial do nome.

**Limpeza a partir do mapa de disco:** no **Mapa de pastas** e em **Maiores ficheiros** podes marcar pastas ou ficheiros (pela checkbox da linha ou pelo canto superior direito de cada bloco do treemap; clicar no bloco continua a abrir a pasta) e carregar em **Limpar selecionados (N)…**. Nada começa selecionado e a raiz que estás a analisar nunca é oferecida para remoção. O botão abre o mesmo diálogo de confirmação transversal, agrupado por pasta de origem, com **Reciclagem por predefinição**, **Simular** e **Permanente** (exige checkbox extra). Itens bloqueados pela blocklist ou nas tuas exclusões aparecem desativados no próprio mapa (o Rust marca `protected`/`excluded` em `ScannedItem` com `Blocklist::windows_default()` e `ExclusionList`); após fechar o diálogo, a pasta atual é analisada novamente para refletir o resultado.

**Análise de disco rápida, tipos e comparação (M4.1–M4.3):** o varrimento de topo corre em paralelo por threads e reutiliza uma cache incremental em `%LOCALAPPDATA%\Cleanarator\Scans\Cache` (a UI mostra «Varrimento por pastas», «Varrimento MFT (NTFS, administrador)» ou «Cache de análise anterior (sem re-varrimento)» e quantas pastas vieram da cache). A partir da beta.10 a cache guarda também os resumos das subpastas relevantes: ao abrir uma pasta depois de analisar uma pasta ascendente, o mapa é reconstruído a partir da cache após validar apenas as entradas diretas (mtime + assinatura), sem voltar a percorrer a subárvore; se algo mudou, a pasta é analisada normalmente. Abrir uma pasta a partir da cache não cria um novo resumo em «Comparar scans». Quando a raiz é a raiz de um volume NTFS e há acesso de administrador, o núcleo lê a `$MFT` em bruto (`\\.\C:`) e reconstrói a árvore por FRN; nos restantes casos recai automaticamente para o varrimento por pastas. A mesma passagem agrega **Tipos de ficheiro** (vídeo, imagens, ISOs, arquivos, dumps de memória, áudio, documentos, código, executáveis, outros). Cada análise guarda um resumo em `%LOCALAPPDATA%\Cleanarator\Scans\<id>.json` (retenção 20 ficheiros / 90 dias) e a vista **Comparar scans** mostra o que cresceu entre dois resumos (pastas e ficheiros, antes/agora/variação). A análise corre em segundo plano: podes mudar de página e voltar sem a cancelar — só o botão **Cancelar** (ou iniciar uma nova análise) interrompe o varrimento em curso.

**Análises em paralelo e Developer completo (beta.10):** a limpeza do sistema mede as cinco categorias em paralelo e o Developer mede as caches globais e as raízes de projetos escolhidas em paralelo, com um número limitado de threads e a ordem dos resultados inalterada. A beta.10 acrescenta as caches predefinidas e as sugestões opcionais de raízes (WP3), o resumo de quatro blocos do Docker com build cache confirmado por ID e a descoberta/compactação WSL via `Lxss`, `fstrim` e `--set-sparse` (WP4); continuam válidas todas as guardas: `.vhdx` nunca é apagado, volumes Docker nunca são removidos automaticamente e `Simular` nunca escreve nem invoca CLI de mutação.

**Limpeza por aplicação (M5.1):** a vista **Limpeza por aplicação** mede as pastas de cache conhecidas de Discord, Microsoft Teams, Slack, Spotify, Steam, Adobe (Media Cache), VS Code (`Cache`, `CachedData`, `logs`) e dos browsers Chrome, Edge, Brave, Chromium e Firefox — estes últimos com mais profundidade (`Cache`, `Code Cache`, `GPUCache` por perfil no Chromium; `cache2` no Firefox). As regras são declarativas e tipadas no núcleo: cada pasta tem um nível de risco («Cache» ou «Revise antes de apagar», para pastas que podem conter dados para além de cache) e a análise só reporta pastas que **existem**, com tamanho e idade. As apps que bloqueiam ficheiros mostram «Fecha a app» e listam os executáveis em execução — o Cleanarator nunca fecha processos. Nada começa selecionado; a confirmação é o diálogo transversal de sempre (Reciclagem por predefinição, Simular ou Permanente com checkbox extra), com as exclusões do Rust a recusarem itens protegidos mesmo na lista confirmada.

**Agendamento (M5.2):** em **Definições → Agendamento** podes ativar (opt-in, desligado por defeito) uma limpeza automática diária ou semanal, com hora, categorias seguras (temporários do utilizador, caches de navegadores e Reciclagem) e modo Reciclagem ou Permanente. O Cleanarator regista a tarefa `CleanaratorAutoCleanup` no Programador de Tarefas do Windows para o utilizador atual, **sem elevação nem palavra-passe**, e o worker headless (`--auto --profile default`) revalida cada item no Rust (blocklist + exclusões) e grava um relatório JSON em `%LOCALAPPDATA%\Cleanarator\Reports` (retenção 20 ficheiros / 90 dias). «Executar agora» corre o mesmo worker sem elevação, com timeout que nunca mata o processo.

**Ponto de restauro antes de operações grandes (M6.1):** opção desligada por defeito em **Definições → Geral**. Quando ativada, o Cleanarator verifica a Proteção do Sistema e, antes de lotes grandes (mais de 50 itens ou mais de 1 GB, limiares configuráveis) ou desinstalações em lote, cria um ponto de restauro do Windows no **mesmo job elevado** (um único aviso UAC), sem bloquear a operação confirmada se o Windows recusar. O diálogo mostra o estado tipado do ponto de restauro e a UI indica claramente quando a Proteção do Sistema está desativada. Em **Simular** nunca é criado ponto de restauro.

## Testar no Windows a partir do código-fonte

Instala o Node.js 24 LTS, o Rust estável com a cadeia de ferramentas MSVC, o Microsoft Edge WebView2 Runtime e o Visual Studio Build Tools com **Desenvolvimento para ambiente de trabalho com C++** e o SDK do Windows. Na raiz do projeto, abre o PowerShell e executa:

```powershell
npm ci
npm run tauri dev
```

Começa pela análise de uma pasta de teste. O modo predefinido é **Reciclagem**; a **eliminação permanente** (disponível mediante confirmação extra) remove de forma irreversível o conteúdo das pastas selecionadas, e o modo **Simular** não toca em nada. Revê os caminhos antes de confirmar. Para testar remoções, usa uma máquina virtual ou dados dispensáveis.

Para gerar o instalador localmente:

```powershell
npm run tauri build -- --bundles nsis
```

O instalador fica em `src-tauri/target/release/bundle/nsis/` após uma compilação bem-sucedida.

## Demonstração no navegador

Depois de `npm ci`, executa `npm run dev` e abre `http://localhost:1420`. A demonstração simula as operações em memória e não modifica os programas ou ficheiros do computador. Recarrega a página para repor os dados de exemplo.

## Desenvolvimento

O frontend usa React, TypeScript, Vite e Zustand. A aplicação nativa usa Tauri 2 e Rust. Os comandos em `src-tauri/src/commands/` ligam a interface à lógica de análise e validação em `src-tauri/src/core/`.

```powershell
npx tsc --noEmit
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

Os testes Rust correm nativamente no Windows (e também em Wine). O teste de aceitação das cópias de registo usa `reg.exe export`/`import` numa chave sintética temporária em HKCU: se tiveres `reg.exe` numa lista de bloqueio de programas (por exemplo no Security Center de uma ferramenta de agentes), desbloqueia-o nessa ferramenta ou corre o comando diretamente na consola Windows. A linha de comando `--elevated-job <ficheiro>` do executável é interna da elevação por ação (worker headless) — não a uses manualmente.

## Distribuição

No Windows x64, `./scripts/windows-release.ps1` instala as dependências do projeto, corre os testes e gera os instaladores EXE e MSI e o ficheiro `SHA256SUMS.txt` em `installers/`. Usa uma pasta de trabalho limpa.

No GitLab, uma execução manual em **Build → Pipelines** gera os artefactos sem publicar. A publicação automática exige uma tag **protegida** no formato `vX.Y.Z-beta.N`, criada por push, e um runner Windows disponível. Antes de criar essa tag, sincroniza as versões de npm, Cargo e Tauri e define `bundle.windows.wix.version` como `X.Y.Z.N`. Sem uma regra de proteção para a tag, não há publicação automática.
