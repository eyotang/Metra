use std::{
    fs,
    path::{Path, PathBuf},
};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::model::Provider;

pub const REFRESH_INTERVALS: [u64; 5] = [1, 5, 15, 30, 60];
pub const DEFAULT_CURSOR_BUBBLE_COLOR: &str = "#9c83ff";
pub const DEFAULT_CODEX_BUBBLE_COLOR: &str = "#4bd8c0";
pub const DEFAULT_CLAUDE_BUBBLE_COLOR: &str = "#e99068";
pub const DEFAULT_AGY_BUBBLE_COLOR: &str = "#7698ee";
pub const BUBBLE_COLOR_PALETTE: [&str; 55] = [
    "#ff6b6b", "#e99068", "#ffc21a", "#91b800", "#34b84a", "#4bd8c0", "#2da9dc", "#7698ee",
    "#d86bb3", "#9c83ff", "#949aa4", "#ffe0df", "#ffe3c7", "#fff0c2", "#e4f3ad", "#cceecd",
    "#c5f0eb", "#caebf7", "#dce6fb", "#f4d9e9", "#e8def9", "#e8eaed", "#ffb5b0", "#ffc98f",
    "#ffe08a", "#c9e45f", "#92da96", "#72d8cc", "#80d1ed", "#b4c8f6", "#efb2d7", "#d2bdf2",
    "#cbd0d6", "#ef4e48", "#eb6f17", "#dfa20a", "#749900", "#2fa43d", "#119b88", "#158eb9",
    "#487bea", "#c23f91", "#8752df", "#656c76", "#cf332d", "#a84d08", "#8f6508", "#496600",
    "#208c2b", "#087164", "#0b6787", "#2456d9", "#98246e", "#6d2bd1", "#3f454d",
];
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BubblePercentMode {
    Used,
    #[default]
    Remaining,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DisplayMode {
    #[default]
    Bubble,
    StatusBar,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum UiLanguage {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "ko")]
    Ko,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "de")]
    De,
    #[serde(rename = "ru")]
    Ru,
}

impl<'de> Deserialize<'de> for UiLanguage {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        let normalized = value
            .as_str()
            .unwrap_or_default()
            .trim()
            .replace('_', "-")
            .to_ascii_lowercase();
        Ok(match normalized.as_str() {
            "zh-cn" => Self::ZhCn,
            "en" => Self::En,
            "ja" => Self::Ja,
            "ko" => Self::Ko,
            "fr" => Self::Fr,
            "de" => Self::De,
            "ru" => Self::Ru,
            _ => Self::System,
        })
    }
}

