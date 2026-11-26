use std::future::pending;
use std::time::Duration;

use ghost_proto::{
    AgentSession, AgentState, AgentsSessions, AgentsUsage, AlertLevel, AudioProfile, AudioProfiles,
    AudioSink, Batteries, Battery, BatteryKind, Brightness, DiskHealth, DisplayBrightness,
    DriveHealth, Endpoint, HostSnapshot, LanLink, LauncherEntries, LauncherEntry, LinkState,
    LinksSnapshot, NightLight, ProviderUsage, RainPeak, RecentFile, RecentFiles, SessionSnapshot,
    SkySnapshot, SpectrumSnapshot, TailscaleLink, TickerSnapshot, UplinkSnapshot, UsageWindow,
    VpnLink, WeatherAlert, WeatherAlerts, WeatherHour, WeatherSnapshot, WindowInfo,
    WindowsSnapshot, topics,
};
use tokio::time::{MissedTickBehavior, interval, sleep};

use super::Wave;
use super::sampled::DRIVES;
use crate::feeds::agents::{FIVE_HOURS_S, SEVEN_DAYS_S, claude, codex};
use crate::feeds::spectrum::{BANDS, FRAMES_PER_S};
use crate::feeds::weather::condition;
use crate::feeds::{unix_now_s, until_unwanted, until_wanted};
use crate::server::Feed;

/// The fake feeds, one per feed topic, plus `weather.alerts` in place of the alerts provider.
pub fn feeds() -> Vec<Feed> {
    vec![
        host(),
        weather(),
        sky(),
        spectrum(),
        alerts(),
        links(),
        disks_health(),
        batteries(),
        brightness(),
        uplink(),
        session(),
        windows(),
        launcher_entries(),
        ticker(),
        recent(),
        super::notifications::feed(),
        agents_usage(),
        agents_sessions(),
        audio_profiles(),
    ]
}

const HOSTNAME: &str = "tkacz-workstation";
const KERNEL: &str = "7.2.11-200.fc44.x86_64";
// The mockup's uptime of 2:14:07.
const UPTIME_S: u64 = 8047;

fn host() -> Feed {
    Feed::new(topics::HOST, |context| async move {
        context.publisher.publish(
            topics::HOST,
            &HostSnapshot {
                hostname: HOSTNAME.to_owned(),
                kernel: KERNEL.to_owned(),
                boot_time_s: unix_now_s().saturating_sub(UPTIME_S),
            },
        );
        pending::<()>().await;
    })
}

const WEATHER_TEMP_C: f32 = 18.0;
const WEATHER_CODE: u8 = 95;
const WEATHER_HUMIDITY_PCT: u8 = 88;
const WEATHER_WIND_KMH: f32 = 31.0;
const WEATHER_HIGH_C: f32 = 22.0;
const WEATHER_LOW_C: f32 = 14.0;
const WEATHER_AQI: u32 = 42;
/// The temperature and chance of rain for each of the next hours.
const WEATHER_HOURS: [(f32, u8); 6] = [
    (18.0, 80),
    (17.0, 95),
    (17.0, 70),
    (16.0, 40),
    (15.0, 20),
    (15.0, 10),
];
const RAIN_PEAK_HOUR: usize = 1;
const HOUR_S: u64 = 60 * 60;

/// The mockup's weather, published once.
fn weather() -> Feed {
    Feed::new(topics::WEATHER, |context| async move {
        context
            .publisher
            .publish(topics::WEATHER, &mockup_weather(unix_now_s()));
        pending::<()>().await;
    })
}

fn mockup_weather(now_s: u64) -> WeatherSnapshot {
    let next_hour_s = (now_s / HOUR_S + 1) * HOUR_S;
    let hours: Vec<WeatherHour> = WEATHER_HOURS
        .iter()
        .zip(0..)
        .map(|(&(temp_c, rain_pct), index)| WeatherHour {
            at_s: next_hour_s + index * HOUR_S,
            temp_c,
            rain_pct,
        })
        .collect();
    let peak = &hours[RAIN_PEAK_HOUR];
    WeatherSnapshot {
        available: true,
        stale: false,
        updated_s: now_s,
        temp_c: WEATHER_TEMP_C,
        code: WEATHER_CODE,
        condition: condition(WEATHER_CODE).to_owned(),
        // The mockup's rain peaks at 22H, two hours ahead, so it is evening there.
        is_day: false,
        humidity_pct: WEATHER_HUMIDITY_PCT,
        wind_kmh: WEATHER_WIND_KMH,
        high_c: WEATHER_HIGH_C,
        low_c: WEATHER_LOW_C,
        rain_peak: Some(RainPeak {
            pct: peak.rain_pct,
            at_s: peak.at_s,
        }),
        hours,
        aqi: Some(WEATHER_AQI),
    }
}

