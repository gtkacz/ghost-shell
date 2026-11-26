# ghost-shell audio profiles: design

## Intent

The user keeps several EQ curves for their headset (a Razer BlackShark V3 Pro): music, FPS gaming, voice meetings,
YouTube, and off. They switch between them several times a day, today by typing `bseq music|game|voice|youtube|off` in a
terminal. Switching should be trivial: one glance shows which curve is on, and a couple of clicks change it.

This is one widget, **audio-profiles**, usable both as a bar chip and as a dashboard panel. Like the agents chip, it is
off by default.

## How the curves exist today (verified on this machine, 2026-11-26)

- Each curve is a PipeWire `libpipewire-module-filter-chain` instance whose capture node (`media.class = Audio/Sink`) is a
  WirePlumber 0.5 **smart filter**: `filter.smart = true`, a `filter.smart.name`, and a `filter.smart.target` match
  object (here `{ node.name = "alsa_output.usb-Razer_…analog-stereo" }`). WirePlumber splices an enabled smart filter
  between any stream and its target device, transparently; the device stays the default sink.
- They live in `~/.config/pipewire/filter-chain.conf.d/60-blackshark-v3-pro-eq.conf`, run by `filter-chain.service`.
  Descriptions are `BlackShark V3 Pro EQ (Music)`, `… EQ (FPS)`, `… EQ (Voice)`, `… EQ (YouTube)`; the music one was
  renamed from a bare `BlackShark V3 Pro EQ` for this design (user's decision, 2026-11-26).
- Enabled or not is `filter.smart.disabled`: WirePlumber reads it from the `filters` metadata object under the capture
  node's id first, then from the node's property. Only `music` lacks `filter.smart.disabled = true` in its config, so after
  a restart only it is on. If two are enabled, WirePlumber chains both, which doubles the EQ.
- ghostd already links `pipewire` 0.10.1 (the spectrum capture runs its own PipeWire main loop on a thread). That crate
  exposes `Metadata::set_property` and a property listener, so ghostd can read and write `filters` metadata natively.

## Goals

- A **profile** is a smart filter (an `Audio/Sink` capture node with `filter.smart = true`) whose `filter.smart.target`
  matches the current default sink. ghostd discovers them; nothing about this headset is hard-coded and nothing is
  listed in ghost-shell's config (user's decision, 2026-11-26).
- Switching to a profile enables it and disables every other profile of the same sink, in that order: others first, so
  two curves are never stacked even for a moment. `OFF` disables them all.
- The chip shows the active profile's name; a click opens a list of the sink's profiles plus `OFF`; picking one switches
  and closes the list. There is no wheel or single-click switching: every switch re-routes the audio, so one must never
  happen by accident (review, 2026-11-26).
- The panel shows the same list, always open, with the sink's description as its title.
- The active state is never colour alone (the user is colour-blind): a marker and the word `ACTIVE`.
- Off by default: `[bar.audio_profiles] enabled = false`; as a panel it appears only where a view's `tabs` place it.

## Non-goals