impl UiLanguage {
    pub fn explicit_locale(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::ZhCn => Some("zh-CN"),
            Self::En => Some("en"),
            Self::Ja => Some("ja"),
            Self::Ko => Some("ko"),
            Self::Fr => Some("fr"),
            Self::De => Some("de"),
            Self::Ru => Some("ru"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub display_mode: DisplayMode,
    pub refresh_minutes: u64,
    pub autostart: bool,
    pub cursor_compat_enabled: bool,
    pub bubble_snap_enabled: bool,
    pub bubble_percent_mode: BubblePercentMode,
    pub ui_language: UiLanguage,
    pub bubble_position: Option<SavedPosition>,
    pub bubble_position_version: u8,
    /// All previously imported tools, including ones that are temporarily absent.
    pub bubble_provider_order: Vec<Provider>,
    /// Display choices for imported tools, including ones that are temporarily absent.
    pub bubble_visible_providers: Vec<Provider>,
    /// Before v1, only Cursor, Codex and Claude could be hidden.
    #[serde(default)]
    pub bubble_visibility_version: u8,
    pub cursor_bubble_label: String,
    pub codex_bubble_label: String,
    pub claude_bubble_label: String,
    pub agy_bubble_label: String,
    pub cursor_bubble_color: String,
    pub codex_bubble_color: String,
    pub claude_bubble_color: String,
    pub agy_bubble_color: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            display_mode: DisplayMode::Bubble,
            refresh_minutes: 5,
            autostart: false,
            cursor_compat_enabled: false,
            bubble_snap_enabled: true,
            bubble_percent_mode: BubblePercentMode::Remaining,
            ui_language: UiLanguage::System,
            bubble_position: None,
            bubble_position_version: 0,
            bubble_provider_order: Vec::new(),
            bubble_visible_providers: Vec::new(),
            bubble_visibility_version: 1,
            cursor_bubble_label: "C".into(),
            codex_bubble_label: "X".into(),
            claude_bubble_label: "A".into(),
            agy_bubble_label: "G".into(),
            cursor_bubble_color: DEFAULT_CURSOR_BUBBLE_COLOR.into(),
            codex_bubble_color: DEFAULT_CODEX_BUBBLE_COLOR.into(),
            claude_bubble_color: DEFAULT_CLAUDE_BUBBLE_COLOR.into(),
            agy_bubble_color: DEFAULT_AGY_BUBBLE_COLOR.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppSettings, UiLanguage};

    #[test]
    fn old_settings_default_to_system_language() {
        let settings: AppSettings = serde_json::from_str(r#"{"refreshMinutes":30}"#).unwrap();
        assert_eq!(settings.refresh_minutes, 30);
        assert_eq!(settings.ui_language, UiLanguage::System);
    }

    #[test]
    fn unknown_language_only_falls_back_to_system() {
        let settings: AppSettings = serde_json::from_str(
            r#"{"refreshMinutes":15,"bubbleSnapEnabled":true,"uiLanguage":"es"}"#,
        )
        .unwrap();
        assert_eq!(settings.refresh_minutes, 15);
        assert!(settings.bubble_snap_enabled);
        assert_eq!(settings.ui_language, UiLanguage::System);

        let non_string: AppSettings = serde_json::from_str(
            r#"{"refreshMinutes":15,"bubbleSnapEnabled":true,"uiLanguage":42}"#,
        )
        .unwrap();
        assert_eq!(non_string.refresh_minutes, 15);
        assert!(non_string.bubble_snap_enabled);
        assert_eq!(non_string.ui_language, UiLanguage::System);
    }

    #[test]
    fn every_language_preference_round_trips() {
        for language in [
            UiLanguage::System,
            UiLanguage::ZhCn,
            UiLanguage::En,
            UiLanguage::Ja,
            UiLanguage::Ko,
            UiLanguage::Fr,
            UiLanguage::De,
            UiLanguage::Ru,
        ] {
            let settings = AppSettings {
                ui_language: language,
                ..AppSettings::default()
            };
            let json = serde_json::to_string(&settings).unwrap();
            let decoded: AppSettings = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded.ui_language, language);
        }
    }
}

impl AppSettings {
    pub fn bubble_style(&self, provider: Provider) -> (&str, &str) {
        match provider {
            Provider::Cursor => (&self.cursor_bubble_label, &self.cursor_bubble_color),
            Provider::Codex => (&self.codex_bubble_label, &self.codex_bubble_color),
            Provider::Claude => (&self.claude_bubble_label, &self.claude_bubble_color),
            Provider::Agy => (&self.agy_bubble_label, &self.agy_bubble_color),
        }
    }

    pub fn import_providers(&mut self, providers: &[Provider]) -> bool {
        let previous = self.bubble_provider_order.len();
        for &provider in providers {
            if !self.bubble_provider_order.contains(&provider) {
                self.bubble_provider_order.push(provider);
                if !self.bubble_visible_providers.contains(&provider) {
                    self.bubble_visible_providers.push(provider);
                }
            }
        }
        self.bubble_provider_order.len() != previous
    }

    /// Filter only the view. A sign-out must never erase an imported tool's choices.
    pub fn retain_active(&mut self, active: &[Provider]) {
        self.import_providers(active);
        self.bubble_provider_order.retain(|id| active.contains(id));
        self.bubble_visible_providers
            .retain(|id| active.contains(id));
    }