const ALERT_SOURCE: &str = "INMET";
const ALERT_ID: &str = "1";
const ALERT_TITLE: &str = "TEMPESTADE";
const ALERT_SEVERITY: &str = "PERIGO POTENCIAL";
const ALERT_RISK: &str = "Chuva entre 20 e 30 mm/h ou até 50 mm/dia, ventos intensos (40-60 km/h). \
                          Baixo risco de corte de energia elétrica, queda de galhos de árvores, \
                          alagamentos e de descargas elétricas.";
const ALERT_STARTS_IN_S: u64 = HOUR_S;
const ALERT_ENDS_IN_S: u64 = 12 * HOUR_S;

/// The mockup's amber storm warning, from an hour to twelve hours from now, published once.
fn alerts() -> Feed {
    Feed::new(topics::WEATHER_ALERTS, |context| async move {
        context
            .publisher
            .publish(topics::WEATHER_ALERTS, &mockup_alerts(unix_now_s()));
        pending::<()>().await;
    })
}

fn mockup_alerts(now_s: u64) -> WeatherAlerts {
    WeatherAlerts {
        source: ALERT_SOURCE.to_owned(),
        updated_s: now_s,
        alerts: vec![WeatherAlert {
            id: ALERT_ID.to_owned(),
            title: ALERT_TITLE.to_owned(),
            severity: ALERT_SEVERITY.to_owned(),
            original_title: None,
            original_severity: None,
            auto_translated: false,
            level: AlertLevel::Warn,
            start_s: now_s + ALERT_STARTS_IN_S,
            end_s: now_s + ALERT_ENDS_IN_S,
            risks: vec![ALERT_RISK.to_owned()],
        }],
    }
}

/// 05:17 and 18:52 in UTC-3; the shell shows only the time of day.
const SKY_SUNRISE_S: u64 = 1_792_570_620;
const SKY_SUNSET_S: u64 = 1_792_619_520;
const SKY_MOON_PHASE: f32 = 0.295;
const SKY_MOON_ILLUMINATION: f32 = 0.64;
const SKY_MOON_NAME: &str = "WAXING GIBBOUS";

/// The mockup's sky, published once.
fn sky() -> Feed {
    Feed::new(topics::SKY, |context| async move {
        context.publisher.publish(
            topics::SKY,
            &SkySnapshot {
                available: true,
                sunrise_s: Some(SKY_SUNRISE_S),
                sunset_s: Some(SKY_SUNSET_S),
                moon_phase: SKY_MOON_PHASE,
                moon_illumination: SKY_MOON_ILLUMINATION,
                moon_name: SKY_MOON_NAME.to_owned(),
            },
        );
        pending::<()>().await;
    })
}

const SPECTRUM_LEVEL: Wave = Wave::new(0.0, 255.0, 45.0);
// Each band runs the wave a little apart from the one below it, so the bands ripple instead of
// moving together.
const SPECTRUM_PHASE_STEP: f64 = 1.0 / BANDS as f64;

/// Sine-shaped bands 30 times a second, but only while some client wants them, and one dark frame
/// on release, as the real feed does.
fn spectrum() -> Feed {
    Feed::new(topics::SPECTRUM, |mut context| async move {
        let mut frame = 0;
        loop {
            until_wanted(&mut context.demand, topics::SPECTRUM).await;
            let mut frames = interval(Duration::from_secs(1) / FRAMES_PER_S);
            frames.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    biased;
                    () = until_unwanted(&mut context.demand, topics::SPECTRUM) => break,
                    _ = frames.tick() => {
                        frame += 1;
                        context.publisher.publish(topics::SPECTRUM, &fake_spectrum(frame));
                    }
                }
            }
            let dark = SpectrumSnapshot {
                bands: vec![0; BANDS],
            };
            context.publisher.publish(topics::SPECTRUM, &dark);
        }
    })
}

fn fake_spectrum(frame: u64) -> SpectrumSnapshot {
    SpectrumSnapshot {
        bands: (0..BANDS)
            .map(|band| {
                SPECTRUM_LEVEL
                    .shifted(band as f64 * SPECTRUM_PHASE_STEP)
                    .at(frame) as u8
            })
            .collect(),
    }
}

