//! Shared settings commands for desktop shells.
use crate::{
    model::Provider,
    settings::{AppSettings, BubblePercentMode, DisplayMode, UiLanguage},
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum Change {
    Display(DisplayMode),
    Percent(BubblePercentMode),
    Refresh(u64),
    Language(UiLanguage),
    Snap(bool),
    Autostart(bool),
    Compat(bool),
    Visible { provider: Provider, visible: bool },
    Label { provider: Provider, label: String },
    Color { provider: Provider, color: String },
    Order(Vec<Provider>),
}
impl Change {
    /// Validate against the active view so offline tools cannot count as visible.
    pub fn validate(&self, settings: &AppSettings) -> Result<(), String> {
        if let Self::Visible {
            provider,
            visible: false,
        } = self
            && settings.bubble_visible_providers.as_slice() == [*provider]
        {
            return Err(crate::i18n::I18n::new(settings.ui_language).t("config.keepOne"));
        }
        Ok(())
    }

    pub fn apply(&self, settings: &mut AppSettings) {
        match self {
            Self::Display(v) => settings.display_mode = *v,
            Self::Percent(v) => settings.bubble_percent_mode = *v,
            Self::Refresh(v) => settings.refresh_minutes = *v,
            Self::Language(v) => settings.ui_language = *v,
            Self::Snap(v) => settings.bubble_snap_enabled = *v,
            Self::Autostart(v) => settings.autostart = *v,
            Self::Compat(v) => settings.cursor_compat_enabled = *v,
            Self::Visible { provider, visible } => {
                let list = &mut settings.bubble_visible_providers;
                if !visible {
                    list.retain(|id| id != provider);
                } else if settings.bubble_provider_order.contains(provider)
                    && !list.contains(provider)
                {
                    list.push(*provider);
                }
            }
            Self::Order(order) => {
                // The UI only knows about the current scan. Keep the slots of absent tools.
                let saved = &mut settings.bubble_provider_order;
                if order
                    .iter()
                    .enumerate()
                    .any(|(i, p)| !saved.contains(p) || order[..i].contains(p))
                {
                    return;
                }
                for (slot, provider) in saved.iter_mut().filter(|p| order.contains(p)).zip(order) {
                    *slot = *provider;
                }
            }
            Self::Label { provider, label } => {
                *match provider {
                    Provider::Cursor => &mut settings.cursor_bubble_label,
                    Provider::Codex => &mut settings.codex_bubble_label,
                    Provider::Claude => &mut settings.claude_bubble_label,
                    Provider::Agy => &mut settings.agy_bubble_label,
                } = label.clone()
            }
            Self::Color { provider, color } => {
                *match provider {
                    Provider::Cursor => &mut settings.cursor_bubble_color,
                    Provider::Codex => &mut settings.codex_bubble_color,
                    Provider::Claude => &mut settings.claude_bubble_color,
                    Provider::Agy => &mut settings.agy_bubble_color,
                } = color.clone()
            }
        }
    }
}
