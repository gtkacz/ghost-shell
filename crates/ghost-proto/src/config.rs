use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{BarLayoutSpec, BarSlotSpec};

/// Every section merges field by field, so a user file only names what it changes.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ResolvedConfig {
    pub appearance: Appearance,
    pub thresholds: Thresholds,
    pub display: DisplayConfig,
    pub sensors: Labels,
    pub disks: Labels,
    pub batteries: Labels,
    pub dashboard: Dashboard,
    pub bar: BarConfig,
    pub greeting: Greeting,
    pub lock: Lock,
    pub location: Location,
    pub i18n: I18n,
    pub shortcuts: Shortcuts,
    pub launcher: Launcher,
    pub notifications: Notifications,
    pub network: Network,
    pub uplink: Uplink,
    pub layout: LayoutConfig,
    pub widgets: Widgets,
    pub agents: Agents,
    pub providers: Vec<ProviderSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Japanese {
    Kanji,
    Katakana,
    #[default]
    Mixed,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Appearance {
    pub palette: Palette,
    pub font: String,
    pub font_cjk: String,
    pub japanese: Japanese,
    pub alert_chips: bool,
    pub panel_fill: u32,
    /// Frames a second for the media spectrum while music plays: 15 or 30.
    pub spectrum_fps: u32,
    /// Seconds for a boxed alert's stripes to travel one tile, blinking or held.
    pub alert_stripe_period_s: f64,
    /// Seconds between the steps of a held alert's stripes.
    pub alert_stripe_step_s: f64,
    /// Seconds a boxed alert flickers, blinks and scrolls its stripes before it holds still.
    pub alert_attention_s: f64,
    pub colors: Colors,
    pub dots: Dots,
    pub scanlines: Scanlines,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            palette: Palette::default(),
            font: "Kode Mono".into(),
            font_cjk: "Noto Sans CJK JP".into(),
            japanese: Japanese::default(),
            alert_chips: true,
            panel_fill: 55,
            spectrum_fps: 15,
            alert_stripe_period_s: 1.6,
            alert_stripe_step_s: 1.0,
            alert_attention_s: 10.0,
            colors: Colors::default(),
            dots: Dots::default(),
            scanlines: Scanlines::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Palette {
    #[default]
    SectionNine,
    Netrunner,
    TronLegacy,
}

impl Palette {
    pub fn colors(self) -> Colors {
        match self {
            Self::SectionNine => Colors::default(),
            Self::Netrunner => serde_json::from_str(include_str!("palettes/netrunner.json"))
                .expect("embedded Netrunner palette must be valid"),
            Self::TronLegacy => serde_json::from_str(include_str!("palettes/tron-legacy.json"))
                .expect("embedded Tron Legacy palette must be valid"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Colors {
    pub ground: String,
    pub panel: String,
    pub hair: String,
    pub hair2: String,
    pub text: String,
    pub hi: String,
    pub dim: String,
    pub signal: String,
    pub warn: String,
    pub crit: String,
    pub dot: String,
    pub burn: String,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            ground: "#0a0f11".into(),
            panel: "#0a0f11".into(),
            hair: "#2a3a3d".into(),
            hair2: "#1a2527".into(),
            text: "#b7d1cd".into(),
            hi: "#e4f1ef".into(),
            dim: "#587170".into(),
            signal: "#a3d4cc".into(),
            warn: "#e9a84c".into(),
            crit: "#ff3b45".into(),
            dot: "#a3d4cc".into(),
            burn: "#ffffff".into(),
        }
    }
}

/// How the background dot grid moves. `None` keeps it still and holds no clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DotMotion {
    #[default]
    None,
    Breathe,
    Sweep,
    Ripple,
    Clouds,
    Rain,
    Packets,
    Interference,
    /// Follows the pointer, so it draws only while the pointer moves over the desktop.
    Cursor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Dots {
    pub spacing: u32,
    pub opacity: u32,
    pub motion: DotMotion,
    /// A dot's radius at the motion's peak, as a multiple of its resting radius.
    pub size_range: f64,
    /// Extra brightness at the motion's peak, as a multiple of the resting opacity.
    pub brightness: f64,
    pub speed: f64,
    /// Size of the motion's features (bands, rings, clouds, the cursor halo); larger is bigger.
    pub scale: f64,
    /// For `clouds`: the noise level below which a dot stays at rest, from 0 (all cloud) to 1 (clear).
    pub cover: f64,
}

impl Default for Dots {
    fn default() -> Self {
        Self {
            spacing: 24,
            opacity: 16,
            motion: DotMotion::default(),
            size_range: 2.5,
            brightness: 1.6,
            speed: 1.0,
            scale: 1.0,
            cover: 0.4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scanlines {
    pub opacity: u32,
}

impl Default for Scanlines {
    fn default() -> Self {
        Self { opacity: 15 }
    }
}

/// Load, temperature and air quality alarm when a value rises past a limit; battery alarms when
/// it falls below one, so its `crit` sits under its `warn`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Thresholds {
    pub load_warn: f32,
    pub load_crit: f32,
    pub temp_warn: f32,
    pub temp_crit: f32,
    pub battery_warn: f32,
    pub battery_crit: f32,
    pub aqi_warn: f32,
    pub aqi_crit: f32,
    pub usage_warn: f32,
    pub usage_crit: f32,
    pub sensors: BTreeMap<String, SensorThreshold>,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            load_warn: 75.0,
            load_crit: 90.0,
            temp_warn: 80.0,
            temp_crit: 90.0,
            battery_warn: 20.0,
            battery_crit: 10.0,
            aqi_warn: 100.0,
            aqi_crit: 150.0,
            usage_warn: 60.0,
            usage_crit: 85.0,
            sensors: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorThreshold {
    pub warn: f32,
    pub crit: f32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DisplayConfig {
    pub model: String,
}

/// Custom names keyed by the device's stable id (sensor id, drive serial, battery id).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Labels {
    pub labels: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Dashboard {
    pub main_views: Vec<String>,
    pub monitor_view: String,
    pub default_view: String,
    pub history_minutes: u32,
}

impl Default for Dashboard {
    fn default() -> Self {
        Self {
            main_views: vec!["v1".into(), "v2".into()],
            monitor_view: "monitor".into(),
            default_view: "v1".into(),
            history_minutes: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarLayout {
    #[default]
    A,
    B,
    C,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarPosition {
    #[default]
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconStyle {
    #[default]
    Mono,
    Colour,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BarConfig {
    pub layout: BarLayout,
    pub position: BarPosition,
    pub icons: IconStyle,
    pub pinned: Vec<String>,
    pub brand: Brand,
    pub clock: Clock,
    pub status: BarStatus,
    pub agents: BarAgents,
    pub audio_profiles: BarAudioProfiles,
    pub tray: BarTray,
    pub view_chip: BarViewChip,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Brand {
    pub enabled: bool,
    pub text: String,
    pub subtitle: String,
}

impl Default for Brand {
    fn default() -> Self {
        Self {
            enabled: true,
            text: "GS//01".into(),
            subtitle: "攻殻".into(),
        }
    }
}

/// When the bar clock shows its seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "String", rename_all = "lowercase")]
pub enum ClockSeconds {
    /// Only while windows cover the dashboard, whose own clock shows them otherwise.
    #[default]
    Covered,
    Always,
}

// Names its path, which the derived unknown-variant error does not.
impl TryFrom<String> for ClockSeconds {
    type Error = String;

    fn try_from(seconds: String) -> Result<Self, String> {
        match seconds.as_str() {
            "covered" => Ok(Self::Covered),
            "always" => Ok(Self::Always),
            _ => Err(format!(
                "bar.clock.seconds: {seconds:?} is not \"covered\" or \"always\""
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Clock {
    pub seconds: ClockSeconds,
}

/// The machine readout in the bar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BarStatus {
    pub enabled: bool,
    /// What it shows; unset keeps what the bar layout shows by default.
    pub parts: Option<Vec<String>>,
}

/// The LLM usage and sessions chip in the bar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BarAgents {
    pub enabled: bool,
}

/// The EQ profile chip in the bar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BarAudioProfiles {
    pub enabled: bool,
}

/// The tray's icons in the bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BarTray {
    /// In design pixels.
    pub icon_size: u32,
}

impl Default for BarTray {
    fn default() -> Self {
        Self { icon_size: 13 }
    }
}

/// The MAIN/MONITOR chip and the swap button beside it in the bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BarViewChip {
    pub enabled: bool,
}

impl Default for BarViewChip {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Greeting {
    pub name: String,
}

/// What the lock screen asks for: a password prompt, a terminal login, or an identity check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LockStyle {
    #[default]
    Prompt,
    Terminal,
    Idcheck,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lock {
    pub style: LockStyle,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Location {
    pub city: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alerts: Alerts,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Alerts {
    pub provider: String,
    pub area: String,
}

/// Language tags such as `pt-BR`; with both empty, the alerts keep the issuer's words.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct I18n {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shortcuts {
    pub monitor: String,
    pub swap: String,
    /// Open the launcher.
    pub launcher: String,
    /// Open the notification centre.
    pub notifications: String,
    /// Focus the nth running app, counted from 1.
    pub tasks: Vec<String>,
}

// Meta+0 is KWin's view_actual_size, so the defaults stop at 9.
const DEFAULT_TASK_SHORTCUTS: u32 = 9;

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            monitor: "Meta+M".into(),
            swap: "Meta+Shift+M".into(),
            launcher: "Meta".into(),
            notifications: "Meta+N".into(),
            tasks: (1..=DEFAULT_TASK_SHORTCUTS)
                .map(|digit| format!("Meta+{digit}"))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "String", rename_all = "lowercase")]
pub enum LauncherStyle {
    #[default]
    Drop,
}

impl AgentProvider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

// Names its path, which the derived unknown-variant error does not.
impl TryFrom<String> for LauncherStyle {
    type Error = String;

    fn try_from(style: String) -> Result<Self, String> {
        match style.as_str() {
            "drop" => Ok(Self::Drop),
            _ => Err(format!(
                "launcher.style: {style:?} is not built; only \"drop\" is"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Launcher {
    pub style: LauncherStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", rename_all = "lowercase")]
pub enum AgentProvider {
    Claude,
    Codex,
}

// Names its path, which the derived unknown-variant error does not.
impl TryFrom<String> for AgentProvider {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        match name.as_str() {
            "claude" => Ok(Self::Claude),
            "codex" => Ok(Self::Codex),
            _ => Err(format!(
                "agents.providers: {name:?} is not a provider; \"claude\" and \"codex\" are"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Agents {
    pub providers: Vec<AgentProvider>,
    pub claude_config_dirs: Vec<String>,
    pub codex_home: String,
}

impl Default for Agents {
    fn default() -> Self {
        Self {
            providers: vec![AgentProvider::Claude, AgentProvider::Codex],
            claude_config_dirs: vec!["~/.claude".into()],
            codex_home: "~/.codex".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Notifications {
    pub history_limit: u32,
    pub popup_timeout_s: u32,
    pub max_popups: u32,
    /// Show the sender's icon in popups.
    pub icons: bool,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            history_limit: 200,
            popup_timeout_s: 6,
            max_popups: 3,
            icons: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Network {
    /// The IPv4 address the network panel pings, or `""` for none.
    pub ping: String,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            ping: "1.1.1.1".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Uplink {
    /// Where the GeoIP databases are, `""` meaning `$XDG_DATA_HOME/ghost-shell/geoip`.
    pub geoip_dir: String,
    /// Endpoint labels keyed by organisation name (any case) or `AS<number>`: fixed text, or
    /// `"process"` for the local process that owns the socket.
    pub labels: BTreeMap<String, String>,
}

/// Sizes are in design pixels; a node without `size` shares the leftover space equally.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LayoutConfig {
    pub gutter: f32,
    pub margin: f32,
    #[serde(deserialize_with = "crate::node_de::views")]
    pub views: BTreeMap<String, LayoutNode>,
    /// Replaces the preset the bar layout names.
    pub bar: Option<BarLayoutSpec>,
    /// Replaces the dock preset; shown only in bar layout `b`.
    pub dock: Option<Vec<BarSlotSpec>>,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            gutter: 12.0,
            margin: 12.0,
            views: BTreeMap::from([
                ("v1".to_owned(), default_v1()),
                ("v2".to_owned(), default_v2()),
                ("monitor".to_owned(), default_monitor()),
            ]),
            bar: None,
            dock: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Row,
    Column,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabSpec {
    pub widget: String,
    pub title: Option<String>,
    #[serde(default)]
    pub settings: Map<String, Value>,
}

/// Untagged, so the variant is chosen by which keys a TOML table carries; reading it back is in
/// `node_de`, which reports a bad key with the node's path.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum LayoutNode {
    Slot {
        widget: String,
        size: Option<f32>,
        settings: Map<String, Value>,
    },
    Split {
        direction: Direction,
        size: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        gutter: Option<f32>,
        children: Vec<LayoutNode>,
    },
    Tabs {
        tabs: Vec<TabSpec>,
        size: Option<f32>,
        default: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Widgets {
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderSpec {
    pub name: String,
    pub exec: Vec<String>,
    #[serde(default = "restart_by_default")]
    pub restart: bool,
}

fn restart_by_default() -> bool {
    true
}

fn slot(widget: &str, size: Option<f32>) -> LayoutNode {
    LayoutNode::Slot {
        widget: widget.into(),
        size,
        settings: Map::new(),
    }
}

fn styled(widget: &str, size: Option<f32>, style: &str) -> LayoutNode {
    LayoutNode::Slot {
        widget: widget.into(),
        size,
        settings: Map::from_iter([("style".to_owned(), Value::String(style.into()))]),
    }
}

fn tab(widget: &str, title: &str) -> TabSpec {
    TabSpec {
        widget: widget.into(),
        title: Some(title.into()),
        settings: Map::new(),
    }
}

fn split(direction: Direction, size: Option<f32>, children: Vec<LayoutNode>) -> LayoutNode {
    LayoutNode::Split {
        direction,
        size,
        gutter: None,
        children,
    }
}

fn default_v1() -> LayoutNode {
    use Direction::{Column, Row};
    split(
        Row,
        None,
        vec![
            split(
                Column,
                Some(300.0),
                vec![
                    slot("processor", Some(250.0)),
                    slot("graphics", Some(204.0)),
                    slot("memory", None),
                ],
            ),
            split(
                Column,
                None,
                vec![
                    styled("clock", Some(262.0), "hero"),
                    split(
                        Row,
                        None,
                        vec![
                            styled("media", Some(290.0), "stack"),
                            slot("notifications", None),
                        ],
                    ),
                ],
            ),
            split(
                Column,
                Some(300.0),
                vec![
                    split(
                        Column,
                        Some(332.0),
                        vec![
                            LayoutNode::Tabs {
                                tabs: vec![tab("uplink", "UPLINK"), tab("silicon", "SILICON")],
                                size: None,
                                default: 0,
                            },
                            styled("network", Some(109.0), "scope"),
                        ],
                    ),
                    slot("storage", None),
                    slot("sensors", Some(158.0)),
                ],
            ),
        ],
    )
}

fn default_v2() -> LayoutNode {
    use Direction::{Column, Row};
    split(
        Row,
        None,
        vec![
            split(
                Column,
                Some(300.0),
                vec![
                    slot("processor", Some(250.0)),
                    slot("graphics", Some(204.0)),
                    slot("memory", None),
                ],
            ),
            split(
                Column,
                None,
                vec![
                    styled("clock", Some(150.0), "band"),
                    LayoutNode::Tabs {
                        tabs: vec![tab("uplink", "UPLINK"), tab("silicon", "SILICON")],
                        size: None,
                        default: 0,
                    },
                    styled("media", Some(120.0), "strip"),
                ],
            ),
            split(
                Column,
                Some(300.0),
                vec![
                    slot("notifications", Some(290.0)),
                    slot("network", Some(164.0)),
                    slot("storage", None),
                ],
            ),
        ],
    )
}

fn default_monitor() -> LayoutNode {
    use Direction::{Column, Row};
    split(
        Column,
        None,
        vec![
            split(
                Row,
                Some(104.0),
                vec![
                    styled("clock", Some(250.0), "compact"),
                    slot("weather", None),
                    styled("media", Some(340.0), "compact"),
                ],
            ),
            split(
                Row,
                None,
                vec![
                    LayoutNode::Split {
                        direction: Column,
                        size: None,
                        gutter: Some(6.0),
                        children: ["cpu", "gpu", "mem", "net", "disk", "therm"]
                            .into_iter()
                            .map(|metric| LayoutNode::Slot {
                                widget: "telemetry-lane".into(),
                                size: None,
                                settings: Map::from_iter([(
                                    "metric".to_owned(),
                                    Value::String(metric.into()),
                                )]),
                            })
                            .collect(),
                    },
                    split(
                        Column,
                        Some(340.0),
                        vec![slot("storage", Some(188.0)), slot("sensors", None)],
                    ),
                ],
            ),
        ],
    )
}