const LAN_IFACE: &str = "enp14s0";
const LAN_ADDRESS: &str = "192.168.15.5/24";
const LAN_SPEED_MBPS: u32 = 1000;
const VPN_NAME: &str = "OpenVPN Flxpoint";
const VPN_KIND: &str = "openvpn";
const VPN_IFACE: &str = "tun0";
const TAILNET_ADDRESS: &str = "100.122.159.93";
const TAILNET_PEERS_ONLINE: u32 = 0;
const TAILNET_PEERS: u32 = 1;
const PING_MS: f32 = 12.0;

/// The mockup's network links, published once.
fn links() -> Feed {
    Feed::new(topics::NET_LINKS, |context| async move {
        context
            .publisher
            .publish(topics::NET_LINKS, &mockup_links());
        pending::<()>().await;
    })
}

fn mockup_links() -> LinksSnapshot {
    LinksSnapshot {
        lan: vec![LanLink {
            iface: LAN_IFACE.to_owned(),
            address: Some(LAN_ADDRESS.to_owned()),
            speed_mbps: Some(LAN_SPEED_MBPS),
            state: LinkState::Up,
        }],
        vpns: vec![VpnLink {
            name: VPN_NAME.to_owned(),
            kind: VPN_KIND.to_owned(),
            iface: Some(VPN_IFACE.to_owned()),
            state: LinkState::Up,
        }],
        tailscale: Some(TailscaleLink {
            address: Some(TAILNET_ADDRESS.to_owned()),
            peers_online: TAILNET_PEERS_ONLINE,
            peers_total: TAILNET_PEERS,
            state: LinkState::Up,
        }),
        ping_ms: Some(PING_MS),
    }
}

/// Wear and power-on hours of each fake drive, in [`DRIVES`] order, as fx/udisks2-drives.json read
/// the live ones. UDisks2 still reports the dead WD from an older cache (fx C5), so the shell must
/// leave it out itself; ATA drives report no wear.
const DRIVE_HEALTH: [(Option<u8>, Option<u32>); DRIVES.len()] = [
    (Some(1), Some(2_908)),
    (Some(37), Some(17_773)),
    (Some(1), Some(12_354)),
    (None, Some(33_429)),
    (None, Some(24_408)),
];

/// The drives' health, published once.
fn disks_health() -> Feed {
    Feed::new(topics::DISKS_HEALTH, |context| async move {
        context
            .publisher
            .publish(topics::DISKS_HEALTH, &fake_disk_health());
        pending::<()>().await;
    })
}

const CONTROLLER_ID: &str = "ps-controller-battery-aa:bb:cc:dd:ee:ff";
const CONTROLLER_LABEL: &str = "DUALSENSE";
const CONTROLLER_PCT: f32 = 80.0;
const PHONE_ID: &str = "kdeconnect:0123456789abcdef0123456789abcdef";
const PHONE_LABEL: &str = "PHONE";
// Under the default battery warning, so the fake shows a warn row.
const PHONE_PCT: f32 = 15.0;

/// A controller and a charging phone, published once.
fn batteries() -> Feed {
    Feed::new(topics::BATTERIES, |context| async move {
        context
            .publisher
            .publish(topics::BATTERIES, &fake_batteries());
        pending::<()>().await;
    })
}

/// Two displays, one of them nearly at its top, and a running Night Light, published once.
fn brightness() -> Feed {
    Feed::new(topics::BRIGHTNESS, |context| async move {
        context
            .publisher
            .publish(topics::BRIGHTNESS, &fake_brightness());
        pending::<()>().await;
    })
}

fn fake_brightness() -> Brightness {
    Brightness {
        displays: vec![
            DisplayBrightness {
                id: "display0".to_owned(),
                label: "GIGA-BYTE TECHNOLOGY CO., LTD. M27Q".to_owned(),
                brightness: 7000,
                max: 10_000,
            },
            DisplayBrightness {
                id: "display1".to_owned(),
                label: "DELL U2723QE".to_owned(),
                brightness: 30,
                max: 100,
            },
        ],
        night_light: NightLight {
            available: true,
            enabled: true,
            inhibited: false,
            running: true,
            temperature: 2500,
            day: false,
        },
    }
}

