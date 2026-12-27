// Values 1 and 2 are persisted by older Macs.
use std::{collections::HashMap, sync::OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Lang {
    En,
    Zh,
    Hant,
    Ja,
    Ko,
    De,
    Fr,
    Es,
    Pt,
    Ru,
}
pub const LANGS: [Lang; 10] = [
    Lang::En,
    Lang::Zh,
    Lang::Hant,
    Lang::Ja,
    Lang::Ko,
    Lang::De,
    Lang::Fr,
    Lang::Es,
    Lang::Pt,
    Lang::Ru,
];
pub const NAMES: [&str; 10] = [
    "English",
    "简体中文",
    "繁體中文",
    "日本語",
    "한국어",
    "Deutsch",
    "Français",
    "Español",
    "Português (Brasil)",
    "Русский",
];
#[cfg(test)]
pub const TAGS: [&str; 10] = [
    "en", "zh-CN", "zh-TW", "ja", "ko", "de", "fr", "es", "pt-BR", "ru",
];

impl Lang {
    pub fn from_tag(tag: &str) -> Self {
        let lower = tag.to_ascii_lowercase();
        let mut parts = lower.split(['-', '_']);
        match parts.next().unwrap_or_default() {
            "zh" => {
                let mut default = Self::Zh;
                for part in parts {
                    match part {
                        _ if part.len() == 1 => break, // BCP 47 extension or private use
                        "hans" => return Self::Zh,
                        "hant" => return Self::Hant,
                        "tw" | "hk" | "mo" => default = Self::Hant,
                        _ => {}
                    }
                }
                default
            }
            "ja" => Self::Ja,
            "ko" => Self::Ko,
            "de" => Self::De,
            "fr" => Self::Fr,
            "es" => Self::Es,
            "pt" => Self::Pt,
            "ru" => Self::Ru,
            _ => Self::En,
        }
    }
    pub fn pair<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        if self == Self::Zh {
            zh
        } else {
            self.t(en)
        }
    }
    pub fn t(self, key: &str) -> &str {
        if matches!(self, Self::En | Self::Zh) {
            return key;
        }
        catalog().get(key).map_or(key, |row| row[self as usize - 2])
    }
}

type Table = HashMap<&'static str, [&'static str; 8]>;
fn catalog() -> &'static Table {
    static DATA: OnceLock<Table> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut table = Table::new();
        for line in include_str!("messages.txt")
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            let mut fields = line.split('|');
            let keys = fields.next().unwrap();
            let row: [&str; 8] = std::array::from_fn(|_| fields.next().unwrap());
            assert!(
                fields.next().is_none() && row.iter().all(|s| !s.is_empty()),
                "{keys}"
            );
            for key in keys.split('¦') {
                assert!(table.insert(key, row).is_none(), "duplicate {key}");
            }
        }
        table
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn language_variants() {
        for (tag, want) in [
            ("zh", Lang::Zh),
            ("zh_Hans_HK", Lang::Zh),
            ("zh-SG", Lang::Zh),
            ("zh-CN-u-rg-hk", Lang::Zh),
            ("zh-Hant-MO", Lang::Hant),
            ("zh-Hant-CN", Lang::Hant),
            ("zh-tw", Lang::Hant),
            ("ZH_HK", Lang::Hant),
            ("zh-MO", Lang::Hant),
            ("pt-PT", Lang::Pt),
            ("es-419", Lang::Es),
            ("fr-CA", Lang::Fr),
            ("de-AT", Lang::De),
            ("it-IT", Lang::En),
            ("", Lang::En),
        ] {
            assert_eq!(Lang::from_tag(tag), want)
        }
        for (i, lang) in LANGS.iter().enumerate() {
            assert_eq!(Lang::from_tag(TAGS[i]), *lang);
            assert!(!NAMES[i].is_empty());
        }
    }
    #[test]
    fn complete_rows() {
        assert!(catalog().len() > 100);
        for key in [
            "System default",
            "Language / 语言",
            "Install",
            "Check for updates",
            "Quit TokenTray",
            "Remaining",
            "Used",
            "Update",
            "Cancel",
        ] {
            assert!(catalog().contains_key(key), "{key}");
        }
    }
}