    pub fn normalized(mut self) -> Self {
        if !REFRESH_INTERVALS.contains(&self.refresh_minutes) {
            self.refresh_minutes = 5;
        }
        for list in [
            &mut self.bubble_provider_order,
            &mut self.bubble_visible_providers,
        ] {
            let mut seen = Vec::new();
            for id in list.iter().copied() {
                if !seen.contains(&id) {
                    seen.push(id);
                }
            }
            *list = seen;
        }
        if self.bubble_visible_providers.is_empty() {
            // v0.6.11 omitted this field for new profiles.
            self.bubble_visible_providers
                .clone_from(&self.bubble_provider_order);
        } else if self.bubble_visibility_version == 0
            && self.bubble_provider_order.contains(&Provider::Agy)
            && !self.bubble_visible_providers.contains(&Provider::Agy)
        {
            // v0.6.11 could import agy without extending an older visibility list.
            self.bubble_visible_providers.push(Provider::Agy);
        }
        self.bubble_visibility_version = 1;
        self.cursor_bubble_label = normalize_bubble_label(&self.cursor_bubble_label, "C");
        self.codex_bubble_label = normalize_bubble_label(&self.codex_bubble_label, "X");
        self.claude_bubble_label = normalize_bubble_label(&self.claude_bubble_label, "A");
        self.agy_bubble_label = normalize_bubble_label(&self.agy_bubble_label, "G");
        self.cursor_bubble_color =
            normalize_bubble_color(&self.cursor_bubble_color, DEFAULT_CURSOR_BUBBLE_COLOR);
        self.codex_bubble_color =
            normalize_bubble_color(&self.codex_bubble_color, DEFAULT_CODEX_BUBBLE_COLOR);
        self.claude_bubble_color =
            normalize_bubble_color(&self.claude_bubble_color, DEFAULT_CLAUDE_BUBBLE_COLOR);
        self.agy_bubble_color =
            normalize_bubble_color(&self.agy_bubble_color, DEFAULT_AGY_BUBBLE_COLOR);
        self
    }
}

fn normalize_bubble_label(value: &str, fallback: &str) -> String {
    let value = value.trim().chars().take(3).collect::<String>();
    if value.is_empty() {
        fallback.into()
    } else {
        value
    }
}

fn normalize_bubble_color(value: &str, fallback: &str) -> String {
    let value = value.trim().to_ascii_lowercase();
    if BUBBLE_COLOR_PALETTE.contains(&value.as_str()) {
        value
    } else {
        fallback.into()
    }
}

pub fn config_dir() -> Result<PathBuf, String> {
    std::env::var_os("METRA_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| dirs::config_dir().map(|directory| directory.join("dev.metra.desktop")))
        .ok_or_else(|| "Configuration directory is unavailable".into())
}

#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> AppSettings {
        if let Ok(Some(raw)) = self.open_database().and_then(|db| Self::read_json(&db)) {
            // A malformed or newer database row must not be replaced by a legacy file.
            return serde_json::from_str::<AppSettings>(&raw)
                .unwrap_or_default()
                .normalized();
        }

        let legacy_settings = fs::read_to_string(self.legacy_json_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok())
            .map(AppSettings::normalized);
        if let Some(settings) = legacy_settings {
            let _ = self.save(&settings);
            return settings;
        }

        AppSettings::default()
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), String> {
        let connection = self.open_database()?;
        let json = serde_json::to_string(&settings.clone().normalized())
            .map_err(|_| "无法序列化配置".to_string())?;
        Self::write_json(&connection, &json)
    }

    /// The desktop and headless widget may discover the same tool concurrently.
    /// Merge the provider lists into the latest row, preserving unrelated fields.
    pub(crate) fn import_detected(
        &self,
        current: &AppSettings,
        found: &[Provider],
    ) -> Result<AppSettings, String> {
        let mut connection = self.open_database()?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| "无法锁定配置数据库".to_string())?;
        let mut json: serde_json::Value = match Self::read_json(&tx)? {
            Some(raw) => serde_json::from_str(&raw),
            None => serde_json::to_value(current),
        }
        .map_err(|_| "无法读取配置".to_string())?;
        if !json.is_object() {
            return Err("无法读取配置".into());
        }
        let mut settings = serde_json::from_value::<AppSettings>(json.clone())
            .map_err(|_| "无法读取配置".to_string())?
            .normalized();
        if settings.import_providers(found) {
            json["bubbleProviderOrder"] = serde_json::json!(settings.bubble_provider_order);
            json["bubbleVisibleProviders"] = serde_json::json!(settings.bubble_visible_providers);
            json["bubbleVisibilityVersion"] = settings.bubble_visibility_version.into();
            Self::write_json(&tx, &json.to_string())?;
        }
        tx.commit().map_err(|_| "无法保存配置".to_string())?;
        Ok(settings)
    }

    fn write_json(connection: &Connection, json: &str) -> Result<(), String> {
        connection
            .execute(
                "INSERT INTO app_settings (id, settings_json) VALUES (1, ?1)\n                 ON CONFLICT(id) DO UPDATE SET settings_json = excluded.settings_json",
                params![json],
            )
            .map_err(|_| "无法保存配置".to_string())?;
        Ok(())
    }

    fn legacy_json_path(&self) -> PathBuf {
        self.path.with_file_name("settings.json")
    }

    fn open_database(&self) -> Result<Connection, String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|_| "无法创建配置目录".to_string())?;
        }
        let connection =
            Connection::open(&self.path).map_err(|_| "无法打开配置数据库".to_string())?;
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS app_settings (\n                    id INTEGER PRIMARY KEY CHECK (id = 1),\n                    settings_json TEXT NOT NULL\n                );",
            )
            .map_err(|_| "无法初始化配置数据库".to_string())?;
        Ok(connection)
    }

    fn read_json(connection: &Connection) -> Result<Option<String>, String> {
        connection
            .query_row(
                "SELECT settings_json FROM app_settings WHERE id = 1",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|_| "无法读取配置数据库".to_string())
    }
}