/// A BlackShark sink with its four EQ profiles, FPS on, published once.
fn audio_profiles() -> Feed {
    Feed::new(topics::AUDIO_PROFILES, |context| async move {
        context
            .publisher
            .publish(topics::AUDIO_PROFILES, &fake_audio_profiles());
        pending::<()>().await;
    })
}

fn fake_audio_profiles() -> AudioProfiles {
    let profile = |name: &str, label: &str, enabled: bool| AudioProfile {
        name: name.to_owned(),
        label: label.to_owned(),
        enabled,
    };
    AudioProfiles {
        sink: Some(AudioSink {
            name: "alsa_output.usb-Razer_Inc_BlackShark_V3_Pro_PS_USB-00.analog-stereo".to_owned(),
            description: "BlackShark V3 Pro PS USB".to_owned(),
        }),
        profiles: vec![
            profile("blackshark-v3-pro-eq", "Music", false),
            profile("blackshark-v3-pro-eq-game", "FPS", true),
            profile("blackshark-v3-pro-eq-voice", "Voice", false),
            profile("blackshark-v3-pro-eq-youtube", "YouTube", false),
        ],
    }
}

fn fake_disk_health() -> DiskHealth {
    DiskHealth {
        drives: DRIVES
            .iter()
            .zip(DRIVE_HEALTH)
            .map(|(drive, (wear_pct, power_on_hours))| DriveHealth {
                serial: drive.serial.to_owned(),
                wear_pct,
                power_on_hours,
            })
            .collect(),
    }
}

fn fake_batteries() -> Batteries {
    Batteries {
        devices: vec![
            Battery {
                id: CONTROLLER_ID.to_owned(),
                label: CONTROLLER_LABEL.to_owned(),
                kind: BatteryKind::Controller,
                pct: Some(CONTROLLER_PCT),
                charging: false,
            },
            Battery {
                id: PHONE_ID.to_owned(),
                label: PHONE_LABEL.to_owned(),
                kind: BatteryKind::Phone,
                pct: Some(PHONE_PCT),
                charging: true,
            },
        ],
    }
}

/// The mockup's `PEERS`: label, latitude, longitude. The mockup gives no socket counts, so they
/// fall one per endpoint down the list, which keeps its order.
const UPLINK_PEERS: [(&str, f32, f32); 6] = [
    ("GITHUB.COM", 39.04, -77.49),
    ("SPOTIFY", 59.33, 18.07),
    ("STEAM", 47.61, -122.33),
    ("DISCORD", 50.11, 8.68),
    ("API.ANTHROPIC.COM", 37.77, -122.42),
    ("TAILNET:PHONE", -22.9, -43.2),
];
const UPLINK_ATTRIBUTION: &str = "IP GEOLOCATION BY DB-IP";

/// The mockup's globe endpoints, published once.
fn uplink() -> Feed {
    Feed::new(topics::UPLINK, |context| async move {
        context.publisher.publish(topics::UPLINK, &mockup_uplink());
        pending::<()>().await;
    })
}

fn mockup_uplink() -> UplinkSnapshot {
    let endpoints: Vec<Endpoint> = UPLINK_PEERS
        .iter()
        .zip((1..=UPLINK_PEERS.len() as u32).rev())
        .map(|(&(label, lat, lon), sockets)| Endpoint {
            label: label.to_owned(),
            lat,
            lon,
            sockets,
            tailnet: label.starts_with("TAILNET:"),
        })
        .collect();
    UplinkSnapshot {
        total: endpoints.len() as u32,
        endpoints,
        attribution: UPLINK_ATTRIBUTION.to_owned(),
    }
}

/// The mockup's session number.
const SESSION_ID: &str = "0412";

/// A session at rest, so a fake run touches neither the screen locker nor logind.
fn session() -> Feed {
    Feed::new(topics::SESSION, |context| async move {
        context.publisher.publish(
            topics::SESSION,
            &SessionSnapshot {
                id: SESSION_ID.to_owned(),
                ..SessionSnapshot::default()
            },
        );
        pending::<()>().await;
    })
}

/// Generic captions, app by app, as `(app id, caption, active, minimized)`.
const WINDOWS: [(&str, &str, bool, bool); 4] = [
    ("org.kde.konsole", "Terminal", true, false),
    ("org.kde.dolphin", "Files \u{2014} Home", false, false),
    ("org.mozilla.firefox", "Web Browser", false, false),
    ("org.kde.kate", "Text Editor", false, true),
];

/// The real desktop feed publishes an empty window list as it starts, and it runs in fake mode too.
const DESKTOP_DEFAULT_SETTLE: Duration = Duration::from_millis(300);

