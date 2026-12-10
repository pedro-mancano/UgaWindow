use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::core::models::{AutomationItem, CatalogState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomizationSection {
    Overview,
    McpServers,
    Skills,
    Instructions,
    Agents,
    Hooks,
    Tools,
}

impl CustomizationSection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Visão geral",
            Self::McpServers => "MCP Servers",
            Self::Skills => "Skills",
            Self::Instructions => "Instructions",
            Self::Agents => "Agents",
            Self::Hooks => "Hooks",
            Self::Tools => "Tools",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomizationScope {
    Project,
    Portable,
    User,
}

impl CustomizationScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Project => "Projeto",
            Self::Portable => "Portátil",
            Self::User => "Usuário",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct McpServerItem {
    pub name: String,
    pub command_or_url: String,
    pub enabled: bool,
    pub scope: CustomizationScope,
    pub config_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillItem {
    pub name: String,
    pub description: String,
    pub scope: CustomizationScope,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstructionItem {
    pub name: String,
    pub scope: CustomizationScope,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentItem {
    pub name: String,
    pub description: String,
    pub scope: CustomizationScope,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct HookItem {
    pub name: String,
    pub summary: String,
    pub scope: CustomizationScope,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolItem {
    pub name: String,
    pub source: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CustomizationsSnapshot {
    pub project_root: Option<PathBuf>,
    pub scanned_paths: Vec<PathBuf>,
    pub mcp_servers: Vec<McpServerItem>,
    pub skills: Vec<SkillItem>,
    pub instructions: Vec<InstructionItem>,
    pub agents: Vec<AgentItem>,
    pub hooks: Vec<HookItem>,
    pub tools: Vec<ToolItem>,
}

/// Descobre todas as customizações reais do GitHub Copilot em background.
pub async fn discover_customizations(
    project_root: Option<PathBuf>,
    copilot_home: PathBuf,
    catalog: CatalogState,
    observed_tools: Vec<String>,
) -> CustomizationsSnapshot {
    tokio::task::spawn_blocking(move || {
        discover_customizations_sync(
            project_root.as_deref(),
            &copilot_home,
            &catalog,
            &observed_tools,
        )
    })
    .await
    .unwrap_or_default()
}

pub fn discover_customizations_sync(
    project_root: Option<&Path>,
    copilot_home: &Path,
    catalog: &CatalogState,
    observed_tools: &[String],
) -> CustomizationsSnapshot {
    let mut snap = CustomizationsSnapshot {
        project_root: project_root.map(Path::to_path_buf),
        ..Default::default()
    };

    // 1. MCP Servers
    let mut mcp_candidates = vec![(
        copilot_home.join("mcp-config.json"),
        CustomizationScope::Portable,
    )];
    if let Some(root) = project_root {
        mcp_candidates.push((root.join(".vscode").join("mcp.json"), CustomizationScope::Project));
        mcp_candidates.push((root.join(".mcp.json"), CustomizationScope::Project));
    }
    if let Some(home) = user_copilot_home() {
        mcp_candidates.push((home.join("mcp-config.json"), CustomizationScope::User));
    }

    for (cfg_path, scope) in mcp_candidates {
        snap.scanned_paths.push(cfg_path.clone());
        if cfg_path.is_file() {
            collect_mcp_servers(&cfg_path, scope, &mut snap.mcp_servers);
        }
    }

    // 2. Skills
    let mut skill_roots = vec![(copilot_home.join("skills"), CustomizationScope::Portable)];
    if let Some(root) = project_root {
        skill_roots.push((root.join(".agents").join("skills"), CustomizationScope::Project));
        skill_roots.push((root.join(".github").join("skills"), CustomizationScope::Project));
    }
    if let Some(home) = user_copilot_home() {
        skill_roots.push((home.join("skills"), CustomizationScope::User));
    }
    for (dir, scope) in skill_roots {
        snap.scanned_paths.push(dir.clone());
        if dir.is_dir() {
            collect_skills(&dir, scope, &mut snap.skills);
        }
    }

    // 3. Instructions
    if let Some(root) = project_root {
        for cand in [
            root.join("AGENTS.md"),
            root.join(".github").join("copilot-instructions.md"),
        ] {
            snap.scanned_paths.push(cand.clone());
            if cand.is_file() {
                let name = cand
                    .strip_prefix(root)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| cand.display().to_string());
                snap.instructions.push(InstructionItem {
                    name,
                    scope: CustomizationScope::Project,
                    path: cand,
                });
            }
        }
        let inst_dir = root.join(".github").join("instructions");
        snap.scanned_paths.push(inst_dir.clone());
        if inst_dir.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&inst_dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        let name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("instruction.md")
                            .to_string();
                        snap.instructions.push(InstructionItem {
                            name,
                            scope: CustomizationScope::Project,
                            path: p,
                        });
                    }
                }
            }
        }
    }

    // 4. Agents
    let mut agent_dirs = vec![(copilot_home.join("agents"), CustomizationScope::Portable)];
    if let Some(root) = project_root {
        agent_dirs.push((root.join(".github").join("agents"), CustomizationScope::Project));
    }
    if let Some(home) = user_copilot_home() {
        agent_dirs.push((home.join("agents"), CustomizationScope::User));
    }
    for (dir, scope) in agent_dirs {
        snap.scanned_paths.push(dir.clone());
        if dir.is_dir() {
            collect_agents(&dir, scope, &mut snap.agents);
        }
    }

    // 5. Hooks
    let portable_hooks = copilot_home.join("hooks.json");
    snap.scanned_paths.push(portable_hooks.clone());
    if portable_hooks.is_file() {
        collect_hook_file(&portable_hooks, CustomizationScope::Portable, &mut snap.hooks);
    }
    if let Some(root) = project_root {
        let hooks_dir = root.join(".github").join("hooks");
        snap.scanned_paths.push(hooks_dir.clone());
        if hooks_dir.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&hooks_dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("json") {
                        collect_hook_file(&p, CustomizationScope::Project, &mut snap.hooks);
                    }
                }
            }
        }
    }

    // 6. Tools (ACP commands + observed tools + MCP namespaces)
    for cmd in &catalog.available_commands {
        snap.tools.push(ToolItem {
            name: format!("/{}", cmd.name),
            source: String::from("Copilot ACP"),
            description: cmd.description.clone(),
        });
    }
    for t in observed_tools {
        if !snap.tools.iter().any(|x| x.name == *t) {
            snap.tools.push(ToolItem {
                name: t.clone(),
                source: String::from("Runtime"),
                description: String::from("Ferramenta usada na sessão"),
            });
        }
    }
    for mcp in &snap.mcp_servers {
        if mcp.enabled {
            snap.tools.push(ToolItem {
                name: format!("mcp:{}", mcp.name),
                source: String::from("MCP Server"),
                description: mcp.command_or_url.clone(),
            });
        }
    }

    snap
}

