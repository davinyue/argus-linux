use std::sync::{
    OnceLock,
    atomic::{AtomicU8, Ordering},
};

use crate::settings::Language;

/// Concrete UI languages bundled in `locales/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ResolvedLanguage {
    ZhCn = 0,
    ZhTw = 1,
    En = 2,
    Es = 3,
    De = 4,
    Ja = 5,
    Ko = 6,
    Fr = 7,
    Ru = 8,
    Tr = 9,
    PtBr = 10,
    He = 11,
    Uk = 12,
}

impl ResolvedLanguage {
    #[cfg(test)]
    pub const ALL: [Self; 13] = [
        Self::ZhCn,
        Self::ZhTw,
        Self::En,
        Self::Es,
        Self::De,
        Self::Ja,
        Self::Ko,
        Self::Fr,
        Self::Ru,
        Self::Tr,
        Self::PtBr,
        Self::He,
        Self::Uk,
    ];

    #[cfg(test)]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::En => "en",
            Self::Es => "es",
            Self::De => "de",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Fr => "fr",
            Self::Ru => "ru",
            Self::Tr => "tr",
            Self::PtBr => "pt-BR",
            Self::He => "he",
            Self::Uk => "uk",
        }
    }

    const fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::ZhCn,
            1 => Self::ZhTw,
            2 => Self::En,
            3 => Self::Es,
            4 => Self::De,
            5 => Self::Ja,
            6 => Self::Ko,
            7 => Self::Fr,
            8 => Self::Ru,
            9 => Self::Tr,
            10 => Self::PtBr,
            11 => Self::He,
            12 => Self::Uk,
            _ => Self::ZhCn,
        }
    }
}

/// JSON translation bundle files present in each `locales/<code>/` directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LocaleFile {
    Actions = 0,
    Common = 1,
    Components = 2,
    Connections = 3,
    Details = 4,
    History = 5,
    Native = 6,
    Performance = 7,
    Processes = 8,
    Services = 9,
    Settings = 10,
    Shell = 11,
    Startup = 12,
    About = 13,
}

impl LocaleFile {
    #[cfg(test)]
    const ALL: [Self; 14] = [
        Self::Actions,
        Self::Common,
        Self::Components,
        Self::Connections,
        Self::Details,
        Self::History,
        Self::Native,
        Self::Performance,
        Self::Processes,
        Self::Services,
        Self::Settings,
        Self::Shell,
        Self::Startup,
        Self::About,
    ];

    #[cfg(test)]
    const fn filename(self) -> &'static str {
        match self {
            Self::Actions => "actions.json",
            Self::Common => "common.json",
            Self::Components => "components.json",
            Self::Connections => "connections.json",
            Self::Details => "details.json",
            Self::History => "history.json",
            Self::Native => "native.json",
            Self::Performance => "performance.json",
            Self::Processes => "processes.json",
            Self::Services => "services.json",
            Self::Settings => "settings.json",
            Self::Shell => "shell.json",
            Self::Startup => "startup.json",
            Self::About => "about.json",
        }
    }
}

macro_rules! locale_files_for_lang {
    ($code:literal, $file:expr) => {
        match $file {
            LocaleFile::Actions => {
                include_str!(concat!("../../../locales/", $code, "/actions.json"))
            }
            LocaleFile::Common => {
                include_str!(concat!("../../../locales/", $code, "/common.json"))
            }
            LocaleFile::Components => {
                include_str!(concat!("../../../locales/", $code, "/components.json"))
            }
            LocaleFile::Connections => {
                include_str!(concat!("../../../locales/", $code, "/connections.json"))
            }
            LocaleFile::Details => {
                include_str!(concat!("../../../locales/", $code, "/details.json"))
            }
            LocaleFile::History => {
                include_str!(concat!("../../../locales/", $code, "/history.json"))
            }
            LocaleFile::Native => {
                include_str!(concat!("../../../locales/", $code, "/native.json"))
            }
            LocaleFile::Performance => {
                include_str!(concat!("../../../locales/", $code, "/performance.json"))
            }
            LocaleFile::Processes => {
                include_str!(concat!("../../../locales/", $code, "/processes.json"))
            }
            LocaleFile::Services => {
                include_str!(concat!("../../../locales/", $code, "/services.json"))
            }
            LocaleFile::Settings => {
                include_str!(concat!("../../../locales/", $code, "/settings.json"))
            }
            LocaleFile::Shell => {
                include_str!(concat!("../../../locales/", $code, "/shell.json"))
            }
            LocaleFile::Startup => {
                include_str!(concat!("../../../locales/", $code, "/startup.json"))
            }
            LocaleFile::About => {
                include_str!(concat!("../../../locales/", $code, "/about.json"))
            }
        }
    };
}

