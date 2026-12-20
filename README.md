# Cleanarator

App desktop de limpeza para Windows, inspirada no Revo Uninstaller e no BleachBit, com uma vertente developer mínima (caches de build em pastas escolhidas pelo utilizador).

Stack: **Tauri v2** (Rust no backend) + **React/TypeScript** (front-end), alvo Windows-first.

Regra dura do produto (D-04): **nada é apagado sem confirmação explícita**. A UI nunca apaga — apresenta e envia a lista confirmada; a validação e a eliminação vivem no Rust.

## Estrutura

- `src/screens/` — um ecrã por vista (Dashboard, Programas Instalados, Limpeza do Sistema, Limpeza Developer, Relatório)
- `src/components/` — componentes de apresentação
- `src/state/` — estado da app e navegação entre vistas
- `src/api/` — bindings para comandos Tauri
- `src-tauri/src/` — comandos Rust (etapas seguintes)

## Desenvolvimento

Requisitos: Node.js e o toolchain Rust (stable), com o WebView2 do Windows.

```sh
npm install
npm run tauri dev
```

Build de release:

```sh
npm run tauri build
```

## Estado

MVP em 8 etapas sequenciais (ver plano no cofre Obsidian do projeto). Esta árvore contém a **etapa 1 — scaffold e navegação**: as 5 vistas navegam entre si com tema escuro e layout que adapta a janela estreita; ainda não há funcionalidades de limpeza.