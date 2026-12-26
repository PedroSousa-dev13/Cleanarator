# Cleanarator — Plano Pós-MVP Detalhado

> **Versão:** 1.0 · **Data:** 23 dezembro 2026  
> **Base de referência:** branch `main` após consolidação (`03e0552`) + integração do refresh visual e handoff de Storage do `.mvp-run` (`6abf2ca`).  
> **Idioma da UI:** Português de Portugal (PT-PT), consistente — eliminar termos mistos de PT-BR (`Lixeira` → `Reciclagem`) e textos de protótipo (`aparecem aqui na etapa 5`).

---

## 0. Visão e Princípios Inegociáveis

### O que o Cleanarator pretende ser
Uma aplicação Windows de limpeza e gestão de programas com três pilares claros, organizada como uma **ferramenta técnica de desktop** e não como um *dashboard* web genérico:

1. **Desinstalador profundo** (o lado Revo Uninstaller): listar, desinstalar com o desinstalador oficial, e remover resíduos reais de registo e ficheiros de forma guiada e reversível. Complementado com apps UWP/Store.
2. **Limpeza do sistema e privacidade** (o lado BleachBit): catálogo grande e extensível de limpadores para Windows, navegadores e aplicações, com pré-visualização, classificação de risco explícita e seleção granular.
3. **Análise de disco visual** (o lado WizTree): descobrir em segundos *onde* está o espaço ocupado, ver árvore, tipos de ficheiro, ficheiros grandes e duplicados, e ligar essa visão diretamente à limpeza.

Diferenciadores próprios que já existem e devem crescer: **Limpeza Developer** (projetos, `node_modules`, `target`, caches de toolchains e Docker), regras claras de segurança e histórico/relatórios honestos.

### Princípios inegociáveis
- **D-04 (confirmação explícita):** nada é apagado sem que o utilizador veja exatamente o que será removido e confirme. O diálogo de confirmação é nosso — nunca depender de caixas do sistema sem resumo nosso.
- **Reversibilidade antes de amplitude:** preferimos adicionar menos limpadores mas reversíveis (Reciclagem / backup `.reg` / ponto de restauro / manifesto de operação) a apagar muito permanentemente sem rede de segurança.
- **Menor privilégio:** a interface principal corre sem elevação (`asInvoker`). Operações que exigem administrador são delegadas a um **helper elevado isolado**, com permissões e funções estritamente limitadas.
- **Nunca seguir ligações simbólicas ou junctions** durante varreduras de limpeza nem ao apagar árvores de pastas.
- **A UI nunca congela:** toda a varredura/desinstalação/pesquisa corre em threads de trabalho (`spawn_blocking`), com progresso por eventos/canais e cancelamento real.
- **Performance realista de IPC:** nunca serializar milhões de nós em JSON para o WebView2. O grafo vive em memória no Rust; o UI pede apenas páginas e subconjuntos visíveis.

---

## 1. Diagnóstico e Validação da Interface: Cleanarator vs Revo Uninstaller

