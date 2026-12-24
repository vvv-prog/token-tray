pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod glm;
pub mod grok;
pub mod workbuddy;

use crate::config::AppConfig;
use crate::model::ProviderSnapshot;
use std::path::PathBuf;

pub struct ProviderMeta {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub bit: u32,
}

pub const ALL_PROVIDERS: &[ProviderMeta] = &[
    ProviderMeta {
        id: "antigravity",
        name_zh: "Antigravity",
        name_en: "Antigravity",
        bit: 1 << 0,
    },
    ProviderMeta {
        id: "claude",
        name_zh: "Claude Code",
        name_en: "Claude Code",
        bit: 1 << 1,
    },
    ProviderMeta {
        id: "codex",
        name_zh: "Codex (OpenAI)",
        name_en: "Codex (OpenAI)",
        bit: 1 << 2,
    },
    ProviderMeta {
        id: "cursor",
        name_zh: "Cursor",
        name_en: "Cursor",
        bit: 1 << 3,
    },
    ProviderMeta {
        id: "copilot",
        name_zh: "GitHub Copilot",
        name_en: "GitHub Copilot",
        bit: 1 << 4,
    },
    ProviderMeta {
        id: "glm",
        name_zh: "GLM / 智谱",
        name_en: "GLM (Z.ai)",
        bit: 1 << 5,
    },
    ProviderMeta {
        id: "grok",
        name_zh: "Grok (xAI)",
        name_en: "Grok (xAI)",
        bit: 1 << 6,
    },
    ProviderMeta {
        id: "workbuddy",
        name_zh: "WorkBuddy",
        name_en: "WorkBuddy",
        bit: 1 << 7,
    },
];

pub fn provider_bit(id: &str) -> u32 {
    ALL_PROVIDERS
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.bit)
        .unwrap_or(0)
}

pub fn is_installed(id: &str) -> bool {
    match id {
        "antigravity" => antigravity::is_present(),
        "claude" => claude::is_present(),
        "codex" => codex::is_present(),
        "cursor" => cursor::is_present(),
        "copilot" => copilot::is_present(),
        "glm" => glm::is_present(),
        "grok" => grok::is_present(),
        "workbuddy" => workbuddy::is_present(),
        _ => false,
    }
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

pub fn appdata_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

pub fn local_appdata_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// Poll all installed & enabled providers in parallel.
pub fn poll_all(prev: &[ProviderSnapshot], cfg: AppConfig) -> Vec<ProviderSnapshot> {
    let prev_map = |id: &str| prev.iter().find(|s| s.id == id).cloned();
    let enabled = |id: &str| cfg.is_provider_enabled(id) && is_installed(id);

    let handles = [
        enabled("antigravity").then(|| {
            let p = prev_map("antigravity");
            std::thread::spawn(move || antigravity::fetch(p))
        }),
        enabled("claude").then(|| {
            let p = prev_map("claude");
            std::thread::spawn(move || claude::fetch(p))
        }),
        enabled("codex").then(|| {
            let p = prev_map("codex");
            std::thread::spawn(move || codex::fetch(p))
        }),
        enabled("cursor").then(|| {
            let p = prev_map("cursor");
            std::thread::spawn(move || cursor::fetch(p))
        }),
        enabled("copilot").then(|| {
            let p = prev_map("copilot");
            std::thread::spawn(move || copilot::fetch(p))
        }),
        enabled("glm").then(|| {
            let p = prev_map("glm");
            std::thread::spawn(move || glm::fetch(p))
        }),
        enabled("grok").then(|| {
            let p = prev_map("grok");
            std::thread::spawn(move || grok::fetch(p))
        }),
        enabled("workbuddy").then(|| {
            let p = prev_map("workbuddy");
            std::thread::spawn(move || workbuddy::fetch(p))
        }),
    ];

    let mut out = Vec::new();
    for h in handles.into_iter().flatten() {
        if let Ok(snap) = h.join() {
            out.push(snap);
        }
    }
    out
}