- Remembering the last pick across restarts. After a reboot or a `filter-chain` restart, whatever the PipeWire config
  enables is what is on (user's decision, 2026-11-26).
- A keyboard shortcut, switching automatically per app or per game, and creating or editing curves from the shell.
- Source-side (microphone) filters, and smart filters with no `filter.smart.target` (those follow every default sink, so
  they are global effects, not a device's profiles).
- Replacing `bseq`. It keeps working; both write the same metadata.

## Anti-goals

- Running a shell command, or `bseq`, from ghostd or the shell. Every other action goes through a ghostd call; this one
  does too, with no config-supplied commands.
- Restarting PipeWire, WirePlumber or `filter-chain.service`. A PipeWire restart drops Slack and Discord audio; switching
  must never disturb what is playing beyond the curve change itself.
- Anything that costs CPU while nothing changes: no polling. The topic updates from PipeWire's registry and metadata
  events only.

## Constraints

- The shell never runs processes; actions are `ClientMsg::Call` methods listed in `ghost_proto::calls::ALL`, and state is a
  topic. Agents working on this repo stay headless (`scripts/qml-smoke.sh`, `scripts/headless-kwin.sh`).
- `ghostd run --fake` must publish a plausible `audio.profiles` and accept the call, so the smoke tests and the gallery work
  without PipeWire filters.
- The topic is built by a pure function from (nodes, `filters` metadata, default sink), with `cargo test` cases for at
  least: a filter with no `filter.smart.target`, a metadata value overriding the node's `filter.smart.disabled`, and a
  description with no parentheses. A reversed precedence would show a disabled curve as ACTIVE after the first switch.
- Widget logic that can be pure goes in an `.mjs` file with node tests (`shell/tests/*.test.mjs` pattern, as
  `widgets/media/audio.mjs` does).
- Every accepted change is installed with `scripts/install.sh`, and its cost goes in README.md's "Performance" section.

## Approaches considered

1. **Discover smart filters from PipeWire (chosen, 2026-11-26).** Works with no configuration, follows any device the user
   sets filters up for, and reads the real state, so it cannot drift from `bseq` or manual `pw-metadata` edits. Naming
   lives in the PipeWire config.
2. **Profiles as commands listed in config** (`name = "FPS", run = "bseq game"`). Most flexible, but ghostd could not know
   which one is active without a second command, and it would be the first place ghost-shell runs arbitrary commands.
3. **The four curves hard-coded.** Fastest to build; fits one machine, which is wrong for a shell meant to be shared.

## Design

### Daemon: topic `audio.profiles`

Published on change, retained, demand-driven like other topics (no PipeWire connection while nobody subscribes). Shape:

```json
{
  "sink": { "name": "alsa_output.usb-Razer_…analog-stereo", "description": "BlackShark V3 Pro PS USB" },
  "profiles": [
    { "name": "blackshark-v3-pro-eq", "label": "Music", "enabled": false },
    { "name": "blackshark-v3-pro-eq-game", "label": "FPS", "enabled": true }
  ]
}
```

- `sink` is the current default audio sink (`default` metadata, key `default.audio.sink`), or `null` with no sink. Its
  `description` is the sink node's `node.nick` (here "BlackShark V3 Pro PS USB"), else its `node.description`; the panel
  and the popup title use it upper-cased (designer's call, 2026-11-26).
- `profiles` lists the smart filters targeting it, one entry per `filter.smart.name`, taken from the node with the
  highest `object.serial` (the node the call switches), in the order of their `filter.smart.name`. Empty when the sink
  has none. `filter.smart.target` is SPA-JSON as PipeWire stores it (`{ node.name = "…" }`), not strict JSON.
- `label` is the text inside the last pair of parentheses in `node.description`, else the whole `node.description`, else
  `filter.smart.name`.
- A filter **matches** the sink when every key of its `filter.smart.target` object equals the sink node's property of that
  name, compared as strings, the rule WirePlumber's `filter-utils.lua` applies.
- **Enabled** follows WirePlumber's precedence: the `filters` metadata value for the node id if set, else the node's
  `filter.smart.disabled` property, else enabled. `"true"` means disabled.

### Daemon: call `audio.profile_set`

`args`: `{ "name": "<filter.smart.name>" }` to select one, or `{ "name": null }` for `OFF`. ghostd writes
`filter.smart.disabled = "true"` under the node id of every other profile of the current sink, then `"false"` under the
chosen one's. An unknown name changes nothing and is refused the way `feeds/brightness.rs` refuses bad
arguments: an internal `CallError::Refused`, logged with `warn!`, with no reply to the client, since calls are
fire-and-forget (builder's call, accepted 2026-11-26). The topic then reflects the result from the metadata events, not
from what the call assumed, so the widget never shows a switch that did not happen.

### Shell: widget `audio-profiles`

Folder `widgets/audio-profiles/`, `kinds = ["bar", "panel"]`, `requires = ["audio.profiles"]`, `settings.style` `chip` or
`panel` (default `chip`), mirroring `widgets/agents/`.

```
bar:    … ▸ EQ FPS ▾   🔔  12:41

popup / panel:
┌ EQ · BLACKSHARK V3 PRO PS USB ┐
│   MUSIC                       │
│ ▸ FPS          ACTIVE         │
│   VOICE                       │
│   YOUTUBE                     │
│   OFF                         │
└───────────────────────────────┘
```

- The chip is hidden while `profiles` is empty or `sink` is null, so it takes no bar space on an output without curves.
- When no profile is enabled the chip reads `EQ OFF`; when two or more are, it reads `EQ ×2` in the warn style (stacked
  curves), and the list marks each enabled one.
- The panel shows `NO EQ PROFILES` with the sink's description when the sink has none, so a placed panel never vanishes
  from its tab.
- Config: `[bar.audio_profiles] enabled = false` in `crates/ghostd/src/config/default.toml`, a `BarAudioProfiles` struct
  beside `BarAgents`, and a `slot("audio-profiles")` in `bar.rs`'s `tail()` next to `agents`, shown only while enabled.

## Left to the builder

- The PipeWire plumbing in ghostd: a dedicated thread with its own main loop like the spectrum capture, or a shared one.
- The popup's exact styling within GhostKit.
- The fake data's content and the README performance method, following the agents feed's precedent.