Esta análise usa os ecrãs reais do **Revo Uninstaller** (imagens extraídas do ficheiro `Revo Uninstaller Help.pdf` da instalação local em `C:\Program Files\VS Revo Group\Revo Uninstaller\` e manual oficial online), os screenshots oficiais do **WizTree v4.33/v4.19** e o código atual do Cleanarator (`src/`).

### 1.1 Porque é que a interface atual parece "genérica e estranha"

Inspecionando `Sidebar.tsx`, `App.tsx`, `DashboardScreen.tsx`, `ProgramsScreen.tsx` e `navigation.ts`:

1. **Sidebar de "produto SaaS de bem-estar", não de utilitário Windows.** Tem blocos de marketing decorativos: `CUIDADO COM O TEU PC`, `Mais espaço. Mais tranquilidade.`, `Analisa, revê e decide. Sempre ao teu ritmo.`, `PRÉ-VISUALIZAÇÃO 0.1`, ícones simbólicos (`✳`, `◫`, `✧`, `⌘`). O Revo e o WizTree têm zero texto motivacional: a área útil é dominada por dados (tabelas, caminhos, tamanhos, checkboxes).
2. **Abre num "Dashboard" de cartões em vez de ir direto ao problema.** No Revo, a janela abre imediatamente na tabela **Uninstaller / All Programs**. Cartões de resumo ocupam o primeiro ecrã com informação que o utilizador só tem depois de analisar — o estado inicial é uma parede de cartões vazios ("Analisa as categorias...").
3. **Botões de ação repetidos dentro de cada linha da tabela.** Em `ProgramsScreen.tsx` cada linha tem uma coluna `Ações` com 2 botões (`Desinstalar` e `Encontrar resíduos`), que se transformam noutros 2 botões (`Confirmar`/`Cancelar`) **dentro da célula** quando clicados. Isto destrói a altura e alinhamento das linhas, não escala para 300 programas e obriga a percorrer linhas com botões. No Revo, clica-se na linha e usa-se o botão **Desinstalar** da barra superior, Enter, duplo clique (conforme opção) ou menu de contexto.
4. **Resíduos aparecem num painel solto em vez de um fluxo guiado.** Hoje "Encontrar resíduos" abre uma caixa (`panel residuals`) debaixo da tabela. No Revo, desinstalar é um **assistente passo-a-passo** (`Back` / `Next` / `Finish` / `Cancel`) com ecrãs dedicados a: modo de análise → execução do desinstalador → **árvore de registo** → **árvore de ficheiros e pastas** → conclusão.
5. **Faltam colunas essenciais e ícones reais.** A nossa tabela só mostra Nome, Editor, Versão, Data de instalação. O Revo mostra ícone de 32px/16px do executável real, **Tamanho**, **Versão**, **Tipo (32-bit/64-bit)**, **Data de instalação**, **Empresa/Editor**, **Website**, e ainda colunas opcionais (`Comentários`, localização). Na versão Pro há também cabeçalhos de grupo recolhíveis (`Internet: 4`, `Jogos: 1`, `Outros: 56`).
6. **"Relatório" ocupa um lugar de topo só para a última operação.** Não justifica um módulo principal permanente. Deve ser uma ferramenta dentro de `Ferramentas / Histórico`, e a exportação da lista de programas deve estar como ação contextual (como `More Commands → Export List to` no Revo).
7. **Limpeza do Sistema e Limpeza Developer são módulos separados sem ligação entre si, e com textos por acabar.** Em `navigation.ts` ainda consta `empty: "As categorias de temporários e caches aparecem aqui na etapa 5."` e `"aparecem aqui na etapa 6."` — textos de planificação esquecidos na UI final.
8. **Mistura de PT-PT com PT-BR e anglicismos soltos.** `recycleBin: "Lixeira"` (PT-BR; em PT-PT é `Reciclagem`), `"à la BleachBit"`, `"Dashboard"`. Um utilitário deve ter terminologia consistente e sóbria.
9. **Densidade e hierarquia visual de web, não de desktop.** Cartões com `border-radius` grande, paddings generosos, banners (`scan-notice`), botões altos. No Revo/WizTree a linha de tabela tem **26–30 px**, cabeçalho de colunas fixo compacto, barras de ferramentas densas com botões de ícone+texto e separadores verticais finos.
10. **A janela mínima e as dimensões não favorecem dados.** `minWidth: 360` (pensado para telemóvel) permite esmagar uma tabela de 7 colunas. Para uma app desktop de tabelas, o mínimo sensato é **~960×600**, com arranque a **1280×800**.

### 1.2 Anatomia real da interface do Revo Uninstaller (o modelo a seguir)

Pelos ecrãs extraídos da instalação local do Revo Free (`obj101`, `obj109`, `obj123`, `obj129`):

```
┌──────────────────────────────────────────────────────────────────────────────────┐
│ Title bar: Cleanarator                                                      ─ □ ✕│
├──────────────────────────────────────────────────────────────────────────────────┤
│ [Ribbon de Módulos]   │ [Comandos do módulo ativo]            │ [Ferramentas]      │
│  ┌────────┐┌────────┐ │  ┌──────────┐ ┌────────┐ ┌─────────┐  │  Opções  Ajuda     │
│  │Desinst.││Apps Win│ │  │Desinst. ▾│ │ Rápida │ │Forçada ▾│  │                    │
│  └────────┘└────────┘ │  └──────────┘ └────────┘ └─────────┘  │  Botões com       │
│   Limpeza    Disco     │   Atualizar   Vista ▾    Exportar ▾   │  dropdown (split) │
├──────────────────────────────────────────────────────────────────────────────────┤
│ 🔍 [____________________________________]   Procurar por: [ Nome ▾ ]                  │
├──────────────────────────────────────────────────────────────────────────────────┤
│ (Em Ferramentas/Limpeza há uma sub-barra vertical de sub-ferramentas à esquerda)   │
│ Nome ▲             │ Tamanho   │ Versão    │ Tipo   │ Data inst. │ Editor  │ Website │
│────────────────────┼───────────┼───────────┼────────┼────────────┼─────────┼─────────│
│ [icon] 7-Zip 23.01 │  5,42 MB  │ 23.01     │ 64-bit │ 12/10/2025 │ Igor P. │ https…  │
│ [icon] Google Chr… │ 385,12 MB │ 131.0…    │ 64-bit │ 02/11/2026 │ Google… │ https…  │
│ ... (linhas densas, 28px, sem botões dentro da célula; clique seleciona)            │
│   → Botão direito abre menu de contexto rico; Enter desinstala; Ctrl seleção múltipla│
├──────────────────────────────────────────────────────────────────────────────────┤
│ ▼ Painel de Detalhes (recolhível com 📌 / ✕)                                      │
│ [icon 48px] Nome completo do programa                                             │
│ Data de instalação: ...  Versão: ...   Tamanho: ...   Pasta: ...   Registo: ...   │
├──────────────────────────────────────────────────────────────────────────────────┤
│ Programas: 154 · Selecionados: 1 (5,42 MB)                         [ Modo: Admin ] │
└──────────────────────────────────────────────────────────────────────────────────┘
```

Características-chave confirmadas na documentação oficial do Revo:
- **Comandos principais visíveis como botões separados** e secundários em `Mais Comandos` (`More Commands`) ou menu de contexto. Botões de módulos sempre visíveis, ações mudam conforme o módulo ativo.
- **Pesquisa em tempo real** com filtro do campo (`Procurar por: Nome / Editor / Comentários`).
- **Clicar no cabeçalho ordena**; **botão direito no cabeçalho** abre menu para mostrar/ocultar colunas e alinhar texto.
- **Dois modos de vista:** `Detalhes` (tabela) e `Ícones` (grelha de ícones grandes com nome por baixo — confirmado no screenshot `obj109`).
- **Painel de Descrição/Detalhes** no fundo: sem seleção, explica o módulo ativo em 1–2 frases; com programa selecionado, mostra ícone grande + grelha de metadados (`Install Date`, `Version`, `Size`, `Company`, `Website`, links). Tem pin/auto-hide e botão fechar.
- **Barra de estado** no fundo absoluto: `Instalações: 154` ou `Itens: 36 · Ativos: 36` (em Ferramentas).
- **Sub-ferramentas em `Tools`** (`obj129`): barra lateral esquerda com ícone + texto para cada sub-ferramenta (`Autorun Manager`, `Junk Files Cleaner`, `Windows Tools`, `Browsers Cleaner`, `Microsoft Office Cleaner`, `Windows Cleaner`, `Evidence Remover`, `Unrecoverable Delete`), botões contextuais no topo (`Run`, `Kill`, `Remove`), tabela agrupada por origem (`Location : Registry: HKCU Run`) com estado a cores e checkboxes. **Este padrão é ideal para o nosso módulo Limpeza.**

### 1.3 Proposta de organização do Cleanarator

**Módulos na barra superior (substituem a sidebar fixa de topo de página):**

| Módulo principal | O que contém | Corresponde hoje a |
|---|---|---|
| **Desinstalador** *(abre aqui por defeito)* | Programas desktop (registo Uninstall). Sub-vistas internas: `Todos`, `Recentes`, `Grandes`, `Sem desinstalador`, `Grupos personalizados`, `Resíduos órfãos`. | `Programas Instalados` (reformulado) |
| **Apps Windows** | Apps UWP/MSIX/Store (WinRT PackageManager). | *(novo)* |
| **Limpeza** | Sub-barra lateral de sub-ferramentas: `Sistema`, `Navegadores e Privacidade`, `Aplicações`, `Developer` (e `Lixeira` dentro de Sistema). | `Limpeza do Sistema` + `Limpeza Developer` + parte do Dashboard |
| **Disco** | Análise estilo WizTree: `Vista de Árvore`, `Vista de Ficheiros`, painel `Extensões`, modo `Duplicados`. | *(novo — pedido do utilizador)* |
| **Ferramentas** | `Histórico e Relatórios`, `Backups e Restauro`, `Arranque do Windows` (Autorun), `Atalhos do Windows`, `Atalhos inválidos`, `Destruição segura` (opcional, fase final). | `Relatório` (promovido a Histórico real dentro de Ferramentas) |

**O que acontece ao antigo `Dashboard`:** deixa de ser o ecrã inicial. Para quem quiser visão global, passa a existir uma entrada compacta **Visão Geral** dentro de `Ferramentas` (ou um painel compacto opcional no topo da Limpeza), nunca bloqueando o acesso imediato às ferramentas.

**Requisitos de Interface (`UI-xx`):**

- **UI-01 — Shell sem sidebar principal:** remover `Sidebar.tsx` lateral permanente. Usar `TopRibbon` (dois níveis: linha de módulos + linha de ações contextuais do módulo, separadas por finos divisores verticais). Ícones reais SVG de 20–24px (Lucide ou conjunto próprio monocromático sóbrio) + rótulo curto; sem emojis decorativos.
- **UI-02 — Barra de pesquisa contextual** imediatamente abaixo do ribbon: input de pesquisa instantânea (debounce 80 ms), dropdown `Procurar por: [Nome | Editor | Comentário | Caminho]`, botão limpar (`×`). Nos módulos onde não se aplique (ex.: Disco Vista de Árvore usa filtro na barra própria), a barra adapta-se sem saltos de altura.
- **UI-03 — Componente `DataTable` partilhado e reutilizável:**
  - Altura de linha 28 px (modo compacto opcional de 24 px), cabeçalho 30 px fixo (`position: sticky`).
  - Seleção única e múltipla (`Ctrl`, `Shift`, `Ctrl+A`); linha ativa com fundo de realce e borda/focus visível; suporte a teclado (`↑`/`↓`, `Enter` ação principal, `Shift+F10` menu de contexto, `Delete` apenas com diálogo de confirmação nosso).
  - Ordenação ao clicar no cabeçalho (seta ▲/▼ persistente por coluna); menu de botão direito no cabeçalho para mostrar/ocultar colunas e definir alinhamento (esquerda/direita — tamanhos e datas alinhados à direita, texto à esquerda).
  - Virtualização de linhas (ex.: `@tanstack/react-virtual`) para suportar milhares de entradas sem DOM inflacionado.
  - Preferências persistidas (larguras de colunas, ordem, colunas visíveis, ordenação ativa) em SQLite (`settings`).
- **UI-04 — Menu de contexto nativo ou customizado consistente** (`ContextMenu` próprio posicionado com verificação de limites do ecrã, sub-menus): nunca depender apenas de botões na linha. Conteúdo específico por módulo (ver secções 2.1 e 2.3).
- **UI-05 — Painel de Detalhes inferior (`DetailsDock`):**
  - Ocupa altura fixa colapsável (padrão 110 px; expandido até 200 px; recolhido a uma barra de 28 px). Botões `📌 fixar`, `— recolher`, `× fechar`.
  - Sem seleção: texto curto de ajuda do módulo (2 linhas máximo, útil e factual — ex.: *"Desinstalação padrão executa o desinstalador oficial e procura resíduos de registo e ficheiros no final. Selecione um programa e prima Enter."*).
  - Com 1 seleção: ícone 48 px à esquerda + grelha de metadados a 2–3 colunas + botões/links (`Abrir localização`, `Abrir entrada no registo`, `Site do editor`, `Analisar pasta no Disco`).
  - Com várias seleções: contagem, soma de tamanho, editores distintos e ações em lote disponíveis.
- **UI-06 — Barra de Estado (`StatusBar`):** 24 px de altura, fundo ligeiramente contrastado, texto 12 px. Esquerda: contagens e tamanhos relevantes (`Programas: 214 · Mostrados: 12`). Centro: última operação concluída (`Última limpeza: 2,4 GB libertados às 14:32`). Direita: indicador de privilégios (`Utilizador normal` / `Elevado (Administrador)`) clicável para elevar, e estado do trabalho em curso (barra fina integrada).
- **UI-07 — Sub-barra lateral interna apenas no módulo `Limpeza` e `Ferramentas`** (largura 200–220 px, estilo `Tools` do Revo): lista vertical de sub-ferramentas com ícone sóbrio + texto; sem frases de marketing no fundo.
- **UI-08 — Remover botões de ação das células** em todas as tabelas (Programas, Resíduos, Limpeza). Ações em lote ou de linha vivem no ribbon, no contexto e no `DetailsDock`. Linhas com estado transitório mostram apenas um pequeno indicador discreto (`⟳` animado sóbrio ou texto `A desinstalar…` na própria coluna de estado) sem alterar a altura da linha.
- **UI-09 — Vistas `Detalhes` / `Ícones` / `Lista`** alternáveis por botão split `Vista ▾` (no ribbon) e no menu de contexto. Vista `Ícones` mostra ícones de 48 px + nome truncado a 2 linhas com tooltip completo.
- **UI-10 — Requisitos de janela e temas:**
  - `tauri.conf.json`: `width: 1280`, `height: 800`, `minWidth: 960`, `minHeight: 600`. Corrigir também `identifier` de `com.cleanarator.app` para `com.pedrosousa.cleanarator` (elimina o warning do Tauri sobre `.app` ser extensão macOS).
  - Temas: **Escuro técnico** (estilo WizTree: fundo `#1b1b1b`, superfícies `#242424`, grelha `#303030`, texto `#e8e8e8`, realce `#2b5c8f`, aviso `#d7a33d`, perigo `#d9534f`) e **Claro clássico** (estilo Revo: `#f4f5f7`, linhas brancas, bordas `#d6d9de`). Alternar em `Opções → Vista → Tema`. Contraste WCAG AA mínimo.
  - Tipografia: `"Segoe UI Variable", "Segoe UI", system-ui` 13 px para tabelas; dados numéricos com `font-variant-numeric: tabular-nums` para alinhar tamanhos e percentagens verticalmente.
  - Respeitar `prefers-reduced-motion` (já iniciado no projeto) e foco de teclado visível de 2 px. Zero animações decorativas.
- **UI-11 — Limpeza de copy e i18n:** substituir textos de `navigation.ts` (`etapa 5`, `à la BleachBit`, `Lixeira`) por rótulos PT-PT sóbrios (`Reciclagem`, `Análise de disco`, `Desinstalador`). Preparar `src/i18n/` para alternar `pt-PT` (defeito) e `en` em `Opções`, sem textos hardcoded em componentes.

**Critérios de aceitação da validação UI:**
1. Ao abrir a app (modo normal), o primeiro ecrã visível é a tabela de programas com dados reais — zero cliques até pesquisar ou selecionar um programa.
2. A 1280×800 cabem **≥ 18 programas visíveis sem scroll** na tabela e o `DetailsDock` visível, sem scroll da janela inteira (só a tabela faz scroll).
3. Nenhuma linha muda de altura ao clicar em Desinstalar (confirmação via diálogo/wizard).
4. Menu de contexto acessível por rato e por `Shift+F10`; cabeçalho permite ocultar/mostrar colunas.
5. Protótipo HTML (`prototipo-ui.html`, entregue junto com este plano) revisto e aprovado pelo utilizador antes da implementação da Fase 1.

---

## 2. Requisitos Funcionais por Módulo (Pós-MVP)

## 2.1 Módulo Desinstalador (e Apps Windows)

### A. Inventário rico e fiável (`UN-xx`)

- **UN-01 — Cobertura completa do registo:** manter leitura de `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` (64-bit), `HKLM\SOFTWARE\WOW6432Node\...\Uninstall` (32-bit) e `HKCU` (utilizador atual). Acrescentar **HKU\<SID>** para perfis de outros utilizadores carregados, apenas visível em modo avançado/elevado.
- **UN-02 — Metadados completos por entrada:**
  - `displayIcon`: ler `DisplayIcon` (formato `"C:\...\app.exe,0"` ou caminho `.ico`), fazer `ExpandEnvironmentStringsW`, guardar índice e extrair ícone real via `ExtractIconExW` / `SHDefExtractIconW` → converter para PNG 32×32 e 48×48 (`image` crate) e guardar cache em `%LOCALAPPDATA%\Cleanarator\icons\<hash>.png` (chave do hash = caminho do ícone + tamanho do ficheiro + timestamp). Fallback: ícone genérico de aplicação por tipo de instalador (MSI, Inno, NSIS, UWP).
  - Campos: `name`, `version`, `publisher`, `installLocation` (expandido), `uninstallString`, `quietUninstallString`, `installDate` (normalizada ISO + texto original), `estimatedSizeBytes` (`EstimatedSize` em KB do registo; fallback medido sob pedido com botão `Calcular tamanho` — nunca varrer 200 pastas no arranque, porque demora!), `architecture` (`32-bit`, `64-bit`, `ARM64`, `MSI`, `Store`), `website` (`URLInfoAbout`), `helpUrl`, `contact`, `displayVersion`, `windowsInstaller` (bool: chave começa por `{GUID}` ou `WindowsInstaller=1`), `uninstallKeyPath` (caminho completo da chave), `comments` (persistente, local).
- **UN-03 — Deduplicação e filtros:** fundir entradas duplicadas de 32/64 bits quando representam o mesmo MSI (`ProductCode` igual), distinguindo visualmente componentes partilhados. Opções (`Menu Opções → Programas`): mostrar atualizações do Windows (`ParentKeyName` / KB...) (off por defeito), mostrar componentes do sistema (off), mostrar entradas sem desinstalador (on, com ícone de aviso e ação `Remover entrada órfã` em vez de `Desinstalar`). Rebuild de cache como no Revo (`Opções → Reconstruir cache de programas`).
- **UN-04 — Agrupamentos como o Revo:** botão `Agrupar por ▾` (ou abas/secções recolhíveis na tabela): `Sem agrupamento` (defeito), `Por categoria` (mapeamento por keywords/publisher para `Internet`, `Jogos`, `Utilitários`, `Multimédia`, `Desenvolvimento`, `Drivers e Sistema`, `Outros` — regras transparentes e editáveis), `Por editor`, `Por tamanho`, `Por data de instalação`. Cabeçalhos de grupo com contagem (`Jogos: 12`), colapsáveis e com `Selecionar grupo` no contexto.
- **UN-05 — Grupos personalizados e comentários do utilizador:** tabela `program_meta` no SQLite persistindo `comment` e `custom_group` por chave estável (hash da chave de registo). O utilizador pode criar grupos próprios (ex.: `Para remover num dia`, `Essenciais`) via `Grupos → Gerir grupos` e filtrar por eles. Comentários aparecem numa coluna opcional `Comentários` editável inline com duplo clique ou `F2` (o único campo editável inline — não confundir com botões de ação).
- **UN-06 — Menu de contexto de programa (molde Revo):**
  - `Desinstalar (assistente)` (`Ctrl+U`)
  - `Desinstalação rápida (sem janelas do desinstalador)` (`Ctrl+Q`) — disponível quando `QuietUninstallString` existe ou o instalador conhecido suporta flags silenciosas verificadas (MSI `/x {GUID} /qn`, Inno `/VERYSILENT /NORESTART`, NSIS `/S` com whitelist verificada do tipo de instalador; **nunca adivinhar flags `/S` às cegas**).
  - `Desinstalação forçada…` (`Ctrl+F`) — abre Forced Uninstall com este nome/chave pré-carregado.
  - ───
  - `Abrir pasta de instalação` (desativado se pasta inexistente)
  - `Abrir entrada no registo` (abre `regedit.exe` e pré-seleciona a chave via abertura de `regedit` com focus — nota: regedit não aceita path na CLI de forma documentada; alternativa fiável: abrir `regedit.exe` e copiar chave para área de transferência + aviso, ou usar `HKCU\Software\Microsoft\Windows\CurrentVersion\Applets\Regedit` `LastKey` antes de lançar `regedit.exe` — este truque funciona no Windows e é documentado pela comunidade, implementá-lo gravando/restaurando `LastKey` com cuidado!)
  - `Abrir página do editor` / `Copiar comando de desinstalação`
  - ───
  - `Adicionar a grupo ▾` / `Remover de grupo`
  - `Editar comentário…`
  - `Mostrar tamanho real na pasta` (corre medição para essa pasta e abre opção `Analisar no Disco`)
  - ───
  - `Eliminar entrada da lista` (remove entrada órfã do registo Uninstall após backup `.reg` e confirmação — nunca executa nada)
- **UN-07 — Exportação da lista:** ação `Exportar lista ▾` no ribbon do Desinstalador → `CSV` (UTF-8 com BOM e `;` ou `,` configurável — Excel em PT-PT abre melhor com `;`, ver `core::report` atual que já usa BOM e cuidados de quoting), `TXT`, `HTML`, `JSON` (e `XML` se fácil). Permite escolher colunas a incluir e exportar apenas visíveis/filtrados. Substitui o antigo módulo Relatório no topo.

### B. Assistente de Desinstalação Guiado (`UN-10` a `UN-19`)

Fluxo em janela modal dedicada (`UninstallWizardModal`, 860×620 px redimensionável) com cabeçalho de passos numerados, barra inferior fixa `Voltar` / `Seguinte` / `Concluir` / `Cancelar` (exatamente a gramática visual dos ecrãs `Found leftover registry items` e `Found leftover files and folders` do Revo).

- **Passo 1 — Modo de análise e segurança:**
  - Escolha de profundidade pós-desinstalação: `Normal` (pastas e chaves órfãs associadas de forma direta), `Moderado` (recomendado — também procura por tokens do nome e editor em locais de dados comuns) (default), `Avançado` (mais locais de registo como `Classes`, `CLSID`, `Uninstall` órfãs, serviços/tasks órfãos com cuidado extra — tudo classificado por confiança).
  - Checkboxes de proteção: `[x] Criar ponto de restauro do Windows antes de começar` (default on, ver SEC-05), `[x] Guardar backup `.reg` das chaves antes de eliminar` (sempre on e não desativável), `[x] Enviar pastas e ficheiros para a Reciclagem quando possível` (default on; se desligado, texto a vermelho `Eliminação permanente — não será possível recuperar da Reciclagem`).
  - Seleção opcional para **Desinstalação em lote**: mostra fila `Fila (3 programas)` se o utilizador selecionou vários; corre sequencialmente e aguarda cada desinstalador terminar (timeout configurável, ex. 15 min por programa, com botão `Saltar programa` e `Cancelar fila`).
- **Passo 2 — Execução do desinstalador oficial:**
  - Executa comando estruturado (`program` + `args` separados — refatoração necessária ao `Command::new("cmd.exe").args(["/c", ...])` atual: usar parsing próprio robusto de linha de comando Windows estilo CommandLineToArgvW para `UninstallString` e só recorrer a `cmd.exe /d /s /c` quando a string usa operadores shell reais `&`, `|`, `>`, variáveis `%...%` após expansão segura). Evita injeção de comandos e perda de códigos de saída.
  - Monitorização em tempo real: processo principal (`CreateProcessW` com `bInheritHandles=FALSE` para não herdar handles de pipes — bug clássico que faz pipes ficarem abertos por processos filhos!), árvore de processos filhos (Job Object `AssignProcessToJobObject` com `JOB_OBJECT_LIMIT_BREAKAWAY_OK` desativado para manter filhos agrupados e saber quando todo o instalador terminou; `TerminateJobObject` só se o utilizador cancelar e confirmar).
  - Verificação de conclusão: código de saída (`0` = sucesso, `3010` = sucesso com reinício necessário — mostrar aviso `Reinício necessário` e não falha!, `1602` = cancelado pelo utilizador, `1605`/`1614` = produto já não instalado → tratar como "já removido" e seguir para resíduos, `1603` = erro fatal genérico → mostrar código), desaparecimento da chave `Uninstall` do registo e existência da pasta de instalação.
  - Log em direto do stdout/stderr recolhido e botão `Ver detalhes do desinstalador` (colapsável), botão `Forçar passagem à procura de resíduos` se o uninstaller ficou preso num prompt ignorado.
- **Passo 3 — Resíduos no registo (árvore com checkboxes, molde Revo):**
  - Vista em **árvore hierárquica de chaves** (não lista plana), raiz `O meu computador` → `HKEY_CURRENT_USER` → `SOFTWARE` → `Publisher` → subchaves encontradas; nós-folha mostram o caminho/valor candidato. Chaves com itens não selecionados ou parcialmente selecionados mostram checkbox tri-estado (indeterminado), como no Revo (`[■]` parcial, `[✓]` tudo, `[ ]` nada).
  - Localizações analisadas pelo scanner Rust:
    - Chaves `Uninstall` órfãs (`UninstallString` aponta para ficheiro inexistente e chave já não corresponde a programa válido — categoria separada "Entradas órfãs").
    - `HKCU\Software\<Publisher>` e `HKCU\Software\<NomeNormalizado>`, `HKLM\Software\<...>` e `WOW6432Node\Software\<...>` (somente subchaves cujo nome casa, **nunca a chave raiz `Publisher` inteira** se o mesmo editor tem outros produtos instalados! Verificação obrigatória: antes de propor `HKCU\Software\Adobe` para desinstalar "Photoshop", cruzar com a lista de programas instalados do mesmo editor — se existem outras apps Adobe instaladas, desce ao subnível e só propõe subchaves específicas do produto).
    - `Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache` (entradas órfãs do exe), `HKCU\Software\Classes\Applications\<exe>`, `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\<exe>` (se exe já não existe), `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\RunMRU`/`RecentDocs` (apenas opção opcional, nunca pré-selecionada — confiança baixa).
    - Serviços e tarefas agendadas órfãs (`HKLM\SYSTEM\CurrentControlSet\Services\<nome>` cujo `ImagePath` aponta para exe inexistente da app) — **só visíveis no modo Avançado, confiança Alta só se o binário deixou de existir e o nome contém o produto, nunca pré-selecionadas por defeito sem revisão**, remoção via API `DeleteService` (exige parar serviço primeiro) ou tarefa via `ITaskService` COM, não `remove_key`.
  - Rodapé do passo (como Revo): contadores vivos `Chaves: N · Valores: M`, botões `Selecionar tudo` / `Limpar seleção` e barra de caminho ao focar item (`Caminho:`). Cada item mostra badge de origem/confiança (`Alta` verde, `Média` âmbar; `Baixa` não pré-selecionada).
  - Antes de `Seguinte` (que já executa a remoção ou guarda plano para o fim? — decisão: **executar remoção no fim, no Passo 5?** No Revo o botão `Delete` remove nessa etapa com undo/backup imediato. **Decisão Cleanarator:** executar a remoção de cada lote no clique `Seguinte` **depois de já termos exportado o `.reg` / feito backup**, para libertar chaves antes de continuar — exatamente como o Revo faz com o botão `Delete`, mas com dupla segurança: ao clicar `Seguinte` com itens selecionados mostra mini-confirmação com resumo ou usa `Delete` explícito como no Revo e `Seguinte` só avança. **Escolha final (mais clara e segura):** botões como o Revo — `Selecionar tudo`, `Eliminar selecionados` (ação explícita com resultado imediato por item: apagado/falhou motivo) e `Seguinte` (passa para ficheiros sem apagar nada). Assim `Voltar`/`Seguinte` nunca tem efeito destrutivo escondido! Isto resolve a ambiguidade clássica de wizards. Aplica-se também ao Passo 4.)
- **Passo 4 — Resíduos em ficheiros e pastas (árvore do sistema de ficheiros):**
  - Estrutura em árvore expansível (`C:\Program Files\...` → subpastas → ficheiros) com colunas `Caminho` (ou árvore + colunas `Tamanho` e `Data` exatamente como o Revo: `File/Folder Path | Size | Date`). Cada item mostra o tamanho recursivo se for pasta.
  - Locais analisados: `InstallLocation` original (capturada ANTES de correr o uninstaller, porque a chave de registo desaparece durante a desinstalação — guardar snapshot da entrada no início do wizard!), restos em `Program Files`/`Program Files (x86)` com nome/variante do produto (também subpastas do publisher dentro de `Program Files\Vendor\<Produto>`), `ProgramData\<Vendor>\<Produto>`, `%LOCALAPPDATA%\<Produto>`, `%APPDATA%\<Vendor>\<Produto>`, `%LOCALAPPDATA%Low\...`, atalhos `.lnk` no Menu Iniciar (`%ProgramData%\Microsoft\Windows\Start Menu\Programs\<...>` e `%APPDATA%\Microsoft\Windows\Start Menu\Programs\<...>` — procurar por ficheiro `.lnk` cujo alvo resolvido apontava para a pasta do programa desinstalado, ver UN-18), atalhos no Ambiente de Trabalho (`%USERPROFILE%\Desktop` e `Public\Desktop` — atalhos apontando para exe inexistente ou na pasta apagada), `Temp` da app (se pasta dedicada com nome do produto), `Prefetch\*.pf` cujo nome começa pelas primeiras letras do executável principal (só modo Avançado, confiança Média, não pré-selecionado por defeito).
  - Rodapé: `Pastas: 6 · Ficheiros: 14 · Tamanho total: 107 MB` + `Selecionar tudo` / `Eliminar selecionados` (move para Reciclagem por defeito via SEC-03; falha mostra motivo inline numa coluna `Estado` ou tooltip sem fechar árvore).
- **Passo 5 — Resumo (`Concluir`):** estado final (`Desinstalado com sucesso` / `Desinstalado com avisos` / `Falhou — desinstalador terminou com código X`), tabela do que foi removido (registo + ficheiros, tamanho total libertado), lista de falhas com motivo legível em PT-PT (`C:\... — Acesso negado (ficheiro em uso pelo processo explorer.exe)` quando detetável) e opção de retry só nos falhados, caminho do backup `.reg` e do manifesto da operação (`Abrir pasta do backup`), checkbox `Reiniciar Windows agora` (só se código 3010 — por defeito **desligado**, para nunca reiniciar o PC por acidente!).

- **UN-17 — Scanner de Resíduos Órfãos ("Resíduos de programas já removidos"):** ferramenta separada em `Desinstalador → Resíduos órfãos` que varre todo o registo `Uninstall` procurando chaves cujo `UninstallString` aponta para `.exe` inexistente e varre pastas `AppData`/`ProgramData` sem correspondência com qualquer programa instalado. Lista cada candidato com evidência ("desinstalador em falta desde...", "nenhum programa instalado usa esta pasta") e confiança. Crucial para limpar lixo acumulado ao longo de anos.
- **UN-18 — Resolução de atalhos `.lnk`:** usar `IShellLinkW` + `IPersistFile` (COM) para ler `GetPath` de cada `.lnk` — muito mais fiável do que procurar strings dentro do ficheiro binário. Se alvo já não existe ou estava dentro da pasta desinstalada, propor remoção do atalho.
- **UN-19 — Desinstalação Forçada (`Forced Uninstall`):**
  - Casos cobertos: programa que não aparece na lista, programa corrompido cujo `UninstallString` está partido, restos depois de uma desinstalação abortada.
  - UI: caixa de pesquisa por nome/pasta ou seleção de pasta no disco; modo de correspondência (por nome do produto, por pasta de instalação escolhida, por entrada de registo órfã selecionada).
  - Executa 3 fases com o mesmo wizard/segurança: (1) tenta desinstalador conhecido se existir algum executável de uninstall (`unins000.exe`, `uninstall.exe` — só se identificado na pasta alvo); (2) termina processos cuja imagem `.exe` está dentro da pasta do produto (mostrando lista de PIDs/nomes ao utilizador e pedindo confirmação explícita antes de `TerminateProcess`!); (3) remove pasta(s) alvo (via Reciclagem quando possível; se falhar por permissões, opção de agendar remoção no reinício via `MoveFileExW(..., MOVEFILE_DELAY_UNTIL_REBOOT)` **só após explicar**) e limpa chaves órfãs correspondentes com backup `.reg`.
  - Criar ponto de restauro obrigatório por defeito no Forced Uninstall (user pode desmarcar, mas com aviso a vermelho).
- **UN-20 — Desinstalação Rápida (sem interação):** usa `QuietUninstallString` se existir; caso contrário tabela interna de regras por instalador detetado (MSI `MsiExec.exe /x{GUID}` → acrescentar `/qn REBOOT=ReallySuppress` via argumentos estruturados; Inno Setup detetado por string `unins` + ficheiro `unins000.dat` na pasta → `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`; NSIS apenas quando string de uninstall termina em `Uninstall.exe`/`uninstall.exe` conhecido → `/S`, assinalado como heurística com confirmação inicial do user). Após saída do processo, executa a mesma recolha de resíduos e mostra resumo.

### C. Apps Windows (UWP / MSIX / Store) — Módulo próprio (`APPW-xx`)

- **APPW-01 — Inventário WinRT:** usar `Windows.Management.Deployment.PackageManager` (`windows` crate com features `Win32_Foundation` e `Foundation`/`Management_Deployment`) chamando `FindPackages` / `FindPackagesForUser("")` (e `FindPackagesByPackageFamilyName` quando necessário). Listar: `Nome` (DisplayName resolvido de recursos MSIX quando vem como `ms-resource:...` — usar `ResourceManager` ou fallback `Name` limpo), `Publisher` (display name do publisher), `Versão` (`Id.Version`), `Arquitetura` (`x64`, `x86`, `arm64`, `neutral`), `Tamanho` (`InstallLocation` calculado sob pedido ou via `PackageStatus`/`StorageFolder` — medir pasta sob pedido para não atrasar arranque), `Localização de instalação` (`C:\Program Files\WindowsApps\...`), `PackageFullName`, `IsFramework` (esconder frameworks por defeito — togglável em `Opções`).
- **APPW-02 — Proteção de pacotes críticos:** lista interna de package family names que **não podem** ser removidos pelo botão normal (ex.: `Microsoft.Windows.StartMenuExperienceHost`, `Microsoft.Windows.ShellExperienceHost`, `Microsoft.Windows.Cortana`/`SearchHost`, `Microsoft.Windows.Shell`, `Windows.PrintDialog`, `Microsoft.SecHealthUI` — Microsoft Defender Security Center). Aparecem como `Protegido` com motivo (podem aparecer num filtro "mostrar protegidos" apenas informativo, sem botão ativo de remoção).
- **APPW-03 — Desinstalação:** `PackageManager::RemovePackageAsync(PackageFullName)` via WinRT (`IAsyncOperationWithProgress<DeploymentResult, DeploymentProgress>`) com callback de progresso para a UI; tratar erros WinRT conhecidos (`0x80073CFA` — pacote não pode ser desinstalado porque é parte do SO/protegido, `0x80073D19` — outro utilizador com sessão iniciada a usar a app, `0x80073CF6` — falha de registo de pacote) traduzidos para mensagens claras PT-PT. Sem necessidade de elevação para remoção per-utilizador de pacotes instalados para o próprio utilizador; elevação pedida apenas se `RemovePackage` devolver erro de privilégios.
- **APPW-04 — Reinstalação / Provisionamento (opcional pós-MVP+):** secção informativa em Opções avançadas para reinstalar pacotes removíveis a partir do `InstallLocation` original (`AddPackageAsync` com `ForceApplicationShutdown` opcional) — útil se o utilizador remover app nativa por engano. Marcar como P2 (prioridade posterior).

---

## 2.2 Módulo Limpeza (estilo BleachBit com organização "Tools" do Revo)

### Estrutura visual interna (UI-07 aplicado)
```
┌ Limpeza ─────────────────────────────────────────────────────────────────────┐
│ Ribbon contextual: [ Analisar ] [ Selecionar seguros ] [ Pré-visualizar ]      │
│                    [ Limpar selecionados ]  (desativado até haver análise)     │
├──────────────────────┬───────────────────────────────────────────────────────┤
│ ▸ Limpeza do Sistema │  ☑ Categoria                 Tamanho   Risco    Estado │
│   Navegadores        │  ☑ Ficheiros temporários…    412 MB    Seguro   Analisado│
│   Aplicações         │  ☑ Cache de miniaturas       86 MB     Seguro   Analisado│
│   Developer          │  ☐ Histórico…                —         Privac… Não an.  │
│                      │    (expandir mostra opções granulares e itens)            │
├──────────────────────┴───────────────────────────────────────────────────────┤
│ Painel de pré-visualização (separador horizontal arrastável):                 │
│ Pasta / caminho selecionado | Tamanho | Motivo (se protegido ou erro)          │
└────────────────────────────────────────────────────────────────────────────────┘
```

Cada sub-ferramenta tem a sua lista de categorias (ou regras) com checkboxes, coluna de `Risco` (`Seguro` / `Atenção` / `Privacidade`), `Tamanho` libertável (0 B calculado = `0 B`, nunca analisado = `—`, falha de leitura = `Erro` com tooltip do motivo) e expansão para sub-opções. A seleção do utilizador é guardada como preferência para a próxima sessão.

### A. Motor de Regras Declarativo (`CL-01` a `CL-06`)

Hoje os 5 caminhos estão fixos em `SystemCleanRoots::from_environment()` em Rust. Para chegarmos ao nível BleachBit, criamos um **motor de cleaners por ficheiros de regra** (TOML, compilados embebidos no binário via `include_str!` e extensíveis por ficheiros do utilizador em `%APPDATA%\Cleanarator\rules\*.toml` que passam por validação estrita — **os ficheiros do utilizador nunca podem remover itens protegidos da blocklist**).

- **CL-01 — Schema TOML de uma regra de limpeza:**
  ```toml
  id = "browser.chrome.cache"
  name = "Google Chrome — Cache"
  group = "browsers"
  subgroup = "Google Chrome"
  version = 2
  risk = "safe"          # "safe" | "caution" | "privacy"
  default_enabled = true # se false, nunca vem pré-marcado

  [[scope]]
    # Variáveis suportadas e whitelist: %LOCALAPPDATA%, %APPDATA%, %USERPROFILE%,
    # %TEMP%, %SystemRoot% (expandido e validado contra blocklist efetiva).
    base = "%LOCALAPPDATA%"
    path = "Google/Chrome/User Data"
    # Procurar em Default, Profile * e Guest Profile
    profile_glob = "(Default|Profile .*|Guest Profile)"
    relative = "Cache/Cache_Data"
    recurse = true
    include = ["**"]          # padrões glob permitidos relativos a `relative`
    exclude = ["**/shaders/**"] # exclusões obrigatórias respeitadas no fim

  # Opções extras da regra:
  require_process_closed = ["chrome.exe"]  # avisar/bloquear antes de apagar
  min_age_hours = 0                        # 0 = sem filtro etário; ex.: Temp usa 24h opcional
  use_native_handler = ""                  # "" | "recycle_bin" | "disk_cleanup_com" | "docker"
  ```

- **CL-02 — Validação de regras no arranque:**
  - Rejeitar qualquer `path` que contenha `..` não normalizado, letra de disco literal fora de allowlist de raízes de utilizador/sistema, ou caminho resultante fora das raízes conhecidas.
  - Expandir variáveis com `ExpandEnvironmentStringsW` e comparar com blocklist (ver SEC-01) **antes de listar**.
  - Toda a regra com `risk = "privacy"` ou `"caution"` tem `default_enabled = false` forçado pelo motor (mesmo que o TOML diga `true` — o código impõe).
  - Regras válidas compilam num catálogo imutável indexado por `group`/`subgroup`; erro de sintaxe num ficheiro customizado é mostrado em `Opções → Regras → Registo de validação` sem impedir a app de arrancar.
- **CL-03 — Três ações distintas e claras no ribbon:**
  1. **Analisar** (só leitura): mede tamanho, nº de ficheiros e itens não apagáveis por regra; devolve sumário imediato + entradas detalhadas paginadas para o painel inferior.
  2. **Pré-visualizar seleção:** abre vista dedicada de itens marcados (com filtros por pasta/tamanho e pesquisa) com total exato de bytes selecionados (não a soma bruta da categoria quando só alguns ficheiros estão selecionados — corrige o requisito em aberto no `PLAN.md` antigo).
  3. **Limpar selecionados:** abre `DeleteDialog` melhorado que resume: nº de ficheiros, tamanho estimado, categorias incluídas (destaque explícito a qualquer item de risco `Privacidade` ou `Atenção`), método (`Reciclagem` vs `Eliminação permanente` vs `API nativa do Windows`), avisos de processos abertos. Só depois do OK chama `delete_items` com **revalidação em tempo de eliminação** (SEC-02).
- **CL-04 — Gestão de processos abertos (`require_process_closed`):** antes da eliminação, verificar processos em execução cujo nome executável corresponde à lista (via `CreateToolhelp32Snapshot` + `Process32FirstW/NextW`). Se algum estiver aberto: mostrar diálogo *"O Google Chrome está aberto. Fechar o navegador antes de limpar cookies/sessões?"* com botões `[Fechar o Chrome por mim]` (envia `WM_CLOSE` graciosamente às janelas do processo via `EnumWindows` + `PostMessageW(WM_CLOSE)`, aguarda 5 s e só depois verifica novamente — **nunca `TerminateProcess` automático em browsers sem aviso de perda de tabs**), `[Continuar mesmo assim (itens bloqueados podem falhar)]` (só para caches) ou `[Cancelar]`.
- **CL-05 — Exclusões e filtros do utilizador:** lista global de pastas/caminhos excluídos configurável pelo utilizador (`Opções → Exclusões`) aplicada a todas as regras.
- **CL-06 — Métricas honestas:** o tamanho mostrado é "tamanho estimado libertável dos itens selecionados e legíveis agora", nunca promessa absoluta de espaço libertado (arquivos comprimidos/deduplicados NTFS e sparse files podem libertar menos do que o tamanho lógico — mostrar `Tamanho` e, onde calculado, `Alocado` no detalhe).

### B. Sub-ferramenta: Limpeza do Sistema (`CL-10` a `CL-16`)

Corrigir e expandir as 5 categorias atuais. **Problema crítico a resolver:** hoje `SystemTemp` e `WindowsUpdateTemp` ficam 100% protegidos porque `C:\Windows` está na blocklist, e a app apenas os despeja num botão que abre `ms-settings:storagesense`.

- **CL-10 — Blocklist por sistema real (não hardcoded em `C:`):** substituir `PROTECTED_ENTRIES` hardcoded por constantes construídas dinamicamente a partir das variáveis de ambiente verdadeiras (`SystemRoot`, `SystemDrive`, `ProgramFiles`, `ProgramFiles(x86)`, `ProgramW6432`, `windir`, `USERPROFILE` etc. + verificação da letra do volume do Windows via `GetWindowsDirectoryW`). Ver SEC-01 para regras cirúrgicas de subpastas permitidas.
- **CL-11 — Tratamento correto de cada alvo do Sistema:**

| Categoria | Como analisar | Como limpar (método seguro) | Risco / defeito |
|---|---|---|---|
| **Temporários do utilizador** (`%TEMP%`) | Recursivo sem seguir reparse points; ficheiros modificados nas últimas 24 h (`min_age_hours = 24` por defeito, configurável para 0) marcados opcionalmente excluídos (evita apagar ficheiros temporários abertos por apps em execução agora). | `IFileOperation` com `FOF_ALLOWUNDO` opcional (por defeito eliminação permanente em Temp com confirmação, porque mandar GBs de Temp para Reciclagem é lento e enche a lixeira — mostrar escolha no diálogo). | Seguro (default on, filtro 24h) |
| **Temporários do sistema** (`%SystemRoot%\Temp`) | Exige elevação para leitura completa (teste real deu Access Denied sem admin). Pedir elevação ao helper (`SEC-10`) com raiz restrita exatamente a `%SystemRoot%\Temp` (allowlist específica da subárvore, nunca `C:\Windows` livre). Só subitens imediatos de `Temp`, nunca a raiz `Temp` ela própria (blocklist `TreeMaxDepth` com `extra: 0` na raiz!). | Helper elevado apaga conteúdo permitido; filtros de 24 h e blocklist de subpastas do sistema (ex.: `Temp\whesvc`, drivers em uso) aplicados. | Atenção (default off se não elevado — mostrar botão `Elevar para analisar`) |
| **Windows Update — downloads aplicados** (`%SystemRoot%\SoftwareDistribution\Download`) | Nunca tratar como pasta normal sem cuidado. Opção A (recomendada, zero manutenção): usar **Disk Cleanup COM (`ICleanupManager` / handlers `IEmptyVolumeCache` — handler `"Update Cleanup"` e `"Downloaded Program Files"` / `"Windows Update Cleanup"`)** via `CoCreateInstance` do CLSID `{3E1D7A29-...}` (DiskCleanup Manager `{90BF1DCB-...}` — usar interfaces documentadas `IEmptyVolumeCache2` enumeradas pelo CLSID do cleanmgr ou invocar `cleanmgr.exe /sageset` não interativo via handler COM registado) ou abrir Storage Sense. Opção B (manual explícita): parar `wuauserv` (e `bits`) temporariamente via Service Control Manager com elevação, limpar **apenas o conteúdo** de `SoftwareDistribution\Download` (com blocklist anti-raiz e anti-outras-subpastas), reiniciar serviços mesmo se falhar (`RAII Drop` garante `StartService` no fim!). | Método A por defeito; método B só em modo avançado documentado. | Atenção (opt-in explícito; nunca apagar `C:\Windows\WinSxS`!) |
| **Cache de miniaturas** (`%LOCALAPPDATA%\Microsoft\Windows\Explorer\thumbcache_*.db`, `iconcache_*.db`) | Ficheiros `thumbcache_*.db` fechados são apagáveis; `iconcache_*.db` requerem reiniciar `explorer.exe` (não obrigatório para thumbnails). Limpar só `thumbcache_*.db` por defeito; `iconcache_*.db` opção avançada com aviso `O Explorador será reiniciado`. | Eliminação de ficheiros `.db` com `FILE_SHARE_DELETE` tolerante; se bloqueado, falha por item com motivo `Em uso pelo Explorador do Windows`. | Seguro (thumbcache default on) |
| **Relatórios de erros e dumps** (WER: `%ProgramData%\Microsoft\Windows\WER\ReportArchive`, `ReportQueue`; `%LOCALAPPDATA%\CrashDumps`; `%SystemRoot%\Minidump` e `MEMORY.DMP` com elevação) | Ficheiros `.dmp`, pastas `Report.wer` e arquivos WER. | Apagar conteúdo interno (com blocklist de raízes). `MEMORY.DMP` isolado com checkbox própria. | Seguro (WER) / Atenção (dumps de kernel — úteis se user debuga o PC) |
| **Delivery Optimization cache** (`%SystemRoot%\SoftwareDistribution\DeliveryOptimization` / `%ProgramData%\Microsoft\Windows\DeliveryOptimization\Cache`) | Cache de atualizações P2P. | Preferencialmente limpeza via Storage Sense / `Delete-DeliveryOptimizationCache` equivalente Win32 ou apagar conteúdo de `Cache` com elevação e blocklist. | Seguro |
| **Reciclagem (`Recycle Bin`)** — corrigir nome de `Lixeira` | Enumerar conteúdo de `C:\$Recycle.Bin\<SID>` **apenas para leitura** (o código atual já protege a raiz e os SIDs com `TreeMaxDepth extra: 1`, o que está correto para não apagar as pastas SID!). | **Nunca apagar ficheiros dentro de `$Recycle.Bin` com `fs::remove_file`!** Usar **`SHEmptyRecycleBinW`** (Win32 UI Shell API oficial: esvazia corretamente os metadados `$I`/`$R` de todos os volumes ou do volume C: conforme parâmetro, respeita direitos e evita corrupção da estrutura da Reciclagem). Mostrar total de itens na Reciclagem (usar `SHQueryRecycleBinW` — devolve nº de itens e bytes exatos em milissegundos sem varrer a árvore!). | Atenção (default off — esvaziar Reciclagem é irreversível para o utilizador; checkbox separada nunca pré-marcada!) |
| **Prefetch do Windows** (`%SystemRoot%\Prefetch`) | Opcional (BleachBit tem, mas a utilidade real de limpar Prefetch é muitas vezes negativa porque o Windows usa prefetch para acelerar arranques). | Incluir apenas com documentação honesta: `"Pode tornar o arranque de programas mais lento nas próximas vezes. Não recomendado como limpeza de rotina."` | Atenção (**default off, nunca pré-marcado**) |
| **Pasta `Windows.old`** | Se existir (`%SystemDrive%\Windows.old`). Muitas vezes 20+ GB. | **Nunca** `remove_dir_all` (tem ACLs especiais, TrustedInstaller e hardlinks). Usar handler oficial Disk Cleanup COM `"Previous Installations"` / Storage Sense com elevação, ou `takeown`/`icacls` como último recurso documentado (recomendo COM/Storage apenas). Aviso explícito: `"Não poderás voltar à versão anterior do Windows."` | Atenção (sempre opt-in, confirmação extra escrita) |
| **Atalhos / Restos de Logs e caches temporários diversos** | `INetCache` temporário (`Temporary Internet Files`), ficheiros `.tmp` antigos em `ProgramData` (regras restritas). | Regras comuns. | Seguro |

### C. Sub-ferramenta: Navegadores e Privacidade (`CL-20` a `CL-24`)

Navegadores a suportar na Fase 3 (ordem por impacto; inclui o Opera GX que está instalado nesta máquina):
- Chromium-based: **Google Chrome**, **Microsoft Edge**, **Brave**, **Opera GX** (`%APPDATA%\Opera Software\Opera GX Stable` — atenção: cache do Opera fica em `%LOCALAPPDATA%\Opera Software\Opera GX Stable` e perfil/dados em `%APPDATA%`!), **Opera normal**, **Vivaldi** (`%LOCALAPPDATA%\Vivaldi\User Data`).
- **Mozilla Firefox**: ler `%APPDATA%\Mozilla\Firefox\profiles.ini` (`[Profile0] Path=...` — fazer parse INI simples, considerar `IsRelative=1` vs `0`, default `Profiles/<pasta>`) e também `%LOCALAPPDATA%\Mozilla\Firefox\Profiles\<...>` para caches. Perfis múltiplos suportados por nome.

**Separação explícita por tipo de dado (o ponto onde BleachBit brilha e o nosso MVP é mais fraco):**

| Categoria de dados | Chrome/Edge/Brave/Vivaldi (por perfil) | Opera / Opera GX (perfil direto) | Firefox (por perfil) | Risco | Pré-marcado? |
|---|---|---|---|---|---|
| **Cache de páginas e código** | `Cache\Cache_Data`, `Code Cache`, `GPUCache`, `Service Worker\CacheStorage`, `Service Worker\ScriptCache` | `Cache\Cache_Data`, `Code Cache`, `GPUCache`, `Service Worker\CacheStorage` | `%LOCALAPPDATA%\...\cache2` | Seguro | **Sim** |
| **Cookies** | `Network\Cookies` (e `Network\Cookies-journal`) | `Network\Cookies` | `cookies.sqlite` (+ `-wal`, `-shm`) | Privacidade (termina sessões logadas!) | **Não** |
| **Histórico de navegação** | `History` (+ `-journal`) — apagar linhas via SQL `DELETE` preservando estrutura ou apagar ficheiro? Apagar o ficheiro inteiro perde também os Bookmarks? **Não**: no Chromium `History` tem urls/visits/downloads E keyword search terms, mas não bookmarks (bookmarks estão em `Bookmarks` — nunca tocar!). Apagar ficheiro `History` recria-o vazio; alternativa mais cirúrgica: abrir SQLite read-write (`rusqlite` bundled!) e `DELETE FROM urls; DELETE FROM visits; DELETE FROM downloads; VACUUM;` com navegador fechado — mais limpo e sem corromper extensões que guardam estado. | igual Chromium | `places.sqlite` — **CUIDADO:** no Firefox `places.sqlite` contém **também os marcadores (bookmarks)** e favoritos na tabela `moz_bookmarks`! Nunca apagar `places.sqlite` inteiro! Executar SQL cirúrgico: `DELETE FROM moz_historyvisits; DELETE FROM moz_places WHERE id NOT IN (SELECT fk FROM moz_bookmarks); DELETE FROM moz_inputhistory;` (`VACUUM` só opcional). **Este detalhe é essencial para não destruir marcadores do Firefox!** | Privacidade | **Não** |
| **Histórico de transferências (só lista)** | No Chromium ficam na tabela `downloads`/`downloads_url_chains` de `History` — tratar como opção separada (`DELETE FROM downloads; DELETE FROM downloads_url_chains;` sem apagar o resto do histórico de navegação se escolhido isoladamente). | igual | `moz_annos` / anotações de transferência | Privacidade | **Não** |
| **Dados de formulários e preenchimento automático** | `Web Data` → `DELETE FROM autofill; DELETE FROM autofill_profiles;` | `Web Data` | `formhistory.sqlite` | Privacidade (apaga nomes/moradas guardados, não passwords) | **Não** |
| **Dados de sessões abertas / Tabs abertas** | `Sessions`, `Current Session`, `Current Tabs`, `Last Session`, `Last Tabs` | `Session Storage` (só dados de sessão web) | `sessionstore.jsonlz4`, `sessionstore-backups` (não apagar `recovery.jsonlz4` recente a meio de sessão) | Privacidade (fecha tabs restauráveis!) | **Não** |
| **Local Storage / IndexedDB / Service Workers de sites** | `Local Storage\leveldb`, `IndexedDB` (só por origem `http*`/`https*`, **excluir `chrome-extension_*`** para não destruir dados de extensões instaladas! Exclusão crítica), `Service Worker\Database` | `Local Storage` | `storage\default` (excluir `moz-extension+++...` para não destruir dados/extensões) | Atenção (faz logout de apps web SPA como Gmail/Discord web; pode apagar dados offline de PWAs!) | **Não** |

Regra de ouro transversal: **nunca tocar em** `Login Data` (palavras-passe), `Bookmarks`, `Bookmarks.bak`, `Preferences`, `Secure Preferences`, `Extensions`/`Extensions.settings`, chaves criptográficas `Local State` — mesmo no modo máximo, a menos que num futuro painel avançado existam limpadores de passwords explicitamente separados (recomendo **nunca incluir passwords** — risco sem benefício para limpeza de disco). Documentar isto na UI: *"Palavras-passe e marcadores nunca são tocados."*

- **CL-23 — Descoberta de perfis em runtime:** listar pastas de perfil existentes (`Default`, `Profile *`, `Guest Profile` no Chromium; secções `[Profile*]` com `Path` do `profiles.ini` no Firefox). Não assumir que todos os perfis têm todos os ficheiros: mostrar apenas categorias com pastas/ficheiros existentes e medir o tamanho real.
- **CL-24 — Verificação de integridade SQL:** para limpezas SQL (`History`, `places.sqlite`, `cookies.sqlite`, `formhistory.sqlite`), abrir com `rusqlite` com `PRAGMA busy_timeout = 2000`, executar transação atómica (`BEGIN IMMEDIATE` → `DELETE ...` → `COMMIT`), rollback automático em erro, e só aceitar se `PRAGMA integrity_check` rápido ou execução da transação correr bem. Se navegador estiver aberto, bloquear (via CL-04) em vez de arriscar base de dados corrompida.

### D. Sub-ferramenta: Aplicações (`CL-30` a `CL-32`)

Regras TOML de alto valor real para utilizadores Windows/gamers/criativos (testadas e com exclusões seguras):
- **GPU / Gráficos:** NVIDIA `DXCache` e `GLCache` (`%LOCALAPPDATA%\NVIDIA\DXCache`, `...\GLCache`, e `%LOCALAPPDATA%\D3DSCache` — cache de shaders DirectX, frequentemente vários GB, **100% segura** — o jogo só recompila shaders na primeira execução seguinte, aviso curto e honesto); AMD `DxCache`/`GLCache` (`%LOCALAPPDATA%\AMD\...`).
- **Gaming:** Steam (`steamapps\htmlcache`, `steamapps\shadercache` marcado como `Atenção — os jogos voltam a compilar shaders no primeiro arranque`, **nunca** tocar em `steamapps\common` — pasta dos jogos — nem `workshop\content` sem confirmação super explícita); Epic Games Launcher (`Saved\webcache*`, `Logs`).
- **Comunicação e Escritório:** Discord (`Cache`, `Code Cache`, `GPUCache` — nunca `Local Storage` por defeito), Microsoft Teams (`%APPDATA%\Microsoft\Teams\Cache`, `Code Cache`, `GPUCache` e Teams novo em `%LOCALAPPDATA%\Packages\MSTeams_*\LocalCache\Microsoft\MSTeams\Cache` — nunca apagar a raiz do pacote UWP do Teams inteira!), Slack (`Cache`, `Code Cache`), Spotify (`%LOCALAPPDATA%\Spotify\Storage` — cache de músicas offline; aviso: voltará a descarregar músicas — `Atenção`).
- **Desenvolvimento (apps desktop):** VS Code (`%APPDATA%\Code\Cache`, `CachedData`, `Code Cache`, `GPUCache`, `logs` — nunca `User\settings.json` nem `User\keybindings.json` nem `User\snippets`), Visual Studio caches temporários, Adobe Media Cache (`%APPDATA%\Adobe\Common\Media Cache`, `Media Cache Files` — `Seguro`, pode demorar a re-gerar miniaturas de vídeo).

### E. Sub-ferramenta: Limpeza Developer (`CL-40` a `CL-45`)

Expandir a vertente Developer atual (que já é boa por nunca varrer o disco inteiro sem raízes escolhidas — **manter essa regra: análise Developer sempre limitada a raízes que o utilizador adiciona**):
- **CL-40 — Mais tipos de artefactos de projeto:** além de `target` (Rust/Cargo) e `node_modules`, adicionar:
  - Front-end/JS: `.next`, `.nuxt`, `.turbo`, `.parcel-cache`, `.vite` (subpasta `node_modules/.vite` já coberta por `node_modules`), `dist` e `build` (**só** se existir `package.json` na pasta-pai que confirme ser projeto Node! Nunca apagar qualquer pasta chamada `build` ou `dist` em disco — falsos positivos enormes), `.cache` (só dentro de projeto com `package.json`).
  - Python: `__pycache__`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache`, `.venv`/`venv` (opt-in, aviso: recriar com `pip install`), `*.egg-info` (pasta imediata).
  - .NET: `bin` e `obj` — **só** quando existe `*.csproj`/`*.fsproj`/`*.sln` na pasta-pai ou pasta-avô (evita apagar `bin` de programas instalados!). Regra transversal importante: todas as deteções por nome genérico (`bin`, `build`, `dist`, `obj`) exigem marcador de projeto adjacente.
  - Java/JVM: `build` ou `target` — **só** se pasta-pai contém `pom.xml` ou `build.gradle`/`build.gradle.kts`; `.gradle` local do projeto.
  - Go/Dart/Outros: `vendor` (Go — opt-in, não pré-selecionado por defeito porque obriga a re-download), `.dart_tool`, `Pods` (não aplicável Windows salvo dev cross, opt-in).
- **CL-41 — Metadados úteis para decidir:** para cada artefacto, mostrar `Caminho`, `Tamanho`, `Última modificação` e **idade da última modificação do projeto** (ex.: `há 14 meses` — destacar projetos antigos > 6 meses sem tocar com badge `Projeto inativo` e opção `Selecionar apenas projetos inativos (> 180 dias)` — libertação de espaço com zero impacto no dia a dia!). Botão `Abrir no Explorador` e `Analisar no Disco`.
- **CL-42 — Caches globais de toolchains (fora das pastas de projeto — sub-secção separada com aviso):**
  - `npm` (`%LOCALAPPDATA%\npm-cache`): limpar preferencialmente via `npm cache clean --force` ou apagar subpasta `_cacache` (seguro). `Seguro`.
  - `pnpm` store (`%LOCALAPPDATA%\pnpm\store`): usar `pnpm store prune` via comando quando CLI existir (método nativo limpa referências órfãs em segurança), fallback pastas. `Seguro`.
  - `yarn` cache (`%LOCALAPPDATA%\Yarn\Cache`). `Seguro`.
  - `pip` cache (`%LOCALAPPDATA%\pip\cache` ou `pip cache purge`): usar `pip cache purge` se `pip` encontrado. `Seguro`.
  - `NuGet` (`%USERPROFILE%\.nuget\packages`): usar `dotnet nuget locals global-packages --clear` (método oficial — evita deixar ficheiros `.nupkg` a meio e pastas `.tmp`). `Seguro`.
  - `Cargo` (`%USERPROFILE%\.cargo\registry\cache`, `...\registry\src` opt-in, `...\git\checkouts` opt-in): nunca apagar `~/.cargo/bin` (executáveis instalados como `cargo`!). `Seguro`/`Atenção`.
  - `Gradle` (`%USERPROFILE%\.gradle\caches\modules-2\files-2.1` — caches de dependências; aviso primeiro build demora mais) e Maven (`~/.m2\repository` — **Atenção**, pode conter artefactos locais `mvn install` que não estão online! Por isso Maven `.m2\repository` deve ser sempre `Atenção` e não pré-marcado; preferir `~/.m2\repository` apenas seleção manual).
- **CL-43 — Docker completo:** manter imagens dangling e volumes reportados; adicionar (opt-in e sempre via API CLI `docker` com argumentos separados, nunca shell string):
  - Build cache (`docker builder prune --filter until=...` ou `docker buildx prune` com `--force` só depois da nossa confirmação — primeiro medir com `docker system df -v` / `docker system df --format json`).
  - Imagens não usadas (`docker image prune -a` — **perigoso** para quem trabalha offline: checkbox separada `Incluir imagens não usadas por contentores` marcada `Atenção`, default off; por defeito só dangling `-f` sem `-a` como já está!).
  - Contentores parados (`docker container prune` — listar nomes/imagens antes no preview e checkbox separada `Atenção`).
  - Volumes (já existem reportados, não apagados automaticamente — **manter essa decisão** ou só permitir seleção individual de volume anónimo não usado com dupla confirmação e aviso de perda de base de dados! Volumes guardam bases de dados Postgres/MySQL — jamais marcar volumes por defeito).
  - Reutilizar estrutura do `core::docker.rs` existente que já testa falha de ligação ao Docker com mensagem por item (boas práticas já presentes).

---

## 2.3 Módulo Disco — Análise estilo WizTree (`DK-xx`)

Este módulo deve seguir de perto a organização do **WizTree 4.33** (ver `wiztree-tree-map.jpg` e `wiztree-fileview.jpg` analisados). Layout proposto para o ecrã:

```
┌ Disco ─────────────────────────────────────────────────────────────────────────┐
│ Select: [ [C:] Disco Local (NTFS) ▾ ]  [ Analisar ] [ Analisar como Admin ⚡ ]    │
│ Análise concluída em 2,84 s · 1.442.310 ficheiros  ████████████ 100%              │
│                         │ Seleção: E:\Users\pedri\AppData                       │
│                         │ Espaço total:    878,3 GB   Livre: 348,7 GB (39,7%)    │
│                         │ Usado:           529,6 GB (60,3%)  Reservado: 14,7 MB │
├────────────────────────────────────────────────────────────────────────────────┤
│ Vista de Árvore   |   Vista de Ficheiros   |   Duplicados                         │
├──────────────────────────────────────────────┬─────────────────────────────────┤
│ Pasta                 │% da mãe│ Tamanho    │ Extensão │ Tipo      │ %   │ Tamanho │
│ [+][-] 📁 C:\         │ 100,0% ▓│ 529,6 GB   │ .vdi     │ Virtual…  │ 11% │ 39,5 GB │
│   [+][-] 📁 Users     │  43,1% ▓│ 150,2 GB   │ .dll     │ App…      │ 10% │ 40,7 GB │
│     [+][-] 📁 pedri   │  62,0% ▓│  93,1 GB   │ .zip     │ WinRAR    │ 7,8%│ 27,8 GB │
│ ... (árvore virtualizada, colunas: Pasta,     │ .exe     │ Aplic.    │ 7,7%│ 27,7 GB │
│  % da mãe (com barra inline), Tamanho, Alocado,│ ... (clique realça no treemap;      │
│  Itens, Ficheiros, Pastas, Modificado, Attr.)  │  duplo clique filtra só essa ext.) │
├──────────────────────────────────────────────┴─────────────────────────────────┤
│ Treemap (canvas, ~34% da altura da área central)            [Caminho do nó focado]│
│  ┌──────────────┐ ┌──────────────┐ ┌────────┐ ┌──────┐                          │
│  │ Windows      │ │ Users        │ │ Prog…  │ │ App… │  (retângulos coloridos    │
│  │ ┌────┐ ┌───┐ │ │ ┌────┐ ┌───┐ │ │ ┌────┐ │ │      │   por extensão, tamanho    │
│  └──────────────┘ └──────────────┘ └────────┘ └──────┘   proporcional ao MB)     │
├────────────────────────────────────────────────────────────────────────────────┤
│ Selecionados: 459.391 ficheiros · Tamanho: 41,7 GB · Alocado: 34,3 GB  E:\Windows │
└────────────────────────────────────────────────────────────────────────────────┘
```

### Especificação funcional da aba Disco

- **DK-01 — Barra superior de seleção e resumo (fiel ao WizTree):**
  - Dropdown de volumes fixos/removíveis detetados (`GetLogicalDrives` + `GetDriveTypeW` filtrando `DRIVE_FIXED` e `DRIVE_REMOVABLE` — nunca tentar analisar drives de rede mapeadas no arranque porque penduram a UI; redes só por caminho UNC escolhido manualmente). Mostrar etiqueta `C: Disco Local (NTFS)` e tamanho total.
  - Campo também aceita **caminho de pasta qualquer** (ex.: `D:\SteamLibrary`) com botão de diálogo nativo de escolha de pasta. Se pasta em vez de raiz de volume, usa varredura por árvore de pastas (fallback), nunca MFT inteira só para uma subpasta (a menos que o user peça modo MFT filtrado por prefixo — suportar prefixo na filtragem pós-leitura é fácil se já leu o volume!).
  - Botões: `Analisar` (modo rápido normal: usa MFT **sem elevação**? MFT direta exige `SeManageVolumePrivilege` / acesso ao volume raw — normalmente só administrador! **Decisão UX:** botão principal `Analisar` tenta leitura MFT rápida via helper elevado se o user autorizar, ou pergunta apenas na primeira vez com opção "Lembrar escolha"; e botão/modo `Varredura normal (sem elevação)` usa `FindExInfoBasic` paralelo). Na barra de estado direita e aqui em cima fica claro que modo está ativo: `Modo MFT (rápido)` vs `Modo varredura (sem admin)`.
  - Barra de progresso azul com texto `A ler MFT…` / `A construir árvore…` / `Concluído em X,XX segundos` e contador `N ficheiros`.
  - Caixa central `Seleção` com metadados do volume: `Total Space`, `Space Used (%)`, `Space Free (%)` (`GetDiskFreeSpaceExW` — chamada instantânea para estatísticas do volume, sem depender do scan!), `Reserved Space` (espelhar apenas se simples via `FSCTL_GET_VOLUME_INFORMATION`; se complexo, omitir Reserved Space em vez de inventar número).
- **DK-02 — Vista de Árvore (painel principal):**
  - Colunas exatas: `Pasta` | `% da mãe` (percentagem + barra de progresso fina preenchida atrás do texto, igual ao WizTree!) | `Tamanho` (tamanho lógico total da subárvore) | `Alocado` (tamanho alocado em clusters no disco — `GetCompressedFileSizeW` ou `allocation_size` do MFT; ficheiros sparse/comprimidos têm alocado < lógico) | `Itens` (ficheiros + pastas) | `Ficheiros` | `Pastas` | `Modificado` (`dd/mm/aaaa hh:mm`) | `Atributos` (letras `R` read-only, `H` hidden, `S` system, `A` archive, `D` directory, `L` link/reparse, `C` compressed — com legenda tooltip ao hover).
  - Primeira linha é a raiz selecionada, sempre expandida, com filhos ordenados por defeito por `Tamanho` descendente. Expandir uma pasta mostra apenas os filhos imediatos (carregados via IPC paginado do snapshot em memória no Rust).
  - Mostrar/ocultar colunas por botão direito no cabeçalho. Ordenação por qualquer coluna numérica (`%`, Tamanho, Alocado, Itens, Ficheiros, Pastas, Modificado) ordena os filhos de cada pasta respetivamente. Coluna `Pasta` ordena alfabeticamente.
  - Barra de filtro superior da árvore: caixa de filtro rápido por nome de pasta/ficheiro dentro do snapshot (filtra o grafo mantendo a cadeia de antepassados até à raiz — calculado em Rust e devolvido em streaming/páginas) + botão `Expandir tudo` / `Recolher tudo` (recolher até nível N: botão com seletor `Recolher para nível: [1▾]` para não explodir 1 milhão de nós abertos de uma vez — expandir até nível 1 ou 2 máximo, nunca "expandir tudo" num disco com 2M ficheiros sem aviso de memória!). Corrigir: botão `Recolher tudo` e `Expandir nível atual +1` — seguro e útil.
  - Ficheiros também podem ser mostrados na árvore? No WizTree a `Tree View` mostra **só pastas** na árvore (ficheiros aparecem no treemap e no File View / seleção). Oferecer toggle `Mostrar ficheiros na árvore` (default off — mais leve e igual ao WizTree).
  - Seleção na árvore: clique seleciona pasta; `Ctrl`/`Shift` multi-seleção; a barra de estado mostra `Selected Files: X Total Size: Y Allocated: Z` (soma de todos os ficheiros selecionados) e caminho da última seleção à direita.
  - Ações de pasta/ficheiro (botão direito): `Abrir no Explorador`, `Copiar caminho`, `Mostrar no treemap` (foca e faz zoom para esse nó), `Propriedades` (abre diálogo de propriedades do Windows via `ShellExecuteEx` `SEE_MASK_INVOKEIDLIST` verb `"properties"` — igual ao WizTree!), `Ignorar/extensão` não — para pastas: `Analisar só esta subpasta`; e **`Mover para a Reciclagem…`** (passa pelo núcleo de segurança SEC-02/SEC-03 com confirmação e blocklist — **pasta do sistema Windows/Program Files/system32 bloqueada ou exige alerta crítico**, e nunca preencher % calculada antiga depois de apagar: atualizar nó no grafo após remoção e reagregar pais para manter árvore coerente sem ter de re-analisar tudo!).
- **DK-03 — Painel `Extensões` à direita (dock):**
  - Largura ~300–340 px (redimensionável por splitter arrastável). Colunas: quadrado de cor (18×18 px) | `Extensão` | `Tipo de ficheiro` (descrição amigável: `.exe` → `Application`, `.jpg` → `JPEG image` — traduzir em PT-PT `Aplicação`, `Imagem JPEG` via tabela própria das top 100 extensões + fallback extensão simples) | `%` (percentagem do total do volume analisado) | `Tamanho` | `Alocado` | `Ficheiros` (contagem — nº de ficheiros dessa extensão, alinhado à direita como no WizTree).
  - Agregação exata no Rust em tempo de agregação do snapshot (`HashMap<ExtId, (count, logical_bytes, allocated_bytes)>` — extensões convertidas para lowercase; sem extensão agrupada sob `(Sem extensão)`, mais 1 linha especial `Outros (N extensões)` para o rabo longo: mostrar top 500 extensões ordenadas por tamanho e agregar o resto numa linha clicável `Mostrar todas` — evita listas de 20.000 extensões malucas em pastas de `node_modules`).
  - Interação:
    - **Clique simples** numa linha de extensão: seleciona-a e **realça todos os ficheiros dessa extensão no treemap** (bordas claras / outros escurecidos) e permite duplo clique → abre vista de ficheiros filtrada apenas por essa extensão.
    - Paleta de cores determinística por extensão (seed fixa por nome da extensão + grupos semânticos iniciais iguais ao WizTree: `.vdi`/`.vmdk` amarelo, `.dll`/`.sys` azul-aço, `.exe`/`.msi` vermelho-alaranjado, `.zip`/`.7z`/`.rar` amarelo-ouro, imagens `.jpg`/`.png`/`.gif` verde-lima, vídeos `.mp4`/`.mkv` violeta, áudio `.mp3`/`.flac` azul-claro, código/texto `.json`/`.ts`/`.rs` verdes pastel...). Garantir contraste mínimo e nunca cores idênticas para top 20 extensões (atribuição gulosa por distância de cor no espaço HSV/Lab sobre o top 50, cor determinística por hash para as restantes — assim o top 50 nunca tem duas cores indistinguíveis!).
- **DK-04 — Treemap (mapa de retângulos proporcionais):**
  - Renderização em **`<canvas>` HTML5 Canvas 2D** (não DOM/SVG para milhares de retângulos). Suporte `devicePixelRatio` para texto e bordas nítidas em ecrãs 125%/150% DPI (muito comum em Windows).
  - Algoritmo: hierarquia squarified treemap (`d3-hierarchy` `treemap().tile(treemapSquarify).paddingInner(1).paddingOuter(2).paddingTop(15)` ou implementação squarified própria sem dependência pesada — `d3-hierarchy` é tiny e testada, recomendo).
  - O que desenhar: subárvore do **nó focado** (inicialmente a raiz do scan; breadcrumbs no topo do treemap `[C:\] > Users > pedri` clicáveis para voltar a níveis anteriores, e duplo clique numa pasta do treemap faz zoom para dentro dela, botão direito → `Voltar ao nível anterior`/`Raiz`). Profundidade máxima desenhada ~6 níveis a partir do foco; filhos cujo retângulo resultante tenha `largura < 4 px` ou `altura < 4 px` (ou área `< 16 px²`) são fundidos num bloco `"Outros"` (cor neutra acinzentada ou respetiva cor média) — mantém layout rápido (< 2 ms para 5.000 retângulos).
  - Cores e etiquetas: cada bloco preenchido com a cor da extensão do ficheiro (ou cor dominante da pasta se representar pasta — como no WizTree cada retângulo pequeno é um ficheiro e os grupos têm moldura com o nome da pasta no topo `paddingTop`, tal como as caixas `Windows`, `Users`, `WinSxS` visíveis na imagem do WizTree!). Texto de nome+MB dentro do retângulo apenas quando cabe (largura > largura medida do texto + 6 px e altura > 14 px).
  - Interações mouse:
    - **Hover:** tooltip flutuante junto ao rato com caminho completo, `Tamanho: X MB`, `Alocado: Y MB`, `% do pai`, `Modificado: ...`; retângulo sob o rato fica com borda branca brilhante; mostra também no cabeçalho da árvore qual a linha correspondente (sincronização treemap ↔ árvore).
    - **Clique:** seleciona o ficheiro/pasta na árvore (faz scroll da árvore virtualizada até esse item se necessário e expande antepassados) e mostra os detalhes no `DetailsDock` (ou barra de estado como no WizTree).
    - **Duplo clique** numa pasta (área de título do bloco): entra nela (zoom); duplo clique num ficheiro: pedir confirmação leve antes de abrir com app predefinida (ou abrir `Explorer /select` para não executar ficheiros potencialmente suspeitos ao fazer duplo clique acidental — melhor: duplo clique faz zoom se pasta, e se ficheiro seleciona-o com opção `Abrir` no contexto).
    - **Botão direito:** menu de contexto com as ações de `DK-02` (incluindo `Enviar para Reciclagem…`).
- **DK-05 — Vista de Ficheiros (`File View`, fiel ao `wiztree-fileview.jpg`):**
  - Barra de opções no topo:
    - Rádios: `(•) Procurar só no nome do ficheiro` `( ) Procurar no caminho completo`
    - `Máx. ficheiros a mostrar: [ 1.000 ▾ ]` (opções 500, 1.000, 5.000, 10.000, 50.000)
    - Checkbox `Incluir pastas` (default off)
    - Dropdown extensão ativa (se filtrada pelo painel Extensões, mostra chip `Extensão: .zip ×` removível)
    - Campo de pesquisa com botão `Limpar` e dropdown colapsável de filtros.
  - Tabela ordenável das maiores entradas do snapshot: `Nome do ficheiro` | `Caminho` | `% do volume` (com barra) | `Tamanho` | `Alocado` | `Modificado` | (`Tipo`).
  - Cálculo eficiente: não ordenar 1,5 milhões de itens em JSON! No Rust, usar `select_nth_unstable` / heap limitado de tamanho `max_files` (1000 a 50.000) sobre o vetor de índices de ficheiros do snapshot — complexidade `O(N log K)` com memória mínima, devolve milissegundos (~10–40 ms para 1,5M ficheiros). Se o utilizador ordenar por nome, calcular sort sobre os top K do filtro ou limitar com aviso; para ordenação por Tamanho/Alocado/Data com filtro de nome, filtrar primeiro e fazer heap de tamanho K. Suportar paginação real se `max_files` grande.
- **DK-06 — Modo `Duplicados` (como o File View → Duplicate Files do WizTree 4.19, mas mais seguro):**
  - Pipeline em 3 etapas para não ler terabytes de disco desnecessariamente:
    1. **Agrupar por tamanho lógico exato:** só ficheiros com tamanho > 0 que partilham exatamente o mesmo tamanho com outro ficheiro são candidatos (descarta 95% de imediato). Ignorar ficheiros de 0 bytes por defeito (checkbox `Incluir ficheiros de 0 bytes` off).
    2. **Hash rápido de amostras:** dos grupos restantes, ler até 64 KB do início + 64 KB do meio + 64 KB do fim (ou ficheiro inteiro se < 192 KB) usando leitura paralela (limite de 4–8 threads de I/O para não saturar HDD) com hash rápido (`xxh3` ou `blake3` — usar crate `blake3` que também usamos para a passagem final). Criar subgrupos com igual hash de amostra.
    3. **Hash completo (`blake3` streaming em buffers de 1 MB):** só para candidatos que ainda coincidem após amostra. Revalidar que tamanho e mtime não mudaram entre passos (proteção contra ficheiro a ser escrito). Progresso por bytes lidos e cancelamento real (`CancellationToken`).
  - UI de resultados: grupos expansíveis (`Grupo 1 — 4 cópias · 1,20 GB por cópia · desperdiçado: 3,60 GB`), mostrando Caminho, Tamanho, Pasta, Data de modificação. Opções de auto-seleção inteligentes e conservadoras: dropdown `Selecionar cópias automáticas ▾`: `Manter cópia mais antiga` / `Manter cópia mais recente` / `Manter caminho mais curto` — **sempre deixa 1 ficheiro por grupo desmarcado e mostra claramente qual será apagado**. **Excluir de auto-seleção** quaisquer ficheiros sob `C:\Windows`, `C:\Program Files*` e pastas de sistema (`System Volume Information`, etc.) — ficheiros de sistema com conteúdo igual não são "duplicados inúteis", são hardlinks/cópias necessárias ao sistema!
  - Ação final passa sempre por confirmação com lista de tamanhos e move para **Reciclagem** (`IFileOperation` `FOF_ALLOWUNDO`) por defeito.
- **DK-07 — Comparação entre scans ("O que cresceu desde a última análise?") — diferenciador face ao WizTree:**
  - Ao guardar um scan na pasta de dados da app (`%LOCALAPPDATA%\Cleanarator\disk-scans\<volume>-<timestamp>.cscan.zst` — snapshot serializado compacto com `zstd`, ~30–80 MB comprimido para 1,5M ficheiros), oferecer dropdown `Comparar com análise anterior ▾` ao lado de `Analisar`.
  - Vista comparativa mostra pastas/ficheiros com maior aumento de bytes (`+12,4 GB`), novos ficheiros grandes e ficheiros apagados — ideal para descobrir *"o que encheu o meu disco esta semana"* (ex.: logs do Docker, snapshots do WSL2 `ext4.vhdx`, caches de jogos). Muita gente prefere isto a treemap para perceber fugas de espaço recorrentes.
- **DK-08 — Casos especiais e integração:**
  - Ficheiros de sistema gigantes como `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`, `ext4.vhdx` (WSL2 — muito relevante para quem usa Docker Desktop no Windows! Docker Desktop guarda `ext4.vhdx` em `%LOCALAPPDATA%\Docker\wsl\` e muitas vezes tem 40–100 GB!): quando o maior ficheiro do disco for um `.vhdx` do WSL/Docker, mostrar dica inteligente (não apagar `.vhdx` com `rm` enquanto o WSL corre! Em vez disso sugerir ação orientada: `compact` do VHDX com `wsl --shutdown` + `diskpart`/`Optimize-VHD` explicado passo a passo, sem execução automática às cegas). Nota fantástica de valor real para um utilizador Windows com Docker — quase nenhum cleaner faz isto bem.
  - Integração bidirecional com resto da app: `DetailsDock` de Programas e de Limpeza Developer ganha botão `Ver no Disco` (abre módulo Disco já com a pasta focada e filtrada).

### Arquitetura técnica de leitura ultra-rápida do Disco

- **DK-20 — Motor 1: leitura da MFT (NTFS, < 5 segundos por milhão de registos):**
  - Requer administrador (ou `SeBackupPrivilege`). Executado **no helper elevado** `cleanarator-mft.exe` (ver SEC-10), que **apenas lê e devolve registos brutos compactados** ao processo principal (o processo não elevado faz a construção da árvore, agregação e UI — minimiza código privilegiado).
  - Abertura do volume: `CreateFileW("\\\\.\\C:", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL)` (flags `FILE_FLAG_SEQUENTIAL_SCAN` se ler em blocos contíguos; se random seek via `ReadFile` por offsets de clusters do `$MFT` com `SetFilePointerEx`, evitar `FILE_FLAG_SEQUENTIAL_SCAN` para o OS não fazer read-ahead errático, usar buffering próprio de 1–4 MB).
  - Obter informação NTFS via `DeviceIoControl` `FSCTL_GET_NTFS_VOLUME_DATA` → `NTFS_VOLUME_DATA_BUFFER` (`MftValidDataLength` = fim real da MFT, `BytesPerCluster`, `BytesPerFileRecordSegment` — tipicamente 1024, nunca assumir 1024 cegamente: calcular a partir de `ClustersPerFileRecordSegment` ou `BytesPerFileRecordSegment`!). Localizar início físico do `$MFT` lendo o registo 0 do MFT (offset `MftStartLcn * BytesPerCluster`) e lendo o seu atributo `$DATA` (0x80) não residente (data runs / runlist do `$MFT` — fragmentação do MFT é rara mas existe; seguir os data runs da runlist dá leitura exata do ficheiro MFT completo sem lacunas). Alternativa Windows 10+ simples: `FSCTL_GET_NTFS_FILE_RECORD` por lotes (mais lento que ler por blocos porque tem chamada IOCTL por registo/lote pequeno, mas evita parsear runlist; melhor estratégia de produção: **ler `$MFT` sequencialmente seguindo a runlist em blocos de 4 MB** — é o método usado pelo WizTree/Everything, atinge centenas de milhares de registos/s em NVMe e GB/s em cache).
  - Parsing de cada `FILE_RECORD` (projetar `src-tauri/src/core/disk/mft.rs`):
    - Verificar assinatura `FILE` (ignorar registos com `BAAD` ou vazios e registos fora de `MftValidDataLength`).
    - Aplicar **Update Sequence Array (USA) fixups** obrigatórios: offsets em `0x04` (`usa_offset`) e `0x06` (`usa_count`); verificar que as últimas 2 palavras (16 bits) de cada setor de 512 bytes coincidem com `usn` em `usa_offset`, e substituir por `usa[1..]` originais — **sem USA fixups os nomes e tamanhos corrompem-se nos limites de setor** (fonte nº 1 de bugs em leitores MFT caseiros!).
    - Flags em `offset 0x16` (16 bits): bit `0x0001` (`FILE_RECORD_IN_USE`) tem de estar ativo — registos marcados livres são ficheiros apagados antigos e devem ser ignorados. Base record (`offset 0x20` `BaseFileRecordSegment` != 0): atributos `$DATA` adicionais em registos de extensão pertencem ao ficheiro principal — agregar tamanho de atributos `$DATA` ao `base_reference` (ou mapear `file_ref → base_ref` antes de somar tamanhos). Essencial para ficheiros grandes fragmentados com atributos em extension records!
    - Iterar atributos a partir de `offset_to_first_attribute` (`u16` em `0x14`) até `0xFFFFFFFF` (`END`):
      - `$FILE_NAME` (`0x30`, residente): contém `parent_file_reference` (8 bytes), `file_name_length` (em caracteres UTF-16, 1 byte no offset `0x40` do atributo), `namespace` (offset `0x41`: `0` = Win32, `1` = DOS 8.3 (`PROGRA~1`), `2` = DOS+Win32, `3` = POSIX/Win32). **Regra de escolha do nome:** preferir namespace `1`? Não — namespace `0` ou `3` (Win32) primeiro; só usar `1` (DOS) se não houver outro (senão a pasta aparece como `PROGRA~1` em vez de `Program Files`!). Ignorar entradas DOS quando exista Win32 com o mesmo parent.
      - `$DATA` (`0x80`): para não residente, `real_size` em offset `0x30` (8 bytes) e `allocated_size` em offset `0x28` (8 bytes) do cabeçalho do atributo não residente; para residente (`non_resident == 0`), tamanho = `value_length` (`u32` no offset `0x10` do cabeçalho residente) e alocado aproximado = value_length arredondado a clusters (ou 0 bytes alocados para ficheiros muito pequenos guardados no próprio MFT — resident files ocupam ~0 clusters fora do MFT: usar `allocated_size` coerente — ficheiros < ~700 bytes vivem dentro do MFT, WizTree mostra `Allocated` deles como 0! Replicar esse detalhe fiel ao WizTree). Só contabilizar `$DATA` **sem nome** (default data stream) no tamanho principal? Alternatives data streams (ADS) existem — para fidelidade com Explorer/WizTree, usar tamanho do stream padrão (o primeiro `$DATA` sem nome ou de nome `""`), ignorando ADS na soma principal (documentado nas Opções).
    - Atributos de arquivo (`u32` flags no `FILE_NAME` offset `0x38` ou atributo `$STANDARD_INFORMATION` `0x10`): usar `file_attributes` de `$STANDARD_INFORMATION` (offset `0x20` do conteúdo, u32 — mais fiável que `$FILE_NAME` para `HIDDEN`/`SYSTEM`/`REPARSE_POINT`/`DIRECTORY`).
    - Chave única de cada registo: **`file_reference` completo de 64 bits** (48 bits índice + 16 bits sequence number) — nunca só o índice de 48 bits, porque o NTFS reutiliza slots do MFT e o `sequence number` distingue a geração atual de entradas antigas; e para ligar filho a pai, ler também `parent_file_reference` completo de 64 bits do `$FILE_NAME`. Isto evita juntar pastas antigas apagadas a pastas novas reutilizadas.
    - Ficheiros com vários hardlinks (múltiplos `$FILE_NAME` para o mesmo `file_reference`): criar nós de diretório na árvore para cada entrada de nome (para o utilizador ver o caminho onde está), mas **só somar `size` e `allocated` ao total do volume uma única vez** por `file_reference` (controlar num `HashSet<u64>` ou bitset por índice de MFT para marcar tamanhos já contabilizados no total; e na agregação da árvore marcar com flag `is_secondary_hardlink` para não duplicar ao somar irmãos, igual abordagem de scanners profissionais). Documentar comportamento.
    - Reparse points / junctions (`file_attributes & 0x400`): nó marcado `is_reparse = true`; na leitura MFT os filhos reais do outro volume aparecem com parent FRN dentro deste volume apenas se forem ligações de diretório do mesmo volume — para não duplicar pastas por junctions (`C:\Documents and Settings` → `C:\Users`!), **não percorrer subárvores de junctions na agregação de tamanhos** (marcar junction com tamanho 0 para agregação e excluir suas subárvores artificiais ao montar a árvore — regra: para cada FRN de pasta, se existirem múltiplos caminhos devido a junction, calcular tamanho a partir da localização canónica e não da entrada de junction; simplificação robusta: filtrar na construção da árvore qualquer entrada cujo próprio registo tenha `REPARSE_POINT` e seja junction de diretório — não expandir os seus filhos ligados). Evita duplicar GBs em `Documents and Settings` / `Application Data` (Windows tem dezenas de junctions de compatibilidade em cada perfil! Se o parser MFT seguir `C:\Users\pedri\AppData\Local\Application Data` recursivamente, cai num ciclo infinito `Application Data\Application Data\...` — famoso bug de scanners que leem MFT sem tratar reparse points!). **Mitigação obrigatória e testada em unit tests:** durante a montagem da árvore por relações `parent_ref → child`, nunca descer para dentro de um nó com `is_reparse == true` (tratá-lo como folha sem filhos na árvore).
  - Construção da árvore e agregação (no processo principal):
    - Estrutura compacta SoA (Structure of Arrays) em Rust:
      ```rust
      struct DiskNode {
          parent: u32,          // índice no vetor de nós (u32::MAX para raiz)
          first_child: u32,     // índice do primeiro filho (contíguos após sort final!)
          child_count: u32,     // número de filhos imediatos
          name_id: u32,         // índice na tabela de strings internadas
          ext_id: u16,          // índice da extensão (65535 = pasta / outro)
          flags: u16,           // bitflags: is_dir, hidden, system, reparse, readonly, compressed...
          logical_size: u64,
          allocated_size: u64,
          mtime: i64,           // segundos desde epoch (convertidos de FILETIME)
          file_count: u32,      // agregados (para pastas)
          dir_count: u32,       // agregados (para pastas)
          total_items: u32,
      }
      ```
      1,5 milhões de nós × ~64 bytes = **~96 MB de RAM** no processo Rust — aceitável e muito mais leve que milhões de `String`/`Box`/`HashMap` soltos. Para deduzir ~60 MB adicionais usar compactação de ponteiros (`u32`) em vez de `usize` (64-bit ponteiros dobram memória — usar índices `u32` em vez de `Box` é decisão de performance chave). Tabela de strings com interning (`HashMap<Rc<str>, u32>` ou `String` indexada, nomes repetidos como `node_modules`, `src`, `index.js` são partilhados uma única vez!).
    - Resolução de raiz de cada nó: levantar `parent` até encontrar `parent == root_frn` (ou FRN ausente no mapa, ex.: ficheiro órfão sem diretório pai visível — colocar em subpasta virtual `"(Sem pasta / itens órfãos)"` em vez de descartar silenciosamente, para a soma bater certo com os bytes do volume!). Ordenação dos filhos contíguos em `Vec<u32>` de índices ordenada por `(logical_size desc)` em fase de build paralela (Rayon `par_sort_unstable_by` por fatias de irmãos) — depois disso `get_children(node_id)` é um `slice` contíguo em memória O(1) + fatia paginada instantânea.
    - Cálculo de totais por subárvore: passagem **iterativa em pós-ordem** (`Vec<(idx, visited_bool)>` explícita em heap, nunca recursão na stack do sistema para não dar stack overflow com árvores profundas ou ciclos corrompidos do MFT — fazer também deteção de ciclo de pais com limite de profundidade máxima 1024!). Soma de `logical_size`, `allocated_size`, `file_count`, `dir_count` propagada para `parent` (cada nó soma a filhos na passagem reversa de uma ordenação topológica garantida — gerar `topo_order` em pre-order iterativo e percorrer `.rev()` para somar filhos em pais em `O(N)` exato sem recursão!).
- **DK-21 — Motor 2: varredura paralela de sistema de ficheiros (`walkdir` rápido custom, sem admin):**
  - Usado quando não há permissão MFT, para caminhos em subpastas, ou sistemas de ficheiros não-NTFS (exFAT de discos externos — comum em pens/exFAT para projetos).
  - Win32 API com `FindFirstFileExW` usando **`FindExInfoBasic`** (não pede `cAlternateFileName` DOS 8.3 — evita carregar/detalhar short names no driver NTFS, ~30–50% mais rápido!) e flag `FIND_FIRST_EX_LARGE_FETCH` (no Windows 10+ o sistema devolve lotes maiores de entradas por IOCTL — enorme ganho de velocidade).
  - Não abrir handles de ficheiros para medir tamanho: `WIN32_FIND_DATAW` já contém `nFileSizeHigh`, `nFileSizeLow`, `dwFileAttributes` e `ftLastWriteTime` — zero syscalls extra por ficheiro! Para `Allocated` exato por clusters em walk normal, obter tamanho alocado apenas onde necessário ou estimar por `round_up(size, cluster_size)` do volume (`GetDiskFreeSpaceW` para setores/clusters — nota: `GetCompressedFileSizeW` abre handle; para não matar performance em modo não-admin, usar estimativa de clusters salvo quando o ficheiro tem `FILE_ATTRIBUTE_COMPRESSED` ou `FILE_ATTRIBUTE_SPARSE_FILE`, onde abrimos `GetCompressedFileSizeW` só para esses! Documentar que `Alocado` em modo walk é aproximado para ficheiros não comprimidos).
  - Paralelismo com fila work-stealing (`crossbeam-deque` `Injector` + workers `std::thread` fixos = nº de núcleos lógicos, tipicamente 8–16 workers) processando diretórios; push/pop de entradas e junção em grafo com locks mínimos (cada thread constrói sub-blocos locais e funde por índice de diretório `AtomicU32` uma única vez por diretório concluído). Profundidade máxima configurável (ex.: 64) com deteção de ciclo por caminho canónico e nunca descer em junctions/symlinks (`dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT`).
- **DK-22 — Transporte entre processos (helper MFT → app principal):**
  - O helper elevado escreve para uma Named Pipe `\\.\pipe\cleanarator-mft-<uuid>` (criada pelo processo não elevado com ACL restrita ao SID do utilizador atual via `ConvertStringSecurityDescriptorToSecurityDescriptorW("D:(A;;GA;;;<UserSID>)")` — só o nosso utilizador pode ligar ao pipe).
  - Formato binário compacto **sem JSON** para milhões de registos (JSON de 1,5M linhas seria ~200 MB e demoraria segundos a fazer parse): cabeçalho `b"CNDK"`, versão `u32`, depois array de registos flat binary via `bincode` / `postcard` ou layout `#[repr(C)]` packed validado com campos: `file_ref: u64`, `parent_ref: u64`, `size: u64`, `alloc: u64`, `mtime: i64`, `attrs: u32`, `name_len: u16` seguido de bytes UTF-8 do nome — enviado em blocos de 50.000 registos com prefixo de comprimento `u32` (`tokio::io` framing `LengthDelimitedCodec` com limite máximo de 8 MB por frame para nunca alocar memória sem limite!).
  - Helper é executado uma vez por scan (`cleanarator-mft.exe --pipe \\.\pipe\... --volume C: --token <nonce>`) e termina logo a seguir à entrega. **Zero elevação permanente a correr no sistema.**

---

## 2.4 Módulo Ferramentas (`TL-xx`)

Sub-ferramentas na sub-barra lateral interna (padrão `Tools` do Revo):

- **TL-01 — Histórico e Relatórios** (substitui o antigo módulo `Relatório` de topo e o "só última operação em memória"):
  - Lista cronológica persistente (SQLite) de todas as operações (`Limpeza`, `Desinstalação`, `Forced Uninstall`, `Limpeza de resíduos`, `Eliminação a partir do Disco`, `Criação de backup`).
  - Colunas: `Data e hora` | `Tipo` | `Alvo / resumo` | `Tamanho libertado` | `Resultado` (`Concluído`, `Parcial (3 falhas)` — âmbar, `Falhou` — vermelho, `Cancelado`).
  - Clicar numa operação mostra no painel inferior/direito os itens removidos com estado individual e motivo exato da falha em linguagem clara; filtro por tipo de operação, intervalo de datas e botão de pesquisa; botão `Exportar seleção ou filtro` (`CSV`, `HTML` legível para imprimir, `JSON` para backup técnico) — exportação HTML bem formatada dá utilidade ao antigo "relatório" sem ser só CSV.
  - Política de retenção configurável (`Manter 90 dias` / `500 operações` por defeito, com opção limpar histórico manualmente — nota: limpar histórico não apaga backups `.reg`, que têm gestão própria).
- **TL-02 — Backups e Restauro (equivalente ao `Backup Manager` do Revo):**
  - Lista de backups de registo e manifestos de eliminação guardados em `%LOCALAPPDATA%\Cleanarator\Backups\<AAAAMMDD-HHMMSS>-<operacao>\` contendo `manifest.json` + ficheiros `.reg` exportados + lista de itens movidos para Reciclagem.
  - `manifest.json` inclui: timestamp, versão da app, ação de origem, utilizador/elevação usado, lista de chaves de registo apagadas (caminho exato hive + subkey, valores, exportação completa da subchave para `.reg` separado), lista de ficheiros/pastas apagados (caminho original, tamanho, método: `recycle_bin` ou `permanent`, IDs `$I` da Reciclagem quando aplicável para restauro direto), código de saída do uninstaller.
  - Ações por backup:
    - `Restaurar registo` (importa os ficheiros `.reg` via `RegRestoreKey` ou `reg.exe import` em processo filho sem shell string injection; pede elevação se contiver `HKEY_LOCAL_MACHINE`; reabre a verificação dos itens depois).
    - `Ver itens na Reciclagem` / `Restaurar ficheiros` (usa `IFileOperation` com undo da Reciclagem ou leitura dos ficheiros `$I<...>` correspondentes para devolver `$R<...>` ao caminho original guardado no `$I` header — ver `SEC-04`; em caso de conflito porque já existe pasta com mesmo nome no local original, pergunta `Substituir / Mudar nome / Ignorar` em vez de sobrescrever dados atuais!).
    - `Apagar backup` (confirmação simples; nunca apaga automaticamente backups associados a operações da última semana sem avisar).
- **TL-03 — Arranque do Windows (Autorun Manager, estilo Revo Tools):**
  - Tabela agrupada por localização (`Localização: Registo HKCU\...\Run`, `HKLM\...\Run (32-bit)`, `HKLM\...\Run (64-bit)`, `Pastas de Arranque`, `Tarefas Agendadas` — tarefas opcionais com filtro "só de terceiros, não Microsoft"):
    - Colunas: `Nome de arranque` | `Ativo` (checkbox on/off — **desativar usa o mecanismo oficial do Windows Task Manager**: mover renomeando valor para chave `...\Explorer\StartupApproved\Run` com primeiro byte `03 00 00 00...` para desativado e `02 00 00 00...` para ativado, preservando o valor original em vez de o destruir! Isto faz com que fique sincronizado com o Gestor de Tarefas do Windows — detalhe técnico profissional), `Comando / Caminho de arranque`, `Descrição`, `Publicador` (ler cabeçalho de versão do `.exe` alvo via `GetFileVersionInfoW` / `VerQueryValueW` — `CompanyName` e `FileDescription` para preencher `Publicador` e `Descrição` reais!), `Estado` (`EM EXECUÇÃO` verde / `NÃO EM EXECUÇÃO` / `INVÁLIDO` vermelho se o `.exe` já não existe — mostrar `INVALID` a vermelho como no screenshot `obj129` do Revo!).
  - Ações no ribbon contextual desta sub-ferramenta: `Ativar` / `Desativar`, `Eliminar entrada` (com confirmação — remove valor ou move `.lnk` da pasta Startup para backup), `Abrir localização do ficheiro`, `Propriedades`.
  - Exige elevação apenas para alterar entradas em `HKLM` (HKCU funciona sem admin).
- **TL-04 — Atalhos das Ferramentas do Windows** (igual à sub-ferramenta `Windows Tools` do Revo Free): grelha simples com ícones do Windows que abrem ferramentas nativas (`appwiz.cpl` Programas e Funcionalidades, `cleanmgr.exe` Limpeza de Disco clássica, `msconfig` Configuração do Sistema, `services.msc` Serviços, `taskmgr` Gestor de Tarefas, `ms-settings:storagesense` Armazenamento do Windows, `regedit` Regedit — com aviso, `control.exe` Painel de Controlo, `perfmon` Monitor de Desempenho, `resmon` Monitor de Recursos). Custo de implementação baixíssimo e dá exatamente aquela sensação de "caixa de ferramentas Windows" do Revo.
- **TL-05 — Atalhos inválidos (`Broken Shortcuts`):** varre Menu Iniciar (todos os utilizadores + utilizador atual), Ambiente de Trabalho (atual + público) e Favoritos do Explorador procurando ficheiros `.lnk` cujo alvo (`IShellLinkW::GetPath` ou `Win32ShortcutTarget`) aponta para caminho inexistente ou vazio com argumento inválido. Lista com origem da pasta, alvo quebrado e `Eliminar selecionados` (move para Reciclagem, default opt-in). Nunca detetar falsos positivos de atalhos para **pasta** que existe nem atalhos de URL (`.url` fica de fora salvo teste HTTP opcional — não fazer HTTP checks, deixar só alvos locais!).
- **TL-06 — Destruição permanente de ficheiros (File Shredder, opcional — fase final):**
  - Acesso apenas por `Ferramentas → Destruição permanente` (nunca misturado com limpeza normal) ou menu de contexto avançado.
  - Método: sobrescrever o conteúdo do ficheiro em passes (1 passo zeros + verificação de comprimento — **não vendemos "7 passes DoD" como garantia**), renomear ficheiro para nome aleatório antes de apagar e repor timestamps, depois `DeleteFileW`.
  - **Aviso obrigatório e honesto na UI:** *"Em discos SSD, NVMe e com formatação moderna (NTFS com wear leveling, TRIM), sobrescrever ficheiros não garante a eliminação física de todas as cópias nos blocos flash, e desgasta o disco. Para dados realmente sensíveis, usa BitLocker/cifragem completa do disco. Para apagar ficheiros individuais em HDD isto reduz recuperação por software comum."* Oferecer `Grau: Padrão (1 passo)` por defeito e `3 passos` — sem promessas falsas.

---

## 3. Segurança, Privilégios, Blocklist e Reversibilidade (`SEC-xx`)

Sem isto a app pode causar danos irreversíveis. Esta secção tem precedência sobre features.

- **SEC-01 — Blocklist dinâmica por sistema e regras cirúrgicas de exceção:**
  - Resolver raízes reais do Windows via `GetWindowsDirectoryW` e `GetSystemWindowsDirectoryW` (pode não ser `C:\Windows`!) e variáveis expandidas.
  - Estrutura de regras separada: `PROTECTED` (árvore inteira bloqueada), `ROOT_ONLY` (a pasta em si é protegida, o conteúdo permitido — usar para `%TEMP%`, `%SystemRoot%\Temp`, `Recycle.Bin\<SID>`, `SoftwareDistribution\Download` para nunca apagar a pasta-mãe que o Windows espera existir com permissões específicas!), `EXACT` (caminho exato bloqueado, ex.: executáveis core), e `ALLOW_SUBTREE` explícita (apenas listas estreitas de exceções à proteção de `C:\Windows`, como `%SystemRoot%\Temp\*` para filhos imediatos de Temp — avaliado na ordem correta: primeira regra `ALLOW_SUBTREE` mais específica verificada por comprimento de prefixo; se há dúvida, bloqueia).
  - Ordem de avaliação formal: (1) se caminho é raiz de volume (`C:\`) → bloqueado; (2) se corresponde a raiz protegida `ROOT_ONLY` → bloqueado como item selecionável, mas permitido listar filhos; (3) se corresponde a `ALLOW_SUBTREE` cujo prefixo é **mais profundo** que o `PROTECTED` que a engloba (ex.: `C:\Windows\Temp` > `C:\Windows`) → permitido sujeito às restrições da própria regra; (4) caso contrário, se corresponde a qualquer `PROTECTED` (`C:\Windows`, `C:\Program Files\Windows*`, `C:\Program Files (x86)\Windows*`, `C:\ProgramData\Microsoft\Windows`, `C:\Boot`, `C:\EFI`, `C:\Recovery`, `C:\System Volume Information`, perfis de sistema, pastas `ProgramData` de serviços críticos) → **bloqueado**; (5) caminhos dentro de pastas de programas instalados (`InstallLocation` de qualquer programa existente) → `BLOCKED_FOR_GENERAL_CLEAN` (só podem ser removidos no contexto de desinstalação/forçada daquele programa específico, nunca por regra de cache genérica!). Esta regra (5) evita o horror de um cleaner apagar "cache" dentro de `C:\Program Files\AlgumPrograma` e partir o programa.
  - Proteger também `bootmgr`, `ntldr`, `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`, `DumpStack.log.tmp` na raiz de volumes.
- **SEC-02 — Proteção contra Junctions, Symlinks, Canonicalização e TOCTOU:**
  - Em qualquer scan recursivo ou eliminação recursiva, usar `CreateFileW` com `FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT` e verificar `dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT` (também via `GetFileInformationByHandleEx` `FileAttributeTagInfo` para confirmar `ReparseTag` `IO_REPARSE_TAG_MOUNT_POINT` ou `IO_REPARSE_TAG_SYMLINK`).
  - Se for reparse point: **eliminar apenas a ligação** (`DeleteFileW` para symlink de ficheiro / `RemoveDirectoryW` para junction — `RemoveDirectoryW` remove o ponto de montagem sem apagar o conteúdo alvo!), **nunca** `fs::remove_dir_all` recursivo que nalgumas versões/implementações atravesse junctions e apague o conteúdo real da pasta de destino (ex.: uma junction em Temp a apontar para `C:\Users\pedri\Documents` seria catastrófica se seguida!). Teste unitário obrigatório: criar pasta alvo com ficheiro sentinela + junction em Temp apontando para ela → limpar Temp → **ficheiro sentinela continua intacto** e junction removida!
  - Revalidação imediata antes de apagar (`revalidate_and_delete` num único fluxo síncrono curto no momento da chamada a eliminar, não usar listas geradas há 20 minutos sem verificar): confirmar que o item continua a existir, continua dentro da raiz permitida da operação (caminho canónico via `GetFinalPathNameByHandleW` começa pelo prefixo da raiz canónica — converte links de volume `\Device\HarddiskVolumeX\...` para `C:\...` com `QueryDosDeviceW` para comparar strings!), não tem `FILE_ATTRIBUTE_REPARSE_POINT` se não for permitido link, e tamanho/caminho correspondem ao que o utilizador viu no diálogo. Se mudou entretanto (ex.: ficheiro recém-criado depois do scan), reportar `Item alterado desde a análise — ignorado por segurança` em vez de apagar às cegas.
  - Manter handles abertos com `FILE_SHARE_READ | FILE_SHARE_WRITE` (sem `FILE_SHARE_DELETE`? Melhor abrir com `DELETE` access e `FILE_FLAG_OPEN_REPARSE_POINT` e apagar por handle usando `SetFileInformationByHandle(FileDispositionInfoEx)` quando aplicável — permite eliminar um ficheiro exato pelo handle que acabámos de inspecionar, **eliminating a race window entre verificar e apagar**! Em Windows 10 RS1+, `FileDispositionInfoEx` com `FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS` ou `FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE` permite marcar o handle aberto para eliminação imediata de forma atómica e segura. Fallback para `DeleteFileW`/`RemoveDirectoryW` quando API devolver não suportado). Este é um padrão anti-TOCTOU de nível profissional.
- **SEC-03 — Envio para a Reciclagem via `IFileOperation`:**
  - Implementar `core/recycle.rs` usando COM (`CoInitializeEx` em thread STA dedicada para chamadas de shell — `IFileOperation` exige apartamento STA para funcionar corretamente e mostrar diálogos/erros consistentes): criar `CoCreateInstance(&FileOperation, None, CLSCTX_ALL, ...)` → `SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT)` → para cada item `SHCreateItemFromParsingName(path)` → `DeleteItem(item, None)` → `PerformOperations()` → verificar `GetAnyOperationsAborted()`.
  - Resultados por item: `IFileOperation` agrupa a operação; para relatório **por item** fiável usar um `IFileOperationProgressSink` próprio (implementação COM simples em Rust via `windows` crate `#[implement(IFileOperationProgressSink)]`) que recebe callbacks `PostDeleteItem` com `hrDelete` por item (`psf` → código HRESULT → mensagem Win32 formatada via `FormatMessageW`). Isto dá lista de sucesso/falha por ficheiro sem depender de adivinhação! Se implementação do sink adicionar complexidade excessiva na primeira iteração, alternativa pragmática com relatório exato por item: invocar `IFileOperation` em pequenos lotes (ex.: 100 ficheiros do mesmo volume por lote, verificando existência pós-operação) — recomendo implementar `IFileOperationProgressSink` desde início (é ~80 linhas Rust com macro `implement`).
  - Limitar tamanho enviado à Reciclagem (se item > ~10 GB e sem espaço na quota da Reciclagem, o Windows pergunta normalmente se quer apagar permanentemente; como `FOF_NOCONFIRMATION` está ativo para não aparecer diálogo duplicado fora do nosso fluxo, se `hrDelete` falhar por exceder capacidade da Reciclagem (`ERROR_FILE_TOO_LARGE` / `0x800700DF` / erro shell `COPYENGINE_E_RECYCLE_BIN_FULL` etc.) → não apagar permanentemente em silêncio! Reportar falha com mensagem clara `Não cabe na Reciclagem. Se quiseres eliminar permanentemente, confirma a eliminação permanente.` e oferecer checkbox no diálogo seguinte `Permitir eliminação permanente quando não couber na Reciclagem` — default off). Isto garante 100% D-04: nunca transformar silenciosamente uma operação reversível em irreversível!