fn raw_json(lang: ResolvedLanguage, file: LocaleFile) -> &'static str {
    match lang {
        ResolvedLanguage::ZhCn => locale_files_for_lang!("zh-CN", file),
        ResolvedLanguage::ZhTw => locale_files_for_lang!("zh-TW", file),
        ResolvedLanguage::En => locale_files_for_lang!("en", file),
        ResolvedLanguage::Es => locale_files_for_lang!("es", file),
        ResolvedLanguage::De => locale_files_for_lang!("de", file),
        ResolvedLanguage::Ja => locale_files_for_lang!("ja", file),
        ResolvedLanguage::Ko => locale_files_for_lang!("ko", file),
        ResolvedLanguage::Fr => locale_files_for_lang!("fr", file),
        ResolvedLanguage::Ru => locale_files_for_lang!("ru", file),
        ResolvedLanguage::Tr => locale_files_for_lang!("tr", file),
        ResolvedLanguage::PtBr => locale_files_for_lang!("pt-BR", file),
        ResolvedLanguage::He => locale_files_for_lang!("he", file),
        ResolvedLanguage::Uk => locale_files_for_lang!("uk", file),
    }
}

static ACTIVE_LANG: AtomicU8 = AtomicU8::new(ResolvedLanguage::ZhCn as u8);
static CACHE: [[OnceLock<serde_json::Value>; 14]; 13] =
    [const { [const { OnceLock::new() }; 14] }; 13];

fn matches_lang_prefix(normalized: &str, prefix: &str) -> bool {
    normalized == prefix
        || (normalized.starts_with(prefix)
            && normalized.as_bytes().get(prefix.len()) == Some(&b'-'))
}

/// Parse a POSIX/BCP-47 locale tag into a supported `ResolvedLanguage`.
pub fn parse_locale_tag(raw: &str) -> Option<ResolvedLanguage> {
    let base = raw.trim().split(['.', '@']).next()?.trim();
    if base.is_empty() {
        return None;
    }
    let normalized = base.replace('_', "-").to_ascii_lowercase();
    if normalized == "c" || normalized == "posix" {
        return None;
    }

    if normalized == "zh-tw"
        || normalized == "zh-hk"
        || normalized == "zh-mo"
        || normalized.starts_with("zh-hant")
    {
        return Some(ResolvedLanguage::ZhTw);
    }
    if normalized == "zh"
        || normalized == "zh-cn"
        || normalized == "zh-sg"
        || normalized.starts_with("zh-hans")
    {
        return Some(ResolvedLanguage::ZhCn);
    }

    if matches_lang_prefix(&normalized, "en") {
        Some(ResolvedLanguage::En)
    } else if matches_lang_prefix(&normalized, "es") {
        Some(ResolvedLanguage::Es)
    } else if matches_lang_prefix(&normalized, "de") {
        Some(ResolvedLanguage::De)
    } else if matches_lang_prefix(&normalized, "ja") {
        Some(ResolvedLanguage::Ja)
    } else if matches_lang_prefix(&normalized, "ko") {
        Some(ResolvedLanguage::Ko)
    } else if matches_lang_prefix(&normalized, "fr") {
        Some(ResolvedLanguage::Fr)
    } else if matches_lang_prefix(&normalized, "ru") {
        Some(ResolvedLanguage::Ru)
    } else if matches_lang_prefix(&normalized, "tr") {
        Some(ResolvedLanguage::Tr)
    } else if matches_lang_prefix(&normalized, "pt") {
        Some(ResolvedLanguage::PtBr)
    } else if matches_lang_prefix(&normalized, "he") || matches_lang_prefix(&normalized, "iw") {
        Some(ResolvedLanguage::He)
    } else if matches_lang_prefix(&normalized, "uk") {
        Some(ResolvedLanguage::Uk)
    } else {
        None
    }
}

/// Resolve the system language from explicit locale environment variable values.
pub fn resolve_system_language_from(
    lc_all: Option<&str>,
    lc_messages: Option<&str>,
    lang: Option<&str>,
    language: Option<&str>,
) -> ResolvedLanguage {
    for candidate in [lc_all, lc_messages, lang].into_iter().flatten() {
        if let Some(resolved) = parse_locale_tag(candidate) {
            return resolved;
        }
    }
    if let Some(language_list) = language {
        for entry in language_list.split(':') {
            if let Some(resolved) = parse_locale_tag(entry) {
                return resolved;
            }
        }
    }
    ResolvedLanguage::En
}

