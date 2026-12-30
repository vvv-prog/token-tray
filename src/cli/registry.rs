use super::models::{PackageIdentifiers, ToolDefinition};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

fn config_dir() -> Option<PathBuf> {
    ["USERPROFILE", "HOME"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .find(|p| p.is_absolute())
        .map(|p| p.join(".aicli-manager"))
}

// Keep package identities separate from executable names. In particular, dsh
// and mmx are short names also used by unrelated programs.
pub(super) fn managed_package(def: &ToolDefinition) -> bool {
    !def.custom
        && matches!(
            def.id.as_str(),
            "minimax-cli" | "minimax-code" | "deepseek-harness"
        )
}

fn agent(id: &str, name: &str, bin: &str, repo: &str, npm: Option<&str>) -> ToolDefinition {
    ToolDefinition {
        custom: false,
        id: id.into(),
        name: name.into(),
        homepage: format!("https://github.com/{repo}"),
        binaries: if id == "zcode" {
            vec![
                bin.into(),
                "zcode-windows-x64".into(),
                "zcode-windows-arm64".into(),
            ]
        } else {
            vec![bin.into()]
        },
        version_args: vec!["--version".into()],
        packages: PackageIdentifiers {
            npm: npm.map(String::from),
            ..Default::default()
        },
        self_update_cmd: None,
        extra_win_paths: vec![],
    }
}

pub fn builtin_tools() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            custom: false,
            id: "antigravity".into(),
            name: "Antigravity CLI".into(),
            homepage: "https://antigravity.google".into(),
            binaries: vec!["agy".into(), "antigravity".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers::default(),
            self_update_cmd: Some(vec!["agy".into(), "update".into()]),
            extra_win_paths: vec!["%LOCALAPPDATA%\\agy\\bin\\agy.exe".into()],
        },
        ToolDefinition {
            custom: false,
            id: "gemini-cli".into(),
            name: "Gemini CLI".into(),
            homepage: "https://github.com/google-gemini/gemini-cli".into(),
            binaries: vec!["gemini".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                npm: Some("@google/gemini-cli".into()),
                github_repo: Some("google-gemini/gemini-cli".into()),
                ..Default::default()
            },
            self_update_cmd: None,
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "gemini-api-cli".into(),
            name: "Gemini API CLI".into(),
            homepage: "https://github.com/google-gemini/gemini-api-cli".into(),
            binaries: vec!["gemini-api".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                github_repo: Some("google-gemini/gemini-api-cli".into()),
                ..Default::default()
            },
            self_update_cmd: None,
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "codex".into(),
            name: "OpenAI Codex CLI".into(),
            homepage: "https://github.com/openai/codex".into(),
            binaries: vec!["codex".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                npm: Some("@openai/codex".into()),
                github_repo: Some("openai/codex".into()),
                ..Default::default()
            },
            self_update_cmd: None,
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "claude-code".into(),
            name: "Claude Code".into(),
            homepage: "https://docs.anthropic.com/en/docs/claude-code".into(),
            binaries: vec!["claude".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                npm: Some("@anthropic-ai/claude-code".into()),
                ..Default::default()
            },
            self_update_cmd: Some(vec!["claude".into(), "update".into()]),
            extra_win_paths: vec!["~/.local/bin/claude.exe".into()],
        },
        ToolDefinition {
            custom: false,
            id: "opencode".into(),
            name: "OpenCode".into(),
            homepage: "https://opencode.ai".into(),
            binaries: vec!["opencode".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                npm: Some("opencode-ai".into()),
                github_repo: Some("anomalyco/opencode".into()),
                ..Default::default()
            },
            self_update_cmd: Some(vec!["opencode".into(), "upgrade".into()]),
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "qwen-code".into(),
            name: "Qwen Code".into(),
            homepage: "https://github.com/QwenLM/qwen-code".into(),
            binaries: vec!["qwen".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                npm: Some("@qwen-code/qwen-code".into()),
                github_repo: Some("QwenLM/qwen-code".into()),
                ..Default::default()
            },
            self_update_cmd: None,
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "aider".into(),
            name: "Aider".into(),
            homepage: "https://aider.chat".into(),
            binaries: vec!["aider".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                pypi: Some("aider-chat".into()),
                github_repo: Some("Aider-AI/aider".into()),
                ..Default::default()
            },
            self_update_cmd: None,
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "copilot-cli".into(),
            name: "GitHub Copilot CLI".into(),
            homepage: "https://github.com/features/copilot/cli".into(),
            binaries: vec!["copilot".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                npm: Some("@github/copilot".into()),
                ..Default::default()
            },
            self_update_cmd: Some(vec!["copilot".into(), "update".into()]),
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "kimi-cli".into(),
            name: "Kimi CLI".into(),
            homepage: "https://github.com/MoonshotAI/kimi-cli".into(),
            binaries: vec!["kimi".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                pypi: Some("kimi-cli".into()),
                github_repo: Some("MoonshotAI/kimi-cli".into()),
                ..Default::default()
            },
            self_update_cmd: None,
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "cline".into(),
            name: "Cline CLI".into(),
            homepage: "https://cline.bot".into(),
            binaries: vec!["cline".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                npm: Some("cline".into()),
                ..Default::default()
            },
            self_update_cmd: None,
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "cursor-agent".into(),
            name: "Cursor Agent CLI".into(),
            homepage: "https://cursor.com".into(),
            binaries: vec!["cursor-agent".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers::default(),
            self_update_cmd: Some(vec!["cursor-agent".into(), "update".into()]),
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "goose".into(),
            name: "Goose CLI".into(),
            homepage: "https://block.github.io/goose".into(),
            binaries: vec!["goose".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers {
                github_repo: Some("aaif-goose/goose".into()),
                ..Default::default()
            },
            self_update_cmd: Some(vec!["goose".into(), "update".into()]),
            extra_win_paths: vec![],
        },
        ToolDefinition {
            custom: false,
            id: "grok".into(),
            name: "Grok Build CLI".into(),
            homepage: "https://x.ai".into(),
            binaries: vec!["grok".into()],
            version_args: vec!["--version".into()],
            packages: PackageIdentifiers::default(),
            self_update_cmd: Some(vec!["grok".into(), "update".into()]),
            extra_win_paths: vec!["~/.grok/bin/grok.exe".into()],
        },
        agent(
            "minimax-cli",
            "MiniMax CLI",
            "mmx",
            "MiniMax-AI/cli",
            Some("mmx-cli"),
        ),
        agent(
            "minimax-code",
            "MiniMax Code",
            "mcode",
            "MiniMax-AI/minimax-code",
            Some("@minimax-ai/code"),
        ),
        agent(
            "deepseek-harness",
            "DeepSeek Harness",
            "dsh",
            "deepseek-ai/deepseek-harness",
            Some("@deepseek-ai/dsh"),
        ),
        agent("zcode", "ZCode", "zcode", "zai-org/ZCode", None),
    ]
}

fn strings(v: &Value) -> Option<Vec<String>> {
    v.as_array()?
        .iter()
        .map(|x| x.as_str().map(String::from))
        .collect()
}
fn custom_tool(v: &Value) -> Option<ToolDefinition> {
    let pkg = |key: &str| v["packages"][key].as_str().map(String::from);
    let t = ToolDefinition {
        custom: true,
        id: v["id"].as_str()?.into(),
        name: v["name"].as_str()?.into(),
        homepage: v["homepage"].as_str().unwrap_or("").into(),
        binaries: strings(&v["binaries"])?,
        version_args: strings(&v["versionArgs"]).unwrap_or_else(|| vec!["--version".into()]),
        packages: PackageIdentifiers {
            npm: pkg("npm"),
            pypi: pkg("pypi"),
            github_repo: pkg("githubRepo"),
        },
        self_update_cmd: strings(&v["selfUpdateCmd"]),
        extra_win_paths: vec![],
    };
    valid_custom(&t).then_some(t)
}
fn catalog(cfg: &Value, manual: bool) -> Vec<ToolDefinition> {
    let disabled: HashSet<_> = strings(&cfg["disabledIds"])
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut tools = builtin_tools();
    tools.retain(|t| !disabled.contains(&t.id));
    if let Some(list) = cfg["customTools"].as_array() {
        for custom in list.iter().filter_map(custom_tool) {
            // A previous manual definition must never silently become a daily job.
            // Match by command/package too, since legacy IDs were user-selected.
            tools.retain(|t| {
                let new_agent = managed_package(t) || (!t.custom && t.id == "zcode");
                let overlap =
                    new_agent
                        && (t.binaries.iter().any(|bin| {
                            custom.binaries.iter().any(|b| b.eq_ignore_ascii_case(bin))
                        }) || t.packages.npm.as_ref().is_some_and(|pkg| {
                            custom
                                .packages
                                .npm
                                .as_ref()
                                .is_some_and(|s| s.eq_ignore_ascii_case(pkg))
                        }));
                t.id != custom.id && !overlap
            });
            if manual && !disabled.contains(&custom.id) {
                tools.push(custom)
            }
        }
    }
    tools
}
pub fn load_all_tools(manual: bool) -> Vec<ToolDefinition> {
    let cfg = config_dir()
        .and_then(|dir| fs::read(dir.join("config.json")).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    catalog(&cfg, manual)
}

// Imported catalogs are data, never a source of arbitrary shell scripts.
fn valid_custom(t: &ToolDefinition) -> bool {
    let atom = |s: &str| {
        !s.is_empty()
            && !s.starts_with(['-', '.'])
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    let pair = |s: &str| s.split_once('/').is_some_and(|(a, b)| atom(a) && atom(b));
    atom(&t.id)
        && !t.name.chars().any(char::is_control)
        && !t.binaries.is_empty()
        && t.binaries.iter().all(|b| atom(b))
        && t.version_args.len() == 1
        && matches!(
            t.version_args[0].as_str(),
            "--version" | "-V" | "-v" | "version"
        )
        && t.packages
            .npm
            .as_deref()
            .is_none_or(|n| atom(n) || n.strip_prefix('@').is_some_and(pair))
        && t.packages.pypi.as_deref().is_none_or(atom)
        && t.packages.github_repo.as_deref().is_none_or(pair)
        && t.self_update_cmd.as_ref().is_none_or(|cmd| {
            cmd.len() == 2
                && t.binaries.contains(&cmd[0])
                && matches!(cmd[1].as_str(), "update" | "upgrade")
        })
}

#[test]
fn imported_tools_are_manual_only_and_respect_disables() {
    let cfg = serde_json::json!({"disabledIds":["codex"],"customTools":[
    {"id":"local","name":"Local","binaries":["local"],"selfUpdateCmd":["local","upgrade"]},
    {"id":"bad","name":"Bad","binaries":["bad"],"versionArgs":["--install"]},
    {"id":"badcmd","name":"Bad","binaries":["test"],"selfUpdateCmd":["other","upgrade"]}
    ]});
    let defs = catalog(&cfg, true);
    assert_eq!(defs.iter().filter(|t| t.custom).count(), 1);
    assert!(!defs.iter().any(|t| t.id == "codex"));
    assert!(!catalog(&cfg, false).iter().any(|t| t.custom));
}

#[test]
fn old_agent_entries_remain_manual_and_do_not_duplicate_builtins() {
    let cfg = serde_json::json!({"customTools":[
        {"id":"my-mmx","name":"Local","binaries":["MMX"]},
        {"id":"other","name":"Private","binaries":["private"],"packages":{"npm":"@deepseek-ai/dsh"}},
        {"id":"minimax-code","name":"Mine","binaries":["mine"]}
    ]});
    let manual = catalog(&cfg, true);
    assert_eq!(manual.len(), builtin_tools().len());
    assert_eq!(manual.iter().filter(|t| t.custom).count(), 3);
    assert!(!catalog(&cfg, false)
        .iter()
        .any(|t| managed_package(t) || t.custom));
}

#[test]
fn manual_arch_aliases_and_package_case_override_daily_entries() {
    for alias in ["zcode-windows-x64", "ZCODE-WINDOWS-ARM64"] {
        let cfg = serde_json::json!({"customTools":[{"id":"local","name":"Local","binaries":[alias]},{"id":"legacy","name":"Legacy","binaries":["mine"],"packages":{"npm":"@MiniMax-AI/Code"}}]});
        assert!(!catalog(&cfg, false)
            .iter()
            .any(|d| matches!(d.id.as_str(), "zcode" | "minimax-code")));
        assert_eq!(catalog(&cfg, true).len(), builtin_tools().len());
    }
}
