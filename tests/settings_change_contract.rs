use metra_lib::{
    model::Provider,
    settings::{AppSettings, SettingsStore},
    settings_change::Change,
};

#[test]
fn sorting_preserves_absent_profiles_and_cannot_import_or_remove_tools() {
    use Provider::*;
    let mut settings = AppSettings {
        bubble_provider_order: vec![Codex, Claude, Agy],
        ..Default::default()
    };
    Change::Order(vec![Agy, Codex]).apply(&mut settings);
    assert_eq!(settings.bubble_provider_order, [Agy, Claude, Codex]);
    for invalid in [vec![Cursor, Codex], vec![Codex, Codex], vec![]] {
        Change::Order(invalid).apply(&mut settings);
        assert_eq!(settings.bubble_provider_order, [Agy, Claude, Codex]);
    }
}

#[test]
fn visibility_is_independent_of_order_and_cannot_hide_the_last_visible_tool() {
    use Provider::*;
    let mut settings = AppSettings::default();
    settings.import_providers(&[Codex, Agy]);
    let hide: Change =
        serde_json::from_str(r#"{"kind":"visible","value":{"provider":"codex","visible":false}}"#)
            .unwrap();
    hide.validate(&settings).unwrap();
    hide.apply(&mut settings);
    assert_eq!(settings.bubble_provider_order, [Codex, Agy]);
    assert_eq!(settings.bubble_visible_providers, [Agy]);
    assert!(
        Change::Visible {
            provider: Agy,
            visible: false
        }
        .validate(&settings)
        .is_err()
    );
    for provider in [Codex, Codex, Claude] {
        Change::Visible {
            provider,
            visible: true,
        }
        .apply(&mut settings);
    }
    assert_eq!(settings.bubble_visible_providers, [Agy, Codex]);
}

#[test]
fn shell_commands_preserve_all_languages_and_provider_preferences_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(dir.path().join("settings.db"));
    for locale in ["system", "en", "zh-CN", "ja", "ko", "fr", "de", "ru"] {
        let mut settings = AppSettings::default();
        settings.import_providers(&Provider::ALL);
        for value in [
            serde_json::json!({"kind":"language", "value":locale}),
            serde_json::json!({"kind":"order", "value":["claude","codex","cursor"]}),
            serde_json::json!({"kind":"visible", "value":{"provider":"agy","visible":false}}),
            serde_json::json!({"kind":"label", "value":{"provider":"codex","label":"AI"}}),
            serde_json::json!({"kind":"label", "value":{"provider":"agy","label":"AG"}}),
            serde_json::json!({"kind":"color", "value":{"provider":"agy","color":"#ff6b6b"}}),
            serde_json::json!({"kind":"percent", "value":"used"}),
            serde_json::json!({"kind":"refresh", "value":15}),
        ] {
            let change: Change = serde_json::from_value(value).unwrap();
            change.apply(&mut settings);
        }
        let settings = settings.normalized();
        store.save(&settings).unwrap();
        assert_eq!(
            serde_json::to_value(store.load()).unwrap(),
            serde_json::to_value(settings).unwrap()
        );
    }
}