- **SEC-04 — Backups de Registo antes de qualquer escrita/eliminamento:**
  - Antes de apagar ou alterar qualquer chave de registo, exportar para `.reg` em UTF-16 LE com BOM (formato standard do Regedit). Implementação em Rust pura via `winreg` lendo valores recursivamente e formatando `.reg` corretamente (tipos `REG_SZ`, `REG_EXPAND_SZ` com escape de `%` não necessário em `.reg` mas escape de `\\` e `\"` sim, `REG_DWORD` hex `dword:00000001`, `REG_QWORD` `hex(b):...`, `REG_MULTI_SZ` `hex(7):...`, `REG_BINARY` `hex:...` com quebras de linha a cada ~25 bytes indentadas com espaço como faz o Regedit) — ou invocar `reg.exe export "<HKCU\...>" "<ficheiro.reg>" /y` (simples, fiável, nativo; usar `Command::new("reg.exe").args(["export", key_path, file_path, "/y"])` **com `.args` separados** sem shell — totalmente imune a injeção e gera formato 100% compatível com `reg import`). Recomendo `reg.exe export` com `.args` separados para máxima fiabilidade de formato + validação de código de saída `0` e existência do ficheiro não-vazio. Se backup falhar → **abortar eliminação dessa chave** (falha segura: sem backup, não se apaga registo).
  - Se remoção de chaves for só de **valores individuais** (ex.: apagar apenas valores específicos de `MuiCache` sem apagar a chave toda), exportar a chave inteira (os valores apagados voltam todos no restore — restauro seguro sem destruir outros valores novos criados entretanto!). No restauro, `reg import` repõe os valores guardados sem apagar valores adicionados depois — comportamento ideal.
