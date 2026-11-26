use std::fs;
use std::path::Path;

use ghost_proto::{BarConfig, BarLayout, ClockSeconds, LayoutConfig, LayoutNode, ResolvedLayout};
use ghostd::config::load_str_with_user;
use ghostd::widgets::{discover, resolve};
use serde_json::json;

const BAR_WIDGETS: [&str; 11] = [
    "brand",
    "media",
    "tasks",
    "ticker",
    "status",
    "tray",
    "view-chip",
    "bar-clock",
    "launcher-tile",
    "agents",
    "audio-profiles",
];

fn install(dir: &Path, id: &str, kind: &str) {
    let widget_dir = dir.join(id);
    fs::create_dir_all(&widget_dir).unwrap();
    let manifest = format!(
        "id = {id:?}\nname = {id:?}\nversion = \"1.0.0\"\napi = 1\nkinds = [{kind:?}]\n\
         [settings.style]\ntype = \"string\"\ndefault = \"icons\"\n\
         [settings.parts]\ntype = \"list\"\ndefault = []\n"
    );
    fs::write(widget_dir.join("manifest.toml"), manifest).unwrap();
}

fn resolve_config(toml: &str, layout: BarLayout) -> ResolvedLayout {
    let dir = tempfile::tempdir().unwrap();
    BAR_WIDGETS
        .iter()
        .for_each(|id| install(dir.path(), id, "bar"));
    install(dir.path(), "processor", "panel");
    let (manifests, problems) = discover(&[dir.path().to_path_buf()]);
    assert!(problems.is_empty(), "{problems:?}");
    let config = load_str_with_user(toml, "u").unwrap();
    let bar = BarConfig {
        layout,
        ..config.bar
    };
    resolve(&config.layout, &bar, &manifests)
}

// The default views name widgets this fixture does not install, so each test reads only its own.
fn errors_at<'a>(resolved: &'a ResolvedLayout, prefix: &str) -> Vec<&'a str> {
    resolved
        .errors
        .iter()
        .map(String::as_str)
        .filter(|error| error.starts_with(prefix))
        .collect()
}

fn widgets(slots: &[ghost_proto::ResolvedSlot]) -> Vec<&str> {
    slots.iter().map(|slot| slot.widget.as_str()).collect()
}

#[test]
fn bar_preset_follows_bar_layout() {
    let resolved = resolve_config("", BarLayout::C);

    assert_eq!(widgets(&resolved.bar.left), ["brand", "tasks"]);
    assert_eq!(resolved.bar.left[1].settings["style"], json!("tabs"));
    assert!(resolved.bar.dock.is_empty());
    assert!(errors_at(&resolved, "layout.bar").is_empty());
}

#[test]
fn every_bar_preset_opens_its_right_group_with_the_media_item() {
    for layout in [BarLayout::A, BarLayout::B, BarLayout::C] {
        let right = resolve_config("", layout).bar.right;

        assert_eq!(right[0].widget, "media");
        assert_eq!(right[0].settings["style"], json!("bar"));
    }
}

#[test]
fn dock_exists_only_in_layout_b() {
    let b = resolve_config("", BarLayout::B);
    assert_eq!(widgets(&b.bar.dock), ["launcher-tile", "tasks"]);
    assert_eq!(b.bar.dock[1].settings["style"], json!("icons"));

    assert!(resolve_config("", BarLayout::A).bar.dock.is_empty());
}

#[test]
fn user_bar_layout_replaces_the_preset() {
    let resolved = resolve_config(
        "[layout.bar]\nleft = [{ widget = \"bar-clock\" }]\n",
        BarLayout::A,
    );

    assert_eq!(widgets(&resolved.bar.left), ["bar-clock"]);
    assert!(resolved.bar.right.is_empty());
}

#[test]
fn panel_widget_in_the_bar_is_an_error() {
    let resolved = resolve_config(
        "[layout.bar]\nleft = [{ widget = \"processor\" }]\n",
        BarLayout::A,
    );

    let message = "widget \"processor\" can't be placed in the bar";
    assert_eq!(resolved.bar.left[0].error.as_deref(), Some(message));
    assert_eq!(
        errors_at(&resolved, "layout.bar"),
        [format!("layout.bar.left[0]: {message}")]
    );
}

#[test]
fn bar_widget_in_a_view_is_an_error() {
    let resolved = resolve_config("[layout.views.v1]\nwidget = \"tray\"\n", BarLayout::A);

    assert_eq!(
        errors_at(&resolved, "layout.v1:"),
        ["layout.v1: widget \"tray\" can't be placed in a panel slot"]
    );
}

