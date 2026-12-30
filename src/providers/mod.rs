pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod glm;
pub mod grok;
mod harness;
mod mmx;
mod plans;
pub mod workbuddy;

use crate::config::AppConfig;
use crate::model::ProviderSnapshot;
use std::path::PathBuf;

pub struct ProviderMeta {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub bit: u32,
    fetch: fn(Option<ProviderSnapshot>) -> ProviderSnapshot,
}

pub const ALL_PROVIDERS: &[ProviderMeta] = &[
    ProviderMeta {
        id: "antigravity",
        fetch: antigravity::fetch,
        name_zh: "Antigravity",
        name_en: "Antigravity",
        bit: 1 << 0,
    },
    ProviderMeta {
        id: "claude",
        fetch: claude::fetch,
        name_zh: "Claude Code",
        name_en: "Claude Code",
        bit: 1 << 1,
    },
    ProviderMeta {
        id: "codex",
        fetch: codex::fetch,
        name_zh: "Codex (OpenAI)",
        name_en: "Codex (OpenAI)",
        bit: 1 << 2,
    },
    ProviderMeta {
        id: "cursor",
        fetch: cursor::fetch,
        name_zh: "Cursor",
        name_en: "Cursor",
        bit: 1 << 3,
    },
    ProviderMeta {
        id: "copilot",
        fetch: copilot::fetch,
        name_zh: "GitHub Copilot",
        name_en: "GitHub Copilot",
        bit: 1 << 4,
    },
    ProviderMeta {
        id: "glm",
        fetch: glm::fetch,
        name_zh: "GLM / 智谱",
        name_en: "GLM (Z.ai)",
        bit: 1 << 5,
    },
    ProviderMeta {
        id: "grok",
        fetch: grok::fetch,
        name_zh: "Grok (xAI)",
        name_en: "Grok (xAI)",
        bit: 1 << 6,
    },
    ProviderMeta {
        id: "workbuddy",
        fetch: workbuddy::fetch,
        name_zh: "WorkBuddy",
        name_en: "WorkBuddy",
        bit: 1 << 7,
    },
    ProviderMeta {
        id: "deepseek",
        name_zh: "DeepSeek API",
        name_en: "DeepSeek API",
        bit: 1 << 8,
        fetch: plans::deepseek,
    },
    ProviderMeta {
        id: "minimax",
        name_zh: "MiniMax M Plan",
        name_en: "MiniMax M Plan",
        bit: 1 << 9,
        fetch: plans::minimax,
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
        "deepseek" | "minimax" => plans::present(id),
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

// Keep the external CLI in the first wave. Workers take the next available
// provider as they finish, without waiting for the slowest member of a batch.
pub fn poll_all(prev: &[ProviderSnapshot], cfg: AppConfig, retry: u32) -> Vec<ProviderSnapshot> {
    let mut out = Vec::new();
    let mut jobs = Vec::new();
    for meta in ALL_PROVIDERS {
        if !cfg.is_provider_enabled(meta.id) {
            continue;
        }
        let previous = prev.iter().find(|s| s.id == meta.id);
        if retry != 0 && retry & meta.bit == 0 {
            out.extend(previous.cloned());
        } else if is_installed(meta.id) {
            jobs.push((meta.fetch, previous.cloned()));
        }
    }
    let count = jobs.len().min(3);
    let queue = std::sync::Mutex::new(jobs.into_iter());
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..count)
            .map(|_| {
                scope.spawn(|| {
                    let mut rows = Vec::new();
                    loop {
                        let job = queue.lock().unwrap().next();
                        let Some((fetch, previous)) = job else { break };
                        rows.push(fetch(previous));
                    }
                    rows
                })
            })
            .collect();
        for worker in workers {
            if let Ok(rows) = worker.join() {
                out.extend(rows);
            }
        }
    });
    out.sort_by_key(|s| provider_bit(s.id));
    out
}

#[test]
fn retry_preserves_other_results_without_refreshing_timestamps() {
    let mut cfg = AppConfig::load_from(None);
    cfg.disabled_mask = provider_bit("antigravity") | provider_bit("cursor");
    let prev: Vec<_> = ALL_PROVIDERS
        .iter()
        .rev()
        .map(|m| ProviderSnapshot {
            id: m.id,
            name: m.name_en,
            status: crate::model::ProviderStatus::Ok,
            lines: vec![],
            note: String::new(),
            fetched_at_ms: 123,
        })
        .collect();
    let next = poll_all(&prev, cfg, provider_bit("antigravity"));
    assert_eq!(next.len(), ALL_PROVIDERS.len() - 2);
    assert!(next
        .iter()
        .all(|s| s.fetched_at_ms == 123 && cfg.is_provider_enabled(s.id)));
    assert!(next
        .windows(2)
        .all(|w| provider_bit(w[0].id) < provider_bit(w[1].id)));
}

// Polls are serialized by the app. Never retain a secret, persist a fingerprint,
// or hand a previous snapshot to a different credential or endpoint.
#[derive(Default)]
struct AccountScope {
    random: std::hash::RandomState,
    last: std::sync::Mutex<Option<u64>>,
}
impl AccountScope {
    fn previous(
        &self,
        site: &str,
        key: &str,
        prev: Option<ProviderSnapshot>,
    ) -> Option<ProviderSnapshot> {
        use std::hash::BuildHasher;
        let current = self.random.hash_one((site, key));
        let old = self
            .last
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .replace(current);
        prev.filter(|_| old == Some(current))
    }
}
#[test]
fn cache_requires_same_site_and_key() {
    let scope = AccountScope::default();
    let old = ProviderSnapshot {
        id: "glm",
        name: "GLM",
        status: crate::model::ProviderStatus::Ok,
        lines: vec![],
        note: String::new(),
        fetched_at_ms: 1,
    };
    for (site, key, expected) in [
        ("cn", "a", false),
        ("cn", "a", true),
        ("cn", "b", false),
        ("io", "b", false),
    ] {
        assert_eq!(
            scope.previous(site, key, Some(old.clone())).is_some(),
            expected
        );
    }
}