- **SEC-05 — Pontos de restauro do sistema (`SRSetRestorePointW`):**
  - API oficial `srclient.dll` (`SRSetRestorePointW` com estrutura `RESTOREPOINTINFOW` `dwEventType = BEGIN_SYSTEM_CHANGE`, `dwRestorePtType = APPLICATION_UNINSTALL` ou `DEVICE_DRIVER_INSTALL`/`MODIFY_SETTINGS` — para uninstall usar `APPLICATION_UNINSTALL`, para cleaners `MODIFY_SETTINGS`).
  - Só funciona se a proteção do sistema estiver ativa na drive C:; pode devolver falha por política de frequência (o Windows limita criação de pontos a 1 por 24 h por defeito via registo `SystemRestore` — no Windows moderno `SRSetRestorePointW` pode devolver `ERROR_SUCCESS` mesmo ignorando por throttling ou erro `0x80070005`). Reportar honestamente no wizard: `Ponto de restauro solicitado` ou `Não foi possível criar ponto de restauro (proteção do sistema desativada ou limite diário atingido)` — **nunca bloquear a desinstalação só porque o Windows não quis criar ponto**, e mostrar link `ms-settings:systemprotection` para o utilizador verificar. Requer elevação (executar via helper).
- **SEC-06 — Bloqueio de elevação na UI e confirmação de comandos privilegiados:** comandos Tauri que alteram sistema `HKLM`, `%SystemRoot%\Temp`, serviços ou MFT não confiam apenas no UI: verificam no backend Rust (`IsUserAnAdmin` ou `CheckTokenMembership` para Administrators group do token do processo atual) se estão a correr no contexto certo, e verificam que a operação está associada a um **ID de operação/plano autorizado** (ver SEC-07).
- **SEC-07 — Tokens de intenção ("plan tokens") para operações destrutivas:**
  - Fluxo reforçado: quando o utilizador clica `Limpar` após pré-visualizar, o backend gera um `plan_id` (UUID) associado ao conjunto exato de caminhos canónicos/hash, timestamps de expiração curta (5 min) e resumo exibido. O comando destrutivo recebe apenas `plan_id` — o frontend não consegue inventar uma lista arbitrária de ficheiros fora do plano revisto. Elimina a classe inteira de ataques onde um script no renderer/WebView chama `delete_items(["C:\\..."])` diretamente com caminhos nunca apresentados ao utilizador. (Melhoria de segurança grande com código simples em Rust: `HashMap<Uuid, DeletePlan>` no `State` do Tauri, consumido uma única vez — *single-use* — e removido ao expirar.)

