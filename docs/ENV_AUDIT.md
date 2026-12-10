# Auditoria do Ambiente (`ENV_AUDIT.md`)

**Data da inspeção:** 2026-12-08  
**Diretório raiz:** `C:\Users\pedro\Documents\Projetos\UgaWindow`

---

## 1. Sistema Operacional e Shell

- **SO:** Microsoft Windows 11 Home (`Win32NT`)
- **Versão / Build:** `10.0.26200` (Build `26200`)
- **Arquitetura:** 64 bits (`x86_64`)
- **Shell padrão:** Windows PowerShell `5.1.26100.9818`
- **COMSPEC:** `C:\WINDOWS\system32\cmd.exe`

---

## 2. Toolchain Rust (Verificada)

| Ferramenta | Status | Versão / Caminho |
| :--- | :--- | :--- |
| `rustc` | **OK** | `rustc 1.100.1 (20ddd0171 2026-11-25)` (`C:\Users\pedro\.cargo\bin\rustc.exe`) |
| `cargo` | **OK** | `cargo 1.100.1 (3acc79c0c 2026-11-05)` (`C:\Users\pedro\.cargo\bin\cargo.exe`) |
| `cargo clippy` | **OK** | `clippy 0.1.100 (20ddd01716 2026-11-25)` |
| `rustfmt` | **OK** | `rustfmt 1.11.0-stable (20ddd01716 2026-11-25)` |
| Target instalado | **OK** | `x86_64-pc-windows-msvc` |

### Linker / MSVC Build Tools

- **Visual Studio Community 2022 (`17.9.34622.214`)** instalado em `C:\Program Files\Microsoft Visual Studio\2022\Community`.
- `link.exe` e `dumpbin.exe` em: `C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC\14.39.33519\bin\Hostx64\x64\`.
- **Windows SDK `10.0.22621.0`** (`Lib` e `Include`) presente.
- Build portátil configurado via `.cargo/config.toml` com `-C target-feature=+crt-static` para zero dependência de DLLs externas do VC++ Redistributable.

---

## 3. Git e Editores (Opcionais em Runtime)

- **Git:** `git version 2.46.0.windows.1` (**OK** no ambiente de dev; opcional em runtime apenas para Worktrees).
- **VS Code:** `C:\Users\pedro\AppData\Local\Programs\Microsoft VS Code\bin\code.cmd` (opcional em runtime apenas para botão "Abrir externamente").
- O UgaWindow calcula diffs (`similar` + snapshot/gix) nativamente em Rust puro e visualiza/edita arquivos no frontend (`Shiki`), sem exigir `git` ou `code` na máquina do usuário.

---

## 4. Runtime do GitHub Copilot (Verificado)

| Item | Status | Detalhe |
| :--- | :--- | :--- |
| `copilot.exe` | **OK** | `C:\Users\pedro\AppData\Local\GitHubCopilotCLI\copilot.exe` (`209.781.536` bytes) |
| Versão | **OK** | `GitHub Copilot CLI 1.0.122.` |
| Empacotamento portátil | **OK** | Copiado como sidecar para `dist/UgaWindow/bin/copilot.exe` |

### Variáveis de Ambiente e Flags Relevantes Capturadas
- `--acp`: Inicia o servidor Agent Client Protocol sobre `stdio` (NDJSON / JSON-RPC 2.0).
- `--no-auto-update`: Desabilita download automático de atualizações.
- `--log-dir <directory>`: Define diretório de logs (direcionado para `./data/copilot/logs`).
- `COPILOT_HOME`: Diretório de configuração/estado/autenticação (direcionado para `./data/copilot/home`).
- `COPILOT_CACHE_HOME`: Diretório de cache (direcionado para `./data/copilot/cache`).
- `COPILOT_AUTO_UPDATE=false`: Garante execução offline/portátil do sidecar sem tentar baixar updates.

### Saída Real Capturada do Handshake `initialize` (`copilot.exe --acp`)
```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "protocolVersion": 1,
    "agentCapabilities": {
      "auth": { "logout": {} },
      "loadSession": true,
      "mcpCapabilities": { "http": true, "sse": true },
      "promptCapabilities": { "image": true, "audio": false, "embeddedContext": true },
      "sessionCapabilities": { "close": {}, "list": {} }
    },
    "agentInfo": { "name": "Copilot", "title": "Copilot", "version": "1.0.122" },
    "authMethods": [
      {
        "id": "copilot-login",
        "name": "Log in with Copilot CLI",
        "description": "Run `copilot login` in the terminal"
      }
    ]
  }
}
```

### Saída Real Capturada de `session/new` (sem login)
Retorna `sessionId`, `modes` (`agent`, `plan`, `autopilot`), `configOptions` (`mode`, `allow_all`), além de notificações `session/update` (`available_commands_update`, `config_option_update`). Quando autenticado, `configOptions` inclui seleção dinâmica de `model`, `fusionTier` / `autoTier`, `reasoning_effort` e `contextTier`.