fn user_copilot_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join(".copilot"))
}

fn collect_mcp_servers(
    path: &Path,
    scope: CustomizationScope,
    out: &mut Vec<McpServerItem>,
) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let map = val
        .get("mcpServers")
        .or_else(|| val.get("servers"))
        .and_then(Value::as_object);
    let Some(obj) = map else {
        return;
    };

    for (name, cfg) in obj {
        let enabled = !cfg
            .get("disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let command_or_url = if let Some(cmd) = cfg.get("command").and_then(Value::as_str) {
            let args = cfg
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            if args.is_empty() {
                cmd.to_string()
            } else {
                format!("{cmd} {args}")
            }
        } else if let Some(url) = cfg.get("url").and_then(Value::as_str) {
            url.to_string()
        } else {
            String::from("(configurado)")
        };

        out.push(McpServerItem {
            name: name.clone(),
            command_or_url,
            enabled,
            scope,
            config_path: path.to_path_buf(),
        });
    }
}

fn collect_skills(dir: &Path, scope: CustomizationScope, out: &mut Vec<SkillItem>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let skill_md = entry.path().join("SKILL.md");
        if skill_md.is_file() {
            let fallback_name = entry
                .file_name()
                .to_string_lossy()
                .to_string();
            let raw = std::fs::read_to_string(&skill_md).unwrap_or_default();
            let (name, description) = parse_yaml_frontmatter(&raw, &fallback_name);
            out.push(SkillItem {
                name,
                description,
                scope,
                path: skill_md,
            });
        }
    }
}

fn collect_agents(dir: &Path, scope: CustomizationScope, out: &mut Vec<AgentItem>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() {
            let fname = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if fname.ends_with(".agent.md") || fname.ends_with(".md") {
                let fallback = fname
                    .trim_end_matches(".agent.md")
                    .trim_end_matches(".md")
                    .to_string();
                let raw = std::fs::read_to_string(&p).unwrap_or_default();
                let (name, description) = parse_yaml_frontmatter(&raw, &fallback);
                out.push(AgentItem {
                    name,
                    description,
                    scope,
                    path: p,
                });
            }
        }
    }
}

fn collect_hook_file(path: &Path, scope: CustomizationScope, out: &mut Vec<HookItem>) {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("hooks.json")
        .to_string();
    let summary = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| {
            v.as_object().map(|obj| {
                let keys: Vec<&str> = obj.keys().map(String::as_str).collect();
                if keys.is_empty() {
                    String::from("vazio")
                } else {
                    keys.join(", ")
                }
            })
        })
        .unwrap_or_else(|| String::from("JSON"));
    out.push(HookItem {
        name,
        summary,
        scope,
        path: path.to_path_buf(),
    });
}