### SEC-10 — Modelo de Elevação e Helper Isolado

**Problema:** o `RevoUnin.exe` exige admin ao arrancar (foi o que vimos ao tentar abrir o Revo sem elevação). O nosso Cleanarator não precisa de obrigar toda a app a correr como administrador para tudo — mas operações como ler MFT, limpar `%SystemRoot%\Temp` e apagar chaves `HKLM` precisam.

**Arquitetura recomendada (menor privilégio + UX fluida):**
- **Processo principal (`cleanarator.exe`):** manifest `asInvoker` (corre como utilizador normal; sem UAC ao abrir para usar Desinstalador normal, Limpeza User Temp/caches de browsers, Apps Windows do próprio user e Disco em modo walk).
- **Helper único `cleanarator-helper.exe`** na mesma pasta de instalação, manifest `requireAdministrator`, responsável por operações específicas atrás de um **enum fechado de comandos permitidos** (sem comando `run_shell_command` genérico — nunca expor execução arbitrária ao helper admin!):
  1. `ReadMftVolume { volume_letter: char }` (só leitura MFT e devolve dados brutos pelo pipe — validação: apenas `'A'..='Z'`).
  2. `DeletePlanItems { plan_id: Uuid, plan_signature: ... }` — o helper não recebe lista livre de ficheiros; recebe um ficheiro de plano assinado/criptograficamente ligado à sessão (ex.: o processo principal cria ficheiro de plano numa pasta protegida por ACL na sua pasta de dados + HMAC com chave aleatória gerada na sessão do processo principal e transmitida via named pipe autenticado). Além disso, **o próprio helper revalida cada caminho contra a sua própria blocklist e contra a allowlist do tipo de operação** (ex.: se comando é `clean_system_temp`, o helper só aceita caminhos cujo pai canónico é exatamente `%SystemRoot%\Temp` — mesmo que o processo não elevado fosse comprometido, não consegue fazer o helper apagar `C:\Windows\System32`!).
  3. `DeleteRegistryKeys { backup_dir, keys: Vec<String> }` — helper faz ele próprio `reg export` para `backup_dir` antes de apagar e só aceita prefixes permitidos (`HKLM\SOFTWARE\...` subchaves Uninstall específicas ou Software de resíduos validados; nunca `HKLM\SYSTEM\CurrentControlSet\Control` crítico).
  4. `CreateRestorePoint { description }` (só cria ponto de restauro).
  5. `StopService`/`StartService` restrito a `wuauserv`/`bits` (se método manual Windows Update estiver ativo).
