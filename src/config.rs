use openidea_plugin::host;

use crate::time::DateFormat;

pub const KEY_OVERRIDE_ENABLED: &str = "override.enabled";
pub const KEY_OVERRIDE_MODE: &str = "override.displayMode";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Zh,
    Auto,
    En,
}

impl Language {
    pub fn from_str(s: &str) -> Self {
        match s {
            "auto" => Self::Auto,
            "en" => Self::En,
            _ => Self::Zh,
        }
    }

    pub fn is_zh(self) -> bool {
        match self {
            Self::Zh => true,
            Self::En => false,
            Self::Auto => host::locale().to_ascii_lowercase().starts_with("zh"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayMode {
    CurrentLine,
    AllLines,
}

impl DisplayMode {
    pub fn from_str(s: &str) -> Self {
        match s {
            "all-lines" => Self::AllLines,
            _ => Self::CurrentLine,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::CurrentLine => "current-line",
            Self::AllLines => "all-lines",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::CurrentLine => Self::AllLines,
            Self::AllLines => Self::CurrentLine,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub show_hover: bool,
    pub language: Language,
    pub display_mode: DisplayMode,
    pub date_format: DateFormat,
    pub timezone_offset_hours: i32,
    pub show_hash: bool,
    pub show_summary: bool,
    pub max_summary_length: usize,
    pub show_uncommitted: bool,
    pub uncommitted_text: String,
    pub max_lines_in_all_mode: usize,
}

impl Config {
    pub fn load() -> Self {
        let enabled_override = host::storage::get(KEY_OVERRIDE_ENABLED)
            .ok()
            .flatten()
            .and_then(|v| v.parse::<bool>().ok());
        let enabled = enabled_override
            .or_else(|| host::setting_bool("enabled"))
            .unwrap_or(true);

        let show_hover = host::setting_bool("showHover").unwrap_or(true);

        let language = host::setting_string("language")
            .map(|s| Language::from_str(&s))
            .unwrap_or(Language::Zh);
        let is_zh = language.is_zh();

        let mode_override = host::storage::get(KEY_OVERRIDE_MODE)
            .ok()
            .flatten()
            .map(|v| DisplayMode::from_str(&v));
        let display_mode = mode_override
            .or_else(|| host::setting_string("displayMode").map(|s| DisplayMode::from_str(&s)))
            .unwrap_or(DisplayMode::CurrentLine);

        let date_format = host::setting_string("dateFormat")
            .map(|s| DateFormat::from_str(&s))
            .unwrap_or(DateFormat::Relative);

        let timezone_offset_hours = host::setting_number("timezoneOffset")
            .map(|n| (n.round() as i32).clamp(-12, 14))
            .unwrap_or(8);

        let show_hash = host::setting_bool("showHash").unwrap_or(false);
        let show_summary = host::setting_bool("showSummary").unwrap_or(true);
        let max_summary_length = host::setting_number("maxSummaryLength")
            .map(|n| (n.round() as usize).clamp(10, 200))
            .unwrap_or(50);

        let show_uncommitted = host::setting_bool("showUncommitted").unwrap_or(true);
        let uncommitted_text = host::setting_string("uncommittedText")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                if is_zh {
                    "未提交".to_string()
                } else {
                    "Not Committed Yet".to_string()
                }
            });

        let max_lines_in_all_mode = host::setting_number("maxLinesInAllMode")
            .map(|n| (n.round() as usize).clamp(100, 10_000))
            .unwrap_or(2000);

        Self {
            enabled,
            show_hover,
            language,
            display_mode,
            date_format,
            timezone_offset_hours,
            show_hash,
            show_summary,
            max_summary_length,
            show_uncommitted,
            uncommitted_text,
            max_lines_in_all_mode,
        }
    }

    pub fn is_zh(&self) -> bool {
        self.language.is_zh()
    }

    pub fn tz_offset_secs(&self) -> i64 {
        (self.timezone_offset_hours as i64) * 3_600
    }

    pub fn set_enabled_override(enabled: bool) {
        let _ = host::storage::set(KEY_OVERRIDE_ENABLED, if enabled { "true" } else { "false" });
    }

    pub fn set_mode_override(mode: DisplayMode) {
        let _ = host::storage::set(KEY_OVERRIDE_MODE, mode.as_str());
    }

    pub fn clear_overrides_for_changed_keys(keys: &[String]) {
        for key in keys {
            match key.as_str() {
                "enabled" => {
                    let _ = host::storage::delete(KEY_OVERRIDE_ENABLED);
                }
                "displayMode" => {
                    let _ = host::storage::delete(KEY_OVERRIDE_MODE);
                }
                _ => {}
            }
        }
    }
}