fn parse_yaml_frontmatter(raw: &str, fallback_name: &str) -> (String, String) {
    let mut name = fallback_name.to_string();
    let mut description = String::new();
    let mut lines = raw.lines();
    if lines.next().map(str::trim) == Some("---") {
        for line in lines {
            let trimmed = line.trim();
            if trimmed == "---" {
                break;
            }
            if let Some(v) = trimmed.strip_prefix("name:") {
                let clean = v.trim().trim_matches(['"', '\'']);
                if !clean.is_empty() {
                    name = clean.to_string();
                }
            } else if let Some(v) = trimmed.strip_prefix("description:") {
                let clean = v.trim().trim_matches(['"', '\'']);
                if !clean.is_empty() {
                    description = clean.to_string();
                }
            }
        }
    }
    (name, description)
}

/// Adiciona ou atualiza um servidor MCP em `mcp-config.json` (portátil ou do projeto).
pub fn upsert_mcp_server(
    config_path: &Path,
    name: &str,
    command: &str,
    args: &[String],
) -> Result<()> {
    let mut root = if config_path.is_file() {
        let raw = std::fs::read_to_string(config_path)?;
        serde_json::from_str::<Value>(&raw).unwrap_or_else(|_| json!({ "mcpServers": {} }))
    } else {
        json!({ "mcpServers": {} })
    };

    if root.get("mcpServers").is_none() && root.get("servers").is_none() {
        root["mcpServers"] = json!({});
    }
    let key = if root.get("servers").is_some() {
        "servers"
    } else {
        "mcpServers"
    };

    let entry = if command.starts_with("http://") || command.starts_with("https://") {
        json!({ "url": command, "disabled": false })
    } else {
        json!({ "command": command, "args": args, "disabled": false })
    };

    root[key][name] = entry;
    if let Some(parent) = config_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(config_path, serde_json::to_string_pretty(&root)?)
        .with_context(|| format!("Falha ao salvar {}", config_path.display()))
}

/// Ativa ou desativa um servidor MCP preservando suas propriedades.
pub fn toggle_mcp_server(config_path: &Path, name: &str, enabled: bool) -> Result<()> {
    let raw = std::fs::read_to_string(config_path)?;
    let mut root = serde_json::from_str::<Value>(&raw)?;
    let key = if root.get("servers").is_some() {
        "servers"
    } else {
        "mcpServers"
    };
    if let Some(entry) = root.get_mut(key).and_then(|m| m.get_mut(name)) {
        entry["disabled"] = json!(!enabled);
    }
    std::fs::write(config_path, serde_json::to_string_pretty(&root)?)?;
    Ok(())
}

pub fn create_skill_template(project_root: &Path, slug: &str, description: &str) -> Result<PathBuf> {
    let clean = slug.trim().replace(' ', "-").to_ascii_lowercase();
    let dir = project_root.join(".agents").join("skills").join(&clean);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("SKILL.md");
    let quoted_desc = serde_json::to_string(description.trim())?;
    let body = format!(
        "---\nname: {clean}\ndescription: {quoted_desc}\n---\n\n# {clean}\n\nDescreva aqui as instruções da skill.\n"
    );
    std::fs::write(&path, body)?;
    Ok(path)
}

pub fn create_instruction_file(project_root: &Path, filename: &str) -> Result<PathBuf> {
    let clean = filename.trim();
    let path = if clean == "AGENTS.md" {
        project_root.join("AGENTS.md")
    } else {
        let dir = project_root.join(".github").join("instructions");
        std::fs::create_dir_all(&dir)?;
        let fname = if clean.ends_with(".md") {
            clean.to_string()
        } else {
            format!("{clean}.instructions.md")
        };
        dir.join(fname)
    };
    if !path.exists() {
        std::fs::write(&path, "# Instruções do Projeto\n\n- Siga os padrões do repositório.\n")?;
    }
    Ok(path)
}

pub fn create_agent_template(project_root: &Path, slug: &str, description: &str) -> Result<PathBuf> {
    let clean = slug.trim().replace(' ', "-").to_ascii_lowercase();
    let dir = project_root.join(".github").join("agents");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{clean}.agent.md"));
    let quoted_desc = serde_json::to_string(description.trim())?;
    let body = format!(
        "---\nname: {clean}\ndescription: {quoted_desc}\n---\n\nVocê é um agente especializado em {clean}.\n"
    );
    std::fs::write(&path, body)?;
    Ok(path)
}