/// Resolve the active system language from `LC_ALL`, `LC_MESSAGES`, `LANG`, and `LANGUAGE`.
pub fn resolve_system_language() -> ResolvedLanguage {
    let lc_all = std::env::var("LC_ALL").ok();
    let lc_messages = std::env::var("LC_MESSAGES").ok();
    let lang = std::env::var("LANG").ok();
    let language = std::env::var("LANGUAGE").ok();
    resolve_system_language_from(
        lc_all.as_deref(),
        lc_messages.as_deref(),
        lang.as_deref(),
        language.as_deref(),
    )
}

/// Resolve a `Language` setting into a concrete `ResolvedLanguage`.
pub fn resolve_language(lang: Language) -> ResolvedLanguage {
    match lang {
        Language::System => resolve_system_language(),
        Language::ZhCn => ResolvedLanguage::ZhCn,
        Language::ZhTw => ResolvedLanguage::ZhTw,
        Language::En => ResolvedLanguage::En,
        Language::Es => ResolvedLanguage::Es,
        Language::De => ResolvedLanguage::De,
        Language::Ja => ResolvedLanguage::Ja,
        Language::Ko => ResolvedLanguage::Ko,
        Language::Fr => ResolvedLanguage::Fr,
        Language::Ru => ResolvedLanguage::Ru,
        Language::Tr => ResolvedLanguage::Tr,
        Language::PtBr => ResolvedLanguage::PtBr,
        Language::He => ResolvedLanguage::He,
        Language::Uk => ResolvedLanguage::Uk,
    }
}

/// Set the process-wide active UI language and return its resolved variant.
pub fn set_language(lang: Language) -> ResolvedLanguage {
    let resolved = resolve_language(lang);
    ACTIVE_LANG.store(resolved as u8, Ordering::Release);
    resolved
}

/// Return the currently active resolved UI language.
pub fn current_language() -> ResolvedLanguage {
    ResolvedLanguage::from_u8(ACTIVE_LANG.load(Ordering::Acquire))
}

/// Return the lazily parsed JSON bundle for a specific language and file.
pub fn value_for(lang: ResolvedLanguage, file: LocaleFile) -> &'static serde_json::Value {
    CACHE[lang as usize][file as usize].get_or_init(|| {
        serde_json::from_str(raw_json(lang, file)).expect("embedded locale JSON must be valid")
    })
}

/// Return the lazily parsed JSON bundle for the active language and `file`.
pub fn value(file: LocaleFile) -> &'static serde_json::Value {
    value_for(current_language(), file)
}

/// Look up a top-level string key in `file`, falling back to `En`, `ZhCn`, and `"—"`.
pub fn get_str(file: LocaleFile, key: &str) -> &'static str {
    let lang = current_language();
    if let Some(s) = value_for(lang, file).get(key).and_then(|v| v.as_str()) {
        return s;
    }
    if lang != ResolvedLanguage::En
        && let Some(s) = value_for(ResolvedLanguage::En, file)
            .get(key)
            .and_then(|v| v.as_str())
    {
        return s;
    }
    if lang != ResolvedLanguage::ZhCn
        && let Some(s) = value_for(ResolvedLanguage::ZhCn, file)
            .get(key)
            .and_then(|v| v.as_str())
    {
        return s;
    }
    "—"
}

/// Look up a top-level translation string in `settings.json` for the active language.
pub fn settings_tr(key: &str) -> &'static str {
    get_str(LocaleFile::Settings, key)
}

/// Look up a top-level translation string in `components.json` for the active language.
pub fn components_tr(key: &str) -> &'static str {
    get_str(LocaleFile::Components, key)
}

