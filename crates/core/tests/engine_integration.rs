//! End-to-end integration tests for `rect-rs-core` exercising multi-screen presets,
//! profiles, 2D specs/DSL, missing-window policies, deduplication, and multi-step undo.

use rect_rs_core::{
    config::{Config, OptionOverrides},
    engine::Engine,
    error::RectError,
    history::HistoryStore,
    layout::{
        ir::LayoutDocument,
        parser::{parse_center, parse_columns, parse_dsl},
    },
    model::{OnMissing, PlacementStatus, Rect, ScreenInfo, ScreenSelector, WindowInfo},
    platform::MockPlatform,
};

fn dual_screens() -> Vec<ScreenInfo> {
    vec![
        ScreenInfo {
            index: 1,
            display_id: 1,
            name: "Studio Display".to_owned(),
            is_main: true,
            frame: Rect::new(0.0, 0.0, 2560.0, 1440.0),
            visible_frame: Rect::new(0.0, 25.0, 2560.0, 1415.0),
        },
        ScreenInfo {
            index: 2,
            display_id: 2,
            name: "Built-in Retina Display".to_owned(),
            is_main: false,
            frame: Rect::new(2560.0, 540.0, 1440.0, 900.0),
            visible_frame: Rect::new(2560.0, 565.0, 1440.0, 875.0),
        },
    ]
}

fn desktop_windows() -> Vec<WindowInfo> {
    vec![
        WindowInfo {
            window_id: 10,
            app_name: "Google Chrome".to_owned(),
            bundle_id: Some("com.google.Chrome".to_owned()),
            pid: 100,
            title: "GitHub - rect-rs".to_owned(),
            screen_index: 1,
            frame: Rect::new(100.0, 100.0, 1000.0, 800.0),
            z_index: 0,
            minimized: false,
            hidden: false,
            focused: true,
            subrole: Some("AXStandardWindow".to_owned()),
        },
        WindowInfo {
            window_id: 11,
            app_name: "Google Chrome".to_owned(),
            bundle_id: Some("com.google.Chrome".to_owned()),
            pid: 100,
            title: "Rust Docs".to_owned(),
            screen_index: 1,
            frame: Rect::new(150.0, 120.0, 900.0, 700.0),
            z_index: 3,
            minimized: false,
            hidden: false,
            focused: false,
            subrole: Some("AXStandardWindow".to_owned()),
        },
        WindowInfo {
            window_id: 20,
            app_name: "Ghostty".to_owned(),
            bundle_id: Some("com.mitchellh.ghostty".to_owned()),
            pid: 200,
            title: "rect-rs - zsh".to_owned(),
            screen_index: 1,
            frame: Rect::new(300.0, 150.0, 1100.0, 750.0),
            z_index: 1,
            minimized: false,
            hidden: false,
            focused: false,
            subrole: Some("AXStandardWindow".to_owned()),
        },
        WindowInfo {
            window_id: 30,
            app_name: "Safari".to_owned(),
            bundle_id: Some("com.apple.Safari".to_owned()),
            pid: 300,
            title: "Apple Developer".to_owned(),
            screen_index: 1,
            frame: Rect::new(400.0, 200.0, 900.0, 700.0),
            z_index: 2,
            minimized: false,
            hidden: false,
            focused: false,
            subrole: Some("AXStandardWindow".to_owned()),
        },
        WindowInfo {
            window_id: 40,
            app_name: "Slack".to_owned(),
            bundle_id: Some("com.tinyspeck.slackmacgap".to_owned()),
            pid: 400,
            title: "Cellis".to_owned(),
            screen_index: 2,
            frame: Rect::new(2600.0, 600.0, 700.0, 600.0),
            z_index: 4,
            minimized: false,
            hidden: false,
            focused: false,
            subrole: Some("AXStandardWindow".to_owned()),
        },
        WindowInfo {
            window_id: 50,
            app_name: "Notes".to_owned(),
            bundle_id: Some("com.apple.Notes".to_owned()),
            pid: 500,
            title: "RFC-63 Notes".to_owned(),
            screen_index: 2,
            frame: Rect::new(3200.0, 600.0, 700.0, 600.0),
            z_index: 5,
            minimized: false,
            hidden: false,
            focused: false,
            subrole: Some("AXStandardWindow".to_owned()),
        },
    ]
}