pub fn create_hook_template(project_root: &Path, name: &str) -> Result<PathBuf> {
    let dir = project_root.join(".github").join("hooks");
    std::fs::create_dir_all(&dir)?;
    let clean = name.trim().replace(' ', "-").to_ascii_lowercase();
    let fname = if clean.ends_with(".json") {
        clean
    } else {
        format!("{clean}.json")
    };
    let path = dir.join(fname);
    if !path.exists() {
        let sample = json!({
            "version": 1,
            "hooks": {
                "preToolUse": []
            }
        });
        std::fs::write(&path, serde_json::to_string_pretty(&sample)?)?;
    }
    Ok(path)
}

pub fn default_automations() -> Vec<AutomationItem> {
    vec![
        AutomationItem {
            id: uuid::Uuid::new_v4(),
            title: String::from("Revisar diffs e rodar testes"),
            prompt: String::from(
                "Revise todas as alterações recentes no workspace, rode os testes do projeto e corrija eventuais falhas.",
            ),
            project_id: None,
            autopilot: false,
        },
        AutomationItem {
            id: uuid::Uuid::new_v4(),
            title: String::from("Atualizar documentação"),
            prompt: String::from(
                "Analise os módulos recentes e atualize o README.md e comentários relevantes mantendo precisão técnica.",
            ),
            project_id: None,
            autopilot: false,
        },
        AutomationItem {
            id: uuid::Uuid::new_v4(),
            title: String::from("Auditar segurança"),
            prompt: String::from(
                "Faça uma auditoria de segurança nas alterações e dependências do projeto procurando riscos ou credenciais expostas.",
            ),
            project_id: None,
            autopilot: false,
        },
    ]
}

pub async fn load_automations(path: &Path) -> Vec<AutomationItem> {
    if !path.exists() {
        let defaults = default_automations();
        let _ = save_automations(path, &defaults).await;
        return defaults;
    }
    match tokio::fs::read_to_string(path).await {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|_| default_automations()),
        Err(_) => default_automations(),
    }
}

pub async fn save_automations(path: &Path, items: &[AutomationItem]) -> Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let json = serde_json::to_string_pretty(items)?;
    tokio::fs::write(path, json.as_bytes()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn discovers_skills_instructions_agents_and_mcp_in_temp_workspace() {
        let tmp = TempDir::new().expect("temp");
        let root = tmp.path().join("proj");
        let copilot_home = tmp.path().join("copilot_home");
        std::fs::create_dir_all(&root).expect("mkdir proj");
        std::fs::create_dir_all(&copilot_home).expect("mkdir home");

        create_skill_template(&root, "rust-review", "Revisa código Rust").expect("skill");
        create_instruction_file(&root, "AGENTS.md").expect("agents md");
        create_agent_template(&root, "qa-bot", "Especialista em testes").expect("agent");
        create_hook_template(&root, "pre-check").expect("hook");
        upsert_mcp_server(
            &root.join(".mcp.json"),
            "github",
            "npx",
            &[String::from("-y"), String::from("@github/mcp")],
        )
        .expect("mcp");

        let snap = discover_customizations_sync(
            Some(&root),
            &copilot_home,
            &CatalogState::default(),
            &[String::from("apply_patch")],
        );

        assert_eq!(snap.skills.len(), 1);
        assert_eq!(snap.skills[0].name, "rust-review");
        assert_eq!(snap.skills[0].description, "Revisa código Rust");
        assert_eq!(snap.instructions.len(), 1);
        assert_eq!(snap.agents.len(), 1);
        assert_eq!(snap.agents[0].name, "qa-bot");
        assert_eq!(snap.hooks.len(), 1);
        assert_eq!(snap.mcp_servers.len(), 1);
        assert!(snap.mcp_servers[0].enabled);

        toggle_mcp_server(&root.join(".mcp.json"), "github", false).expect("toggle");
        let snap2 = discover_customizations_sync(
            Some(&root),
            &copilot_home,
            &CatalogState::default(),
            &[],
        );
        assert!(!snap2.mcp_servers[0].enabled);
    }

    #[tokio::test]
    async fn automations_save_and_load_portable() {
        let tmp = TempDir::new().expect("temp");
        let file = tmp.path().join("automations.json");
        let defaults = load_automations(&file).await;
        assert_eq!(defaults.len(), 3);
        assert!(file.is_file());

        let mut updated = defaults;
        updated.push(AutomationItem {
            id: uuid::Uuid::new_v4(),
            title: String::from("Custom"),
            prompt: String::from("Rodar clippy"),
            project_id: None,
            autopilot: true,
        });
        save_automations(&file, &updated).await.expect("save");
        let reloaded = load_automations(&file).await;
        assert_eq!(reloaded.len(), 4);
        assert_eq!(reloaded[3].title, "Custom");
    }
}
