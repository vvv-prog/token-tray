use crate::config::{Lang, QuotaMode};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub enum Reading {
    Text(String),
    Balance {
        currency: &'static str,
        display: String,
        low: bool,
    },
}
impl From<&str> for Reading {
    fn from(value: &str) -> Self {
        Self::Text(value.into())
    }
}
impl std::ops::Deref for Reading {
    type Target = str;
    fn deref(&self) -> &str {
        match self {
            Self::Text(s) | Self::Balance { display: s, .. } => s,
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuotaLine {
    /// Short label shown on the left (e.g. "自带模型", "第三方模型", "5h 额度", "剩余积分")
    pub label: String,
    /// Primary remaining percentage (0.0..=100.0)
    pub remaining_pct: f64,
    /// Optional secondary window remaining percentage (e.g. weekly remaining alongside 5h)
    pub secondary_label: Option<String>,
    pub secondary_remaining_pct: Option<f64>,
    /// Earliest reset timestamp in epoch milliseconds
    pub resets_at_ms: Option<u64>,
    /// Optional custom display text for non-percentage lines (e.g. "59,779 积分")
    pub value_text: Option<Reading>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderStatus {
    Ok,
    Stale,
    NeedsAuth,
    Error,
}

#[derive(Debug, Clone)]
pub struct ProviderSnapshot {
    pub id: &'static str,
    pub name: &'static str,
    pub status: ProviderStatus,
    /// Ordered display lines. For providers with split built-in vs 3rd-party quotas
    /// (like Antigravity), line 0 is built-in models and line 1 is 3rd-party models.
    pub lines: Vec<QuotaLine>,
    pub note: String,
    #[allow(dead_code)]
    pub fetched_at_ms: u64,
}

pub fn is_low(pct: f64) -> bool {
    (0.0..10.0).contains(&pct)
}

impl QuotaLine {
    pub fn low_balance(&self) -> bool {
        matches!(self.value_text, Some(Reading::Balance { low: true, .. }))
    }
}

impl ProviderSnapshot {
    // Never infer a percentage from a credit balance, unlimited plan or cached reading.
    pub fn low_quota(&self) -> Option<(&QuotaLine, bool, f64)> {
        if self.status != ProviderStatus::Ok {
            return None;
        }
        self.lines
            .iter()
            .filter(|l| l.value_text.is_none())
            .flat_map(|l| {
                [
                    (l, false, l.remaining_pct),
                    (l, true, l.secondary_remaining_pct.unwrap_or(100.0)),
                ]
            })
            .filter(|(_, _, pct)| is_low(*pct))
            .min_by(|a, b| a.2.total_cmp(&b.2))
    }

    fn balances(&self) -> impl Iterator<Item = (&'static str, &str, bool)> {
        self.lines
            .iter()
            .filter_map(|l| match l.value_text.as_ref()? {
                Reading::Balance {
                    currency,
                    display,
                    low,
                } if self.status == ProviderStatus::Ok => Some((*currency, display.as_str(), *low)),
                _ => None,
            })
    }
    pub fn low_balance(&self) -> bool {
        self.balances().any(|(_, _, low)| low)
    }
    fn warning(&self, lang: Lang, mode: QuotaMode) -> Option<String> {
        let (line, weekly, pct) = self.low_quota()?;
        let mut label = localize_label(&line.label, lang, mode);
        if weekly {
            let week = localize_secondary("周", lang);
            label = match label.split_once(" · ") {
                Some((group, _)) => format!("{group} · {}", week.trim()),
                None => week.trim().into(),
            };
        }
        Some(format!(
            "{} · {} {}",
            self.display_name(lang),
            label,
            mode.format_pct(pct)
        ))
    }

    pub fn display_name(&self, lang: Lang) -> &'static str {
        if self.name == "GLM (BigModel)" {
            return if lang == Lang::Zh {
                "GLM / 智谱"
            } else {
                self.name
            };
        }
        if self.id == "glm" && lang != Lang::Zh {
            "GLM (Z.ai)"
        } else {
            self.name
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Minimal zero-dependency RFC3339 parser returning UTC epoch milliseconds.
/// Supports `YYYY-MM-DDTHH:MM:SS[.fff](Z|+HH:MM|-HH:MM)`.
pub fn parse_rfc3339_ms(s: &str) -> Option<u64> {
    let b = s.trim().as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let parse_u = |range: std::ops::Range<usize>| -> Option<i64> {
        let digits = b.get(range)?;
        digits.iter().all(u8::is_ascii_digit).then_some(())?;
        std::str::from_utf8(digits).ok()?.parse().ok()
    };
    let year = parse_u(0..4)?;
    let month = parse_u(5..7)?;
    let day = parse_u(8..10)?;
    let hour = parse_u(11..13)?;
    let min = parse_u(14..16)?;
    let sec = parse_u(17..19)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if !(1..=last).contains(&day) || hour >= 24 || min >= 60 || sec >= 60 {
        return None;
    }

    // Civil date to days since 1970-01-01 (Howard Hinnant's algorithm)
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;

    let mut idx = 19;
    let mut ms = 0;
    if b[idx] == b'.' {
        idx += 1;
        let start = idx;
        while idx < b.len() && b[idx].is_ascii_digit() {
            if let Some(weight) = [100, 10, 1].get(idx - start) {
                ms += u64::from(b[idx] - b'0') * weight;
            }
            idx += 1;
        }
        if idx == start {
            return None;
        }
    }
    let offset = match &b[idx..] {
        [b'Z' | b'z'] => 0,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let h = parse_u(idx + 1..idx + 3)?;
            let m = parse_u(idx + 4..idx + 6)?;
            if h >= 24 || m >= 60 {
                return None;
            }
            (h * 3600 + m * 60) * if *sign == b'+' { 1 } else { -1 }
        }
        _ => return None,
    };
    let secs = days * 86400 + hour * 3600 + min * 60 + sec - offset;
    Some(u64::try_from(secs).ok()? * 1000 + ms)
}

pub fn reset_ms(value: &serde_json::Value) -> Option<u64> {
    let n = if let Some(s) = value.as_str() {
        if let Some(ms) = parse_rfc3339_ms(s) {
            return Some(ms);
        }
        s.trim().parse::<u64>().ok()?
    } else {
        value.as_u64()?
    };
    match n {
        0 => None,
        1..=9_999_999_999 => Some(n * 1000),
        10_000_000_000..=253_402_300_799_999 => Some(n),
        _ => None,
    }
}

pub fn earliest(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    a.into_iter().chain(b).min()
}

impl QuotaMode {
    pub fn format_pct(self, remaining: f64) -> String {
        let remaining = remaining.clamp(0., 100.);
        let used = self == Self::Used;
        // Round one reading once. Complementing that reading keeps both views
        // consistent at half-percent ties and around the warning threshold.
        if remaining == 0. || remaining == 100. {
            return format!("{}%", self.percent(remaining) as u32);
        }
        if remaining < 1. || remaining > 99. {
            return if self.percent(remaining) < 1. {
                "<1%"
            } else {
                ">99%"
            }
            .into();
        }
        if is_low(remaining) {
            let tenths = (remaining * 10.).round() as u32;
            if tenths == 100 {
                return if used { ">90%" } else { "<10%" }.into();
            }
            let n = if used { 1000 - tenths } else { tenths };
            if n % 10 != 0 {
                return format!("{}.{}%", n / 10, n % 10);
            }
            return format!("{}%", n / 10);
        }
        format!("{}%", self.percent(remaining.round()) as u32)
    }
}

pub fn fmt_reset_lang(resets_at_ms: Option<u64>, lang: Lang) -> String {
    let Some(ts) = resets_at_ms else {
        return String::new();
    };
    let now = now_ms();
    if ts <= now {
        return match lang {
            Lang::Zh => "即将重置".to_string(),
            _ => lang.t("Resetting soon").to_string(),
        };
    }
    let diff_mins = (ts - now).div_ceil(60_000);
    match lang {
        Lang::Zh => {
            if diff_mins < 60 {
                format!("{}m后重置", diff_mins.max(1))
            } else if diff_mins < 24 * 60 {
                let h = diff_mins / 60;
                let m = diff_mins % 60;
                if m == 0 {
                    format!("{}h后重置", h)
                } else {
                    format!("{}h{}m后重置", h, m)
                }
            } else {
                let d = diff_mins / (24 * 60);
                let h = (diff_mins % (24 * 60)) / 60;
                if h == 0 {
                    format!("{}天后重置", d)
                } else {
                    format!("{}天{}h后重置", d, h)
                }
            }
        }
        _ => {
            let reset = lang.t("Resets in");
            if diff_mins < 60 {
                format!("{reset} {}m", diff_mins.max(1))
            } else if diff_mins < 24 * 60 {
                let h = diff_mins / 60;
                let m = diff_mins % 60;
                if m == 0 {
                    format!("{reset} {}h", h)
                } else {
                    format!("{reset} {}h {}m", h, m)
                }
            } else {
                let d = diff_mins / (24 * 60);
                let h = (diff_mins % (24 * 60)) / 60;
                if h == 0 {
                    format!("{reset} {}d", d)
                } else {
                    format!("{reset} {}d {}h", d, h)
                }
            }
        }
    }
}

pub fn fmt_reset(resets_at_ms: Option<u64>) -> String {
    fmt_reset_lang(resets_at_ms, Lang::Zh)
}

pub fn localize_label(label: &str, lang: Lang, mode: QuotaMode) -> String {
    if mode == QuotaMode::Used {
        match (label, lang) {
            ("上下文剩余", Lang::Zh) => return "已用上下文".into(),
            ("剩余积分", _) if lang != Lang::Zh => return lang.t("Credits left").into(),
            _ => {}
        }
    }
    if lang == Lang::Zh {
        return label.to_string();
    }
    match label {
        "自带模型 · 5h" => lang.t("Built-in · 5h").into(),
        "自带模型 · 周" => lang.t("Built-in · Weekly").into(),
        "自带模型" => lang.t("Built-in").into(),
        "第三方模型 · 5h" => lang.t("Third-party · 5h").into(),
        "第三方模型 · 周" => lang.t("Third-party · Weekly").into(),
        "第三方模型" => lang.t("Third-party").into(),
        "5h 额度" if lang == Lang::En => "5-Hour".into(),
        "5h 额度" => lang.t("5 hours").into(),
        "周额度" => lang.t("Weekly").into(),
        "当前额度" => lang.t("Current").into(),
        "套餐额度" => lang.t("Plan").into(),
        "API 额度" => lang.t("API").into(),
        "高级请求" => lang.t("Premium").into(),
        "聊天额度" => lang.t("Chat").into(),
        "补全额度" => lang.t("Completions").into(),
        "充值余额" => lang.t("Recharge").into(),
        "赠送余额" => lang.t("Bonus").into(),
        "API 余额" => lang.t("Balance").into(),
        "剩余积分" => lang.t("Credits").into(),
        "上下文剩余" => lang.t("Context").into(),
        other => other.to_string(),
    }
}

pub fn localize_secondary(label: &str, lang: Lang) -> String {
    if lang == Lang::Zh {
        return label.to_string();
    }
    match label {
        "周" => lang.t("Weekly").into(),
        other => other.to_string(),
    }
}

pub fn localize_value_text(val: &str, lang: Lang) -> String {
    if lang == Lang::Zh {
        return val.to_string();
    }
    if val == "无限" {
        return lang.t("Unlimited").into();
    }
    if let Some(num) = val.strip_suffix(" 积分") {
        return format!("{num} {}", lang.t("credits"));
    }
    val.to_string()
}

pub fn localize_note(note: &str, lang: Lang) -> String {
    if lang == Lang::Zh {
        return note.to_string();
    }
    match note {
        "未配置" => lang.t("Not configured").into(),
        "mmx 不兼容，请用套餐密钥" => lang.t("Unsupported mmx · use plan key").into(),
        "配置错误" => lang.t("Invalid configuration").into(),
        "请选择站点" => lang.t("Select site").into(),
        "未安装" => lang.t("Not installed").into(),
        "插件无响应" => lang.t("Plugin not responding").into(),
        "未登录" => lang.t("Sign in required").into(),
        "实时" => lang.t("Live").into(),
        "本地桥接" => lang.t("Local").into(),
        "本地" => lang.t("Local").into(),
        "本地日志" => lang.t("Local log").into(),
        "本地日志 (需重新登录)" => lang.t("Cached · Sign in").into(),
        "限流等待中" => lang.t("Rate limited").into(),
        "使用上次缓存" => lang.t("Cached").into(),
        "未获取到额度" => lang.t("Unavailable").into(),
        "请打开 Codex 刷新登录" => lang.t("Sign in to Codex").into(),
        "请在 Cursor 中登录" => lang.t("Sign in to Cursor").into(),
        "登录已过期" => lang.t("Session expired").into(),
        "请运行 grok login" => lang.t("Run grok login").into(),
        "请在 Claude Code 中登录" => lang.t("Sign in to Claude Code").into(),
        "请登录 GitHub Copilot" => lang.t("Sign in to Copilot").into(),
        "未配置 GLM 密钥" => lang.t("API key required").into(),
        "未找到数据库" => lang.t("Database not found").into(),
        "暂无会话" => lang.t("No sessions yet").into(),
        other => other.to_string(),
    }
}

/// Effective remaining percentage across active providers (used for the tray icon ring).
/// Averages each provider's remaining quota (falling back to weekly % or 100% if credits remain)
/// so a single 0% short window does not permanently blank the ring.
pub fn overall_min_remaining(snapshots: &[ProviderSnapshot]) -> Option<f64> {
    let mut sum = 0.0;
    let mut count = 0usize;
    for s in snapshots {
        if s.lines.is_empty() {
            continue;
        }
        // If provider has a positive credits line (e.g. Codex balance), treat as healthy (100%)
        let has_credits = s
            .lines
            .iter()
            .any(|l| l.label == "剩余积分" && l.remaining_pct > 0.0 && l.value_text.is_some());
        let mut p_sum = 0.0;
        let mut p_cnt = 0usize;
        for l in &s.lines {
            if l.value_text.is_some() {
                continue;
            }
            let effective = if l.remaining_pct <= 0.0 {
                l.secondary_remaining_pct
                    .filter(|p| *p > 0.0)
                    .unwrap_or(if has_credits { 100.0 } else { 0.0 })
            } else {
                l.remaining_pct
            };
            p_sum += effective.clamp(0.0, 100.0);
            p_cnt += 1;
        }
        if p_cnt == 0 && has_credits {
            sum += 100.0;
            count += 1;
        } else if p_cnt > 0 {
            sum += p_sum / p_cnt as f64;
            count += 1;
        }
    }
    if count == 0 {
        None
    } else {
        Some(sum / count as f64)
    }
}

// One alert per provider per low period. A failed poll does not rearm it.
#[derive(Default)]
pub struct LowAlerts(Vec<(&'static str, &'static str)>);

impl LowAlerts {
    #[cfg(test)]
    pub fn update(
        &mut self,
        snaps: &[ProviderSnapshot],
        lang: Lang,
        mode: QuotaMode,
    ) -> Option<String> {
        self.notification(snaps, lang, mode).map(|(_, body)| body)
    }
    pub fn forget(&mut self, id: &str) {
        self.0.retain(|pair| pair.0 != id);
    }
    pub fn notification(
        &mut self,
        snaps: &[ProviderSnapshot],
        lang: Lang,
        mode: QuotaMode,
    ) -> Option<(String, String)> {
        let mut quota = false;
        let mut messages = Vec::new();
        for snap in snaps {
            // Currency wallets recover independently. Missing, failed or cached
            // responses must not rearm a previously delivered notification.
            for (currency, display, low) in snap.balances() {
                if low && !self.0.contains(&(snap.id, currency)) {
                    self.0.push((snap.id, currency));
                    messages.push(format!(
                        "{} · {} {}",
                        snap.display_name(lang),
                        lang.pair("余额低", "Low balance"),
                        display
                    ));
                } else if !low {
                    self.0.retain(|id| *id != (snap.id, currency));
                }
            }
            if let Some(warning) = snap.warning(lang, mode) {
                if !self.0.contains(&(snap.id, "")) {
                    self.0.push((snap.id, ""));
                    quota = true;
                    messages.push(warning);
                }
            } else if snap.status == ProviderStatus::Ok
                && snap
                    .lines
                    .iter()
                    .any(|l| l.value_text.is_none() && l.remaining_pct.is_finite())
            {
                self.0.retain(|id| *id != (snap.id, ""));
            }
        }
        (!messages.is_empty()).then(|| {
            (
                if quota {
                    format!("TokenTray · {}", mode.label(lang))
                } else {
                    "TokenTray".into()
                },
                messages.join("\n"),
            )
        })
    }
}

/// Build a concise tooltip string that fits within Windows' 127-char NOTIFYICONDATAW.szTip limit.
pub fn build_tooltip(snapshots: &[ProviderSnapshot], lang: Lang, mode: QuotaMode) -> String {
    if snapshots.is_empty() {
        return match lang {
            Lang::Zh => "Token 额度监控 — 暂无可用供应商".to_string(),
            _ => lang.t("Token Quota — No active providers").to_string(),
        };
    }
    let mut parts = Vec::new();
    if snapshots
        .iter()
        .any(|s| s.lines.iter().any(|l| l.value_text.is_none()))
    {
        parts.push(mode.label(lang).to_string());
    }
    for snap in snapshots {
        for (_, display, low) in snap.balances() {
            if low {
                parts.push(format!(
                    "{} · {} {}",
                    lang.pair("余额低", "Low balance"),
                    snap.display_name(lang),
                    display
                ));
            }
        }
        if let Some(warning) = snap.warning(lang, mode) {
            let low = match (mode, lang) {
                (QuotaMode::Used, Lang::Zh) => "用量高",
                (QuotaMode::Used, _) => lang.t("High usage"),
                (_, Lang::Zh) => "额度低",
                (_, _) => lang.t("Low"),
            };
            parts.push(format!("{low} · {warning}"));
        }
    }
    for s in snapshots {
        if s.lines.is_empty() {
            let tag = match (s.status.clone(), lang) {
                (ProviderStatus::NeedsAuth, Lang::Zh) => "需登录",
                (ProviderStatus::NeedsAuth, _) => lang.t("Sign in required"),
                (ProviderStatus::Error, Lang::Zh) => "获取失败",
                (ProviderStatus::Error, _) => lang.t("Unavailable"),
                (_, Lang::Zh) => "无数据",
                (_, _) => lang.t("No data"),
            };
            let tag = if crate::accounts::IDS.contains(&s.id) && !s.note.is_empty() {
                localize_note(&s.note, lang)
            } else {
                tag.into()
            };
            parts.push(format!("{}: {}", s.display_name(lang), tag));
            continue;
        }
        if s.id == "antigravity" && s.lines.len() >= 2 {
            // Line 1: built-in, Line 2: 3rd-party
            let l0 = &s.lines[0];
            let l1 = &s.lines[1];
            let builtin = lang.t("Built-in");
            let third = lang.t("3rd-party");
            let week = lang.t("Wk");
            let (s0, s1) = match lang {
                Lang::Zh => (
                    match l0.secondary_remaining_pct {
                        Some(w) => {
                            format!(
                                "自带5h {} · 周{}",
                                mode.format_pct(l0.remaining_pct),
                                mode.format_pct(w)
                            )
                        }
                        None => format!("自带 {}", mode.format_pct(l0.remaining_pct)),
                    },
                    match l1.secondary_remaining_pct {
                        Some(w) => {
                            format!(
                                "三方5h {} · 周{}",
                                mode.format_pct(l1.remaining_pct),
                                mode.format_pct(w)
                            )
                        }
                        None => format!("三方 {}", mode.format_pct(l1.remaining_pct)),
                    },
                ),
                _ => (
                    match l0.secondary_remaining_pct {
                        Some(w) => {
                            format!(
                                "{builtin} {} ({week} {})",
                                mode.format_pct(l0.remaining_pct),
                                mode.format_pct(w)
                            )
                        }
                        None => format!("{builtin} {}", mode.format_pct(l0.remaining_pct)),
                    },
                    match l1.secondary_remaining_pct {
                        Some(w) => format!(
                            "{third} {} ({week} {})",
                            mode.format_pct(l1.remaining_pct),
                            mode.format_pct(w)
                        ),
                        None => format!("{third} {}", mode.format_pct(l1.remaining_pct)),
                    },
                ),
            };
            parts.push(format!("AGY {}\nAGY {}", s0, s1));
        } else {
            let l = &s.lines[0];
            let mut txt = if let Some(ref vt) = l.value_text {
                format!("{} {}", s.display_name(lang), localize_value_text(vt, lang))
            } else {
                match (l.secondary_remaining_pct, lang) {
                    (Some(w), Lang::Zh) => {
                        format!(
                            "{} {} (周{})",
                            s.display_name(lang),
                            mode.format_pct(l.remaining_pct),
                            mode.format_pct(w)
                        )
                    }
                    (Some(w), _) => format!(
                        "{} {} ({} {})",
                        s.display_name(lang),
                        mode.format_pct(l.remaining_pct),
                        lang.t("Wk"),
                        mode.format_pct(w)
                    ),
                    (None, _) => format!(
                        "{} {}",
                        s.display_name(lang),
                        mode.format_pct(l.remaining_pct)
                    ),
                }
            };
            if let Some(extra) = s.lines.iter().skip(1).find_map(|x| x.value_text.as_deref()) {
                txt.push_str(&format!(" · {}", localize_value_text(extra, lang)));
            }
            parts.push(txt);
        }
    }
    let joined = parts.join("\n");
    truncate_utf16(&joined, 126)
}

pub(crate) fn truncate_utf16(s: &str, max_units: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    for ch in s.chars() {
        let len = ch.len_utf16();
        if count + len > max_units {
            break;
        }
        out.push(ch);
        count += len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glm_tooltip_uses_selected_language() {
        let data = [ProviderSnapshot {
            id: "glm",
            name: "GLM / 智谱",
            status: ProviderStatus::NeedsAuth,
            note: String::new(),
            fetched_at_ms: 0,
            lines: vec![],
        }];
        assert_eq!(
            build_tooltip(&data, Lang::En, QuotaMode::Remaining),
            "GLM (Z.ai): Sign in required"
        );
        assert_eq!(
            build_tooltip(&data, Lang::Zh, QuotaMode::Remaining),
            "GLM / 智谱: 需登录"
        );
    }

    #[test]
    fn credit_only_and_exhausted_windows() {
        let mut snap = ProviderSnapshot {
            id: "codex",
            name: "Codex",
            status: ProviderStatus::Ok,
            note: String::new(),
            fetched_at_ms: 0,
            lines: vec![QuotaLine {
                label: "剩余积分".into(),
                remaining_pct: 100.0,
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: None,
                value_text: Some("无限".into()),
            }],
        };
        assert_eq!(
            overall_min_remaining(std::slice::from_ref(&snap)),
            Some(100.0)
        );
        snap.lines.push(QuotaLine {
            label: "5h 额度".into(),
            remaining_pct: 0.0,
            secondary_label: Some("周".into()),
            secondary_remaining_pct: Some(0.0),
            resets_at_ms: None,
            value_text: None,
        });
        assert_eq!(
            overall_min_remaining(std::slice::from_ref(&snap)),
            Some(100.0)
        );
        snap.lines[0].remaining_pct = 0.0;
        assert_eq!(overall_min_remaining(&[snap]), Some(0.0));
    }

    fn alert_sample(pct: f64, weekly: Option<f64>) -> ProviderSnapshot {
        ProviderSnapshot {
            id: "codex",
            name: "Codex",
            status: ProviderStatus::Ok,
            note: String::new(),
            fetched_at_ms: 0,
            lines: vec![QuotaLine {
                label: "5h 额度".into(),
                remaining_pct: pct,
                secondary_label: weekly.map(|_| "周".into()),
                secondary_remaining_pct: weekly,
                resets_at_ms: None,
                value_text: None,
            }],
        }
    }

    #[test]
    fn both_modes_share_one_reading() {
        for (rem, left, used) in [
            (0., "0%", "100%"),
            (0.2, "<1%", ">99%"),
            (9.8, "9.8%", "90.2%"),
            (9.99, "<10%", ">90%"),
            (10., "10%", "90%"),
            (42.5, "43%", "57%"),
            (99.8, ">99%", "<1%"),
            (100., "100%", "0%"),
        ] {
            assert_eq!(QuotaMode::Remaining.format_pct(rem), left);
            assert_eq!(QuotaMode::Used.format_pct(rem), used);
        }
        let data = [alert_sample(84., Some(4.))];
        let mut alerts = LowAlerts::default();
        assert_eq!(
            alerts.update(&data, Lang::En, QuotaMode::Used).unwrap(),
            "Codex · Weekly 96%"
        );
        assert!(alerts
            .update(&data, Lang::En, QuotaMode::Remaining)
            .is_none());
        let tip = build_tooltip(&data, Lang::Zh, QuotaMode::Used);
        assert!(tip.starts_with("已用额度\n用量高"));
        assert!(tip.contains("Codex 16% (周96%)"));
        assert_eq!(
            localize_label("上下文剩余", Lang::Zh, QuotaMode::Used),
            "已用上下文"
        );
        assert_eq!(
            localize_label("剩余积分", Lang::Zh, QuotaMode::Used),
            "剩余积分"
        );
    }

    #[test]
    fn low_threshold_is_strict_and_never_rounds_up_to_ten() {
        for pct in [0., 0.1, 9.49, 9.5, 9.999] {
            assert!(is_low(pct));
            assert_ne!(QuotaMode::Remaining.format_pct(pct), "10%");
        }
        for pct in [10., 100., -1., f64::NAN, f64::INFINITY] {
            assert!(!is_low(pct));
        }
        assert_eq!(QuotaMode::Remaining.format_pct(9.8), "9.8%");
        assert_eq!(QuotaMode::Remaining.format_pct(9.99), "<10%");
        assert_eq!(QuotaMode::Remaining.format_pct(10.), "10%");
    }

    #[test]
    fn alerts_ignore_credits_and_stale_data_and_rearm_after_recovery() {
        let mut alerts = LowAlerts::default();
        let mut data = [alert_sample(0., None)];
        data[0].lines[0].value_text = Some("0 积分".into());
        assert!(alerts
            .update(&data, Lang::Zh, QuotaMode::Remaining)
            .is_none());
        data[0] = alert_sample(82., Some(8.));
        data[0].status = ProviderStatus::Stale;
        assert!(alerts
            .update(&data, Lang::Zh, QuotaMode::Remaining)
            .is_none());
        data[0].status = ProviderStatus::Ok;
        assert_eq!(
            alerts
                .update(&data, Lang::En, QuotaMode::Remaining)
                .unwrap(),
            "Codex · Weekly 8%"
        );
        assert!(alerts
            .update(&data, Lang::Zh, QuotaMode::Remaining)
            .is_none());
        data[0].status = ProviderStatus::Error;
        assert!(alerts
            .update(&data, Lang::Zh, QuotaMode::Remaining)
            .is_none());
        data[0] = alert_sample(0., Some(5.));
        assert!(alerts
            .update(&data, Lang::Zh, QuotaMode::Remaining)
            .is_none());
        data[0] = alert_sample(10., Some(10.));
        assert!(alerts
            .update(&data, Lang::Zh, QuotaMode::Remaining)
            .is_none());
        data[0] = alert_sample(0., Some(10.));
        assert_eq!(
            alerts
                .update(&data, Lang::Zh, QuotaMode::Remaining)
                .unwrap(),
            "Codex · 5h 额度 0%"
        );
    }

    #[test]
    fn warnings_prioritize_lowest_window_and_group_providers() {
        let mut ag = alert_sample(90., Some(50.));
        ag.name = "Antigravity";
        ag.id = "antigravity";
        ag.lines.push(QuotaLine {
            label: "第三方模型 · 5h".into(),
            remaining_pct: 8.,
            secondary_remaining_pct: Some(3.),
            ..ag.lines[0].clone()
        });
        let data = [ag, alert_sample(9., None)];
        let mut alerts = LowAlerts::default();
        assert_eq!(
            alerts
                .update(&data, Lang::En, QuotaMode::Remaining)
                .unwrap(),
            "Antigravity · Third-party · Weekly 3%\nCodex · 5-Hour 9%"
        );
        let tip = build_tooltip(&data, Lang::Zh, QuotaMode::Remaining);
        assert!(tip.starts_with("剩余额度\n额度低 · Antigravity · 第三方模型 · 周 3%"));
        assert!(tip.encode_utf16().count() <= 127);
    }

    #[test]
    fn calendar_and_zone_validation() {
        assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_ms("1969-12-31t23:30:00.123456-00:30"),
            Some(123)
        );
        assert_eq!(parse_rfc3339_ms("1970-01-01T08:00:00.4+08:00"), Some(400));
        assert!(parse_rfc3339_ms("2000-02-29T00:00:00z").is_some());
        for s in [
            "2100-02-29T00:00:00Z",
            "2024-04-31T00:00:00Z",
            "2024/01/01T00:00:00Z",
            "2024-01-01T24:00:00Z",
            "2024-01-01T00:00:00.Z",
            "2024-01-01T00:00:00.1",
            "2024-01-01T00:00:00Zx",
            "2024-01-01T00:00:00+01:60",
            "2024-01-01T00:00:00+01",
        ] {
            assert_eq!(parse_rfc3339_ms(s), None, "{s}");
        }
    }
}

#[test]
fn new_percentage_notices_keep_mode_with_low_balances() {
    let mut balance = ProviderSnapshot {
        id: "a",
        name: "A",
        status: ProviderStatus::Ok,
        lines: vec![QuotaLine {
            label: "API 余额".into(),
            remaining_pct: 0.,
            secondary_label: None,
            secondary_remaining_pct: None,
            resets_at_ms: None,
            value_text: Some(Reading::Balance {
                currency: "USD",
                display: "USD 0.10".into(),
                low: true,
            }),
        }],
        note: String::new(),
        fetched_at_ms: 0,
    };
    let mut other = balance.clone();
    other.id = "b";
    let mut alerts = LowAlerts::default();
    let mut send = |list: &[ProviderSnapshot]| {
        alerts
            .notification(list, Lang::En, QuotaMode::Used)
            .unwrap()
    };
    assert_eq!(send(&[balance.clone()]).0, "TokenTray");
    assert_eq!(send(&[other]).0, "TokenTray");
    let mut pct = balance.clone();
    pct.id = "pct";
    pct.lines[0].value_text = None;
    let (title, body) = send(&[balance.clone(), pct.clone()]);
    assert!(title.contains(QuotaMode::Used.label(Lang::En)) && !body.contains("USD"));
    pct.id = "second";
    balance.id = "c";
    let (title, body) = send(&[balance, pct]);
    assert!(title.contains(QuotaMode::Used.label(Lang::En)) && body.contains("USD"));
}
