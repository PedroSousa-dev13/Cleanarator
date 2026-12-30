# Cleanarator · 1.0.0

O Cleanarator ajuda-te a descobrir o que ocupa espaço no Windows e a escolher o que queres remover. Reúne a desinstalação guiada, a limpeza do sistema, a comparação de caches de desenvolvimento e um mapa interativo do disco com limpeza direta. A interface está em português de Portugal.

**[Descarregar 1.0.0 para Windows x64 (GitHub)](https://github.com/PedroSousa-dev13/Cleanarator/releases/tag/v1.0.0)** · [Todas as releases](https://github.com/PedroSousa-dev13/Cleanarator/releases) · [Espelho no GitLab](https://gitlab.com/pedrosousa-dev13/pessoal/cleanarator/-/releases)

## Instalação no Windows x64

Na página da release `v1.0.0`, em **Assets**, escolhe **um** dos instaladores da mesma versão que o ficheiro `SHA256SUMS.txt`.

- `Cleanarator_1.0.0_x64-setup.exe` (NSIS)
- `Cleanarator_1.0.0_x64_pt-PT.msi` (MSI)

Os instaladores não têm assinatura digital. O Windows SmartScreen pode mostrar um aviso. Testa primeiro numa máquina virtual com ficheiros descartáveis.

1. Descarrega o instalador e o `SHA256SUMS.txt`. Não precisas do Node.js nem do Rust. O WebView2 é necessário e a instalação pode precisar de acesso à Internet.
2. Na pasta de transferências, abre o PowerShell e compara o hash com o valor em `SHA256SUMS.txt`:

   ```powershell
   (Get-FileHash .\Cleanarator_1.0.0_x64-setup.exe -Algorithm SHA256).Hash.ToLower()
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

- **Caches globais** — Compara as caches de Cargo, npm, npx, pnpm, Yarn, pip, uv, Poetry, Bun, Deno, Gradle, NuGet, Go, Composer, Maven, conda, VS Code, vcpkg, Conan, CMake, node-gyp, Docker buildx, Android, Electron, electron-builder, Cypress, Playwright e Puppeteer. Os modelos Hugging Face e Ollama ficam apenas para consulta. Cada resultado indica o impacto, a idade e se deves fechar a ferramenta. A análise do VS Code limita-se a `CachedData`, `Cache`, `Code Cache` e `GPUCache`. A do Cargo mede `registry\cache` e `registry\src`.
- **Projetos** — Escolhe as pastas de trabalho e seleciona **Analisar projetos**. A pesquisa desce até oito níveis e agrupa por projeto `target`, `node_modules`, `.next\cache`, `.angular\cache`, `.turbo\cache`, `.parcel-cache`, `__pycache__`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache` e `Library` do Unity. A deteção de `obj` em .NET exige um projeto associado e `project.assets.json`. A deteção de `build` em Gradle exige o ficheiro de compilação e sinais de resultados gerados. Uma pasta `target` sem sinais de compilação Cargo fica apenas para consulta.
- **Sugestões de raízes** — Apresenta apenas pastas existentes, como `Documents\GitHub`, `Documents\GitLab`, `Projetos`, `source`, `AndroidStudioProjects` e `IdeaProjects`. Só analisa raízes que escolhas adicionar.
- **Docker:** sem escolher uma pasta, apresenta quatro blocos (`Images`, `Containers`, `Local Volumes`, `Build Cache`) com tamanho ocupado e espaço recuperável via `docker system df` / `docker system df -v`, e lista entradas de build cache via `docker buildx du` (com fallback para `docker builder du`). A limpeza de imagens órfãs e de entradas de build cache confirmadas por ID passa pelo diálogo de confirmação e respeita `Simular` (sem escrita). **Nunca** corre `docker system prune -a` nem `docker volume rm` automáticos: os volumes continuam apenas para consulta e remoção manual.
- **WSL / Docker (M3.1 / WP4):** localiza os ficheiros `ext4.vhdx` das distribuições WSL2 pelo registo `HKCU\...\Lxss` (com `wsl -l -v` para nome/estado da distro e `wsl --version` para detetar `--set-sparse`) e o disco do Docker Desktop. **Nunca apaga o `.vhdx`**: só o compacta, mediante confirmação e um único aviso UAC, com `fstrim -a` dentro da distro quando aplicável, `wsl --shutdown` + `Optimize-VHD -Mode Full` quando o Hyper-V existe, ou `diskpart` em modo `readonly`, e ainda a opção `wsl --manage <distro> --set-sparse true` quando suportada. A UI avisa explicitamente que `wsl --shutdown` para **todas** as distribuições WSL e mostra o tamanho antes/depois e o espaço recuperado.

![Comparação das caches globais com a discriminação dos dados do Cargo](docs/screenshots/developer.png)

Os valores são estimativas, não uma garantia de espaço recuperável. No Developer, nada começa selecionado. Fecha as ferramentas em utilização, expande cada grupo e verifica os caminhos antes de escolher **Rever seleção**. Limpar estas pastas pode obrigar a descarregar dependências ou a recompilar projetos.

## Segurança e recuperação

O diálogo oferece três modos de remoção.

- **Reciclagem** é o modo predefinido. A aplicação pede ao Windows que recicle cada alvo e recusa a operação quando o sistema indica que o vai apagar diretamente. Se a Reciclagem estiver indisponível, a aplicação comunica a falha sem repetir a operação em modo Permanente. O relatório distingue os itens reciclados do espaço efetivamente libertado. **Esvaziar a Reciclagem exige o modo Permanente.** As chaves de registo e as imagens Docker têm operações próprias, sem possibilidade de reciclagem.
- **Simular:** corre toda a validação da blocklist e medição sem apagar, alterar o registo ou escrever ficheiros de cópia.
- **Permanente:** exige marcar uma checkbox de confirmação extra antes de o botão de apagar ficar disponível.

A Reciclagem processa até 256 itens por operação do Windows. A remoção permanente usa um conjunto limitado de tarefas em paralelo. O Rust revalida cada caminho, as exclusões e a proteção de programas instalados. Selecionar uma pasta que contenha um ficheiro excluído também bloqueia a remoção dessa pasta. As listas grandes de limpeza do sistema, confirmação e relatório mostram até 200 linhas de cada vez e mantêm a seleção entre páginas.

A aplicação corre como utilizador normal. Ações que exigem administrador (como os temporários do Windows, Windows Update e resíduos em Program Files ou HKLM) são marcadas **antes** da confirmação com «Requer administrador» e executadas num único relançamento elevado agrupado (um só aviso do UAC). Se cancelares o UAC ou o lote exceder o tempo limite, os itens recebem um estado próprio — nunca são tratados como erro genérico nem apagados parcialmente em silêncio. A blocklist de caminhos protegidos aplica-se em todas as remoções, incluindo no processo elevado.

O histórico não é uma cópia de segurança: por predefinição, dura uma sessão. Em **Definições → Privacidade**, podes guardar os últimos 20 relatórios nas definições locais, ou desativar a opção para os apagar.

**Definições persistentes e exclusões (M0.3):** tema, análise automática ao iniciar, conservação/histórico e pastas escolhidas no Developer ficam guardados em `%APPDATA%\Cleanarator\settings.json` (migração única a partir do `localStorage` na primeira execução após atualizar). Se o ficheiro estiver corrompido ou com uma versão de esquema desconhecida, é posto em quarentena `.bak` (sem apagar `.bak` anteriores) e a app arranca com os valores predefinidos. Em **Definições → Exclusões** podes adicionar pastas, ficheiros ou chaves `HKCU`/`HKLM` que **nunca** são removidas: a verificação corre no Rust antes de qualquer remoção (inclusive no processo elevado e em modo Simular), recusando com motivo `Excluído nas definições` qualquer item excluído que chegue na lista confirmada.

**Diagnóstico exportável (M0.5):** operações reais de remoção geram linhas JSONL append-only em `%LOCALAPPDATA%\Cleanarator\logs\<ano-mês>.jsonl` com contagens, bytes e motivos tipados — sem caminhos pessoais nos logs — e rotação automática a 30 dias. Em modo **Simular** não é escrito log. O botão **Exportar diagnóstico…** em **Definições → Privacidade** grava um `.zip` com esses logs, `diagnostico.json` (versão do Cleanarator e build do Windows) pronto a anexar a um pedido de suporte.

Antes de remover uma chave residual do Registo, o Cleanarator exporta-a para `%LOCALAPPDATA%\Cleanarator\Registo`. Se a exportação falhar, mantém a chave. Para a repor, consulta o caminho no Histórico, verifica o conteúdo do `.reg` e usa **Ficheiro → Importar** no Editor de Registo. A cópia é independente do histórico e não repõe programas nem ficheiros.

**Desinstalação com identidade e raízes extra (M1.1/M1.2):** o inventário lê também `InstallLocation` e `DisplayIcon` (limpa aspas, `%VAR%` e o sufixo `,0`). A deteção de resíduos cobre agora `AppData\Local\Programs`, `ProgramData`, `AppData\LocalLow`, `Common Files`, Menu Iniciar e Ambiente de Trabalho (atalhos `.lnk`, filhos diretos), a própria pasta de instalação (só consulta enquanto o programa está instalado) e a pasta do fabricante em LocalAppData/Roaming/ProgramData (editores genéricos/partilhados como Microsoft, Google, Mozilla ou Adobe são ignorados). **Guarda de ascendência:** nunca é apagada uma pasta igual ou ascendente da `InstallLocation` de outro programa instalado — aplicada na deteção, em qualquer remoção de ficheiros e no processo elevado.

**Fotografia, comparação, limpeza forçada e rastreio (M2.1–M2.3):** ao desinstalar, o Cleanarator tira uma fotografia do sistema (registo `HKCU\Software`, `HKLM\SOFTWARE`, `HKLM\SOFTWARE\WOW6432Node` — excluindo `Classes`, `Microsoft`, `Policies`, `RegisteredApplications` — mais `Run`/`RunOnce`; pastas até 3 níveis), corre o desinstalador oficial (ou pede para fechares o programa, listando os executáveis em execução sob a pasta de instalação — nunca fecha processos), tira uma segunda fotografia e compara. Os candidatos passam por três filtros em série: ruído (`Temp`, `Cache`, `Crashpad`, `logs`, `Packages`, `Microsoft\Windows\*`, atualizadores), janela temporal e âncora obrigatória (nome, editora ou `InstallLocation`). O resultado é agrupado em «Provavelmente desta aplicação» e «Relacionado — verifica antes de apagar», e a decisão é sempre tua. Sem desinstalador oficial, o fluxo é a **limpeza forçada** e a UI diz «resíduos limpos», nunca «desinstalação confirmada». O botão **Rastrear instalação…** grava um perfil em `%LOCALAPPDATA%\Cleanarator\Traces\<id>.json` (fotografia → instalador escolhido por ti → fotografia → diferença) que a desinstalação seguinte desse programa usa em vez de adivinhar. As fotografias ficam em `%LOCALAPPDATA%\Cleanarator\Snapshots\<id>.json` (retenção 10 ficheiros / 30 dias). Valores de registo em `Run`/`RunOnce` são removidos sempre com cópia `.reg` obrigatória; `HKLM\SYSTEM\CurrentControlSet\Services\<token>` aparece marcado como remoção manual (exige administrador).

**Desinstalação em lote e ícones (M2.4):** seleciona vários programas com as checkboxes, usa **Desinstalar selecionados (N)** e acompanha a fila sequencial com relatório por programa (também guardado no Histórico como «Desinstalação em lote»). Os ícones são extraídos de `DisplayIcon` via `SHGetFileInfo` e guardados em cache em `%LOCALAPPDATA%\Cleanarator\Icons`; quando não há ícone legível, a tabela mostra a inicial do nome.

### Explorar e limpar o disco

1. Escolhe uma unidade ou pasta e inicia a análise. Podes mudar de ecrã enquanto decorre. **Cancelar** interrompe a análise em curso.
2. Clica numa pasta do mapa ou na barra de navegação para avançar e voltar atrás. A aplicação usa a árvore da última análise concluída, incluindo as pastas pequenas. A navegação não inicia outro varrimento nem acrescenta entradas ao histórico.
3. Marca os ficheiros ou pastas a rever no mapa ou em **Maiores ficheiros**. Confirma o modo e a seleção. As remoções comunicadas ao mapa atualizam os totais em memória. **Simular** preserva o mapa.
4. Consulta a hora da análise. Usa **Atualizar análise** para incluir alterações feitas por outros programas, recalcular o espaço após uma limpeza parcial ou atualizar a Reciclagem. A aplicação volta a analisar a raiz escolhida e tenta reabrir a pasta atual.

Na raiz de um volume NTFS, o Cleanarator tenta ler a `$MFT` se tiver acesso. Nos restantes casos, percorre pastas em paralelo e aproveita os metadados devolvidos pelo Windows. A análise agrega os tipos de ficheiro e os 100 maiores ficheiros. Cada nível do mapa apresenta até 500 entradas por tamanho. O índice completo permanece em memória durante a sessão. **Comparar scans** usa apenas os resumos em `%LOCALAPPDATA%\Cleanarator\Scans`, com um limite de 20 análises e 90 dias.

A limpeza do sistema mede cinco categorias em paralelo. O Developer também mede as caches globais e as raízes escolhidas em paralelo, com um número limitado de tarefas e uma ordem de resultados estável.

**Limpeza por aplicação (M5.1):** a vista **Limpeza por aplicação** mede as pastas de cache conhecidas de Discord, Microsoft Teams, Slack, Spotify, Steam, Adobe (Media Cache), VS Code (`Cache`, `CachedData`, `logs`) e dos browsers Chrome, Edge, Brave, Chromium e Firefox — estes últimos com mais profundidade (`Cache`, `Code Cache`, `GPUCache` por perfil no Chromium; `cache2` no Firefox). As regras são declarativas e tipadas no núcleo: cada pasta tem um nível de risco («Cache» ou «Revise antes de apagar», para pastas que podem conter dados para além de cache) e a análise só reporta pastas que **existem**, com tamanho e idade. As apps que bloqueiam ficheiros mostram «Fecha a app» e listam os executáveis em execução — o Cleanarator nunca fecha processos. Nada começa selecionado; a confirmação é o diálogo transversal de sempre (Reciclagem por predefinição, Simular ou Permanente com checkbox extra), com as exclusões do Rust a recusarem itens protegidos mesmo na lista confirmada.

**Agendamento (M5.2):** em **Definições → Agendamento** podes ativar (opt-in, desligado por defeito) uma limpeza automática diária ou semanal, com hora, categorias seguras (temporários do utilizador, caches de navegadores e Reciclagem) e modo Reciclagem ou Permanente. Para incluir o conteúdo da Reciclagem, tens de confirmar o modo Permanente. O Cleanarator regista a tarefa `CleanaratorAutoCleanup` no Programador de Tarefas do Windows para o utilizador atual, **sem elevação nem palavra-passe**, e o worker headless (`--auto --profile default`) revalida cada item no Rust (blocklist + exclusões) e grava um relatório JSON em `%LOCALAPPDATA%\Cleanarator\Reports` (retenção 20 ficheiros / 90 dias). «Executar agora» exige que as opções visíveis correspondam ao perfil guardado. O modo Permanente pede confirmação adicional ao ativar o agendamento ou executar manualmente. A execução decorre sem elevação e pode continuar em segundo plano se exceder o tempo limite.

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

No GitLab, uma execução manual em **Build → Pipelines** gera os artefactos sem publicar. A publicação automática exige uma tag **protegida** no formato `vX.Y.Z` ou `vX.Y.Z-beta.N`, criada por push, e um runner Windows disponível. Antes de criar essa tag, sincroniza as versões de npm, Cargo e Tauri e define `bundle.windows.wix.version` como `X.Y.Z.0` para a versão estável ou `X.Y.Z.N` para a beta. Sem uma regra de proteção para a tag, não há publicação automática.