/// A fixed window list, published once; the window calls have nothing to act on in fake mode.
fn windows() -> Feed {
    Feed::new(topics::WINDOWS, |context| async move {
        // After that default, which would otherwise replace this list for good.
        sleep(DESKTOP_DEFAULT_SETTLE).await;
        let windows = WINDOWS
            .iter()
            .zip(1_u32..)
            .map(
                |(&(app_id, caption, active, minimized), number)| WindowInfo {
                    id: format!("{{fake-window-{number}}}"),
                    app_id: app_id.to_owned(),
                    resource_class: app_id.to_owned(),
                    caption: caption.to_owned(),
                    pid: number,
                    active,
                    minimized,
                    ..WindowInfo::default()
                },
            )
            .collect();
        context
            .publisher
            .publish(topics::WINDOWS, &WindowsSnapshot { windows });
        pending::<()>().await;
    })
}

/// Generic apps with a badge, a download and an attention request, as `(desktop id, entry)`.
fn launcher_entries() -> Feed {
    Feed::new(topics::LAUNCHER_ENTRIES, |context| async move {
        let entries = [
            (
                "org.kde.dolphin",
                LauncherEntry {
                    count: None,
                    progress: Some(0.42),
                    urgent: false,
                },
            ),
            (
                "firefox",
                LauncherEntry {
                    count: Some(3),
                    progress: None,
                    urgent: false,
                },
            ),
            (
                "org.kde.kate",
                LauncherEntry {
                    count: None,
                    progress: None,
                    urgent: true,
                },
            ),
        ]
        .into_iter()
        .map(|(id, entry)| (id.to_owned(), entry))
        .collect();
        context
            .publisher
            .publish(topics::LAUNCHER_ENTRIES, &LauncherEntries { entries });
        pending::<()>().await;
    })
}

const TICKER_FAILED_UNITS: u32 = 1;
const TICKER_UPDATES: u32 = 12;
const TICKER_NVIDIA_DRIVER: &str = "580.95.05";

/// The mockup's ticker values, published once.
fn ticker() -> Feed {
    Feed::new(topics::TICKER, |context| async move {
        context.publisher.publish(
            topics::TICKER,
            &TickerSnapshot {
                failed_units: Some(TICKER_FAILED_UNITS),
                firewalld: Some(true),
                updates: Some(TICKER_UPDATES),
                nvidia_driver: Some(TICKER_NVIDIA_DRIVER.to_owned()),
            },
        );
        pending::<()>().await;
    })
}

const RECENT_NEWEST_S: u64 = 1_792_500_000;
const RECENT_STEP_S: u64 = 3600;

/// Generic documents, newest first, published once.
fn recent() -> Feed {
    Feed::new(topics::RECENT, |context| async move {
        let files = [
            ("budget.ods", "~/Documents"),
            ("notes.md", "~/Documents"),
            ("holiday.jpg", "~/Pictures"),
            ("report.pdf", "~/Downloads"),
            ("script.py", "~/Projects"),
        ]
        .into_iter()
        .zip(0u64..)
        .map(|((name, dir), age)| RecentFile {
            path: format!("{}/{name}", dir.replacen('~', "/home/user", 1)),
            name: name.to_owned(),
            dir: dir.to_owned(),
            modified_s: RECENT_NEWEST_S - age * RECENT_STEP_S,
        })
        .collect();
        context
            .publisher
            .publish(topics::RECENT, &RecentFiles { files });
        pending::<()>().await;
    })
}

const CLAUDE_5H_PCT: f64 = 42.0;
const CLAUDE_5H_RESETS_IN_S: u64 = 2 * 3600 + 14 * 60;
const CLAUDE_7D_PCT: f64 = 61.0;
const CLAUDE_7D_RESETS_IN_S: u64 = 3 * 24 * 3600;
const CODEX_PLAN: &str = "plus";
const CODEX_5H_PCT: f64 = 0.0;
const CODEX_5H_RESETS_IN_S: u64 = 4 * 3600 + 59 * 60;
const CODEX_7D_PCT: f64 = 14.0;
const CODEX_7D_RESETS_IN_S: u64 = 2 * 24 * 3600 + 20 * 3600;

/// The mockup's Claude and Codex usage, published once.
fn agents_usage() -> Feed {
    Feed::new(topics::AGENTS_USAGE, |context| async move {
        context
            .publisher
            .publish(topics::AGENTS_USAGE, &mockup_usage(unix_now_s()));
        pending::<()>().await;
    })
}

