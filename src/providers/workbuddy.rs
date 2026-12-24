use crate::model::{now_ms, ProviderSnapshot, ProviderStatus, QuotaLine};
use crate::providers::home_dir;
use crate::sqlite::SqliteConn;
use std::path::PathBuf;

fn db_path() -> Option<PathBuf> {
    Some(home_dir()?.join(".workbuddy").join("workbuddy.db"))
}

pub fn is_present() -> bool {
    db_path().map(|p| p.is_file()).unwrap_or(false)
}

pub fn fetch(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    let Some(path) = db_path() else {
        return ProviderSnapshot {
            id: "workbuddy",
            name: "WorkBuddy",
            status: ProviderStatus::Error,
            lines: vec![],
            note: "未找到数据库".into(),
            fetched_at_ms: now_ms(),
        };
    };

    let result = SqliteConn::open_readonly(&path, "SELECT 1 FROM session_usage LIMIT 1")
        .and_then(|db| db.query_workbuddy_latest());
    if let Ok(Some((used, size))) = result {
        let rem = (100.0 - used as f64 / size as f64 * 100.0).clamp(0.0, 100.0);
        return ProviderSnapshot {
            id: "workbuddy",
            name: "WorkBuddy",
            status: ProviderStatus::Ok,
            lines: vec![QuotaLine {
                label: "上下文剩余".into(),
                remaining_pct: rem,
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: None,
                value_text: None,
            }],
            note: "本地".into(),
            fetched_at_ms: now_ms(),
        };
    }
    if let Some(mut old) = prev.filter(|s| result.is_err() && !s.lines.is_empty()) {
        old.status = ProviderStatus::Stale;
        old.note = "使用上次缓存".into();
        return old;
    }

    ProviderSnapshot {
        id: "workbuddy",
        name: "WorkBuddy",
        status: ProviderStatus::Error,
        lines: vec![],
        note: if result.is_err() {
            "未获取到额度"
        } else {
            "暂无会话"
        }
        .into(),
        fetched_at_ms: now_ms(),
    }
}