#[tokio::test]
async fn test_should_execute_multi_screen_preset_with_profile_settings() {
    let toml_cfg = r#"
[defaults]
gap = 8
padding = 8
on_missing = "keep-slot"

[profiles.compact]
gap = 0
padding = 0
on_missing = "reflow"

[presets.dual-desk]
description = "Coordinated dual-display layout"
profile = "compact"

[[presets.dual-desk.screens]]
screen = "Studio Display"
columns = ["chrome", "ghostty:50%", "safari"]

[[presets.dual-desk.screens]]
screen = "Built-in"
columns = ["slack", "notes"]
"#;

    let cfg: Config = toml::from_str(toml_cfg).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(
        MockPlatform::with_single_screen(dual_screens(), desktop_windows()),
        cfg,
        dir.path().join("config.toml"),
        HistoryStore::in_state_dir(dir.path()),
    );

    let report = engine
        .apply_preset("dual-desk", &OptionOverrides::default(), false)
        .await
        .unwrap();

    assert!(report.ok);
    assert_eq!(report.profile.as_deref(), Some("compact"));
    assert_eq!(report.on_missing, OnMissing::Reflow);
    assert_eq!(report.placements.len(), 5);

    // Screen 1: Studio Display (0,25 2560x1415), gap=0, padding=0 -> 640 / 1280 / 640
    assert_eq!(
        report.placements[0].requested,
        Rect::new(0.0, 25.0, 640.0, 1415.0)
    );
    assert_eq!(
        report.placements[1].requested,
        Rect::new(640.0, 25.0, 1280.0, 1415.0)
    );
    assert_eq!(
        report.placements[2].requested,
        Rect::new(1920.0, 25.0, 640.0, 1415.0)
    );

    // Screen 2: Built-in (2560,565 1440x875), gap=0, padding=0 -> 720 / 720
    assert_eq!(
        report.placements[3].requested,
        Rect::new(2560.0, 565.0, 720.0, 875.0)
    );
    assert_eq!(
        report.placements[4].requested,
        Rect::new(3280.0, 565.0, 720.0, 875.0)
    );
}

#[tokio::test]
async fn test_should_support_json_spec_2d_and_dry_run_without_mutating_state() {
    let dir = tempfile::tempdir().unwrap();
    let platform = MockPlatform::with_single_screen(dual_screens(), desktop_windows());
    let engine = Engine::new(
        platform,
        Config::default(),
        dir.path().join("config.toml"),
        HistoryStore::in_state_dir(dir.path()),
    );

    let spec_json = r#"{
        "screen": "main",
        "gap": 10,
        "padding": 0,
        "layout": {
            "direction": "row",
            "children": [
                { "app": "ghostty", "size": "60%" },
                {
                    "direction": "col",
                    "children": [
                        { "app": "chrome[title~=\"GitHub\"]" },
                        { "app": "safari" }
                    ]
                }
            ]
        }
    }"#;
    let doc: LayoutDocument = serde_json::from_str(spec_json).unwrap();

    // Dry-run plans without moving windows or writing history
    let preview = engine
        .apply_document("spec-preview", &doc, &OptionOverrides::default(), true)
        .await
        .unwrap();
    assert!(preview.dry_run);
    assert_eq!(preview.placements.len(), 3);
    assert!(
        preview
            .placements
            .iter()
            .all(|p| p.status == PlacementStatus::Planned)
    );
    assert!(engine.platform().recorded_moves().is_empty());

    // Live apply executes all 3 moves
    let applied = engine
        .apply_document("spec-live", &doc, &OptionOverrides::default(), false)
        .await
        .unwrap();
    assert!(!applied.dry_run);
    assert!(applied.ok);
    assert_eq!(engine.platform().recorded_moves().len(), 3);
    assert_eq!(applied.placements[0].window_id, 20);
    assert_eq!(applied.placements[1].window_id, 10);
    assert_eq!(applied.placements[2].window_id, 30);
}

#[tokio::test]
async fn test_should_respect_strict_error_profile_and_dsl_and_center() {
    let toml_cfg = r#"
[profiles.strict]
on_missing = "error"
"#;
    let cfg: Config = toml::from_str(toml_cfg).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(
        MockPlatform::with_single_screen(dual_screens(), desktop_windows()),
        cfg,
        dir.path().join("config.toml"),
        HistoryStore::in_state_dir(dir.path()),
    );

    // Missing app `zed` fails immediately under `--profile strict` before any move happens
    let layout = parse_columns(&["chrome".into(), "zed".into()]).unwrap();
    let cli = OptionOverrides {
        profile: Some("strict".to_owned()),
        ..Default::default()
    };
    let err = engine
        .apply_single(
            "strict-test",
            layout,
            &OptionOverrides::default(),
            &cli,
            false,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, RectError::WindowNotFound { .. }));
    assert!(engine.platform().recorded_moves().is_empty());

    // Center command compiles and places ghostty centered with chrome & safari flanking
    let center_ir = parse_center("ghostty", "50%", &["chrome".into(), "safari".into()]).unwrap();
    let center_rep = engine
        .apply_single(
            "center",
            center_ir,
            &OptionOverrides::default(),
            &OptionOverrides {
                gap: Some(0.0),
                padding: Some(0.0),
                ..Default::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(center_rep.placements.len(), 3);
    assert_eq!(center_rep.placements[1].window_id, 20);
    assert_eq!(center_rep.placements[1].requested.x, 640.0);
    assert_eq!(center_rep.placements[1].requested.width, 1280.0);

    // DSL with two Chrome windows deduplicates automatically across slots
    let dsl_ir = parse_dsl("chrome | ghostty | chrome").unwrap();
    let dsl_rep = engine
        .apply_single(
            "dsl-dedup",
            dsl_ir,
            &OptionOverrides::default(),
            &OptionOverrides {
                screen: Some(ScreenSelector::Cursor),
                ..Default::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(dsl_rep.placements.len(), 3);
    assert_ne!(
        dsl_rep.placements[0].window_id,
        dsl_rep.placements[2].window_id
    );

    // Undo 2 steps restores pre-center frames
    let undo_rep = engine.undo(2, false).await.unwrap();
    assert_eq!(undo_rep.steps_undone, 2);
    assert_eq!(undo_rep.restored_label, "center");
    assert_eq!(undo_rep.remaining_history, 0);
}