fn mockup_usage(now_s: u64) -> AgentsUsage {
    let provider = |id: &str,
                    label: &str,
                    plan: Option<&str>,
                    five_hour: (f64, u64),
                    seven_day: (f64, u64)| ProviderUsage {
        id: id.to_owned(),
        label: label.to_owned(),
        plan: plan.map(str::to_owned),
        available: true,
        reason: None,
        read_at_s: now_s,
        windows: [(FIVE_HOURS_S, five_hour), (SEVEN_DAYS_S, seven_day)]
            .into_iter()
            .map(|(length_s, (used_pct, resets_in_s))| UsageWindow {
                length_s,
                used_pct,
                resets_at_s: Some(now_s + resets_in_s),
            })
            .collect(),
    };
    AgentsUsage {
        providers: vec![
            provider(
                claude::ID,
                claude::LABEL,
                None,
                (CLAUDE_5H_PCT, CLAUDE_5H_RESETS_IN_S),
                (CLAUDE_7D_PCT, CLAUDE_7D_RESETS_IN_S),
            ),
            provider(
                codex::ID,
                codex::LABEL,
                Some(CODEX_PLAN),
                (CODEX_5H_PCT, CODEX_5H_RESETS_IN_S),
                (CODEX_7D_PCT, CODEX_7D_RESETS_IN_S),
            ),
        ],
    }
}

const WAITING_FOR: &str = "permission prompt";
const PROJECT_CWD: &str = "/home/u/Codes/proj";
const CONTENT_PLATFORM_CWD: &str = "/home/u/Codes/content-platform";
const IDLE_SESSIONS: u64 = 14;
const IDLE_NEWEST_AGE_S: u64 = 15 * 3600;
const IDLE_OLDEST_AGE_S: u64 = 2 * 24 * 3600;

/// The mockup's fleet, published once.
fn agents_sessions() -> Feed {
    Feed::new(topics::AGENTS_SESSIONS, |context| async move {
        context
            .publisher
            .publish(topics::AGENTS_SESSIONS, &mockup_sessions(unix_now_s()));
        pending::<()>().await;
    })
}

/// In the order the real feed sorts: waiting, busy, idle, newest first within each group.
fn mockup_sessions(now_s: u64) -> AgentsSessions {
    let session = |provider: &str, name: &str, cwd: &str, state, age_s: u64| AgentSession {
        provider: provider.to_owned(),
        id: name.to_lowercase().replace(' ', "-"),
        name: name.to_owned(),
        cwd: cwd.to_owned(),
        state,
        waiting_for: (state == AgentState::Waiting).then(|| WAITING_FOR.to_owned()),
        since_s: now_s - age_s,
        pid: None,
        tmux: None,
    };
    let mut sessions = vec![
        session(
            claude::ID,
            "proj-68",
            PROJECT_CWD,
            AgentState::Waiting,
            11 * 60,
        ),
        session(claude::ID, "proj-65", PROJECT_CWD, AgentState::Busy, 40),
        session(claude::ID, "proj-56", PROJECT_CWD, AgentState::Busy, 60),
        session(
            codex::ID,
            "AGENTS.md draft",
            CONTENT_PLATFORM_CWD,
            AgentState::Busy,
            3 * 60,
        ),
    ];
    sessions.extend((0..IDLE_SESSIONS).map(|index| {
        let age_s = IDLE_NEWEST_AGE_S
            + index * (IDLE_OLDEST_AGE_S - IDLE_NEWEST_AGE_S) / (IDLE_SESSIONS - 1);
        session(
            claude::ID,
            &format!("proj-{:02}", index + 1),
            PROJECT_CWD,
            AgentState::Idle,
            age_s,
        )
    }));
    AgentsSessions { sessions }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_792_500_000;

    #[test]
    fn the_fake_fleet_matches_the_mockup() {
        let sessions = mockup_sessions(NOW);
        assert_eq!(sessions.sessions.len(), 18);
        assert_eq!(
            sessions
                .sessions
                .iter()
                .filter(|s| s.state == AgentState::Waiting)
                .count(),
            1
        );
        assert_eq!(sessions.sessions[0].name, "proj-68");
        let usage = mockup_usage(NOW);
        assert_eq!(usage.providers[0].windows[1].used_pct, 61.0);
        assert_eq!(usage.providers[1].plan.as_deref(), Some("plus"));
    }
}
