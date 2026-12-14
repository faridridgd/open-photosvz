//! Modular localization.
//!
//! Translations live in `locales/*.json` (flat `key -> text` maps) and are
//! embedded into the executable. Optional overrides can be dropped into a
//! `locales` folder next to the executable (same file names), which makes
//! community translations possible without recompiling.
//! Missing keys fall back to English and finally to the key itself.

use std::collections::HashMap;
use std::path::Path;

pub struct LanguageInfo {
    pub code: &'static str,
    pub native_name: &'static str,
    json: &'static str,
}

pub const LANGUAGES: &[LanguageInfo] = &[
    LanguageInfo {
        code: "en",
        native_name: "English",
        json: include_str!("../../locales/en.json"),
    },
    LanguageInfo {
        code: "ms",
        native_name: "Bahasa Malaysia",
        json: include_str!("../../locales/ms.json"),
    },
    LanguageInfo {
        code: "zh-CN",
        native_name: "简体中文",
        json: include_str!("../../locales/zh-CN.json"),
    },
    LanguageInfo {
        code: "hi",
        native_name: "हिन्दी",
        json: include_str!("../../locales/hi.json"),
    },
];

pub fn is_known_language(code: &str) -> bool {
    LANGUAGES.iter().any(|l| l.code == code)
}

/// Raw embedded JSON for a language (used by tests and tooling).
pub fn embedded_json(code: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|l| l.code == code).map(|l| l.json)
}

pub struct Localizer {
    code: String,
    strings: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

fn parse(json: &str) -> HashMap<String, String> {
    serde_json::from_str::<HashMap<String, String>>(json).unwrap_or_default()
}

impl Localizer {
    pub fn new(code: &str) -> Self {
        Self::with_override_dir(code, None)
    }

    /// `override_dir` is a folder that may contain `<code>.json` files.
    pub fn with_override_dir(code: &str, override_dir: Option<&Path>) -> Self {
        let code = if is_known_language(code) { code } else { "en" };
        let mut fallback = parse(embedded_json("en").unwrap_or("{}"));
        if let Some(dir) = override_dir {
            if let Ok(text) = std::fs::read_to_string(dir.join("en.json")) {
                fallback.extend(parse(&text));
            }
        }
        let mut strings = if code == "en" {
            fallback.clone()
        } else {
            parse(embedded_json(code).unwrap_or("{}"))
        };
        if code != "en" {
            if let Some(dir) = override_dir {
                if let Ok(text) = std::fs::read_to_string(dir.join(format!("{code}.json"))) {
                    strings.extend(parse(&text));
                }
            }
        }
        Self {
            code: code.to_string(),
            strings,
            fallback,
        }
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    /// Looks up `key`; falls back to English, then to the key itself.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.strings
            .get(key)
            .or_else(|| self.fallback.get(key))
            .map(String::as_str)
            .unwrap_or(key)
    }

    /// Like [`t`](Self::t) but replaces `{name}` placeholders.
    pub fn tf(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut s = self.t(key).to_string();
        for (name, value) in args {
            s = s.replace(&format!("{{{name}}}"), value);
        }
        s
    }

    /// Whether the key exists in the active language (not only in the fallback).
    pub fn has_native(&self, key: &str) -> bool {
        self.strings.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn keys(code: &str) -> BTreeSet<String> {
        parse(embedded_json(code).unwrap()).into_keys().collect()
    }

    #[test]
    fn every_language_file_is_valid_json() {
        for l in LANGUAGES {
            let v: Result<HashMap<String, String>, _> = serde_json::from_str(l.json);
            assert!(v.is_ok(), "{} is not a valid flat string map", l.code);
        }
    }

    #[test]
    fn all_languages_have_exactly_the_english_keys() {
        let en = keys("en");
        assert!(en.len() > 100);
        for l in LANGUAGES {
            let k = keys(l.code);
            let missing: Vec<_> = en.difference(&k).collect();
            let extra: Vec<_> = k.difference(&en).collect();
            assert!(
                missing.is_empty(),
                "{} is missing keys: {:?}",
                l.code,
                missing
            );
            assert!(extra.is_empty(), "{} has unknown keys: {:?}", l.code, extra);
        }
    }

    #[test]
    fn placeholders_match_between_languages() {
        let en = parse(embedded_json("en").unwrap());
        let placeholders = |s: &str| -> BTreeSet<String> {
            let mut out = BTreeSet::new();
            let mut rest = s;
            while let Some(a) = rest.find('{') {
                if let Some(b) = rest[a..].find('}') {
                    out.insert(rest[a..a + b + 1].to_string());
                    rest = &rest[a + b + 1..];
                } else {
                    break;
                }
            }
            out
        };
        for l in LANGUAGES {
            let m = parse(l.json);
            for (k, v) in &en {
                assert_eq!(
                    placeholders(v),
                    placeholders(&m[k]),
                    "placeholder mismatch in {} for {}",
                    l.code,
                    k
                );
            }
        }
    }

    #[test]
    fn lookup_falls_back() {
        let loc = Localizer::new("ms");
        assert_eq!(loc.t("definitely.not.a.key"), "definitely.not.a.key");
        assert_ne!(loc.t("app.name"), "");
        let unknown = Localizer::new("xx");
        assert_eq!(unknown.code(), "en");
    }

    #[test]
    fn placeholder_replacement() {
        let loc = Localizer::new("en");
        let s = loc.tf("status.image_of", &[("index", "3"), ("total", "10")]);
        assert!(s.contains('3') && s.contains("10"));
    }
}