#[test]
fn a_bad_dock_slot_names_its_path() {
    let resolved = resolve_config(
        "[layout]\ndock = [{ widget = \"tasks\" }, { widget = \"processor\" }]\n",
        BarLayout::B,
    );

    assert_eq!(errors_at(&resolved, "layout.dock").len(), 1);
    assert!(errors_at(&resolved, "layout.dock[1]: ").len() == 1);
}

#[test]
fn task_shortcuts_default_to_meta_digits() {
    let tasks = load_str_with_user("", "u").unwrap().shortcuts.tasks;

    assert_eq!(tasks.len(), 9);
    assert_eq!(tasks[0], "Meta+1");
    assert_eq!(tasks[8], "Meta+9");
}

#[test]
fn task_shortcut_clashing_with_monitor_is_rejected() {
    let error = load_str_with_user("[shortcuts]\ntasks = [\"Meta+M\"]\n", "u").unwrap_err();

    assert!(error.message.contains("shortcuts.tasks[0]"), "{error}");
}

#[test]
fn task_shortcuts_sharing_a_key_are_rejected() {
    let error =
        load_str_with_user("[shortcuts]\ntasks = [\"Meta+1\", \"Meta+1\"]\n", "u").unwrap_err();

    assert!(error.message.contains("shortcuts.tasks[1]"), "{error}");
}

#[test]
fn more_than_ten_task_shortcuts_are_rejected() {
    let keys = (0..11)
        .map(|n| format!("\"Meta+Alt+{}\"", (b'a' + n) as char))
        .collect::<Vec<_>>()
        .join(", ");
    let error = load_str_with_user(&format!("[shortcuts]\ntasks = [{keys}]\n"), "u").unwrap_err();

    assert!(error.message.contains("shortcuts.tasks"), "{error}");
}

#[test]
fn launcher_style_other_than_drop_is_rejected() {
    let error = load_str_with_user("[launcher]\nstyle = \"panes\"\n", "u").unwrap_err();

    assert!(error.message.contains("launcher.style"), "{error}");
}

#[test]
fn unknown_bar_layout_key_names_its_path() {
    let error = load_str_with_user("[layout.bar]\nmiddle = []\n", "u").unwrap_err();

    assert!(error.message.contains("layout.bar"), "{error}");
    assert!(error.message.contains("middle"), "{error}");
}

#[test]
fn default_layout_has_no_bar_override() {
    let layout = LayoutConfig::default();

    assert!(layout.bar.is_none() && layout.dock.is_none());
    assert!(matches!(layout.views["v1"], LayoutNode::Split { .. }));
}

#[test]
fn bar_clock_shows_seconds_only_when_covered_by_default() {
    let config = load_str_with_user("", "u").unwrap();

    assert_eq!(config.bar.clock.seconds, ClockSeconds::Covered);
}

#[test]
fn bar_clock_seconds_always_is_accepted() {
    let config = load_str_with_user("[bar.clock]\nseconds = \"always\"\n", "u").unwrap();

    assert_eq!(config.bar.clock.seconds, ClockSeconds::Always);
}

#[test]
fn bar_clock_seconds_other_than_covered_or_always_names_its_path() {
    let error = load_str_with_user("[bar.clock]\nseconds = \"sometimes\"\n", "u").unwrap_err();

    assert!(error.message.contains("bar.clock.seconds"), "{error}");
}

#[test]
fn tray_icons_keep_the_mockup_size_by_default() {
    let config = load_str_with_user("", "u").unwrap();

    assert_eq!(config.bar.tray.icon_size, 13);
}

#[test]
fn tray_icon_size_is_taken_from_the_config() {
    let config = load_str_with_user("[bar.tray]\nicon_size = 16\n", "u").unwrap();

    assert_eq!(config.bar.tray.icon_size, 16);
}

#[test]
fn tray_icon_size_may_reach_the_largest_that_keeps_the_bells_badge_on_the_bar() {
    let config = load_str_with_user("[bar.tray]\nicon_size = 18\n", "u").unwrap();

    assert_eq!(config.bar.tray.icon_size, 18);
}

#[test]
fn tray_icon_size_of_zero_names_its_path() {
    let error = load_str_with_user("[bar.tray]\nicon_size = 0\n", "u").unwrap_err();

    assert!(error.message.contains("bar.tray.icon_size"), "{error}");
}

#[test]
fn tray_icon_size_that_pushes_the_bells_badge_off_the_bar_names_its_path() {
    let error = load_str_with_user("[bar.tray]\nicon_size = 19\n", "u").unwrap_err();

    assert!(error.message.contains("bar.tray.icon_size"), "{error}");
}

