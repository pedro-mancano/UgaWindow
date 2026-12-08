# UgaWindow

Aplicação desktop **100% portátil em Rust puro** (`eframe`/`egui` + `tokio`) estilo **Codex / Antigravity**, dedicada exclusivamente ao runtime oficial do **GitHub Copilot**.

## Onde Abrir a Versão Portátil

Após gerar o pacote portátil (ou baixar a pasta `dist/UgaWindow/`):

- **Clique duplo em:** `dist/UgaWindow/UgaWindow.exe`
- **Modo de simulação sem login:** `dist/UgaWindow/UgaWindow.exe --mock`

Tudo é armazenado exclusivamente em `dist/UgaWindow/data/` (projetos, sessões, snapshots, logs e credenciais do sidecar `bin/copilot.exe`), sem instalador e sem gravar em `%APPDATA%` ou no Registro do Windows.

## Como Fazer o Primeiro Login no GitHub Copilot

1. Abra `dist/UgaWindow/UgaWindow.exe`.
2. Na tela inicial, clique em **Entrar com Código de Dispositivo** (ou **Entrar via Navegador**).
3. Copie o código exibido (`XXXX-XXXX`), abra o link do GitHub no navegador e autorize sua conta Copilot.
4. Clique em **Verificar Autenticação** — o catálogo de modelos (incluindo **Copilot Fusion** `Standard`/`High`/`Max` e os modelos individuais do seu plano) será carregado automaticamente.

## Atalhos

- `Ctrl+O` — Abrir pasta de projeto
- `Ctrl+N` — Nova sessão
- `Ctrl+P` — Busca rápida de arquivos e sessões
- `Ctrl+B` — Alternar barra lateral (Inbox)
- `Ctrl+Shift+D` — Alternar painel direito (`Changes` / `Arquivos` / `Rodar Código`)
- `Ctrl+Shift+A` — Alternar `Autopilot` na sessão atual
- `@` no composer — Menção fuzzy instantânea de arquivos do projeto

## Build e Empacotamento (Desenvolvimento)

```powershell
cargo check
cargo clippy --all-targets
cargo test
powershell -ExecutionPolicy Bypass -File scripts/package_portable.ps1
```
