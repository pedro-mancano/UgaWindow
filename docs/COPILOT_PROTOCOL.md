# Protocolo do Runtime GitHub Copilot (`COPILOT_PROTOCOL.md`)

Documentação técnica verificada contra o binário oficial **GitHub Copilot CLI `1.0.122`** (`copilot.exe --acp`).

---

## 1. Resolução Portátil do Sidecar e Isolamento de Dados

O UgaWindow resolve o binário do Copilot na seguinte ordem de prioridade:
1. **Sidecar portátil:** `<exe_dir>/bin/copilot.exe` (Windows) ou `<exe_dir>/bin/copilot` (Linux).
2. **Caminho configurado:** `settings.custom_copilot_path` salvo em `./data/state.json`.
3. **Fallback de desenvolvimento:** `copilot` no `PATH` do sistema.

### Variáveis de Ambiente Portáteis
Ao iniciar qualquer subprocesso do Copilot (`--acp`, `login`, `config`), o UgaWindow injeta:
- `COPILOT_HOME=<exe_dir>/data/copilot/home`
- `COPILOT_CACHE_HOME=<exe_dir>/data/copilot/cache`
- `COPILOT_AUTO_UPDATE=false`

Argumentos do servidor ACP:
```text
copilot.exe --acp --no-auto-update --log-dir <exe_dir>/data/copilot/logs
```
No Windows, o processo usa `CREATE_NO_WINDOW` (`0x08000000`) e `kill_on_drop(true)`.

---

## 2. Transporte e Framing

- **Transporte:** `stdio` (`stdin` / `stdout` em UTF-8, `stderr` drenado em task dedicada para evitar deadlock do pipe do SO).
- **Framing:** **NDJSON** (JSON-RPC 2.0, exatamente 1 objeto JSON por linha terminada em `\n`).

---

## 3. Handshake `initialize`

