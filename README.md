# Cleanarator · 0.2.0-beta.1

O Cleanarator reúne num só utilitário para Windows a desinstalação de programas, a limpeza de ficheiros temporários e a análise visual de disco. A interface está em português de Portugal e inclui temas claro e escuro.

![Visão geral com espaço recuperável, ferramentas, armazenamento e atividade recente](docs/screenshots/overview.png)

_As imagens mostram o modo de demonstração, com dados fictícios. A aplicação nativa ainda precisa de validação no Windows._

## O que mudou nesta beta

- **Desinstalador:** pesquisa por nome, editora ou versão, ordena por tamanho estimado e executa o desinstalador oficial. Enquanto o programa estiver instalado, os itens associados são apenas para consulta. Depois de confirmar a desinstalação, revê as pastas e chaves de registo encontradas.
- **Limpeza do sistema:** escolhe os temporários e as caches do Chrome, Edge, Brave e Firefox. A Reciclagem começa desmarcada. Os temporários protegidos e as atualizações ficam a cargo do Windows.
- **Análise de disco:** escolhe um disco ou pasta. No mapa, o tamanho dos blocos corresponde ao espaço ocupado. Abre uma pasta para explorar o conteúdo ou consulta os 100 maiores ficheiros. A análise é só de leitura e pode ser cancelada.
- **Developer:** escolhe as pastas dos projetos para procurar `node_modules`, `target` e caches de ferramentas. Se o Docker estiver disponível, podes rever imagens órfãs. Os volumes são apenas para consulta.
- **Histórico:** consulta os resultados e as falhas por operação. Exporta o relatório em CSV antes de fechares a aplicação, porque o histórico só dura uma sessão.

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