#[cfg(test)]
pub(crate) static TEST_LANG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    struct ActiveLangGuard(u8);

    impl ActiveLangGuard {
        fn capture() -> Self {
            Self(ACTIVE_LANG.load(Ordering::Acquire))
        }
    }

    impl Drop for ActiveLangGuard {
        fn drop(&mut self) {
            ACTIVE_LANG.store(self.0, Ordering::Release);
        }
    }

    fn extract_placeholders(s: &str) -> BTreeSet<String> {
        let mut placeholders = BTreeSet::new();
        let mut rest = s;
        while let Some(start) = rest.find('{') {
            let after_open = &rest[start + 1..];
            if let Some(end) = after_open.find('}') {
                placeholders.insert(after_open[..end].to_owned());
                rest = &after_open[end + 1..];
            } else {
                break;
            }
        }
        placeholders
    }

    fn assert_schema_parity(
        lang: ResolvedLanguage,
        file: LocaleFile,
        path: &str,
        base: &serde_json::Value,
        target: &serde_json::Value,
    ) {
        let code = lang.code();
        let fname = file.filename();
        match (base, target) {
            (serde_json::Value::Object(base_map), serde_json::Value::Object(target_map)) => {
                let base_keys: BTreeSet<&str> = base_map.keys().map(String::as_str).collect();
                let target_keys: BTreeSet<&str> = target_map.keys().map(String::as_str).collect();
                assert_eq!(
                    target_keys, base_keys,
                    "[{code}/{fname}] key mismatch at `{path}`"
                );
                for (k, base_val) in base_map {
                    let child_path = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    let target_val = &target_map[k];
                    assert_schema_parity(lang, file, &child_path, base_val, target_val);
                }
            }
            (serde_json::Value::String(base_str), serde_json::Value::String(target_str)) => {
                assert!(
                    !target_str.trim().is_empty(),
                    "[{code}/{fname}] empty string at `{path}`"
                );
                let base_ph = extract_placeholders(base_str);
                let target_ph = extract_placeholders(target_str);
                assert_eq!(
                    target_ph, base_ph,
                    "[{code}/{fname}] placeholder mismatch at `{path}`: expected {base_ph:?}, got {target_ph:?}"
                );
            }
            (serde_json::Value::Array(base_arr), serde_json::Value::Array(target_arr)) => {
                assert_eq!(
                    target_arr.len(),
                    base_arr.len(),
                    "[{code}/{fname}] array length mismatch at `{path}`"
                );
                for (idx, (b, t)) in base_arr.iter().zip(target_arr.iter()).enumerate() {
                    let child_path = format!("{path}[{idx}]");
                    assert_schema_parity(lang, file, &child_path, b, t);
                }
            }
            (serde_json::Value::Bool(_), serde_json::Value::Bool(_))
            | (serde_json::Value::Number(_), serde_json::Value::Number(_))
            | (serde_json::Value::Null, serde_json::Value::Null) => {}
            _ => panic!(
                "[{code}/{fname}] value type mismatch at `{path}`: base={base:?}, target={target:?}"
            ),
        }
    }

    #[test]
    fn parse_locale_tag_handles_all_locales_and_variants() {
        assert_eq!(parse_locale_tag(""), None);
        assert_eq!(parse_locale_tag("   "), None);
        assert_eq!(parse_locale_tag("C"), None);
        assert_eq!(parse_locale_tag("c"), None);
        assert_eq!(parse_locale_tag("POSIX"), None);
        assert_eq!(parse_locale_tag("C.UTF-8"), None);
        assert_eq!(parse_locale_tag("xx_YY.UTF-8"), None);

        assert_eq!(parse_locale_tag("zh"), Some(ResolvedLanguage::ZhCn));
        assert_eq!(parse_locale_tag("zh_CN"), Some(ResolvedLanguage::ZhCn));
        assert_eq!(
            parse_locale_tag("zh-CN.UTF-8"),
            Some(ResolvedLanguage::ZhCn)
        );
        assert_eq!(parse_locale_tag("zh_SG"), Some(ResolvedLanguage::ZhCn));
        assert_eq!(parse_locale_tag("zh-Hans"), Some(ResolvedLanguage::ZhCn));
        assert_eq!(parse_locale_tag("zh-Hans-CN"), Some(ResolvedLanguage::ZhCn));

        assert_eq!(parse_locale_tag("zh_TW"), Some(ResolvedLanguage::ZhTw));
        assert_eq!(
            parse_locale_tag("zh-TW.UTF-8"),
            Some(ResolvedLanguage::ZhTw)
        );
        assert_eq!(parse_locale_tag("zh_HK"), Some(ResolvedLanguage::ZhTw));
        assert_eq!(parse_locale_tag("zh_MO"), Some(ResolvedLanguage::ZhTw));
        assert_eq!(parse_locale_tag("zh-Hant"), Some(ResolvedLanguage::ZhTw));
        assert_eq!(parse_locale_tag("zh_Hant_HK"), Some(ResolvedLanguage::ZhTw));

        assert_eq!(parse_locale_tag("en"), Some(ResolvedLanguage::En));
        assert_eq!(parse_locale_tag("en_US.UTF-8"), Some(ResolvedLanguage::En));
        assert_eq!(parse_locale_tag("en-GB"), Some(ResolvedLanguage::En));
        assert_eq!(parse_locale_tag("es_ES.UTF-8"), Some(ResolvedLanguage::Es));
        assert_eq!(parse_locale_tag("es-419"), Some(ResolvedLanguage::Es));
        assert_eq!(
            parse_locale_tag("de_DE.UTF-8@euro"),
            Some(ResolvedLanguage::De)
        );
        assert_eq!(parse_locale_tag("de_AT@euro"), Some(ResolvedLanguage::De));
        assert_eq!(parse_locale_tag("ja_JP.UTF-8"), Some(ResolvedLanguage::Ja));
        assert_eq!(parse_locale_tag("ko_KR.UTF-8"), Some(ResolvedLanguage::Ko));
        assert_eq!(parse_locale_tag("fr_FR.UTF-8"), Some(ResolvedLanguage::Fr));
        assert_eq!(parse_locale_tag("fr-CA"), Some(ResolvedLanguage::Fr));
        assert_eq!(parse_locale_tag("ru_RU.UTF-8"), Some(ResolvedLanguage::Ru));
        assert_eq!(parse_locale_tag("tr_TR.UTF-8"), Some(ResolvedLanguage::Tr));
        assert_eq!(
            parse_locale_tag("pt_BR.UTF-8"),
            Some(ResolvedLanguage::PtBr)
        );
        assert_eq!(parse_locale_tag("pt-PT"), Some(ResolvedLanguage::PtBr));
        assert_eq!(parse_locale_tag("pt"), Some(ResolvedLanguage::PtBr));
        assert_eq!(parse_locale_tag("he_IL.UTF-8"), Some(ResolvedLanguage::He));
        assert_eq!(parse_locale_tag("iw_IL"), Some(ResolvedLanguage::He));
        assert_eq!(parse_locale_tag("iw"), Some(ResolvedLanguage::He));
        assert_eq!(parse_locale_tag("uk_UA.UTF-8"), Some(ResolvedLanguage::Uk));
    }

    #[test]
    fn resolve_system_language_precedence() {
        assert_eq!(
            resolve_system_language_from(
                Some("ja_JP.UTF-8"),
                Some("fr_FR.UTF-8"),
                Some("de_DE.UTF-8"),
                Some("es:ko"),
            ),
            ResolvedLanguage::Ja
        );
        assert_eq!(
            resolve_system_language_from(
                Some("C"),
                Some("fr_FR.UTF-8"),
                Some("de_DE.UTF-8"),
                Some("es:ko"),
            ),
            ResolvedLanguage::Fr
        );
        assert_eq!(
            resolve_system_language_from(None, Some(""), Some("de_DE.UTF-8@euro"), Some("es:ko"),),
            ResolvedLanguage::De
        );
        assert_eq!(
            resolve_system_language_from(
                None,
                Some("POSIX"),
                Some("C.UTF-8"),
                Some(":xx_YY:C:pt_BR:en"),
            ),
            ResolvedLanguage::PtBr
        );
        assert_eq!(
            resolve_system_language_from(None, None, None, Some("xx:yy")),
            ResolvedLanguage::En
        );
        assert_eq!(
            resolve_system_language_from(None, None, None, None),
            ResolvedLanguage::En
        );

        assert_eq!(resolve_language(Language::ZhTw), ResolvedLanguage::ZhTw);
        assert_eq!(resolve_language(Language::Uk), ResolvedLanguage::Uk);
    }

    #[test]
    fn all_13_locales_have_complete_key_and_placeholder_parity_with_zh_cn() {
        for file in LocaleFile::ALL {
            let base = value_for(ResolvedLanguage::ZhCn, file);
            for lang in ResolvedLanguage::ALL {
                let target = value_for(lang, file);
                assert_schema_parity(lang, file, "", base, target);
            }
        }
    }

    #[test]
    fn runtime_language_switch_updates_tr() {
        let _lock = TEST_LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = ActiveLangGuard::capture();

        assert_eq!(set_language(Language::ZhCn), ResolvedLanguage::ZhCn);
        assert_eq!(current_language(), ResolvedLanguage::ZhCn);
        assert_eq!(crate::settings::tr("interfaceLanguage"), "界面语言");
        assert_eq!(crate::components::tr("title"), "组件");

        assert_eq!(set_language(Language::En), ResolvedLanguage::En);
        assert_eq!(current_language(), ResolvedLanguage::En);
        assert_eq!(
            crate::settings::tr("interfaceLanguage"),
            "Interface language"
        );
        assert_eq!(crate::components::tr("title"), "Components");

        assert_eq!(set_language(Language::Ja), ResolvedLanguage::Ja);
        assert_eq!(current_language(), ResolvedLanguage::Ja);
        assert_ne!(crate::settings::tr("interfaceLanguage"), "—");
        assert_ne!(
            crate::settings::tr("interfaceLanguage"),
            "Interface language"
        );
    }
}
