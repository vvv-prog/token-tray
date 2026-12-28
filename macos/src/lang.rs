//! Localize only when presenting text. Keep command arguments, identifiers,
//! stored receipts and the updater's decision inputs independent of language.
use crate::ns;
use objc2_foundation::{NSLocale, NSUserDefaults};
use std::{
    borrow::Cow,
    sync::atomic::{AtomicUsize, Ordering},
};

const KEY: &str = "TokenTrayLanguage";
use crate::i18n::{Lang, LANGS};
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
// Smoke runs must never modify the installed app's language preference.
pub fn preferences() -> objc2::rc::Retained<NSUserDefaults> {
    use objc2::AnyThread;
    if std::env::args().any(|s| s == "--smoke") {
        let id =
            std::env::var("TOKENTRAY_SMOKE_ID").unwrap_or_else(|_| std::process::id().to_string());
        assert!(id.bytes().all(|c| c.is_ascii_digit()));
        let suite = ns(&format!("io.github.vvv-prog.TokenTray.smoke.{id}"));
        return NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&suite)).unwrap();
    }
    NSUserDefaults::standardUserDefaults()
}
pub fn choice() -> isize {
    let value = preferences().integerForKey(&ns(KEY));
    if (1..=LANGS.len() as isize).contains(&value) {
        value
    } else {
        0
    }
}
pub fn init() {
    let preferred = NSLocale::preferredLanguages()
        .firstObject()
        .map(|s| s.to_string())
        .unwrap_or_default();
    let lang = LANGS
        .get(choice().wrapping_sub(1) as usize)
        .copied()
        .unwrap_or_else(|| Lang::from_tag(&preferred));
    ACTIVE.store(lang as usize, Ordering::Relaxed);
}
pub fn current() -> Lang {
    LANGS[ACTIVE.load(Ordering::Relaxed)]
}
pub fn select(value: isize) {
    let prefs = preferences();
    if value == 0 {
        prefs.removeObjectForKey(&ns(KEY))
    } else {
        prefs.setInteger_forKey(value, &ns(KEY))
    }
    init()
}
pub fn simplified_chinese() -> bool {
    current() == Lang::Zh
}
pub fn pair<'a>(zh: &'a str, en: &'a str) -> &'a str {
    current().pair(zh, en)
}
pub fn text(s: &str) -> Cow<'_, str> {
    if simplified_chinese() {
        return s.into();
    }
    if s.is_ascii() {
        return current().t(s).into();
    }
    translate(s)
}
fn translate(s: &str) -> Cow<'_, str> {
    let fixed=match s {
        "正在下载 TokenTray…"=>"Downloading TokenTray…",
        "正在检查 TokenTray 更新…"=>"Checking for TokenTray updates…",
        "正在验证 TokenTray…"=>"Verifying TokenTray…",
        "正在重启 TokenTray…"=>"Restarting TokenTray…",
        "跟随系统"=>"System default",
        "自动更新已安装的 CLI"=>"Automatically update installed CLIs",
        "更新策略"=>"Update policies",
        "自动更新"=>"Auto-update",
        "自动更新已关"=>"Auto-update off",
        "仅通知"=>"Notify only",
        "手动"=>"Manual",
        "自动"=>"Automatic",
        "未知"=>"Unknown",
        "解除锁定"=>"Unpin version",
        "锁定当前版本"=>"Pin current version",
        "显示已用额度"=>"Show used quota",
        "显示 CLI"=>"Visible CLIs",
        "GitHub 项目主页"=>"GitHub project",
        "TokenTray 对你有帮助吗？"=>"Enjoying TokenTray?",
        "在 GitHub 点个 Star"=>"Star on GitHub",
        "永久关闭 Star 邀请"=>"Dismiss Star invitation permanently",
        "打开 GitHub 项目主页，手动点 Star"=>"Open GitHub project to give a star",
        "退出 TokenTray"=>"Quit TokenTray",
        "本地记录"=>"Local records",
        "联网查询"=>"Online quota",
        "仅显示安装状态"=>"Installation only",
        "每 5 分钟重新扫描，隐藏后停止刷新"=>"Rescan every 5 min. Hidden quotas stop refreshing.",
        "Claude / GPT · 周"=>"Claude/GPT · 7d",
        "Claude / GPT · 5h"=>"Claude/GPT · 5h",
        "本周"=>"Weekly",
        "本月"=>"Monthly",
        "5 小时"=>"5 hours",
        "当前"=>"Current",
        "本地"=>"Local",
        "查询"=>"As of",
        "上次更新"=>"Last updated",
        "查询失败"=>"Refresh failed",
        "记录已过期"=>"Stale data",
        "重置时间未知"=>"Reset unknown",
        "积分不限"=>"Unlimited credits",
        "未找到近期额度记录"=>"No recent quota records",
        "额度不可用，请检查 CLI 登录"=>"Quota unavailable. Check CLI sign-in.",
        "TokenTray · 暂无近期额度"=>"TokenTray · No recent quota data",
        "已安装"=>"Installed",
        "正在读取…"=>"Loading…",
        "已用额度"=>"Used",
        "剩余额度"=>"Remaining",
        "CLI 管理"=>"CLI Manager",
        "显示设置、自动更新与退出"=>"Display, updates, language and quit",
        "暂无可显示的工具，请检查显示设置"=>"No visible tools. Check Visible CLIs in settings.",
        "正在刷新…"=>"Refreshing…",
        "刷新额度"=>"Refresh quotas",
        "正在检查…"=>"Checking…",
        "检查失败"=>"Check failed",
        "已安装全部工具"=>"All tools installed",
        "暂无已安装工具"=>"No installed tools",
        "更新"=>"Update",
        "运行更新器"=>"Run updater",
        "重试"=>"Retry",
        "已是最新"=>"Up to date",
        "更新说明"=>"Update guide",
        "详情"=>"Details",
        "安装"=>"Install",
        "安装说明"=>"Install guide",
        "正在读取版本…"=>"Reading version…",
        "检查中"=>"Checking",
        "正在检查工具版本…"=>"Checking CLI versions…",
        "重新扫描"=>"Rescan",
        "检查更新"=>"Check for updates",
        "取消"=>"Cancel",
        "好"=>"OK",
        "继续"=>"Continue",
        "由 ego lite 应用管理。"=>"Managed by the ego lite app.",
        "确认执行以下 CLI 操作？"=>"Run these CLI commands?",
        "正在核对版本和安装路径…"=>"Verifying versions and install paths…",
        "原 CLI Manager 仍在使用"=>"CLI Manager is still active",
        "请先退出旧应用并停用它的启动项。"=>"Quit the old app and disable its login and scheduled jobs first.",
        "开启自动更新？"=>"Enable automatic updates?",
        "每 6 小时检查一次，仅升级已安装且已确认有新版本的工具。"=>"Check every six hours. Only installed tools with a confirmed newer version are eligible.",
        "保存更新策略…"=>"Saving update policy…",
        "更新策略已保存"=>"Update policy saved",
        "无法保存，请检查配置"=>"Could not save. Check your settings.",
        "无法保存更新请求，请检查目录权限"=>"Cannot queue update. Check folder permissions.",
        "正在核对已安装工具…"=>"Checking installed tools…",
        "安装尚未恢复，已保留备份"=>"Recovery pending. Backups retained.",
        "更新暂不可用，已保留请求"=>"Updater busy. Request queued.",
        "本机版本较新"=>"Local version is newer",
        "自定义配置 · 跳过"=>"Custom tool · Skipped",
        "旧配置已忽略"=>"Ignored by policy",
        "与 Grok 共用程序"=>"Shares the Grok executable",
        "版本未知"=>"Version unknown",
        "未确认安装路径"=>"Unverified install path",
        "仅本机版本"=>"Local version only",
        "未联网检查"=>"Not checked online",
        "安装进行中或待恢复，请稍后再试"=>"Install or recovery pending. Try again later.",
        "无法读取 CLI Manager 配置，已暂停检查"=>"Cannot read CLI Manager settings. Checks paused.",
        "更新正在进行或恢复未完成"=>"Update or recovery in progress",
        "更新锁或恢复检查未通过，未执行"=>"Update blocked by a lock or pending recovery",
        "已暂停，请检查配置或旧管理器"=>"Paused. Check settings or the old manager.",
        "没有可自动更新的项目"=>"No automatic updates available",
        "正在复查安装结果…"=>"Verifying installation…",
        "未确认"=>"Unconfirmed",
        "等待首次自动检查"=>"Waiting for the first automatic check",
        "官方渠道"=>"Official site",
        "未安装"=>"Not installed",
        "旧管理器仍在使用，已跳过"=>"Skipped because the old manager is active.",
        "无法保存自动更新记录"=>"Cannot save automatic update results.",
        "无法保存 status.json"=>"Cannot save status.json.",
        "更新锁正忙，本次未执行。"=>"Another update holds the lock. Nothing ran.",
        "存在待恢复安装，无法取得锁或文件已被其他程序修改。保留原文件与备份。"=>"Pending recovery blocked by a lock or changed files. Backups retained.",
        "不支持此参数组合。不会绕过版本锁定。"=>"Unsupported options. Pinned versions cannot be overridden.",
        "没有已确认的可更新项"=>"No confirmed updates available.",
        _=>return formatted(s),
    };
    Cow::Borrowed(current().t(fixed))
}
fn localized_fragment(s: &str) -> String {
    let key = s.trim().trim_end_matches(" (").trim_start_matches("· ");
    if current() == Lang::En || key.is_empty() {
        return s.to_owned();
    }
    s.replacen(key, current().t(key), 1)
}
// Only display strings composed by TokenTray reach these formatters.
fn formatted(s: &str) -> Cow<'_, str> {
    if s.contains(" · ") && !s.starts_with("已锁定 · 上游 ") && !s.ends_with(" · 周") {
        return Cow::Owned(
            s.split(" · ")
                .map(|part| translate(part.trim()))
                .collect::<Vec<_>>()
                .join(" · "),
        );
    }
    for (prefix, replacement) in [
        ("已安装 ", "Installed "),
        ("工具库 ", "Catalog "),
        ("全部更新 (", "Update all ("),
        ("上次检查  ", "Last checked  "),
        ("重置   ", "Reset  "),
        ("积分余额   ", "Credits   "),
        ("已锁定 · 上游 ", "Pinned · Latest "),
        ("已完成并核验 ", "Verified "),
        ("已核验 ", "Verified "),
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return Cow::Owned(format!(
                "{}{}",
                localized_fragment(replacement),
                rest.trim_end_matches(" 项")
            ));
        }
    }
    if let Some(num) = s.strip_suffix(" 项可更新") {
        if current() != Lang::En {
            return Cow::Owned(format!("{num} {}", current().t("updates")));
        }
        return Cow::Owned(format!("{num} update{}", if num == "1" { "" } else { "s" }));
    }
    for (suffix, en) in [
        (" · 周", " · Week"),
        (" 分钟", " min"),
        (" 项版本未确认", " unconfirmed"),
        (" 项未确认版本", " unconfirmed"),
        (" 项待处理", " pending"),
        (" 项已是最新", " up to date"),
        (" 项最新", " current"),
        (" 项上游又有新版", " newer upstream"),
        (" 项上游未确认", " upstream unconfirmed"),
        (" 项", ""),
    ] {
        if let Some(value) = s.strip_suffix(suffix) {
            if !value.contains(" · ") {
                return Cow::Owned(format!("{value}{}", localized_fragment(en)));
            }
        }
    }
    if let Some(v) = s.strip_prefix("锁定 ") {
        return Cow::Owned(format!(
            "{} {}",
            current().t("Pinned"),
            if v == "未知" {
                current().t("Unknown")
            } else {
                v
            }
        ));
    }
    if let Some((n, id)) = s.split_once("  正在更新 ") {
        return Cow::Owned(format!("{n}  {} {id}", current().t("Updating")));
    }
    if let Some((n, id)) = s.split_once("  正在安装 ") {
        return Cow::Owned(format!("{n}  {} {id}", current().t("Installing")));
    }
    match s {
        "其余未达目标、失败或跳过" => {
            current().t("Others incomplete or skipped").into()
        }
        "30 分钟后复查" => current().t("Retry in 30 min").into(),
        _ => Cow::Borrowed(s),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_preferences() {
        assert_eq!(LANGS[0], Lang::En);
        assert_eq!(LANGS[1], Lang::Zh);
    }
    #[test]
    fn dynamic_content() {
        for (zh, en) in [
            ("0.180.0  ·  自动更新已关", "0.180.0 · Auto-update off"),
            ("Claude / GPT · 周", "Claude/GPT · 7d"),
            ("Gemini · 周", "Gemini · Week"),
            ("1 项可更新", "1 update"),
            ("0 项可更新", "0 updates"),
            ("工具库 9", "Catalog 9"),
            ("已安装 6", "Installed 6"),
            (
                "已完成并核验 1 项 · 1 项上游又有新版",
                "Verified 1 · 1 newer upstream",
            ),
            (
                "2 项未确认版本 · 30 分钟后复查",
                "2 unconfirmed · Retry in 30 min",
            ),
            ("1/2  正在更新 codex", "1/2  Updating codex"),
            ("自动 · 锁定 1.0.0", "Automatic · Pinned 1.0.0"),
            ("Grok", "Grok"),
        ] {
            assert_eq!(translate(zh), en)
        }
    }
}