Obrigatório como primeira mensagem após spawnar o processo:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {
    "protocolVersion": 1,
    "clientInfo": { "name": "UgaWindow", "version": "0.1.0" },
    "clientCapabilities": {
      "_meta": {
        "github.com/copilot": {
          "interactive": true,
          "events": ["assistant.turn_start", "assistant.idle", "session.idle"]
        }
      }
    }
  }
}
```
> **Importante:** Sem `"interactive": true`, o Copilot classifica a sessão como automação em vez de cliente interativo guiado por pessoa.

---

## 4. Sessões, Descoberta Dinâmica de Modelos e Copilot Fusion

### Criação/Carregamento de Sessão
- `session/new`: `{ "cwd": "<workspace_dir>", "mcpServers": [] }`
- `session/load`: `{ "sessionId": "<id>", "cwd": "<workspace_dir>", "mcpServers": [] }`

### Descoberta Dinâmica (`configOptions` e `config_option_update`)
A resposta de `session/new` e as notificações `session/update` (`sessionUpdate: "config_option_update"`) trazem `configOptions` com controles `type: "select"`:
- `mode` (`Agent`, `Plan`, `Autopilot`)
- `allow_all` (`off` = Manual, `auto` = Assisted, `on` = Allow All)
- `model` (catálogo dinâmico da conta conectada; nunca hardcoded)
- `fusionTier` / `autoTier` (níveis do **Copilot Fusion**: `standard`, `high`, `max`)
- `reasoning_effort` / `effortLevel` (`low`, `medium`, `high`, `max`, etc., conforme o modelo)

### Alteração de Modelo, Copilot Fusion e Esforço
Usa `session/set_config_option`:
```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "method": "session/set_config_option",
  "params": {
    "sessionId": "<session_id>",
    "configId": "model",
    "value": "auto"
  }
}
```
- **Copilot Fusion:** O ID armazenado é `"auto"` (ou `"fusion"` como alias aceito pelo CLI), exibido como **Copilot Fusion**. O nível de esforço (`Standard` / `High` / `Max`) é aplicado via `session/set_config_option` (`configId: "fusionTier"` quando anunciado) e sincronizado via `<sidecar> config fusionTier <standard|high|max>` para preservar o billing/desconto da assinatura.
- **Estado não autenticado:** Quando não há login ativo, `session/new` omite `model` em `configOptions` ou retorna erro de autenticação; a UI exibe o card de onboarding para login.

---

## 5. Envio de Prompts e Anexos `@arquivo`

Método `session/prompt` (usando `promptCapabilities.embeddedContext: true`):
```json
{
  "jsonrpc": "2.0",
  "id": 4,
  "method": "session/prompt",
  "params": {
    "sessionId": "<session_id>",
    "prompt": [
      { "type": "text", "text": "<mensagem do usuário>" },
      {
        "type": "resource",
        "resource": {
          "uri": "file:///C:/caminho/para/arquivo.rs",
          "mimeType": "text/plain",
          "text": "<conteúdo do arquivo>"
        }
      }
    ]
  }
}
```

---

## 6. Streaming de Eventos, Permissões e Cancelamento

### Notificações `session/update`
`params.sessionId` + `params.update.sessionUpdate`:
- `agent_message_chunk`: `content.text` (streaming token-a-token da resposta).
- `agent_thought_chunk`: `content.text` (raciocínio/pensamento em tempo real).
- `tool_call` / `tool_call_update`: execução de ferramentas (`toolCallId`, `title`, `kind`, `status`, `rawInput`, `content`, `locations`).
- `plan`: etapas de planejamento.
- `config_option_update`: atualização dinâmica de modelos/opções.
- `available_commands_update`: comandos slash disponíveis.

### Notificações `github.com/copilot/sessionEvent`
- `assistant.turn_start`, `assistant.idle`, `session.idle` (`data.aborted`).

### Gate de Permissão (`session/request_permission`)
Request servidor -> cliente com `id`, `sessionId`, `toolCall`, `options` (`allow_once`, `allow_always`, `reject_once`).
- O cliente verifica primeiro a guarda de comandos destrutivos (`is_destructive_command`).
- Em modo **Autopilot**, comandos não-destrutivos são aprovados automaticamente; comandos destrutivos exigem aprovação explícita.
- Em modo **Manual**, cria um `tokio::sync::oneshot::channel` e envia para a UI; aguarda via `tokio::select!` com o `CancellationToken` (fail-closed: se cancelado ou dropped, responde com rejeição/cancelamento).

### Cancelamento
Notificação `session/cancel`: `{ "sessionId": "<session_id>" }` + cancelamento do `CancellationToken`.

---

## 7. Autenticação Portátil (Sem Login Prévio no Build)

- **Device Code Flow:** `<sidecar> login --device-code` com `COPILOT_HOME` e `COPILOT_CACHE_HOME` apontando para `./data/copilot/`. A saída fornece URL (`https://github.com/login/device`) e código (`XXXX-XXXX`), exibidos na UI.
- **Web Flow:** `<sidecar> login --web-flow` (abre navegador padrão do SO).
- Após concluir, o botão **"Verificar Autenticação"** reinicia o handshake `initialize` + `session/new` e carrega dinamicamente o catálogo de modelos da conta.

---

## 8. Empacotamento Portátil (`dist/UgaWindow/`)

- Binário local verificado: `C:\Users\pedro\AppData\Local\GitHubCopilotCLI\copilot.exe`
- Destino no pacote portátil: `dist/UgaWindow/bin/copilot.exe`

---

## 9. Descoberta de Plano, Cota e Telemetria (`copilot 1.0.122`)

Auditoria verificada diretamente contra `copilot --help`, `copilot help billing`, `copilot help acp` e `copilot config --list --json` na versão `1.0.122`:
- **Subcomandos CLI:** Não existe subcomando CLI dedicado de cota/billing (os comandos existentes são `app`, `login`, `help`, `init`, `config`, `update`, `version`, `workflow`, `sessions`, `memories`, `plugin`, `mcp`, `skill`, `instruction`, `lsp`, `sandbox`, `completion`).
- **Configuração local não-secreta (`$COPILOT_HOME`):**
  - `settings.json` expõe `fusionTier` (`standard`, `high`, `max`).
  - `config.json` armazena metadados de conta (`last_logged_in_user.login` / `logged_in_users`), lidos sem acessar ou logar tokens.
- **ACP e `/usage`:**
  - O servidor anuncia o comando slash `usage` (*"Display session usage metrics and statistics"*) via `available_commands_update`.
  - O UgaWindow consulta `/usage` via ACP em background (timeout de 8s) combinando com `session.usage_checkpoint` e `usage`/`_meta` quando emitidos pelo runtime.
  - **Regra de honestidade:** Caso o runtime ACP não exponha plano, limite mensal ou data de reset na resposta de `/usage` desta versão, os valores permanecem `None` e a UI exibe `"Não reportado pelo runtime"` / `—` (nunca valores inventados). Em `--mock`, todos os campos são simulados.
