use crate::providers::{appdata_dir, provider_bit, ALL_PROVIDERS};
use serde_json::Value;
use std::path::PathBuf;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Glass,
    PhantomComic,
}

impl Theme {
    fn from_config(key: &str) -> Self {
        match key {
            "phantom_comic" | "persona5" => Self::PhantomComic,
            _ => Self::Glass,
        }
    }

    fn config_key(self) -> &'static str {
        match self {
            Self::Glass => "glass",
            Self::PhantomComic => "phantom_comic",
        }
    }
}

#[test]
fn legacy_theme_migrates_on_save() {
    let old = Theme::from_config("persona5");
    assert_eq!(old, Theme::PhantomComic);
    assert_eq!(old.config_key(), "phantom_comic");
    for theme in [Theme::Glass, old] {
        assert_eq!(Theme::from_config(theme.config_key()), theme);
    }
    assert_eq!(Theme::from_config("unknown"), Theme::Glass);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppConfig {
    pub theme: Theme,
    pub lang: Lang,
    pub disabled_mask: u32,
}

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

    pub fn load_or_default() -> Self {
        let default_lang = detect_system_lang();
        let mut cfg = Self {
            theme: Theme::Glass,
            lang: default_lang,
            disabled_mask: 0,
        };
        if let Some(path) = config_path() {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(v) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
                    if let Some(t) = v.get("theme").and_then(|x| x.as_str()) {
                        cfg.theme = Theme::from_config(t);
                    }
                    if let Some(l) = v.get("lang").and_then(|x| x.as_str()) {
                        cfg.lang = match l {
                            "zh" => Lang::Zh,
                            "en" => Lang::En,
                            _ => default_lang,
                        };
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
        let Some(path) = config_path() else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let theme_str = self.theme.config_key();
        let lang_str = match self.lang {
            Lang::Zh => "zh",
            Lang::En => "en",
        };
        let disabled: Vec<&str> = ALL_PROVIDERS
            .iter()
            .filter(|p| (self.disabled_mask & p.bit) != 0)
            .map(|p| p.id)
            .collect();
        let dis_json = serde_json::to_string(&disabled).unwrap_or_else(|_| "[]".into());
        let json = format!(
            "{{\"theme\":\"{theme_str}\",\"lang\":\"{lang_str}\",\"disabled_providers\":{dis_json}}}"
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

/// Detect Windows UI language: primary language ID 0x04 is Chinese (zh-CN, zh-TW, zh-HK, etc.).
pub fn detect_system_lang() -> Lang {
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    let primary = lang_id & 0x03FF;
    if primary == 0x04 {
        Lang::Zh
    } else {
        Lang::En
    }
}
#[test]
fn toggles_are_independent_and_reversible() {
    let mut cfg = AppConfig {
        lang: Lang::En,
        theme: Theme::Glass,
        disabled_mask: 0,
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
