use crate::providers::{appdata_dir, provider_bit, ALL_PROVIDERS};
use serde_json::Value;
use std::path::PathBuf;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Glass,
    GlassLight,
    PhantomComic,
}

impl Theme {
    fn from_config(key: &str) -> Self {
        match key {
            "glass_light" => Self::GlassLight,
            "phantom_comic" | "persona5" => Self::PhantomComic,
            _ => Self::Glass,
        }
    }

    fn config_key(self) -> &'static str {
        match self {
            Self::Glass => "glass",
            Self::GlassLight => "glass_light",
            Self::PhantomComic => "phantom_comic",
        }
    }
}

#[test]
fn legacy_theme_migrates_on_save() {
    let old = Theme::from_config("persona5");
    assert_eq!(old, Theme::PhantomComic);
    assert_eq!(old.config_key(), "phantom_comic");
    for theme in [Theme::Glass, Theme::GlassLight, old] {
        assert_eq!(Theme::from_config(theme.config_key()), theme);
    }
    assert_eq!(Theme::from_config("unknown"), Theme::Glass);
}

pub use crate::i18n::Lang;
use crate::i18n::{LANGS, TAGS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaMode {
    Remaining,
    Used,
}

impl QuotaMode {
    fn from_key(key: Option<&str>) -> Self {
        if key == Some("used") {
            Self::Used
        } else {
            Self::Remaining
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Remaining => "remaining",
            Self::Used => "used",
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Remaining, Lang::Zh) => "剩余额度",
            (Self::Used, Lang::Zh) => "已用额度",
            (Self::Remaining, _) => lang.t("Remaining"),
            (Self::Used, _) => lang.t("Used"),
        }
    }

    pub fn percent(self, remaining: f64) -> f64 {
        let rem = remaining.clamp(0., 100.);
        match self {
            Self::Remaining => rem,
            Self::Used => 100. - rem,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppConfig {
    pub quota_mode: QuotaMode,
    pub theme: Theme,
    pub lang: Lang,
    pub follow_system: bool,
    pub disabled_mask: u32,
    pub refresh_minutes: u64,
}

pub const INTERVALS: [u64; 5] = [1, 3, 5, 10, 15];
impl AppConfig {
    pub fn is_provider_enabled(&self, id: &str) -> bool {
        (self.disabled_mask & provider_bit(id)) == 0
    }

    pub fn toggle_provider(&mut self, id: &str) {
        let bit = provider_bit(id);
        if bit != 0 {
            self.disabled_mask ^= bit;
        }
    }

    // Choice zero is reserved for the system. Keep this separate from the
    // effective language so changing an unrelated option never pins it.
    pub fn select_language(&mut self, choice: usize) {
        self.follow_system = choice == 0;
        self.lang = if self.follow_system {
            detect_system_lang()
        } else {
            LANGS[choice - 1]
        };
    }

    pub fn load_or_default() -> Self {
        Self::load_from(config_path())
    }

    pub(crate) fn load_from(path: Option<PathBuf>) -> Self {
        let default_lang = detect_system_lang();
        let mut cfg = Self {
            theme: Theme::Glass,
            lang: default_lang,
            follow_system: true,
            quota_mode: QuotaMode::Remaining,
            disabled_mask: 0,
            refresh_minutes: 5,
        };
        if let Some(path) = path {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(v) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
                    cfg.refresh_minutes = v
                        .get("refresh_minutes")
                        .and_then(Value::as_u64)
                        .filter(|m| INTERVALS.contains(m))
                        .unwrap_or(5);
                    cfg.quota_mode =
                        QuotaMode::from_key(v.get("quota_mode").and_then(Value::as_str));
                    if let Some(t) = v.get("theme").and_then(|x| x.as_str()) {
                        cfg.theme = Theme::from_config(t);
                    }
                    if let Some(l) = v.get("lang").and_then(|x| x.as_str()) {
                        if let Some(index) = TAGS.iter().position(|tag| *tag == l) {
                            cfg.lang = LANGS[index];
                            cfg.follow_system = false;
                        }
                    }
                    if let Some(arr) = v.get("disabled_providers").and_then(|x| x.as_array()) {
                        let mut mask = 0u32;
                        for item in arr {
                            if let Some(id) = item.as_str() {
                                mask |= provider_bit(id);
                            }
                        }
                        cfg.disabled_mask = mask;
                    }
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        if let Some(path) = config_path() {
            self.save_to(path);
        }
    }

    fn save_to(&self, path: PathBuf) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mode = self.quota_mode.key();
        let minutes = self.refresh_minutes;
        let theme_str = self.theme.config_key();
        let lang_str = if self.follow_system {
            "auto"
        } else {
            TAGS[self.lang as usize]
        };
        let disabled: Vec<&str> = ALL_PROVIDERS
            .iter()
            .filter(|p| (self.disabled_mask & p.bit) != 0)
            .map(|p| p.id)
            .collect();
        let dis_json = serde_json::to_string(&disabled).unwrap_or_else(|_| "[]".into());
        let json = format!(
            "{{\"theme\":\"{theme_str}\",\"lang\":\"{lang_str}\",\"quota_mode\":\"{mode}\",\"refresh_minutes\":{minutes},\"disabled_providers\":{dis_json}}}"
        );
        // Keep the previous settings intact if the disk fills up during a write.
        use std::io::Write;
        let temp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        let Ok(mut file) = std::fs::File::create_new(&temp) else {
            return;
        };
        let written = file
            .write_all(json.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        if written.and_then(|_| std::fs::rename(&temp, &path)).is_err() {
            let _ = std::fs::remove_file(temp);
        }
    }
}

fn config_path() -> Option<PathBuf> {
    Some(appdata_dir()?.join("token-tray").join("config.json"))
}

pub fn detect_system_lang() -> Lang {
    windows_lang(unsafe { GetUserDefaultUILanguage() })
}

fn windows_lang(id: u16) -> Lang {
    // Windows language IDs use the low ten bits for the primary language.
    let tag = match id & 0x3ff {
        4 if matches!(id, 0x0404 | 0x0c04 | 0x1404 | 0x7c04) => "zh-Hant",
        4 => "zh",
        17 => "ja",
        18 => "ko",
        7 => "de",
        12 => "fr",
        10 => "es",
        22 => "pt",
        25 => "ru",
        _ => "en",
    };
    Lang::from_tag(tag)
}

#[test]
fn language_defaults_and_saved_overrides() {
    for (id, tag) in [
        (0x804, "zh"),
        (0x1004, "zh"),
        (0x404, "zh-Hant"),
        (0xc04, "zh-Hant"),
        (0x1404, "zh-Hant"),
        (0x411, "ja"),
        (0x412, "ko"),
        (0x807, "de"),
        (0xc0c, "fr"),
        (0x80a, "es"),
        (0x816, "pt-BR"),
        (0x419, "ru"),
        (0x410, "en"),
    ] {
        assert_eq!(windows_lang(id), Lang::from_tag(tag));
    }
    let path = std::env::temp_dir().join(format!(
        "tt-lang-{}-{}.json",
        std::process::id(),
        crate::model::now_ms()
    ));
    for value in ["0", "-1", "null", "1.5", "999", "true", r#""5""#] {
        std::fs::write(&path, format!(r#"{{"refresh_minutes":{value}}}"#)).unwrap();
        assert_eq!(AppConfig::load_from(Some(path.clone())).refresh_minutes, 5);
    }
    for minutes in INTERVALS {
        let mut cfg = AppConfig::load_from(None);
        cfg.refresh_minutes = minutes;
        cfg.save_to(path.clone());
        assert_eq!(cfg, AppConfig::load_from(Some(path.clone())));
    }
    for key in TAGS.into_iter().chain(["auto", "invalid"]) {
        std::fs::write(&path, serde_json::json!({"lang":key}).to_string()).unwrap();
        let mut cfg = AppConfig::load_from(Some(path.clone()));
        assert_eq!(cfg.follow_system, matches!(key, "auto" | "invalid"));
        if !cfg.follow_system {
            assert_eq!(cfg.lang, Lang::from_tag(key));
        }
        assert_eq!(cfg.refresh_minutes, 5);
        cfg.refresh_minutes = 15;
        cfg.theme = Theme::GlassLight;
        cfg.save_to(path.clone());
        assert_eq!(cfg, AppConfig::load_from(Some(path.clone())));
    }
    let mut cfg = AppConfig::load_from(None);
    for choice in (1..=LANGS.len()).chain([0]) {
        cfg.select_language(choice);
        assert_eq!(cfg.follow_system, choice == 0);
        assert_eq!(
            cfg.lang,
            if choice == 0 {
                detect_system_lang()
            } else {
                LANGS[choice - 1]
            }
        );
        cfg.save_to(path.clone());
        assert_eq!(cfg, AppConfig::load_from(Some(path.clone())));
    }
    std::fs::remove_file(path).unwrap();
}
#[test]
fn toggles_are_independent_and_reversible() {
    let mut cfg = AppConfig {
        lang: Lang::En,
        follow_system: false,
        theme: Theme::Glass,
        quota_mode: QuotaMode::Remaining,
        disabled_mask: 0,
        refresh_minutes: 5,
    };
    for provider in ALL_PROVIDERS {
        cfg.toggle_provider(provider.id);
        assert!(ALL_PROVIDERS
            .iter()
            .all(|p| cfg.is_provider_enabled(p.id) == (p.id != provider.id)));
        cfg.toggle_provider(provider.id);
        assert_eq!(cfg.disabled_mask, 0);
    }
}

#[test]
fn quota_mode_defaults_and_roundtrip() {
    for key in [None, Some("unknown")] {
        assert_eq!(QuotaMode::from_key(key), QuotaMode::Remaining);
    }
    for mode in [QuotaMode::Remaining, QuotaMode::Used] {
        assert_eq!(QuotaMode::from_key(Some(mode.key())), mode);
    }
}

#[test]
fn mode_persists_without_changing_legacy_preferences() {
    let dir = std::env::temp_dir().join(format!(
        "tokentray-mode-{}-{}",
        std::process::id(),
        crate::model::now_ms()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("config.json");
    std::fs::write(
        &path,
        r#"{"theme":"phantom_comic","lang":"en","disabled_providers":["glm"]}"#,
    )
    .unwrap();
    let mut cfg = AppConfig::load_from(Some(path.clone()));
    assert_eq!(cfg.quota_mode, QuotaMode::Remaining);
    assert!(!cfg.is_provider_enabled("glm"));
    for mode in [QuotaMode::Used, QuotaMode::Remaining] {
        cfg.quota_mode = mode;
        cfg.save_to(path.clone());
        assert_eq!(AppConfig::load_from(Some(path.clone())), cfg);
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
