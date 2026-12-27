# Cleanarator · 0.2.0-beta.3

O Cleanarator ajuda-te a descobrir o que ocupa espaço no Windows e a escolher o que queres remover. Reúne a desinstalação guiada, a limpeza do sistema, a comparação de caches de desenvolvimento e um mapa interativo do disco. A interface está em português de Portugal.

**[Descarregar para Windows x64 (.exe, 3,19 MiB)](https://gitlab.com/-/project/90440262/uploads/a2bbcbb1022e1c8b301c92751f006133/Cleanarator_0.2.0-beta.3_x64-setup.exe)** · [Notas da beta.3](https://gitlab.com/pedrosousa-dev13/pessoal/cleanarator/-/releases/v0.2.0-beta.3) · [SHA-256](https://gitlab.com/-/project/90440262/uploads/0b41fc6252e4d7ae9c3bdfd603ebd492/Cleanarator_0.2.0-beta.3_x64-setup.exe.sha256)

## Instalar a beta

O instalador NSIS foi gerado por compilação cruzada e **não tem assinatura digital**. Falta validar a instalação, o arranque com WebView2 e a desinstalação num Windows real. Recomenda-se testar primeiro numa máquina virtual.

1. Descarrega o `.exe`. Não precisas do Node.js nem do Rust. O WebView2 é necessário e a instalação pode precisar de acesso à Internet.
2. Na pasta de transferências, abre o PowerShell e verifica o ficheiro:

   ```powershell
   (Get-FileHash .\Cleanarator_0.2.0-beta.3_x64-setup.exe -Algorithm SHA256).Hash -eq 'c35c5d7ad6bc3d8008c715755a512e8898f0e21c17a3c1785623bc8e9ad59f87'
   ```

3. Se o resultado for `False`, não executes o instalador. Se for `True`, o ficheiro corresponde à versão publicada. Abre-o e segue o assistente.

![Painel da beta.3 com as quatro ferramentas e a atividade recente](docs/screenshots/overview.png)

_As capturas mostram a demonstração no navegador, com dados fictícios. A aplicação Windows trabalha com os teus ficheiros e programas reais._

## Mapa dos menus

Na beta.3, usa **Ctrl + K** para pesquisar os 18 destinos. Por exemplo, escreve `Cargo`, `resíduos` ou `CSV` e prime **Enter** para abrir o primeiro resultado. A pesquisa não inicia uma limpeza.

| Menu | Vistas | O que podes fazer |
| --- | --- | --- |
| Visão geral | Painel | Atualizar a análise do sistema, consultar o espaço livre e abrir operações recentes. |
| Desinstalador | Instalados · Por tamanho · Por data | Pesquisar por nome, editora ou versão e iniciar o desinstalador oficial. Enquanto o programa estiver instalado, os resíduos são apenas para consulta. |
| Limpeza do sistema | Todas · Temporários · Navegadores · Reciclagem · Windows | Rever categorias e ficheiros. A Reciclagem começa desmarcada. O Windows gere os temporários protegidos e as atualizações. |
| Análise de disco | Mapa de pastas · Maiores ficheiros | Explorar os blocos de uma unidade ou pasta e localizar os 100 maiores ficheiros. A análise é só de leitura e pode ser cancelada. |
| Developer | Caches globais · Projetos · Docker | Comparar o espaço ocupado por ferramenta ou projeto e rever imagens órfãs. |
| Histórico | Relatório · Detalhes | Consultar falhas, caminhos e espaço libertado por item ou exportar em CSV. |
| Definições | Geral · Privacidade | Escolher o tema, a análise ao iniciar e a conservação do histórico. |

| Desinstalador | Limpeza do sistema | Análise de disco |
| --- | --- | --- |
| [![Programas instalados](docs/screenshots/programs.png)](docs/screenshots/programs.png) | [![Categorias de limpeza](docs/screenshots/cleanup.png)](docs/screenshots/cleanup.png) | [![Mapa de utilização do disco](docs/screenshots/disk.png)](docs/screenshots/disk.png) |

## Developer: onde está o espaço ocupado?

- **Caches globais:** seleciona **Analisar caches globais** para comparar Rust/Cargo, npm, pnpm, Yarn, pip, Gradle e NuGet. A análise limita-se a localizações conhecidas. Para o Cargo, mede `registry\cache` e `registry\src` em `CARGO_HOME` (por defeito, `%USERPROFILE%\.cargo`), sem incluir os executáveis nem as credenciais.
- **Projetos:** escolhe as pastas de trabalho e seleciona **Analisar projetos**. A pesquisa desce até oito níveis e agrupa por pasta de projeto os artefactos como `target`, `node_modules`, `.next\cache` e `__pycache__`. Uma pasta `target` sem sinais de compilação Cargo fica apenas para consulta.
- **Docker:** analisa as imagens órfãs e os volumes não utilizados sem escolher uma pasta. Os volumes nunca são removidos pelo Cleanarator.

![Comparação das caches globais com a discriminação dos dados do Cargo](docs/screenshots/developer.png)

Os valores são estimativas, não uma garantia de espaço recuperável. No Developer, nada começa selecionado. Fecha as ferramentas em utilização, expande cada grupo e verifica os caminhos antes de escolher **Rever seleção**. Limpar estas pastas pode obrigar a descarregar dependências ou a recompilar projetos.

## Segurança e recuperação

**A eliminação de ficheiros e pastas é permanente.** A aplicação pede confirmação. O histórico não é uma cópia de segurança: por predefinição, dura uma sessão. Em **Definições → Privacidade**, podes guardar localmente os últimos 20 relatórios, incluindo caminhos, ou desativar a opção para os apagar.

Antes de remover uma chave residual do Registo, o Cleanarator exporta-a para `%LOCALAPPDATA%\Cleanarator\Registo`. Se a exportação falhar, mantém a chave. Para a repor, consulta o caminho no Histórico, verifica o conteúdo do `.reg` e usa **Ficheiro → Importar** no Editor de Registo. A cópia é independente do histórico e não repõe programas nem ficheiros.

## Testar no Windows a partir do código-fonte

Instala o Node.js 24 LTS, o Rust estável com a cadeia de ferramentas MSVC, o Microsoft Edge WebView2 Runtime e o Visual Studio Build Tools com **Desenvolvimento para ambiente de trabalho com C++** e o SDK do Windows. Na raiz do projeto, abre o PowerShell e executa:

```powershell
npm ci
npm run tauri dev
```

Começa pela análise de uma pasta de teste. **A eliminação é permanente** e inclui o conteúdo das pastas selecionadas. Revê os caminhos antes de confirmar. Para testar remoções, usa uma máquina virtual ou dados dispensáveis.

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
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

## Distribuição

No Windows x64, `./scripts/windows-release.ps1` instala as dependências do projeto, corre os testes e gera os instaladores EXE e MSI e o ficheiro `SHA256SUMS.txt` em `installers/`. Usa uma pasta de trabalho limpa.

No GitLab, uma execução manual em **Build → Pipelines** gera os artefactos sem publicar. A publicação automática exige uma tag **protegida** no formato `vX.Y.Z-beta.N`, criada por push, e um runner Windows disponível. Antes de criar essa tag, sincroniza as versões de npm, Cargo e Tauri e define `bundle.windows.wix.version` como `X.Y.Z.N`. Sem uma regra de proteção para a tag, não há publicação automática.