- **Canal de comunicação seguro:** Named Pipe criado pelo processo não elevado com **DACL restrita ao SID do utilizador atual** (`D:P(A;;GA;;;<SID-do-utilizador>)(A;;GA;;;SY)`). Antes de trocar mensagens:
  - O cliente verifica o PID do dono do pipe servidor? No nosso modelo o pipe servidor pode estar no helper elevado (que cria pipe com ACL só do nosso utilizador SID, não `Everyone`!) e o processo normal liga-se. Para impedir *pipe squatting* (outro processo do mesmo utilizador criar o mesmo nome de pipe antes do helper), o processo principal cria o pipe **servidor** e passa o nome único com UUID aleatório de 128 bits gerado criptograficamente (`OsRng`) ao helper na linha de comando; o helper liga-se como cliente; o processo principal (servidor do pipe) chama `GetNamedPipeClientProcessId` para obter o PID que se ligou, abre o processo com `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` e verifica dois factos: (a) `GetTokenInformation(TokenElevation)` = elevado, (b) caminho da imagem do executável de PID == caminho exato esperado `cleanarator-helper.exe` na pasta do nosso executável. Só após essas verificações aceita mensagens. Um processo não elevado malicioso não consegue passar no teste de TokenElevation. Especificar este handshake no documento de arquitetura.
  - Protocolo com limite de tamanho por mensagem (ex.: máx 16 MB), timeout de inatividade 120 s (o helper auto-termina se não receber nada — não deixa processo admin esquecido), logs de auditoria de tudo o que o helper executa.
- **UX de elevação:** elevar uma vez por sessão para o "modo administrador contínuo" é opcional — alternativa aceite na Fase 4 (Disco) para evitar UAC a cada scan: manter **helper servidor persistente em background durante a sessão** iniciado com UAC uma vez (mostra ícone na barra de tarefas ou corre escondido com janela oculta e fecha-se automaticamente quando a app principal fecha — handshake de heartbeat via pipe a cada 15 s: se perder heartbeat por 45 s, helper encerra-se sozinho!). Assim o user clica UAC uma vez e faz vários scans de disco rápidos sem novo prompt.

---

## 3bis. Modelo de Privilégios para Itens Instalados por Outros Utilizadores (nota curta)
Programas instalados só para outro utilizador Windows (HKU\SID de outros perfis) não devem ser alterados sem que o administrador saiba que afeta outro perfil — indicar coluna/badge `Âmbito` (`Todos os utilizadores` vs `Só eu`) na tabela de programas (`HKCU` → `Só eu`; `HKLM` → `Todos os utilizadores`). Revo tem essa distinção conceptual em All Programs; para nós é útil e simples de mostrar.

---

## 4. Arquitetura de Código e Refatoração

### 4.1 Estrutura proposta em Rust (`src-tauri/src/`)

```text
src-tauri/
├── Cargo.toml
├── build.rs
├── tauri.conf.json
├── capabilities/
│   └── default.json           # permissões mínimas (remover allow genérico se não usado; manter opener restrito a URLs específicos/scope seguro)
└── src/
    ├── main.rs                # entry binário — delega em lib::run() ou lib::run_helper() consoante argv[0]/flag --mft-helper
    ├── lib.rs                 # registo de plugins, estado (AppState), comandos Tauri, migrations DB
    ├── commands/              # fina camada IPC: valida input, gera plano, chama core (sem lógica de negócio)
    │   ├── mod.rs
    │   ├── programs.rs        # list_installed_programs, get_program_details, group/comment ops
    │   ├── uninstall.rs       # plan_uninstall, run_uninstall_step, scan_registry_residuals, scan_file_residuals, forced_uninstall
    │   ├── store_apps.rs      # list_uwp_apps, remove_uwp_app
    │   ├── cleanup.rs         # catalog, analyze_rules, preview_plan, execute_plan, delete_registry_residuals
    │   ├── disk.rs            # start_disk_scan, cancel_disk_scan, get_children, query_files, get_extensions, compare_scans, plan_disk_delete
    │   ├── tools.rs           # startup_list/toggle/remove, broken_shortcuts, shredder
    │   ├── history.rs         # list_operations, get_operation_items, restore_backup, export_report
    │   └── settings.rs        # get/set settings, rules validation status
    ├── core/                  # lógica pura e testável (sem dependência de Tauri AppHandle quando possível — injetar sink/trait para eventos!)
    │   ├── programs/          # inventory.rs (refactor), icon_cache.rs, metadata.rs, grouping.rs, persistence.rs
    │   ├── uninstall/         # commandline.rs (parser CommandLineToArgvW), runner.rs (Job Objects, exit codes, timeout), batch.rs
    │   ├── residuals/         # registry_scan.rs, file_scan.rs, confidence.rs, matching.rs, registry_delete.rs (backup .reg obrigatório), lnk.rs
    │   ├── store_apps/        # winrt_packages.rs (PackageManager), protection.rs (lista UWP protegidos)
    │   ├── cleanup/           # engine.rs, rules.rs (schema TOML + validador), browser_profiles.rs, sql_clean.rs (rusqlite cirúrgico), system.rs, developer.rs, docker.rs, native_cache.rs (DiskCleanup COM, SHEmptyRecycleBinW)
    │   ├── delete/            # mod.rs (executor por handle + plan tokens), blocklist.rs (dinâmica + ROOT_ONLY + ALLOW_SUBTREE), recycle.rs (IFileOperation + sink), plan_store.rs
    │   ├── security/          # paths.rs (canonicalização, prefixos, \\?\ stripping, QueryDosDevice), reparse.rs, verify.rs (token admin, SIDs)
    │   ├── backup/            # reg_export.rs, restore_point.rs (SRSetRestorePointW), manifest.rs
    │   ├── disk/              # mod.rs, snapshot.rs (SoA Vec<Node> + paginação + sort), mft.rs (MFT parser + USA + runlist + hardlinks), walk.rs (FindExInfoBasic paralelo), treemap_data.rs, extensions.rs, duplicates.rs, compare.rs
    │   ├── tools/             # startup.rs (StartupApproved + TaskManager sync), shortcuts.rs (IShellLinkW COM), windows_tools.rs, shredder.rs
    │   └── scan.rs            # utilitários comuns de scan com progresso/cancelamento
    ├── db/                    # SQLite (rusqlite bundled) + migrations (001_initial.sql, 002_...)
    │   ├── mod.rs             # pool simples Mutex<Connection> ou r2d2_sqlite (Mutex único basta: escritas curtas serializadas em thread dedicada DB via canal mpsc — evita "database is locked"!)
    │   ├── operations.rs
    │   ├── program_meta.rs
    │   └── settings.rs
    ├── elevated/              # protocolo pipe, framing, handshake PID/token/elevação, cliente (no processo principal) e servidor (no helper)
    │   ├── protocol.rs
    │   ├── pipe_security.rs
    │   ├── client.rs
    │   └── server.rs
    ├── telemetry/             # tracing subscriber com logs em ficheiro (%LOCALAPPDATA%\Cleanarator\logs\app.log, rotação diária simples) + modo debug
    └── events/                # wrappers tipados para emitir progresso/cancelamento sem espalhar strings mágicas de eventos pelo código
```

`src-tauri/src/bin/cleanarator-helper.rs` (ou target binário extra declarado em `Cargo.toml` `[[bin]] name = "cleanarator-helper" path = "src/bin/helper.rs"`) com manifesto próprio embutido via `winresource` em `build.rs` (`requireAdministrator` para o helper, `asInvoker` para o principal — o Tauri configura `manifest` por binário principal; para o helper usar `embed-resource` ou `winresource` condicionado a `CARGO_BIN_NAME` em `build.rs`!).

### 4.2 Dependências Rust a adicionar (e justificação)

| Crate | Papel | Notas |
|---|---|---|
| `windows` (já vem via Tauri; adicionar features explícitas) | APIs Win32 diretas | Features: `Win32_Foundation`, `Win32_Storage_FileSystem`, `Win32_System_Ioctl`, `Win32_System_Threading`, `Win32_System_JobObjects`, `Win32_System_Services`, `Win32_System_Registry`, `Win32_Security`, `Win32_Security_Authorization`, `Win32_UI_Shell` (`IFileOperation`, `IShellLink`, `SHQueryRecycleBin`, `SHEmptyRecycleBin`), `Win32_System_Restore` (`SRSetRestorePoint`), `Win32_System_Com`, `Win32_System_Diagnostics_ToolHelp`, `Win32_UI_WindowsAndMessaging` (`EnumWindows`, `WM_CLOSE`), `Win32_Graphics_Gdi` (ícones HICON→bitmap) |
| WinRT via `windows` crate | Apps UWP | Features `Foundation`, `Foundation_Collections`, `Management_Deployment`, `ApplicationModel` |
| `rusqlite` (`features = ["bundled"]`) | SQLite embutido + limpeza SQL cirúrgica de `places.sqlite`/`History` | `bundled` compila SQLite sem exigir DLL externa no PC do user |
| `image` (só com features `png`, `ico`) | Converter ícones extraídos para PNG em cache | Desativar codecs desnecessários para binário pequeno |
| `toml` + `serde` | Regras de limpeza declarativas | Validação estrita em `serde(deny_unknown_fields)` |
| `rayon` ou `crossbeam-deque` + `crossbeam-channel` | Paralelismo MFT / walk / agregação | Escolher `crossbeam` para filas custom de diretórios (walk) e `rayon` para parsing/agregação de blocos MFT |
| `blake3` | Hash rápido para duplicados | Paralelizável com `rayon` (`Hasher::update_rayon` com feature `rayon`) |
| `ts-rs` | Gerar tipos TypeScript dos DTOs Rust | `#[derive(TS)]` nos structs `#[serde]` — gera ficheiros em `src/api/generated/`; teste em CI verifica `git diff --exit-code` depois de correr testes de exportação |
| `zstd` | Comprimir snapshots de disco para comparação histórica | Leitura/escrita rápida |
| `uuid` (`features = ["v4"]`) | IDs de planos, scans, pipes, backups | Aleatoriedade criptográfica para tokens de pipe/plano |
| `tracing` + `tracing-subscriber` + `tracing-appender` | Logs de diagnóstico em ficheiro | Níveis configuráveis; nunca fazer `println!` de dados sensíveis em release |
| `lru` (opcional) | Cache pequena de páginas ordenadas para pesquisa rápida | Evita reordenar grafo em cada keystroke de filtro |

Para parsing MFT: avaliar primeiro crate `ntfs` (leitura de estruturas NTFS em Rust puro) num spike de 1–2 dias com benchmark num volume real; se `ntfs` dificultar leitura sequencial de todos os registos rápido via volume handle (ele lê por file handle de volume — compatível com `Read`/`Seek` via wrapper Win32 `OVERLAPPED`? `ntfs` exige `Read + Seek` síncrono sobre o handle do volume, funciona com `SetFilePointerEx`+`ReadFile` sincrono! Rapidez suficiente se bufferizarmos leituras grandes do MFT), manter `ntfs` + camada nossa para os campos. Se tivermos de controlar buffers de 4 MB com seek offsets calculados, **parser próprio focado** (~400 linhas bem testadas com ficheiros MFT sintéticos de fixture) dá controle total de velocidade e hardlinks — recomendo spike comparativo antes de decidir (ver Fase 4, `T4.0`).

### 4.3 Estrutura proposta em TypeScript/React (`src/`)

```text
src/
├── main.tsx
├── App.tsx                    # só monta AppShell + providers + modais globais (DeleteDialog, WizardHost, RestoreDialog)
├── app/
│   ├── AppShell.tsx           # Ribbon + SearchStrip + módulo ativo + DetailsDock + StatusBar
│   ├── TopRibbon.tsx          # módulos + comandos contextuais por módulo + split buttons + dropdown menus
│   ├── SearchStrip.tsx        # pesquisa instantânea + seletor "Procurar por"
│   ├── DetailsDock.tsx        # painel inferior recolhível (pin/close) com conteúdo por módulo
│   ├── StatusBar.tsx
│   └── ContextMenu.tsx        # menu de contexto posicionado com suporte teclado/submenus
├── components/
│   ├── DataTable/             # tabela virtualizada genérica (DataTable.tsx, ColumnHeaderMenu.tsx, types.ts)
│   ├── TreeTable/             # árvore virtualizada com checkboxes tri-estado e colunas (usada em resíduos e Disco!)
│   ├── DeleteDialog.tsx       # existente — melhorado para plan_id e distinção Reciclagem vs Permanente
│   ├── Icon.tsx               # ícones SVG sóbrios (substituir ✳✧◫)
│   └── Modal.tsx              # modal base com focus trap e Escape
├── modules/
│   ├── uninstaller/           # UninstallerModule.tsx, ProgramsTable.tsx, UninstallWizard.tsx (5 steps em subficheiros Step1..Step5), ForcedUninstallDialog.tsx, OrphanScanView.tsx, BatchQueueBar.tsx
│   ├── storeApps/             # StoreAppsModule.tsx
│   ├── cleanup/               # CleanupModule.tsx, SubToolNav.tsx, RuleCategoryList.tsx, PreviewDrawer.tsx, SystemStorageCard.tsx (integra o botão Storage Sense de forma sóbria)
│   ├── disk/                  # DiskModule.tsx, DriveBar.tsx, DiskTreeView.tsx, ExtensionsPanel.tsx, TreemapCanvas.tsx (hook useTreemapLayout + draw canvas + hit test), FileView.tsx, DuplicatesView.tsx, CompareView.tsx
│   └── tools/                 # ToolsModule.tsx, HistoryView.tsx, BackupsView.tsx, StartupView.tsx, WindowsShortcutsView.tsx, BrokenLinksView.tsx
├── api/
│   ├── generated/             # gerado por ts-rs (nunca editar à mão)
│   ├── client.ts              # wrappers tipados invoke<...> com tratamento uniforme de ApiError { code, message }
│   └── events.ts              # subscribe helper que limpa listeners Tauri on unmount (Tauri listen devolve Promise<UnlistenFn> — cuidado clássico de memory leak de listeners em React: usar pattern correto com flag `active` e unlisten assíncrono)
├── state/                     # store por módulo (zustand já é dependência — usar slices pequenos com seletores para não re-renderizar 50.000 linhas a cada keystroke)
└── i18n/                      # pt-PT.ts (tudo num dicionário tipado, como já existe em messages.ts — expandir), en.ts
```

### 4.4 Esquema SQLite (`migrations/001_initial.sql`)

```sql
CREATE TABLE schema_version (version INTEGER NOT NULL);

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE program_meta (
    key_hash TEXT PRIMARY KEY,       -- hash da chave de registo normalizada (HKLM/HKCU + path)
    comment TEXT NOT NULL DEFAULT '',
    custom_group TEXT,
    last_seen_name TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE operations (
    id TEXT PRIMARY KEY,             -- UUID
    kind TEXT NOT NULL,              -- 'uninstall' | 'forced_uninstall' | 'cleanup' | 'residuals' | 'disk_delete' | 'startup_change'
    title TEXT NOT NULL,
    started_at INTEGER NOT NULL,     -- epoch ms UTC
    finished_at INTEGER,
    status TEXT NOT NULL,            -- 'running' | 'completed' | 'partial' | 'failed' | 'cancelled'
    freed_bytes INTEGER NOT NULL DEFAULT 0,
    freed_estimated_bytes INTEGER NOT NULL DEFAULT 0,
    backup_dir TEXT,                 -- caminho do backup associado (se houver)
    summary_json TEXT NOT NULL       -- totais e metadata específica (código uninstall, versão, etc.)
);
CREATE INDEX idx_operations_started ON operations(started_at DESC);
CREATE INDEX idx_operations_kind ON operations(kind, started_at DESC);

CREATE TABLE operation_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_id TEXT NOT NULL REFERENCES operations(id) ON DELETE CASCADE,
    item_type TEXT NOT NULL,         -- 'file' | 'dir' | 'reg_key' | 'reg_value' | 'service' | 'uwp_package'
    target TEXT NOT NULL,            -- caminho ou chave
    bytes INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL,            -- 'deleted_permanent' | 'recycled' | 'failed' | 'skipped_protected' | 'skipped_changed' | 'restored'
    reason TEXT,                     -- motivo legível PT-PT + código Win32 se aplicável
    recycle_info TEXT                -- dados necessários p/ ajudar restauro (ex.: nome original $I)
);
CREATE INDEX idx_op_items_op ON operation_items(operation_id);

CREATE TABLE backups (
    id TEXT PRIMARY KEY,             -- UUID (pasta do backup usa timestamp legível + uuid curto)
    created_at INTEGER NOT NULL,
    operation_id TEXT REFERENCES operations(id) ON DELETE SET NULL,
    dir_path TEXT NOT NULL,
    reg_files_json TEXT NOT NULL,    -- lista de ficheiros .reg e chaves de origem
    size_bytes INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_backups_created ON backups(created_at DESC);

CREATE TABLE disk_scans_meta (
    id TEXT PRIMARY KEY,             -- UUID
    volume TEXT NOT NULL,            -- 'C:' ou caminho
    mode TEXT NOT NULL,              -- 'mft' | 'walk'
    scanned_at INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    file_count INTEGER NOT NULL,
    dir_count INTEGER NOT NULL,
    total_logical_bytes INTEGER NOT NULL,
    total_allocated_bytes INTEGER NOT NULL,
    snapshot_file TEXT,              -- caminho do .cscan.zst (NULL se não guardado)
    label TEXT NOT NULL DEFAULT ''
);
```

Concorrência SQLite: abrir conexão numa thread dedicada da base de dados com canal `tokio::sync::mpsc` de pedidos request-response (`oneshot` para resposta) — serializa todas as escritas, zero erros `SQLITE_BUSY`, sem `Mutex<Connection>` bloqueando threads async do Tokio (todas as chamadas DB em `spawn_blocking` ou via esse actor DB). Simples, robusto e fácil de testar.

---

## 5. Roadmap de Implementação (Fases, Tarefas e Critérios de Aceitação)

Cada fase tem dependências explícitas. Não começar features destrutivas novas sem a segurança base da fase anterior concluída. Estimativas indicam **complexidade relativa** (`P` = pequeno, `M` = médio, `G` = grande, `GG` = muito grande / investigação), não prazos fixos.

### Fase 0 — Higiene do Repositório e Fundações de Segurança (Pré-requisito de tudo)
**Objetivo:** base limpa, sem lixo nem confusão de código, segurança básica corrigida antes de tocar em UI.

- `T0.1` (`P`) — Integrar `.mvp-run` na `main` (**já feito em `6abf2ca`**), corrigir `README.md` Estado (está a dizer que só existe a etapa 1), adicionar `PLANO-POS-MVP.md`. Limpar pastas temporárias: decidir destino de `.mvp-run/` (apagar depois de confirmar que está tudo commitado — era apenas cópia extraída), `src-dist/` (adicionar `src-dist/` ao `.gitignore`), `.ui-audit/` (pasta temporária de screenshots — remover ao final do trabalho). Verificar `package-lock.json` e `src-tauri/gen/schemas` (decidir se `src-tauri/gen/schemas` fica no `.gitignore` — o Tauri regenera em `build`, normalmente não precisa de estar versionado: confirmar convenção Tauri v2 e ignorar para não haver diffs constantes a cada `cargo test`).
- `T0.2` (`P`) — `.gitignore` e `tauri.conf.json`: ignorar `src-tauri/target/`, `src-dist/`, `.mvp-run/`, artefactos locais; mudar `identifier` para `com.pedrosousa.cleanarator`; ajustar `width: 1280, height: 800, minWidth: 960, minHeight: 600`. Atualizar `Cargo.toml` `authors`/`description` coerentes.
- `T0.3` (`G`) — **Blocklist dinâmica (`SEC-01`) e proteção de reparse points (`SEC-02`):** refatorar `core/delete/blocklist.rs` e `core/delete/mod.rs`; implementar `core/security/paths.rs` e `reparse.rs`; substituir eliminação recursiva insegura por eliminação por handle/reparse-safe. Testes obrigatórios: Windows noutra letra (`D:\Windows`), junction a apontar para pasta sentinela (ficheiro sentinela nunca apagado), `ROOT_ONLY` em Temp (pasta Temp nunca é apagada, só o conteúdo).
- `T0.4` (`G`) — **Plan tokens (`SEC-07`) e tipos partilhados:** `core/delete/plan_store.rs`; comandos de scan devolvem `analysis_id`/`plan_id`; `delete_items` passa a aceitar `plan_id` + subconjunto de IDs de itens previstos no plano (para permitir ao user desmarcar alguns na caixa de confirmação! Interface: `delete_items(plan_id: String, selected_item_ids: Vec<String>)` onde `selected_item_ids` só pode conter IDs que estavam dentro do plano). Substitui chamadas antigas e atualiza `DeleteDialog` e `src/api/` + testes Rust. Instalar `ts-rs` e gerar DTOs em `src/api/generated/`.
- `T0.5` (`G`) — **Reciclagem via `IFileOperation` (`SEC-03`)** e `SHEmptyRecycleBinW`/`SHQueryRecycleBinW` (`CL-11` para Reciclagem): `core/delete/recycle.rs`. Testes: mover ficheiro sintético para Reciclagem e confirmar que **existe no contentor da Reciclagem real** (`SHQueryRecycleBinW` incrementa e utilizador consegue restaurar manualmente — teste com ficheiro marcador único e cleanup responsável). Reciclagem passa a mostrar tamanho real sem varrer `$Recycle.Bin`.
- `T0.6` (`M`) — **Backups `.reg` obrigatórios (`SEC-04`)** e `manifest.json` para `delete_registry_residuals`: nenhuma chave é eliminada sem `.reg` exportado com sucesso. Testes em chave temporária isolada em `HKCU\Software\Cleanarator-Tests-<GUID>` (criada e limpa pelo próprio teste) verificando que `reg import` repõe valores apagados.
- `T0.7` (`M`) — **Logging (`tracing`)** e erros estruturados uniformes `ApiError { code: String, message: String }` em todos os comandos.

**DoD Fase 0:** `npm run build` OK; `cargo test` e `cargo clippy` sem warnings bloqueantes; todos os novos testes de segurança (junction, TOCTOU, recycle, reg backup, plan tokens) passam; app antiga continua funcional nos 5 ecrãs existentes.

---

### Fase 1 — Reorganização da Interface (Molde Revo) — Pré-requisito validado pelo Protótipo
**Objetivo:** passar de "web dashboard genérico" para a estrutura de utilitário Windows do Revo, sem alterar ainda a lógica de desinstalação profunda (funciona com os comandos já existentes).

