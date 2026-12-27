# Cleanarator · 0.2.0-beta.2

O Cleanarator reúne num só utilitário para Windows a desinstalação de programas, a limpeza de ficheiros temporários e a análise visual de disco. A interface está em português de Portugal e inclui temas claro e escuro.

## Instalar a beta no Windows x64

Na [página da versão](https://gitlab.com/pedrosousa-dev13/pessoal/cleanarator/-/releases/v0.2.0-beta.2), descarrega `Cleanarator_0.2.0-beta.2_x64-setup.exe`. Não precisas de instalar o Node.js nem o Rust. O WebView2 é necessário e a instalação pode precisar de acesso à Internet.

O instalador **não tem assinatura digital**. Confere o SHA-256 com o valor publicado antes de o executares. Na pasta de transferências, usa o PowerShell:

```powershell
Get-FileHash .\Cleanarator_0.2.0-beta.2_x64-setup.exe -Algorithm SHA256
```

Testa primeiro numa máquina virtual. A análise do disco não altera ficheiros. A eliminação de ficheiros e pastas é permanente, mesmo que o histórico esteja ativo.

![Visão geral com espaço recuperável, ferramentas, armazenamento e atividade recente](docs/screenshots/overview.png)

_As imagens mostram o modo de demonstração, com dados fictícios. A aplicação nativa ainda precisa de validação no Windows._

## O que mudou nesta beta

- **Desinstalador:** pesquisa por nome, editora ou versão, ordena por tamanho estimado e executa o desinstalador oficial. Enquanto o programa estiver instalado, os itens associados são apenas para consulta. Depois de confirmar a desinstalação, revê as pastas e chaves de registo encontradas.
- **Limpeza do sistema:** escolhe os temporários e as caches do Chrome, Edge, Brave e Firefox. A Reciclagem começa desmarcada. Os temporários protegidos e as atualizações ficam a cargo do Windows.
- **Análise de disco:** escolhe um disco ou pasta. No mapa, o tamanho dos blocos corresponde ao espaço ocupado. Abre uma pasta para explorar o conteúdo ou consulta os 100 maiores ficheiros. A análise é só de leitura e pode ser cancelada.
- **Developer:** escolhe as pastas dos projetos para procurar `node_modules`, `target` e caches de ferramentas. Se o Docker estiver disponível, podes rever imagens órfãs. Os volumes são apenas para consulta.
- **Histórico:** consulta os resultados e as falhas por operação. Exporta o relatório em CSV. Por predefinição, o histórico dura uma sessão. Em **Definições**, podes guardar localmente os últimos 20 relatórios, incluindo caminhos, ou desativar a opção para apagar os relatórios guardados.
- **Recuperação do registo:** antes de remover uma chave residual, o Cleanarator exporta-a para `%LOCALAPPDATA%\Cleanarator\Registo`. Se a exportação falhar, a chave é mantida. Consulta o caminho no Histórico. Para repor só essa chave, verifica o conteúdo do `.reg` e usa **Ficheiro → Importar** no Editor de Registo. Isto não repõe programas nem ficheiros. As cópias são independentes do histórico.

| Desinstalador | Limpeza do sistema | Análise de disco |
| --- | --- | --- |
| [![Programas instalados](docs/screenshots/programs.png)](docs/screenshots/programs.png) | [![Categorias de limpeza](docs/screenshots/cleanup.png)](docs/screenshots/cleanup.png) | [![Mapa de utilização do disco](docs/screenshots/disk.png)](docs/screenshots/disk.png) |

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
