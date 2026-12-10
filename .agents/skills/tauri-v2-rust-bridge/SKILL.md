---
name: tauri-v2-rust-bridge
description: "Padrões de integração Tauri v2 + backend Rust assíncrono (tokio) para o UgaWindow portátil: comandos tipados, eventos, WebView2 data_directory portátil, janela frameless e plugins oficiais."
---

# Tauri v2 Rust Bridge — UgaWindow

## 1. Portabilidade Obrigatória do WebView2
- Configurar `app.windows: []` em `src-tauri/tauri.conf.json`.
- Criar a janela `"main"` no `.setup(|app| ...)` usando `WebviewWindowBuilder`:
  - `.data_directory(paths.webview2_dir.clone())` apontando para `<exe_dir>/data/webview2/` (garantir `create_dir_all` antes).
  - `.decorations(false).resizable(true).inner_size(1380.0, 860.0).min_inner_size(980.0, 640.0)`.
- Nunca gravar estado de aplicação ou WebView2 em `%APPDATA%`.

## 2. Comandos IPC Tipados (`#[tauri::command]`)
- Todos os comandos retornam `Result<T, String>` (mapeando erros `anyhow`/`thiserror` com `.map_err(|e| e.to_string())`).
- Zero `.unwrap()` e `.expect()` fora de `#[cfg(test)]`.
- Nunca bloquear a thread do comando com I/O pesado síncrono; usar `async fn` com `tokio::sync::RwLock`/`Mutex` (nunca segurar lock durante `.await` de I/O externo ou subprocesso).

## 3. Eventos em Tempo Real (`app.emit`)
- Emitir eventos tipados do backend para o Vue (`session:event`, `session:updated`, `changes:updated`, `runner:output`, `runner:status`, `auth:updated`, `catalog:updated`, `copilot:quota`, `login:event`, `customizations:updated`, `toast:show`).
- Proteger contra eventos atrasados após `Steer` ou `CancelTurn` usando `turn_id: u64` por sessão.

## 4. Janela Frameless & Plugins Oficiais
- Arraste da barra superior: `data-tauri-drag-region` na `TitleBar.vue`, garantindo que botões/inputs filhos fiquem fora ou com `pointer-events: auto` sem roubar cliques.
- Controles nativos via `@tauri-apps/api/window` (`getCurrentWindow().minimize()`, `toggleMaximize()`, `close()`, `isMaximized()`).
- Plugins registrados em `src-tauri/src/main.rs` e liberados em `src-tauri/capabilities/default.json`:
  - `tauri-plugin-dialog` (selecionar pasta de projeto / arquivo anexo)
  - `tauri-plugin-opener` (abrir URLs externas e pastas no Explorer)
  - `tauri-plugin-clipboard-manager` (copiar código, resposta e diagnóstico).