#[test]
fn a_switched_off_view_chip_leaves_every_preset() {
    for layout in [BarLayout::A, BarLayout::B, BarLayout::C] {
        let right = resolve_config("[bar.view_chip]\nenabled = false\n", layout)
            .bar
            .right;

        assert_eq!(widgets(&right), ["media", "tray", "bar-clock"]);
    }
}

#[test]
fn a_switched_off_view_chip_stays_off_when_the_users_bar_lists_it() {
    let resolved = resolve_config(
        "[bar.view_chip]\nenabled = false\n\
         [layout.bar]\nright = [{ widget = \"view-chip\" }, { widget = \"tray\" }]\n",
        BarLayout::A,
    );

    assert_eq!(widgets(&resolved.bar.right), ["tray"]);
}

#[test]
fn the_status_readout_and_the_agents_chip_and_the_eq_chip_are_off_in_every_preset_by_default() {
    for layout in [BarLayout::A, BarLayout::B, BarLayout::C] {
        let right = resolve_config("", layout).bar.right;

        assert_eq!(widgets(&right), ["media", "tray", "view-chip", "bar-clock"]);
    }
}

#[test]
fn enabling_the_eq_chip_places_it_after_the_agents_chip() {
    let right = resolve_config(
        "[bar.agents]\nenabled = true\n[bar.audio_profiles]\nenabled = true\n",
        BarLayout::A,
    )
    .bar
    .right;

    assert_eq!(
        widgets(&right),
        [
            "media",
            "agents",
            "audio-profiles",
            "tray",
            "view-chip",
            "bar-clock"
        ]
    );
    assert!(right.iter().all(|slot| slot.error.is_none()));
}

#[test]
fn enabling_both_places_them_between_the_media_item_and_the_tray() {
    let right = resolve_config(
        "[bar.status]\nenabled = true\n[bar.agents]\nenabled = true\n",
        BarLayout::A,
    )
    .bar
    .right;

    assert_eq!(
        widgets(&right),
        [
            "media",
            "status",
            "agents",
            "tray",
            "view-chip",
            "bar-clock"
        ]
    );
}

#[test]
fn an_enabled_status_keeps_what_each_layout_showed_until_parts_are_set() {
    let cases = [
        (BarLayout::A, json!(["cpu", "net", "vpn", "weather"])),
        (
            BarLayout::B,
            json!(["cpu", "gpu", "mem", "net", "vpn", "weather"]),
        ),
        (BarLayout::C, json!(["weather"])),
    ];
    for (layout, parts) in cases {
        let right = resolve_config("[bar.status]\nenabled = true\n", layout)
            .bar
            .right;

        assert_eq!(right[1].settings["parts"], parts);
    }

    let right = resolve_config(
        "[bar.status]\nenabled = true\nparts = [\"cpu\", \"mem\"]\n",
        BarLayout::A,
    )
    .bar
    .right;
    assert_eq!(right[1].settings["parts"], json!(["cpu", "mem"]));
}

#[test]
fn the_switches_also_govern_a_user_bar() {
    let user_bar = "[layout.bar]\nright = [{ widget = \"status\" }, { widget = \"agents\" }, { widget = \"tray\" }]\n";

    assert_eq!(
        widgets(&resolve_config(user_bar, BarLayout::A).bar.right),
        ["tray"]
    );

    let switched_on = format!(
        "[bar.status]\nenabled = true\nparts = [\"net\"]\n[bar.agents]\nenabled = true\n{user_bar}"
    );
    let right = resolve_config(&switched_on, BarLayout::A).bar.right;
    assert_eq!(widgets(&right), ["status", "agents", "tray"]);
    assert_eq!(right[0].settings["parts"], json!(["net"]));
}

#[test]
fn a_problem_after_a_switched_off_slot_names_its_place_in_the_users_list() {
    let resolved = resolve_config(
        "[layout.bar]\nright = [{ widget = \"status\" }, { widget = \"nope\" }]\n",
        BarLayout::A,
    );

    assert!(
        errors_at(&resolved, "layout.bar.right[1]").len() == 1,
        "{:?}",
        resolved.errors
    );
}

#[test]
fn an_unknown_status_part_names_its_path() {
    let error = load_str_with_user("[bar.status]\nparts = [\"cpu\", \"disk\"]\n", "u").unwrap_err();

    assert!(error.to_string().contains("bar.status.parts[1]"), "{error}");
}