- `T1.0` (`P`) — **Validação do protótipo:** rever `prototipo-ui.html` com o utilizador, ajustar disposição/densidade/cores/rótulos até aprovação formal antes de código React definitivo.
- `T1.1` (`M`) — Fundação do shell (`UI-01` a `UI-06`): `AppShell`, `TopRibbon` (linha de módulos `Desinstalador | Limpeza | Disco | Ferramentas` + linha de comandos contextuais), `SearchStrip`, `DetailsDock`, `StatusBar`, `ContextMenu`, `Icon.tsx` com SVGs sóbrios. Temas Claro/Escuro com variáveis CSS e seletor em Opções (`UI-10`).
- `T1.2` (`G`) — `DataTable` virtualizada (`UI-03`): ordenação, larguras arrastáveis e persistidas em `settings` SQLite (usa backend DB mínimo introduzido aqui: trazer `T` de `settings` da Fase 4 antecipadamente para persistência — adicionar `rusqlite` + tabela `settings` nesta fase), seleção múltipla e por teclado, cabeçalho com menu de colunas, 2 vistas (`Detalhes` e `Ícones`).
- `T1.3` (`M`) — Reescrever `ProgramsScreen` como **Desinstalador** (ecrã inicial por defeito): remover coluna de botões, usar `DetailsDock` para metadados, menu de contexto, `Desinstalar` / `Encontrar resíduos` / `Atualizar` no ribbon; adicionar colunas `Tamanho` (usando `EstimatedSize` do registo + coluna de ícone via UN-02 simplificado), `Tipo` (32/64-bit), `Data` (`dd/mm/aaaa`), `Website` opcional; árvore/fluxo de resíduos abre em modal centrado (pré-wizard) com checkboxes tri-estado e botões explícitos `Eliminar selecionados` / `Concluir` (mantém lógica `detect_residuals`/`delete_registry_residuals` existente inicialmente, melhorando a UI já).
- `T1.4` (`G`) — Fundir `Limpeza do Sistema` + `Limpeza Developer` no módulo **Limpeza** com sub-barra lateral interna (`Sistema`, `Developer`) (UI-07): categorias em tabela de checkboxes + colunas Tamanho/Risco/Estado, separador horizontal com itens da pré-visualização; integrar de forma sóbria a caixa "Gerido pelo Windows (Armazenamento)" com botão para `ms-settings:storagesense` (mantendo permissão restrita do `capabilities/default.json`), explicando porque Temp do Sistema e Windows Update usam a Definições do Windows (já corrigido no `6abf2ca`).
- `T1.5` (`M`) — Mover antigo `Relatório` para `Ferramentas → Histórico` (nesta fase mostra última operação + placeholder "Histórico completo chega na Fase 4" **sem textos técnicos de etapa**, e exportação contextual no Desinstalador); eliminar `Dashboard` como entrada da barra principal e `Sidebar.tsx`; limpar `navigation.ts` e `messages.ts` (`Lixeira`→`Reciclagem`, etc.).
- `T1.6` (`M`) — Testes E2E de interface com Playwright + mock do bridge Tauri (`src/test-utils/tauriMock.ts` que implementa `window.__TAURI_INTERNALS__.invoke` devolvendo fixtures determinísticas para cada comando) a correr em `npm run test:e2e` — testa navegação pelos módulos, pesquisa em tempo real, seleção, menu de contexto, diálogo de eliminação (verifica que `delete` não é chamado sem confirmação!), teclado e larguras 960×600 e 1280×800 com screenshots automáticos.

**DoD Fase 1:** todos os 11 critérios `UI-01..11` cumpridos; critérios de aceitação UI 1–4 da secção 1.3 verificados por testes Playwright; app abre diretamente no Desinstalador; temas claro/escuro funcionais; acessibilidade básica (tab order e foco) validada.

---

### Fase 2 — Desinstalador Profundo (Revo Free+) e Apps Windows
**Objetivo:** paridade funcional sólida com Revo Uninstaller Free e superior na transparência de segurança.

- `T2.1` (`M`) — Parsing robusto de `UninstallString` e execução com Job Objects (`UN-10`, passo 2): `commandline.rs` (testado com dezenas de casos reais de strings do registo do Windows: `MsiExec.exe /I{...}`, `"C:\Program Files\App\unins000.exe"`, `rundll32.exe ...`, strings com `&`), `runner.rs` com `CreateProcessW` sem herança de handles, `JobObject` para grupo de processos, timeout, cancelamento gracioso e interpretação de códigos (0, 3010, 1602, 1605...), captura de stdout/stderr.
- `T2.2` (`M`) — Inventário enriquecido (`UN-02`, `UN-03`): `InstallLocation`, `DisplayIcon` → `icon_cache.rs` com extração real do ícone para PNG e servido ao frontend (como URLs custom protocol Tauri `asset:` scope restrito ou converter em `data:image/png;base64` pequenos cacheados em `lru` — ícones 32×32 PNG têm ~1–2 KB; enviar base64 para os primeiros visíveis sob pedido `get_program_icon(key_hash)` sob cache frontend + backend evita configurar permissões de protocolo asset! Simples e seguro), arquitetura, `EstimatedSize` formatado, `website`, âmbito (`Só eu`/`Todos os utilizadores`), filtros de updates/componentes.
- `T2.3` (`G`) — **Scanner de resíduos v2 (`UN-17`, `UN-18`, Passos 3 e 4 do wizard):**
  - `core/residuals/matching.rs`: normalização de nomes (remover sufixos de versão/ano, `Setup`, `Installer`, `x64`, `64-bit`, parênteses `(...)`, tokens stopwords só quando combinados — com testes para casos difíceis como `Adobe Photoshop 2024` vs pasta `Adobe` — regra: **nunca propor eliminar pasta-pai de editor se contém subpastas de outros produtos instalados**!), tokens por palavra com tamanho mínimo (ignorar palavras genéricas `Pro`, `Suite`, `App`, `Client`, `Manager`, `Desktop`, `Tools` isoladamente para matching de pasta! Lista `GENERIC_TOKENS` para evitar propor eliminar pasta `Tools` por causa de `"ABC Tools"` — crítico para não apagar pastas partilhadas!).
  - `confidence.rs`: `High` (caminho exato da chave Uninstall da app ou `InstallLocation` exato da app), `Medium` (nome normalizado igual ou contém token distintivo único do produto + publisher bate certo), `Low` (só palavra parcial ou editor genérico — **nunca incluído por defeito nem pré-selecionado**, e em locais ambíguos escondido atrás de toggle "Mostrar candidatos de baixa confiança").
  - `registry_scan.rs` (todos os locais da secção Passo 3 com regra de proteção de chaves partilhadas do publisher), `file_scan.rs` (locais do Passo 4 + verificação de atalhos `.lnk` via `IShellLinkW` COM em thread STA), árvores com contadores e tamanhos.
- `T2.4` (`M`) — Integrar reversibilidade completa na remoção de resíduos: `IFileOperation` Reciclagem para pastas/ficheiros de resíduos por defeito (`SEC-03`), `.reg` obrigatório (`SEC-04`), gravação em `operations` + `operation_items` + `backups` (SQLite), e ponto de restauro opcional `SRSetRestorePointW` (`SEC-05`, correndo no helper elevado quando necessário — antecipar `elevated/` mínimo aqui para `CreateRestorePoint` e `HKLM` registry ops).
- `T2.5` (`M`) — **Helper elevado e canal seguro (`SEC-10`):** binário `cleanarator-helper.exe` com `requireAdministrator` embebido no manifest via `build.rs`; named pipe com DACL do SID do utilizador, verificação de PID e TokenElevation no handshake, protocolo framed binário com limite de tamanho, heartbeat de encerramento automático (45 s sem cliente → termina), comandos restritos a enum (`ReadMft` vem na Fase 4; nesta fase: `CreateRestorePoint`, `RegistryExportAndDelete` para `HKLM`, `DeleteSystemTempItems` restrito).
- `T2.6` (`G`) — **Wizard completo de 5 passos (`UninstallWizard`):** implementar UI dos passos 1–5 com barras `Voltar`/`Seguinte`/`Concluir`/`Cancelar`, botões explícitos `Eliminar selecionados` nos passos 3 e 4 (nunca efeitos destrutivos escondidos em `Seguinte`), estado de `3010` (reinício pendente sugerido no resumo, nunca automático), modo lote com fila sequencial e progresso por item.
- `T2.7` (`M`) — **Desinstalação Rápida (`UN-20`)** e **Desinstalação Forçada (`UN-19`):** tabela de flags silenciosas por instalador com deteção segura; Forced Uninstall com término de processos da pasta (com lista e confirmação explícita), remoção de pasta via Reciclagem/helper, e opção `MoveFileExW(MOVEFILE_DELAY_UNTIL_REBOOT)` mediante diálogo específico explicando que só remove no próximo arranque.
- `T2.8` (`M`) — **Grupos, comentários, agrupamentos e exportação (`UN-04`–`UN-07`):** tabela `program_meta`, `grouping.rs` para categorias padrão + personalizadas, gestão de colunas persistida, export CSV/TXT/HTML/JSON de programas visíveis/filtrados.
- `T2.9` (`G`) — **Apps Windows (UWP):** módulo `Apps Windows` na barra principal, `PackageManager` WinRT, resolução de nomes `ms-resource` (simplificação: se nome começa por `ms-resource:`, tentar ler `AppxManifest.xml` da `InstallLocation` via XML parser leve `quick-xml` procurando `DisplayName` real não `ms-resource` ou fallback `Name` + publisher — robusto e sem API complexa de MRT), proteção de pacotes críticos (APPW-02), remoção `RemovePackageAsync` com progresso e tradução de erros `0x80073...`.

**DoD Fase 2:**
- Fluxo completo testado em **Windows Sandbox** (ver secção 6.3) com 3 instaladores reais de teste inofensivos (ex.: 7-Zip, um `.msi` de teste próprio gerado com WiX/instalador dummy, app UWP de teste sideloaded) — confirma que desinstalação remove chave Uninstall e resíduos propostos, e backups restauram chaves apagadas.
- Nenhuma eliminação de registo ocorre sem ficheiro `.reg` existente.
- Nenhuma pasta de publisher partilhada com outros programas instalados é proposta inteira.
- Suporte a `3010` não mostra erro.

---

### Fase 3 — Limpeza BleachBit Completa (Motor de Regras, Browsers, Apps e Developer)
**Objetivo:** deixar de ter "5 categorias fixas" para ter um catálogo BleachBit real e seguro.

- `T3.1` (`G`) — Motor de regras TOML (`CL-01`, `CL-02`, `CL-05`, `CL-06`): parser, validador anti-escape/anti-`..`, imposição de `default_enabled = false` para risco `privacy`/`caution`, internamento de paths glob (`glob` crate ou match simples por componentes — usar `globset` crate para matching rápido de `include`/`exclude` compilados uma vez em `GlobSet` — muito mais rápido que chamar glob string por ficheiro!), motor de análise paralela por regra (`rayon` sobre regras, cada regra percorre as suas pastas sequencialmente — equilibra CPU e disco sem milhares de threads), `analysis_id` partilhado com plan tokens para execução de `CL-03`.
- `T3.2` (`M`) — Gestão de processos abertos (`CL-04`): enumeração Toolhelp, envio `WM_CLOSE` gracioso com timeout e verificação, UI com aviso por navegador (`browser_process_guard.rs`); bloqueio de categorias SQLite quando processo aberto.
- `T3.3` (`G`) — **Navegadores (`CL-20`–`CL-24`):** deteção de perfis Chromium (Chrome, Edge, Brave, Opera, **Opera GX**, Vivaldi) e Firefox (`profiles.ini`); tabela de caminhos por categoria exatamente como especificado na tabela da secção C (incluindo exclusões de `chrome-extension_*` / `moz-extension` e **limpeza SQL cirúrgica de `places.sqlite` e `History`** preservando marcadores!). Testes unitários essenciais: fixture SQLite de `places.sqlite` e `History` com marcadores, passwords (não tocados), cookies e histórico → correr cleaner → **marcadores e passwords continuam intactos**, histórico/cookies escolhidos desaparecem, ficheiro `.sqlite` não corrompido (`PRAGMA integrity_check` = `ok`).
- `T3.4` (`G`) — **Sistema completo (`CL-11`):** Thumbcache, WER, CrashDumps, Delivery Optimization, Prefetch (opt-in com aviso), `Windows.old` via handler COM Disk Cleanup (pesquisa em `cleanmgr` handlers — implementar `native_cache.rs` com `IEmptyVolumeCache2` enumerado a partir da chave `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches` — **método oficial documentado!** Ler subchaves de `VolumeCaches` (`Temporary Files`, `Windows Update Cleanup`, `Delivery Optimization Files`, `Thumbnail Cache`, `Recycle Bin`, `Previous Windows installation(s)`) onde cada subchave tem CLSID; criar instância COM desse CLSID e chamar `Initialize` com flags de `VolumeCaches` registry values, `GetSpaceUsed` para obter espaço real medido pelo próprio Windows, e `Purge` para limpar com o código oficial da Microsoft! **Esta é a arquitetura correta para limpar `C:\Windows` e Windows Update sem inventar paths perigosos** — é o próprio motor do `cleanmgr.exe`! Complementa com handoff Storage Sense quando o handler exigir interação). Vale enfatizar: usar `VolumeCaches` COM (`IEmptyVolumeCache2`) para categorias nativas do Windows resolve de forma limpa e segura o bloqueio `C:\Windows` do MVP!
  - Como funciona `IEmptyVolumeCache2` na prática (especificar para implementação): abrir `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches`, ler subchaves ativas (filtros `Folder` path e flags `AppliesTo` etc.), para cada CLSID `CoCreateInstance` interface `IEmptyVolumeCache2`, chamar `Initialize(regkey_path_or_handle, volume_guid_or_root_path, flags)`, ler valor de tamanho disponível via callback de progresso (`IEmptyVolumeCacheCallBack::SpaceUsed(dwSpaceUsed)` chamado por `GetSpaceUsed`) e para apagar chamar `Purge()` (só chamado no nosso botão após confirmação — nunca mostrar UI própria desses handlers com `DisplayProperties`!). Elevação necessária para handlers do sistema (`Windows Update Cleanup` exige admin — correr esse grupo no helper elevado). Documentar esta descoberta como solução preferida para Windows Update/Temp do sistema em vez de apagar à mão!
- `T3.5` (`M`) — **Aplicações (`CL-30`–`CL-32`):** regras TOML para NVIDIA/AMD/D3DSCache, Steam htmlcache, Discord, Teams (classic+new com path restrito `Packages\MSTeams_*` — cuidado: regras customizadas para pacotes UWP em `Packages\<familia>\LocalCache` só com `base` `%LOCALAPPDATA%\Packages` e nome exato do pacote na allowlist do motor — adicionar `base = "%PACKAGES%"` dedicado ao validador para nunca permitir tocar em pacotes fora de `LocalCache` do seu subdiretório! Implementação: `scope` com `base = "%LOCALAPPDATA%/Packages"` e `path = "MSTeams_.../LocalCache/..."` sem glob no primeiro nível do pacote — `profile_glob` proibido em `%PACKAGES%` para evitar wildcard apagar `LocalCache` de todos os pacotes UWP de uma vez! Ótima proteção a acrescentar ao validador `CL-02`.), VS Code, Adobe Media Cache, Spotify (opt-in).
- `T3.6` (`M`) — **Developer avançado (`CL-40`–`CL-43`):** marcadores de projeto para pastas genéricas (`build`/`dist`/`bin`/`obj`/`target` exigem ficheiro de projeto pai), idade do projeto (badge `Inativo > 180 dias` e filtro de seleção rápida), caches globais com comandos CLI nativos quando instalados (`pnpm store prune`, `pip cache purge`, `dotnet nuget locals global-packages --clear`) com deteção via `where.exe` / PATH seguro (resolver caminho completo do executável com `SearchPathW` antes de `CreateProcessW` para evitar DLL/EXE hijacking de binários no diretório atual!), Docker ampliado (build cache medido via `docker system df`, contentores parados, imagens `-a` sempre opt-in atrás de aviso, volumes nunca pré-selecionados).
- `T3.7` (`M`) — **Catálogo versionado e Gestor de Regras em Opções:** UI para ativar/desativar regras individuais sem apagar a regra de sistema, ver ficheiro/caminho expandido de cada regra ("Mostrar caminhos reais" — transparência total, vê exatamente o que uma regra aponta antes de analisar) e validar regras customizadas colocadas em `%APPDATA%\Cleanarator\rules\`.

**DoD Fase 3:**
- Pelo menos **40+ regras de limpeza** disponíveis (distribuídas por Sistema, 6 browsers com cache e privacidade separadas, apps GPU/comunicação/dev).
- Zero eliminação de `chrome-extension` ou `moz-extension` e marcadores intactos nos testes de browsers.
- `VolumeCaches` COM usado para categorias do Windows que exigem TrustedInstaller/limpeza oficial, sem contornar `C:\Windows` à força.
- Testes E2E Playwright validam que categorias `privacy` nunca vêm marcadas por defeito.

---

### Fase 4 — Módulo Disco (WizTree Integrado) (`DK-01`–`DK-22`)
**Objetivo:** ter uma ferramenta de análise de disco visual tão rápida como o WizTree, integrada com o Cleanarator.

- `T4.0` (`M`) — **Spike técnico MFT + benchmark:** comparar leitura via `FSCTL_GET_NTFS_VOLUME_DATA` + runlist (blocos de 4 MB) e crate `ntfs` no volume real do utilizador (executado a partir do helper elevado já construído na Fase 2). Medir tempo de leitura e parsing de 100% dos registos válidos do volume, validar contagem de ficheiros vs `fsutil volume diskfree` e testar casos especiais (nomes com emojis/caracteres Unicode astrais UTF-16 surrogates, ficheiros com vários hardlinks, `MftValidDataLength` vs registos inativos, junctions de perfil `Application Data`).
- `T4.1` (`G`) — **Parser MFT completo e robusto (`DK-20`)** e **extensão `ReadMftVolume` do helper (`DK-22`)**:
  - USA fixups verificados (rejeitar registo se assinatura USA não bater no setor — registo corrompido/a meio de escrita não deve entrar como dados falsos; contar e reportar `records_skipped` no resumo técnico).
  - Suporte a extension records (`BaseFileRecordSegment` — ligar `$DATA` de extensões ao `base_ref` antes de agregar tamanhos).
  - Preferência namespace Win32 sobre DOS 8.3; `FileReference` de 64 bits completo; deteção de reparse/junctions sem nunca descer filhos de junctions (folhas); hardlinks sem dupla contagem global; filtrar registos `!IN_USE` e metadados internos do NTFS (`$MFT`, `$MFTMirr`, `$LogFile`, `$Volume`, `$AttrDef`, `$Bitmap`, `$Boot`, `$BadClus`, `$Secure`, `$UpCase`, `$Extend` — estes metadados internos têm FRNs baixos conhecidos `0..=15` e não devem aparecer como pastas com tamanhos estranhos na árvore do utilizador, **exceto** mostrar opcionalmente uma linha informativa `Metadados NTFS (MFT, journal...)` com tamanho de `$MFT` e `$LogFile` somado corretamente para que `Total` bata certo com o usado do volume — muito útil quando `$MFT` tem 1–3 GB e não aparece em lado nenhum!).
  - Envio por pipe binário em blocos de 50.000 registos com framing e progresso para o cliente.
- `T4.2` (`G`) — **Grafo SoA e API paginada de snapshot (`DK-20` agregação + IPC):** `snapshot.rs` com `Vec<DiskNode>` (~64B/nó), interning de nomes (`StringPool`), tabela de extensões (até 65.534 extensões, sem cap problema), ordenação topológica de filhos contíguos e agregação reversa em `O(N)` iterativa sem recursão. Comandos IPC `disk_get_children` (paginação + ordenação por coluna + filtro por texto/extensão), `disk_get_extensions` (top N), `disk_get_root_summary`, `disk_close_snapshot` (libertar memória ao fechar módulo — libertar snapshots antigos automaticamente mantendo no máximo 1 scan aberto + 1 scan de comparação para não consumir 500 MB de RAM com 3 scans abertos!). Teste de benchmark Rust (`cargo test --release -- --ignored bench_snapshot_1m`) com árvore sintética de 1.500.000 nós: memória < 200 MB e `disk_get_children` p95 < 5 ms.
- `T4.3` (`G`) — **Motor fallback `walk` paralelo (`DK-21`):** `FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`, filas `crossbeam-deque` com workers fixos, sem abrir handles desnecessários, reparse points bloqueados, mesma interface de produção de nós para o mesmo `snapshot.rs` — a UI nem sabe se os dados vieram de MFT ou walk!
- `T4.4` (`G`) — **UI Vista de Árvore + Painel Extensões (`DK-02`, `DK-03`):**
  - Tabela virtualizada de árvore (`TreeTable` partilhado da Fase 1) com carregamento lazy de filhos paginados (cache LRU de páginas carregadas por `node_id` no Zustand/ref para scroll instantâneo de volta), colunas do WizTree incluindo barra `% da mãe` inline, atributos como letras, ordenação local da página e ordenação remota por coluna (quando ordenação muda, pede ordenação de todos os filhos daquele pai ao Rust — rápido porque filhos de um pai são um vetor contíguo em memória!).
  - Painel `Extensões` com paleta de cores atribuída (top 50 distintas + hash determinístico para resto), tipos de ficheiro PT-PT, clique para realçar no treemap e duplo clique para filtrar na `Vista de Ficheiros`.
- `T4.5` (`G`) — **Treemap em Canvas 2D (`DK-04`):**
  - `TreemapCanvas.tsx`: pede subárvore limitada ao foco via `disk_get_treemap_layout` **calculada no Rust ou JS?** Decisão: pedir estrutura dos filhos do nó focado até profundidade K filtrada por limiar mínimo de bytes (`min_bytes_for_node` calculado como ~0.02% do tamanho do nó foco — assim só vem do IPC o que tem hipótese de ter área visível, tipicamente 3.000–15.000 nós e não 1,5M!) e correr `d3-hierarchy` squarified no JS dentro de `requestAnimationFrame`/Web Worker? Cálculo de treemap para 10.000 nós leva ~2–5 ms em JS — fazer diretamente no JS com memoização por `(focusNodeId, width, height, minBytes)` em cache LRU (últimos 8 layouts — redimensionar ou voltar atrás é instantâneo sem recomputar!).
  - Desenho otimizado: desenhar fundo dos blocos de pasta (molduras escuras com barra de título com nome da pasta quando `w > 40 && h > 18`), depois retângulos de ficheiros ordenados do maior para o menor, depois textos legíveis; redesenho completo só em mudança de estado (hover usa overlay no canvas 2D limpando só o retângulo anterior ou camada `<canvas>` dupla — canvas de fundo para o treemap estático + canvas overlay transparente por cima só para bordas de hover e highlight de extensão → **hover a 120 fps sem redesenhar os 10.000 retângulos**! E para realçar extensão inteira basta redesenhar o overlay iterando apenas os retângulos daquela extensão usando um índice `Map<ext_id, Rect[]>` guardado no layout!). Hit-testing rápido por `(x, y)`: ordenar retângulos por área decrescente e procurar primeiro que contenha o ponto (ou construir quadtree simples espacial em JS ~40 linhas para lookups em `<0,1 ms` em 15k rects — quadtree é trivial e rápido, recomendo).
  - Sincronização árvore ↔ treemap (`focusNodeId`, `selectedNodeIds`, `highlightExtId`), breadcrumb clicável, zoom por duplo clique e scroll wheel com Ctrl (zoom centrado no cursor — ajustar `focusNodeId` ao nó sob cursor após zoom? Melhor manter simples: duplo clique zoom, botão Voltar / breadcrumb desfaz).
- `T4.6` (`M`) — **Vista de Ficheiros (`DK-05`):** comando Rust `disk_query_top_files` com heap limitado K para os filtros (texto no nome/caminho, extensão, tipo pasta/ficheiro) e colunas do WizTree.
- `T4.7` (`M`) — **Integração segura com eliminação a partir do Disco:** selecionar ficheiros/pastas no treemap/árvore/File View → `Enviar para Reciclagem…` (gera plano no `plan_store` do módulo delete — reutiliza `SEC-07`! Revalida blocklist: em `C:\Windows`/`Program Files` mostra bloqueio claro e não deixa plano apagar pastas de sistema nem pastas de programas instalados). Após sucesso parcial/total, atualiza tamanhos dos nós afetados e seus pais incrementalmente no `snapshot.rs` (`subtract_bytes_from_ancestors`) e emite evento para UI atualizar — sem obrigar a re-analisar o disco inteiro de 5 segundos.
- `T4.8` (`G`) — **Duplicados (`DK-06`):** pipeline tamanho → amostra blake3 → hash completo paralelo limitado a I/O (4 workers em HDD, 8 em SSD — detetar `DriveSeekPenalty` via `FSCTL_GET_DRIVE_GEOMETRY` ou simplesmente usar 4 workers por defeito conservador), progresso e cancelamento, UI de grupos com auto-seleção conservadora (nunca toca em ficheiros de sistema em auto-seleção, nunca deixa grupo sem original).
- `T4.9` (`M`) — **Snapshots guardados e comparação (`DK-07`)** + deteção de `.vhdx` do WSL/Docker com dica de compactação (`DK-08`): serializar `DiskNode` flat + strings com `bincode`/`serde` + `zstd` nível 3 (rápido, ~50 MB por disco) e comparar árvores por caminho normalizado (`BTreeMap<path, size>` ou hash map de caminhos internados — para 1,5M ficheiros, reconstruir mapa caminho→tamanho em Rust leva ~1 s e ~150 MB; usar apenas ficheiros e pastas de 1º/2º nível para comparação rápida por defeito e modo completo sob pedido). Dica VHDX: encontrar `.vhdx` grandes (> 5 GB) dentro de `AppData\Local\Docker` ou `AppData\Local\Packages\...\LocalState` e exibir cartão de dica explicativo com comandos sugeridos (copiar botão para `wsl --shutdown` + instruções `diskpart compact vdisk`) — **apenas informativo com confirmação manual, nunca compactar automaticamente**.
- `T4.10` (`M`) — **Benchmark contra WizTree real nesta máquina:** medir tempo de análise do volume `C:` e RAM usada nos dois modos; registar valores alvo: MFT (admin) `< 5 s` para volumes típicos de 1–2M ficheiros (ou `< 6 s` em HDD/SATA lento — WizTree em NVMe faz 1M ficheiros em ~3–5 s, mostrado nas capturas oficiais `5.64 s` e `3.39 s`!). Teto de exigência razoável para a nossa v1 da aba Disco: **ficar dentro de 1,5× do tempo do WizTree** na mesma máquina, sem congelar a UI e com RAM < 350 MB.

**DoD Fase 4:** leitura MFT correta (soma de ficheiros e pastas dentro de margem explicável face ao `fsutil`/`dir` — diferenças apenas de metadados/reparse explicadas na UI); zero ciclos infinitos em junctions; tree/treemap/extensões sincronizados; File View mostra top 1000 corretamente; duplicados nunca auto-selecionam ambos os ficheiros de um par; eliminação a partir do Disco usa Reciclagem e respeita blocklist.

---

### Fase 5 — Ferramentas de Sistema, Histórico Completo e Restauro Avançado
- `T5.1` (`M`) — **Histórico persistente completo (`TL-01`)** ligado a todas as operações executadas nas Fases 2–4: escrita assíncrona na thread do SQLite com buffer de itens (`INSERT` em transação única por lote de 500 linhas para rapidez em operações que apagam 50.000 ficheiros — nunca 50.000 commits individuais! Detalhe crucial de performance: para categorias com milhares de ficheiros apagados com sucesso, guardar sumário por categoria/pasta + lista completa apenas das **falhas** e de operações pequenas (< 2.000 itens) — caso contrário a tabela `operation_items` incha por gigabytes só de caches de browser apagados. **Regra inteligente:** guardar todos os itens quando `total_items <= 2000` (ex.: resíduos de desinstalação), e quando `total_items > 2000` (limpezas grandes de Temp/cache) guardar agregados por pasta raiz selecionada + **todos os itens que falharam ou foram ignorados** — é exatamente o que interessa auditar! Documentar isto no `TL-01` e na UI ("Operações de limpeza em massa guardam detalhe de falhas e subpastas, não milhões de linhas individuais")). Export CSV/HTML/JSON.
- `T5.2` (`M`) — **Centro de Backups e Restauro (`TL-02`):** restaurar `.reg` com `reg import` (e pedir elevação quando contém HKLM através do helper), restauro de itens da Reciclagem via leitura de `$I` + `IFileOperation` move para caminho original com gestão de colisões (substituir / mudar nome / ignorar por item), eliminação segura de backups antigos.
- `T5.3` (`G`) — **Autorun Manager (`TL-03`):** HKCU/HKLM Run + WOW6432Node + pastas Startup (resolver `.lnk` via COM) + `StartupApproved\Run` / `StartupApproved\StartupFolder` (formato de 12 bytes: byte 0 `0x02` ativo / `0x03` desativado + timestamp FILETIME nos bytes 4..12 ao desativar — escrever exatamente estes 12 bytes para compatibilidade 100% com o Gestor de Tarefas do Windows!), leitura de metadados de versão do executável (`CompanyName`, `FileDescription`), estado (`EM EXECUÇÃO` cruzando PID com caminho de imagem do executável em execução — rodando `GetModuleFileNameExW` nos processos abertos — e comparando com Launch Path), `INVALID` a vermelho quando caminho alvo não existe. Tarefas agendadas via COM `Schedule.Service` (listar apenas `TASK_ENABLED` ou todas com estado, filtrar `\Microsoft\` por defeito) — se complexo na 1ª versão da Fase 5, lançar com Run keys + pastas Startup e adicionar Scheduled Tasks em `T5.3b` seguido (planeado).
- `T5.4` (`P`) — **Atalhos Windows Tools e Atalhos Inválidos (`TL-04`, `TL-05`):** botões para ferramentas nativas + scanner de `.lnk` quebrados com Reciclagem.
- `T5.5` (`P`) — **Menu Opções completo:** Tema (Claro/Escuro/Sistema), Idioma (`Português (Portugal)` / `English`), Vista por defeito, regras e exclusões, pastas de backup, retenção de histórico e backups (limpeza automática de `.reg` backups > 180 dias só após aviso), comportamento de elevação ("Perguntar sempre" vs "Lembrar para esta sessão").

**DoD Fase 5:** desativar item de arranque reflete-se no Gestor de Tarefas do Windows (verificado manualmente/integração real em VM); restauro de chave apagada traz valores originais; restauro da Reciclagem devolve ficheiro ao caminho exato.

---

### Fase 6 — Funcionalidades Avançadas "Pro" e Publicação (`Pós-v1.0`)

Estas funcionalidades são complexas ou têm risco elevado — só depois do núcleo estabilizado, testado em VM e com backups robustos.

- `T6.1` — **Monitorização de instalações (estilo Revo Pro Traced Programs) — investigação e protótipo (`GG`):**
  - Como fazer de forma fiável sem driver kernel (drivers exigem assinatura EV/WHCP e são risco de BSOD — **não escrever driver kernel próprio**):
    - Método 1 (USN Journal + Snapshot de Registo): antes de lançar instalador, registar `USN` atual de cada volume NTFS (`FSCTL_QUERY_USN_JOURNAL`) e exportar ramo de registo relevante (`HKLM\Software`, `HKCU\Software`, `Classes`, `Uninstall`, `Run` — exportação via `RegSaveKeyExW` para hive ficheiro offline, muito mais rápido que exportar `reg export` de 500 MB de texto!). Depois de o instalador terminar (incluindo árvore de processos filhos via Job Object!), ler o journal USN (`FSCTL_READ_USN_JOURNAL`) desde o `USN` inicial para obter todas as entradas MFT criadas/modificadas/apagadas no volume e cruzar com comparação das hives de registo guardadas (`RegLoadKey` numa chave temporária `HKLM\TempHive_<guid>` em modo admin → comparação de chaves/valores diffs → `RegUnLoadKey`!). Resultado: lista precisa de ficheiros e chaves criados/alterados pela instalação.
    - Método 2 (complemento ETW — Event Tracing for Windows: sessão kernel `Microsoft-Windows-Kernel-File` e `Kernel-Registry` filtrada por PID da árvore do instalador) para apanhar também alterações transitórias — marcar ETW como nível 2 de precisão porque exige controlo fino de sessões ETW.
  - Guardar "log de instalação" (`.ctrace` na nossa BD) associado à entrada do programa instalado. O utilizador pode então fazer "Desinstalação monitorizada" que remove exatamente os ficheiros/chaves registados (excluindo ficheiros que foram modificados por outros programas entretanto — verificar hash/tamanho/data atual vs registado! Se ficheiro mudou depois da instalação, marcar como alterado e perguntar caso a caso). Backup `.reg` obrigatório antes de reverter.
  - Critério de avanço: testar em VM com instaladores MSI, Inno e NSIS populares, medir falsos positivos de alterações concorrentes do sistema (Windows Update a correr em background não pode ser apagado como resíduo da app — filtrar por PID da árvore do instalador sempre que possível!).
- `T6.2` — **Hunter Mode (estilo Revo):** botão `Hunter Mode` (ou ícone no system tray — Tauri `tray-icon` feature) que minimiza a janela e mostra uma mira crosshair flutuante/arrastável: ao largar sobre uma janela ou ícone da barra de tarefas, usar `WindowFromPoint` → `GetAncestor(hwnd, GA_ROOT)` → `GetWindowThreadProcessId` para obter PID → `QueryFullProcessImageNameW` para obter caminho do `.exe` → procurar na lista de programas instalados qual tem `InstallLocation` ou `DisplayIcon` que contém esse executável → menu ações: `Desinstalar`, `Abrir localização`, `Terminar processo` (com confirmação), `Abrir propriedades`. Custo médio (COM/Win32 janelas), muito apreciado pelos utilizadores do Revo — boa candidata a **primeira feature Pro da Fase 6** por ser bastante mais simples e segura do que monitorização de instalações!
- `T6.3` — **Destruição permanente avançada (`TL-06`)** com avisos SSD, e limpeza de espaço livre (`SDelete`-like usando ficheiro temporário que cresce até encher clusters livres + sobrescrever — marcar como opcional e explicar SSD/trim ineficácia e risco de desgaste; recomendo manter desativado por defeito).
- `T6.4` — **Monitorização de espaço de pastas escolhidas e alertas:** tarefa leve agendada (opcional, só corre quando a app abre) que compara tamanho de pastas monitorizadas (`Docker vhdx`, `Downloads`, `node_modules` globais) com o último valor e mostra aviso discreto.
- `T6.5` — **Empacotamento, Assinatura e Release Open Source:**
  - Licença: escolher (MIT/Apache-2.0 para código próprio — nota: **não copiar** código GPL do BleachBit nem regras XML Winapp2 sem verificar licença; as nossas regras TOML são escritas do zero com caminhos Windows públicos — licença MIT/Apache mantém liberdade comercial). Gerar `LICENSE`, `NOTICE` de crates, `SECURITY.md` com contacto de reporte e política de elevação.
  - Bundles Tauri (`tauri.conf.json` bundle `active: true`): instalar NSIS (instalador `.exe` típico Windows — incluir `cleanarator.exe` e `cleanarator-helper.exe` juntos na instalação! Configurar `bundle.externalBin` ou `resources` e pipeline de build para compilar ambos os binários e embutir o helper ao lado do principal — **atenção de empacotamento crítico**: o helper tem de ser colocado junto ao `.exe` final no bundle NSIS; configurar `src-tauri/tauri.conf.json` com `bundle.externalBin` requer target triple `x86_64-pc-windows-msvc` no nome do binário (`cleanarator-helper-x86_64-pc-windows-msvc.exe`) — planejar script `scripts/build-release.ps1` que compila o helper, copia para o nome com target triple e corre `tauri build`!), instalação `perMachine` vs `currentUser` (recomendo `currentUser` para não exigir admin na instalação da app principal, elevando só o helper quando necessário — com instalador perMachine o caminho em `Program Files` é protegido contra escrita por processos não-admin, o que é **melhor segurança** para o helper elevado contra trojanização! Escolher `perMachine` ou colocar helper em pasta protegida do instalador `Program Files` — **decisão de segurança importante:** se a app for instalada em `%LOCALAPPDATA%\Programs` (gravável por malware sem admin), um processo elevado de helper correndo a partir dali pode ser substituído por um `.exe` modificado por malware não-elevado que depois espera por UAC! Como o nosso modelo já protege o pipe (verifica TokenElevation do cliente), mesmo assim o ideal é instalar em `C:\Program Files\Cleanarator` (`perMachine`) para proteger o binário elevado de escrita por não-admins. Registar esta razão de segurança explicitamente — é um vetor real conhecido em apps com helpers elevados).
  - Assinatura de código Authenticode: sem certificado EV pago, o SmartScreen mostra aviso nos primeiros downloads (documentar hashes SHA-256 e assinatura GPG/release checksums; opção futura de certificado OV com reputação).
  - CI/CD: GitHub Actions `windows-latest` a correr `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `npm ci`, `npm run build`, Playwright E2E com mock, build NSIS de artefacto de teste, e build release em tag `v*` com gitleaks e SBOM.
  - Updater integrado (`tauri-plugin-updater`) opcional em versão posterior, assinando updates com chave pública embutida (seguro mesmo sem certificado code signing extra).

---

## 6. Estratégia de Testes, Validação e Qualidade

### 6.1 Testes unitários Rust (rápidos, em cada commit)
- Continuar a convenção atual do projeto: raízes e paths injetáveis em structs (`ResidualRoots`, `SystemCleanRoots` — estende este padrão a `CleanupContext` com `env` map injetável e `registry_root` isolado!).
- Testes de registo usam **sempre** chave temporária em `HKCU\Software\Cleanarator-Tests\<uuid>` criada no setup e apagada em guarda `Drop` (mesmo em panic com `#[should_panic]` não corre Drop se abortar, mas testes normais correm Drop; para maior segurança usar `tempfile`-style guard + test runner serial `#[serial_test]` para testes que tocam HKCU `Regedit\LastKey`).
- Casos obrigatórios adicionados por módulo:
  - `commandline.rs`: strings reais recolhidas do registo da máquina (amostras anonimizadas) e edge cases com aspas desalinhadas.
  - `mft.rs`: buffers binários sintéticos de registos MFT de 1024 bytes construídos no teste — com USA fixups corretos e com USA corrompido (deve saltar), entrada DOS `~1` vs Win32 `Program Files`, dois `file_ref` com mesmo índice e `sequence` diferente, hardlinks duplos (tamanho contado uma vez no volume), extension `$DATA` records, junction records cujos filhos não são expandidos, ciclo artificial `A->B->A` (agregação não pode fazer loop nem panicar).
  - `snapshot.rs`: árvore com 1,5M nós gerada programaticamente — testar memória, ordenação por colunas, paginação, soma total igual ao esperado, `subtract_bytes_from_ancestors` consistente.

### 6.2 Testes de Interface (Vitest / Testing Library + Playwright)
- **Testes de componentes e lógica de estado** com Vitest (rápidos, headless) para: lógica tri-state de checkboxes em árvores de resíduos (selecionar chave pai seleciona subchaves? **Decisão UX de árvores com checkboxes de pastas de resíduos:** selecionar uma pasta NÃO tem de selecionar cada filho visualmente de forma independente — usar semântica clara: marcar nó seleciona a pasta inteira e filhos visíveis ficam com check por herança, desmarcar filho específico põe pai em estado indeterminado `[■]` e na eliminação manda-se apenas a pasta-pai como unidade (mais eficiente) com lista de sub-exclusões — ou mais simples e sem bugs: marcar/desmarcar faz cascata nos descendentes e estado do pai reflete contagem de descendentes marcados; na eliminação enviam-se apenas os nós marcados cujo pai NÃO está marcado (compactação de lista — não apagar filhos individualmente se já se apagou a pasta-mãe, evitando falsos "erros de caminho inexistente"!). **Esta regra de compactação de nós ancestrais** é essencial — documentar e testar em `core/delete/plan_store.rs`: antes de eliminar, eliminar da lista qualquer caminho que seja descendente de outro caminho selecionado. Teste unitário obrigatório para isto!).
- **E2E Playwright com Tauri mock** (da Fase 1): 30+ cenários — abertura direta em programas, pesquisa por editor, ordenação, ocultar colunas, menu contexto, assistente passo-a-passo (garantir que `Seguinte` nunca chama comando destrutivo), Limpeza com privacidade desmarcada por defeito, Disco com 50.000 nós mock (verificar que DOM tem < 200 linhas de tabela graças à virtualização e que hover no treemap atualiza tooltip em < 16 ms).

### 6.3 Testes destrutivos reais em ambiente isolado — Windows Sandbox (recomendado!)
Como tens Windows com PowerShell e ambiente de desenvolvimento, o Windows **Sandbox** (se estiver ativado como funcionalidade do Windows — verificar `OptionalFeatures.exe` → *Windows Sandbox*; nativo nas edições Pro/Enterprise) é perfeito:
- Criar `tools/windows-sandbox/CleanaratorTest.wsb` (ficheiro XML de configuração do Windows Sandbox):
  - Mapeia a pasta de build (read-only) com o instalador NSIS/MSI e o `cleanarator.exe`.
  - Mapeia uma pasta `tools/windows-sandbox/Scripts` com `Bootstrap.ps1` que corre no arranque: instala silenciosamente a nossa build e instala 2 programas gratuitos de teste (ou copia instaladores portáteis/mocks), corre script de smoke tests de desinstalação + resíduos + verificação de registo e grava relatório de resultados de volta na pasta partilhada.
- A Sandbox é deitada fora ao fechar — podemos testar **Forced Uninstall, apagar serviços falsos, mexer em HKLM e limpar System Temp** à vontade com elevação sem risco nenhum para a tua máquina real.
- Alternativa para testes mais longos/reinícios: VM Hyper-V com checkpoints ("snapshots" antes de cada bateria de testes).

### 6.4 Auditoria de segurança contínua
- Regras de blocklist revistas manualmente antes de cada release; teste automatizado de fuzzing simples (casos com `\\?\C:\`, forward slashes, trailing spaces/reserved DOS names `CON`, `NUL`, `C:foo` drive-relative paths! **Atenção ao caminho drive-relative `C:foo`** que não é absoluto e resolve para o diretório atual no drive C: — normalizar ou rejeitar qualquer input de plano que não comece por letra `X:\` depois de canonicalização por handle! Incluir nos testes unitários de `paths.rs` caminhos `C:foo`, `\\?\GLOBALROOT\...`, `\\.\C:\...`, UNC paths para bloquear em limpezas locais).
- Verificação periódica com `cargo audit` (dependências com CVEs conhecidas) e `gitleaks` (já corre em hooks pre-commit — observado nos commits!).

---

## 7. Riscos Principais e Mitigações

| Risco | Impacto | Mitigação planeada |
|---|---|---|
| Apagar algo de um sistema/jogo/projeto por regra mal desenhada | Crítico | Motor de regras com blocklist dinâmica, `ROOT_ONLY`, proteção de `InstallLocation` de apps (SEC-01 (5)), validação `..`, bloqueio a `glob` no nível de pacotes UWP, Reciclagem por defeito em resíduos/duplicados, sem backup `.reg` sem delete. |
| Helper elevado usado para executar comandos arbitrários ("LPE" — elevação local de privilégio) | Crítico de segurança | Helper só executa enum fechado de operações; helper próprio faz `reg export` e valida paths; pipe com ACL do utilizador + verificação PID + TokenElevation; helper instalado em `Program Files` (pasta não gravável por não-admin); heartbeat de auto-fecho; sem comando shell genérico. |
| Corromper `places.sqlite` do Firefox ou cookies com navegador aberto | Alto (perda de dados do utilizador) | Nunca apagar `places.sqlite` inteiro (perderia bookmarks); SQL transacional cirúrgico; bloqueio por processo aberto (`CL-04`); fechar graciosamente com `WM_CLOSE` e confirmação; testes SQLite reais com integrity_check. |
| Treemap/árvore do Disco consumir gigabytes de RAM ou congelar WebView2 | Alto (UX inutilizável em disco grande) | Snapshot SoA em Rust (~100 MB para 1,5M nós); IPC paginado e limiares por área para treemap; canvas 2D com overlay separado; heap limitado K para File View; máximo 2 snapshots em RAM. |
| Leitura MFT errada (junctions em ciclo, hardlinks, sequence reuse) a somar GBs a dobrar ou mostrar pastas falsas | Médio/Alto (dados incorretos) | FileReference 64-bit completo, USA fixups obrigatórios, nunca descer em reparse points, metadados NTFS separados em linha informativa, hardlinks contabilizados uma vez no volume, testes com fixtures sintéticas + comparação com WizTree real. |
| Incompatibilidade UAC/admin em PCs de utilizadores finais | Médio | Funciona sem admin para 80% das funções (`asInvoker`); botão `Elevar` discreto e opcional; explicação clara do porquê quando algo precisa de admin. |
| Escopo gigante → projeto nunca acabar | Alto (gestão) | Roadmap por fases estritamente ordenadas com DoD verificável; Fases 0–1 entregam logo interface profissional validável; Fase 2 dá Revo Free; Fase 3 dá BleachBit; Fase 4 dá WizTree. Funcionalidades "Pro" (monitorização instalação) ficam no fim sem bloquear nada. |

---

## 8. Resumo de Entregas por Grande Marco

| Marco | O que o utilizador tem nas mãos no fim | Paridade aproximada |
|---|---|---|
| **Fim Fase 0** | Código consolidado e limpo, blocklist à prova de junctions e multi-letra, apagar passa pela Reciclagem quando pedido, `.reg` com backup garantido. | Base segura (superior em segurança a muitos tools gratuitos) |
| **Fim Fase 1** | Interface sóbria molde Revo: abre na tabela de programas, ribbon contextual, pesquisa por coluna, menu botão direito, painel de detalhes em baixo, sub-ferramentas na Limpeza. | Organização visual e fluxo tipo Revo |
| **Fim Fase 2** | Assistente de desinstalação em 5 passos com árvores de registo/ficheiros, backups e ponto de restauro, Quick/Forced/Batch uninstall, resíduos com confiança, Apps Windows (Store). | **Revo Uninstaller Free** (e alguns extra do Pro, ex. export moderno e backup seguro) |
| **Fim Fase 3** | 40+ limpadores TOML, browsers (incl. Opera GX e Firefox) com privacidade granular sem tocar em passwords/marcadores, caches GPU/apps/dev/Docker e APIs oficiais Windows (`VolumeCaches`). | **BleachBit funcional core** (catálogo menor que os ~80 cleaners do BleachBit, mas focado no Windows moderno, com estrutura pronta a expandir com TOMLs sem recompilar código Rust) |
| **Fim Fase 4** | Aba **Disco** completa estilo WizTree: leitura MFT em segundos via helper, árvore + Extensões + Treemap canvas sincronizados, Vista de Ficheiros, Duplicados, comparação entre scans e ligação direta à limpeza. | **WizTree v4 core** (análise, treemap, extensões, ficheiros grandes, duplicados — com integração de limpeza e comparação histórica que o WizTree não tem) |
| **Fim Fase 5** | Autorun Manager sincronizado com Gestor de Tarefas, Histórico persistente com exportação HTML/CSV, Backups e Restauro completos, Windows Tools e Atalhos Inválidos. | Ferramentas extra do Revo Free (Tools menu) |
| **Fase 6 (opcional)** | Hunter Mode, monitorização de instalações (Traced Programs), assinatura, instalador NSIS perMachine e releases automáticas. | **Revo Uninstaller Pro** (features distintivas Pro, sem necessidade de drivers kernel próprios) |
