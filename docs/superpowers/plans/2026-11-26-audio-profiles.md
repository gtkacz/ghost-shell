# ghost-shell audio profiles Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An `audio-profiles` widget, as a bar chip and a dashboard panel and off by default, that shows which of the current output's WirePlumber smart-filter EQ curves is on and switches between them.

**Architecture:** ghostd gains a feed for topic `audio.profiles` and call `audio.profile_set`. A pure function turns PipeWire's nodes and its `filters` and `default` metadata into the topic, and another turns a call into an ordered list of metadata writes; both are unit-tested. A PipeWire thread (own main loop, as `feeds/spectrum/capture.rs` does) feeds those functions while the topic is wanted and applies the writes. The shell widget renders the topic from a pure `.mjs` and calls the daemon.

**Tech Stack:** Rust (`pipewire` 0.10.1, tokio, serde), QML in Quickshell with GhostKit, Node 24 for `.mjs` tests.

**Spec:** `docs/superpowers/specs/2026-11-26-audio-profiles-design.md`.

## Decisions the spec left to the builder

1. **PipeWire plumbing:** a dedicated thread with its own `MainLoop`, started when the topic becomes wanted and stopped when it is released, with the spectrum feed's retry and backoff. A call that arrives while it is not running is refused with a `warn!` ("no PipeWire connection"); the widget only calls while it shows, so while it subscribes.
2. **Duplicate `filter.smart.name`:** the topic lists one entry per capture node (spec). The call resolves a name to the node with the highest `object.serial` (ids are reused, serials never are), the rule `~/.local/bin/bseq` uses.
3. **Fake mode:** publishes a fixed snapshot once (four profiles, FPS on) and ignores calls, as the fake brightness feed does.
4. **Chip text for stacked curves:** `EQ ×N` with N the number enabled (spec shows `×2`).

## Global Constraints

- Conventional Commits, **no trailer or attribution of any kind**. Stage by explicit path; stage Markdown in its own command. WHY-only comments, braces always, files ≤ 800 lines.
- Headless only (`scripts/qml-smoke.sh`); nothing opens on the user's display before Task 5. Never restart the user's `pipewire`, `wireplumber` or `filter-chain.service`: a PipeWire restart drops Slack and Discord audio.
- Before each commit, as relevant: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `node --test 'shell/tests/*.test.mjs'`.
- Names: topic `audio.profiles` (`topics::AUDIO_PROFILES`), call `audio.profile_set` (`calls::AUDIO_PROFILE_SET`), widget id `audio-profiles`, config `[bar.audio_profiles] enabled = false`.
- Metadata: object `filters`, key `filter.smart.disabled`, values `"true"`/`"false"` (type `None`), subject = capture node id. Object `default`, key `default.audio.sink`, value JSON `{"name": "<node.name>"}`.
- Copy: chip `EQ <LABEL>`, `EQ OFF`, `EQ ×N`; list title `EQ · <SINK>`; last row `OFF`; active marker `▸` plus text `ACTIVE`; empty panel `NO EQ PROFILES`. Labels and the sink are shown upper-cased.

## Review Focus

1. **Default output switches to one without curves** (Bluetooth, onboard): the chip hides, a placed panel shows `NO EQ PROFILES` with the new sink. Pinned in Task 1 (`profiles` with no matching filters) and Task 4 (`chipVisible` / `panelEmpty`).
2. **`filter-chain.service` restarts while the chip shows:** nodes vanish and come back with new ids while metadata for the old ids remains. Metadata for an id with no node must be ignored, and the new nodes read their config default. Pinned in Task 1.
3. **PipeWire itself restarts:** the thread's connection ends; the feed must reconnect with backoff and republish, never leave a stale ACTIVE. Pinned in Task 2 (fake `start` that ends, then succeeds).
4. **A `filter.smart.target` with a non-string value** (e.g. `{ object.serial = 79 }`): compared as strings, as WirePlumber's `tostring` does. Pinned in Task 1.
5. **A click lands after the default output changed** (the name is not a profile of the current sink): refused, nothing written. Pinned in Task 1 (`switch_writes`).

---

### Task 1: Protocol types and the pure model

**Files:**
- Modify: `crates/ghost-proto/src/lib.rs` (topic and call constants; `calls::ALL` becomes `[&str; 21]`)
- Modify: `crates/ghost-proto/src/snapshot.rs` (snapshot types)
- Create: `crates/ghostd/src/feeds/audio_profiles/mod.rs` (module root; only `pub mod model;` in this task)
- Create: `crates/ghostd/src/feeds/audio_profiles/model.rs`
- Modify: `crates/ghostd/src/feeds/mod.rs` (`pub mod audio_profiles;`)
- Test: `crates/ghostd/tests/audio_profiles.rs`

**Interfaces:**
- Produces, in `ghost_proto`:
  - `topics::AUDIO_PROFILES: &str = "audio.profiles"`; `calls::AUDIO_PROFILE_SET: &str = "audio.profile_set"` with doc `` `{"name": "<filter.smart.name>"}` or `{"name": null}` ``, added to `calls::ALL`.
  - `AudioProfiles { sink: Option<AudioSink>, profiles: Vec<AudioProfile> }`, `AudioSink { name: String, description: String }`, `AudioProfile { name: String, label: String, enabled: bool }`; all `Debug, Clone, PartialEq, Eq, Default (AudioProfiles only), Serialize, Deserialize`, field names as written (they are the JSON).
- Produces, in `ghostd::feeds::audio_profiles::model`:
  - `pub struct Node { pub id: u32, pub serial: u64, pub props: BTreeMap<String, String> }`
  - `pub struct Graph { pub nodes: Vec<Node>, pub disabled: BTreeMap<u32, String>, pub default_sink: Option<String> }` where `disabled` is the `filters` metadata's `filter.smart.disabled` by subject and `default_sink` the `name` parsed from `default.audio.sink`.
  - `pub fn profiles(graph: &Graph) -> AudioProfiles`
  - `pub fn switch_writes(graph: &Graph, name: Option<&str>) -> Result<Vec<(u32, bool)>, Refused>`: `(node id, disabled)` pairs, every `true` before the `false`.
  - `#[derive(Debug, PartialEq, Eq, thiserror::Error)] pub enum Refused { #[error("no default sink")] NoSink, #[error("{0:?} is not a profile of the default sink")] Unknown(String) }`

- [ ] **Step 1: Write the failing tests** in `crates/ghostd/tests/audio_profiles.rs`, with a helper `filter(id, serial, smart_name, description, target_json, disabled_prop: Option<&str>) -> Node` (props `media.class = Audio/Sink`, `filter.smart = true`, `filter.smart.name`, `node.description`, `filter.smart.target`, optional `filter.smart.disabled`) and `sink(id, name, nick) -> Node`:

```rust
#[test] fn lists_only_the_filters_that_target_the_default_sink_sorted_by_smart_name()
// two filters on sink A ("b-eq" "(FPS)", "a-eq" "(Music)"), one on sink B, one with no target; default A
// => profiles names ["a-eq", "b-eq"], labels ["Music", "FPS"]; sink == AudioSink{name: A, description: <A's nick>}
#[test] fn the_sink_description_falls_back_to_node_description_without_a_nick()
#[test] fn metadata_overrides_the_node_property_and_absence_means_enabled()
// prop "true" + metadata "false" => enabled; no prop + metadata "true" => disabled; nothing set => enabled
#[test] fn metadata_for_an_id_with_no_node_is_ignored()
// disabled = {999: "true"}, the only filter has id 5 and no prop => enabled
#[test] fn the_label_is_the_last_parenthesised_text_else_the_description_else_the_smart_name()
// "BlackShark V3 Pro EQ (Music)" => "Music"; "Plain EQ" => "Plain EQ"; no description => smart name; "A (x) (Y)" => "Y"
#[test] fn a_numeric_target_value_matches_as_a_string()
// target r#"{ "object.serial": 79 }"# matches a sink whose props has object.serial = "79"
#[test] fn no_default_sink_publishes_a_null_sink_and_no_profiles()
#[test] fn switching_disables_the_others_before_enabling_the_choice()
// profiles 1 "a", 2 "b", 3 "c"; switch_writes(Some("b")) == Ok(vec![(1, true), (3, true), (2, false)])
#[test] fn off_disables_every_profile()
#[test] fn a_name_that_is_not_a_profile_of_the_default_sink_is_refused()
// filter "x" targets sink B, default is A => Err(Refused::Unknown("x".into())); no sink => Err(Refused::NoSink)
#[test] fn a_duplicated_name_switches_only_the_node_with_the_highest_serial()
// ids 50 (serial 50) and 153 (serial 153) both "a-eq", plus "b-eq" id 102: Some("a-eq") => [(50, true), (102, true), (153, false)]
```

The duplicate's older copy is written `true` because it is "another profile of the sink" by node; this keeps it off.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p ghostd --test audio_profiles`
Expected: compile errors for the missing `model` module and types.

- [ ] **Step 3: Add the constants and snapshot types, then implement `profiles` and `switch_writes`.** A filter is a node whose props have `media.class == "Audio/Sink"`, `filter.smart == "true"` and a `filter.smart.target`. It matches when the target parses as a JSON object and every entry equals the sink's prop of that key, with JSON strings compared by content and other JSON values by `to_string()`. A target that does not parse matches nothing. Enabled is `graph.disabled.get(&id)` if present, else the `filter.smart.disabled` prop, else enabled, where `"true"` means disabled.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p ghostd --test audio_profiles && cargo test -p ghost-proto`
Expected: PASS (fix any test in `ghost-proto` that pins `calls::ALL`'s length).

- [ ] **Step 5: Commit**

```bash
git add crates/ghost-proto/src/lib.rs crates/ghost-proto/src/snapshot.rs crates/ghostd/src/feeds/mod.rs crates/ghostd/src/feeds/audio_profiles/mod.rs crates/ghostd/src/feeds/audio_profiles/model.rs crates/ghostd/tests/audio_profiles.rs
git commit -m "feat(audio-profiles): model smart-filter EQ profiles from PipeWire state"
```

### Task 2: The feed and its PipeWire thread

**Files:**
- Modify: `crates/ghostd/src/feeds/audio_profiles/mod.rs` (the feed)
- Create: `crates/ghostd/src/feeds/audio_profiles/pw.rs` (the thread)
- Modify: `crates/ghostd/src/main.rs` (`host_feeds`: add `feeds::audio_profiles::feed()` after `feeds::spectrum::feed()`)
- Modify: `crates/ghostd/tests/feeds.rs` (add `topics::AUDIO_PROFILES` to its topic list)
- Test: `crates/ghostd/tests/audio_profiles.rs`

**Interfaces:**
- Consumes: `model::{Graph, profiles, switch_writes}` from Task 1.
- Produces:
  - `pub fn feed() -> Feed` and `pub fn feed_with(start: impl FnMut() -> io::Result<Connection> + Send + 'static) -> Feed` (the test seam, as the spectrum feed's `run(context, start)`).
  - `pub struct Connection { pub graph: tokio::sync::watch::Receiver<Graph>, pub writes: tokio::sync::mpsc::UnboundedSender<Vec<(u32, bool)>>, ended: … }` with `pub fn ended(&self) -> impl Future<Output = ()>` and `pub async fn stop(self)`. `pw::Connection::start() -> io::Result<Connection>` is the real one.

- [ ] **Step 1: Write the failing tests** (in-process feed with a fake `start`, using the harness `crates/ghostd/tests/agents.rs` and `brightness.rs` use to run a feed against a demand channel):

```rust
#[tokio::test] async fn publishes_the_model_while_wanted_and_republishes_on_change()
// fake graph watch: send graph A => topic == profiles(A); send graph B => topic == profiles(B)
#[tokio::test] async fn does_not_connect_until_the_topic_is_wanted()
// start counter stays 0 until demand contains "audio.profiles"
#[tokio::test] async fn a_call_sends_the_writes_switch_writes_returns()
// call audio.profile_set {"name": "b"} => writes receiver gets [(1,true),(3,true),(2,false)]
#[tokio::test] async fn a_refused_call_sends_nothing()
// {"name": "nope"} and {"name": 5} => writes receiver stays empty
#[tokio::test] async fn reconnects_after_the_connection_ends()
// first fake Connection ends at once; second start() call happens within RETRY_FIRST * 2 (use tokio::time::pause)
```

- [ ] **Step 2: Run to see them fail**

Run: `cargo test -p ghostd --test audio_profiles`
Expected: compile errors for `feed_with`/`Connection`.

- [ ] **Step 3: Implement the feed in `mod.rs`.** The loop: `until_wanted`, `start()`, publish `profiles(&graph)` on every graph change that differs from the last published, until `until_unwanted` or `ended()`; then `stop()`. Retry with `RETRY_FIRST`/`RETRY_CAP` the spectrum feed defines (reuse its constants' values: copy them as named consts here). Calls are served on a `select!` branch for the feed's lifetime: parse `args.name` as `Option<String>` (anything else is refused), run `switch_writes` on the current graph, send the result on `writes`; with no connection, `warn!` and drop. Refusals are `warn!` only (spec).

- [ ] **Step 4: Implement `pw.rs`.** A thread with its own `pw::main_loop::MainLoop`, a registry listener that keeps every `Node` global's id, `object.serial` and props, binds the `Metadata` globals whose `metadata.name` is `filters` and `default`, and tracks `filter.smart.disabled` by subject and `default.audio.sink`. After each registry or metadata event it sends the new `Graph` on the `watch` (send only when changed). Writes arrive through a `pipewire::channel` attached to the loop and are applied in order with `Metadata::set_property(id, "filter.smart.disabled", None, Some("true"|"false"))` on the `filters` proxy. A core error or the core's `done` after a disconnect ends the loop and resolves `ended`. `stop()` quits the loop and joins with the spectrum capture's stop timeout.

- [ ] **Step 5: Run the tests and the workspace checks**

Run: `cargo test -p ghostd --test audio_profiles --test feeds && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS, no warnings.

- [ ] **Step 6: Check against the live PipeWire, read-only**

Run: `cargo build -p ghostd && (target/debug/ghostd run --socket /tmp/ap.sock & echo $! > /tmp/ap.pid) && sleep 1 && uv run --no-project python -I scripts/topic-tap.py /tmp/ap.sock 3 audio.profiles; kill "$(cat /tmp/ap.pid)"`
Expected: `sink.description == "BlackShark V3 Pro PS USB"`, five profiles in the order Music, FPS, Voice, YouTube plus the stale `BlackShark V3 Pro EQ` copy until the next reboot, exactly one `enabled: true`. Do not send a call here.

- [ ] **Step 7: Commit**

```bash
git add crates/ghostd/src/feeds/audio_profiles/mod.rs crates/ghostd/src/feeds/audio_profiles/pw.rs crates/ghostd/src/main.rs crates/ghostd/tests/feeds.rs crates/ghostd/tests/audio_profiles.rs
git commit -m "feat(audio-profiles): publish audio.profiles and serve audio.profile_set"
```

### Task 3: Config switch, bar slot and fake feed

**Files:**
- Modify: `crates/ghost-proto/src/config.rs` (`BarAudioProfiles { pub enabled: bool }` beside `BarAgents`, same derives; `BarConfig.audio_profiles: BarAudioProfiles` after `agents`)
- Modify: `crates/ghost-proto/src/bar.rs` (`slot("audio-profiles")` in `tail()` right after `slot("agents")`; extend the comment above `tail` to name it)
- Modify: `crates/ghostd/src/widgets/resolve.rs` (`AUDIO_PROFILES_WIDGET: &str = "audio-profiles"` in `is_switched_on`, reading `config.audio_profiles.enabled`)
- Modify: `crates/ghostd/src/config/default.toml` (section after `[bar.agents]`: comment `# The EQ profile chip: switches between the default output's WirePlumber smart filters.` and `enabled = false`)
- Modify: `crates/ghostd/src/fake/feeds.rs` (`audio_profiles()` in `feeds()`)
- Test: `crates/ghostd/tests/config_bar.rs`

**Interfaces:**
- Consumes: `AudioProfiles` types and `topics::AUDIO_PROFILES` from Task 1.
- Produces: the resolved bar places `audio-profiles` only while `[bar.audio_profiles] enabled = true`.

- [ ] **Step 1: Write the failing tests** in `config_bar.rs`: extend `the_status_readout_and_the_agents_chip_are_off_in_every_preset_by_default` to state the chip is off too (its assertion already lists the four default widgets, so rename it `…_the_agents_chip_and_the_eq_chip_are_off…` and keep the assertion), and add:

```rust
#[test] fn enabling_the_eq_chip_places_it_after_the_agents_chip()
// "[bar.agents]\nenabled = true\n[bar.audio_profiles]\nenabled = true\n", layout A
// => ["media", "agents", "audio-profiles", "tray", "view-chip", "bar-clock"]
```

- [ ] **Step 2: Run to see it fail**

Run: `cargo test -p ghostd --test config_bar`
Expected: FAIL (unknown field `audio_profiles` from `deny_unknown_fields`).

- [ ] **Step 3: Implement the config, the slot, the gate and the fake feed.** The fake publishes once, then `pending()`: sink `{name: "alsa_output.usb-Razer_Inc_BlackShark_V3_Pro_PS_USB-00.analog-stereo", description: "BlackShark V3 Pro PS USB"}`, profiles `blackshark-v3-pro-eq` "Music" off, `blackshark-v3-pro-eq-game` "FPS" on, `blackshark-v3-pro-eq-voice` "Voice" off, `blackshark-v3-pro-eq-youtube` "YouTube" off.

- [ ] **Step 4: Run the tests**

Run: `cargo test --workspace`
Expected: PASS, including `config_load.rs` against the edited `default.toml`.

- [ ] **Step 5: Commit**

```bash
git add crates/ghost-proto/src/config.rs crates/ghost-proto/src/bar.rs crates/ghostd/src/widgets/resolve.rs crates/ghostd/src/config/default.toml crates/ghostd/src/fake/feeds.rs crates/ghostd/tests/config_bar.rs
git commit -m "feat(audio-profiles): add the off-by-default bar slot and fake feed"
```

### Task 4: The widget

**Files:**
- Create: `widgets/audio-profiles/manifest.toml` (`id = "audio-profiles"`, `name = "EQ profiles"`, `version = "0.1.0"`, `api = 1`, `kinds = ["bar", "panel"]`, `requires = ["audio.profiles"]`, `animates = false`, `[settings.style]` enum `["chip", "panel"]` default `"chip"`)
- Create: `widgets/audio-profiles/profiles.mjs`
- Create: `widgets/audio-profiles/Widget.qml` (as `widgets/agents/Widget.qml`: `Panel`, `inBar` from `settings.style`, `label: "EQ"`, a `Loader` choosing chip or list)
- Create: `widgets/audio-profiles/ProfilesChip.qml` (chip text plus `BarPopup` holding a `ProfilesList`, as `AgentsChip.qml` opens `AgentsPopup`)
- Create: `widgets/audio-profiles/ProfilesList.qml` (title row and one row per `rows()` item; a click calls `Data.call("audio.profile_set", { name })` and emits `picked()`, which the chip uses to close its popup)
- Create: `scripts/audio-profiles-smoke.toml`; Modify: `Makefile` (target `smoke-audio-profiles`, added to `.PHONY`)
- Test: `shell/tests/audio-profiles.test.mjs`

**Interfaces:**
- Consumes: topic `audio.profiles` (shape in Task 1), call `audio.profile_set`.
- Produces, from `profiles.mjs`: `chipVisible(topic) -> bool`, `chipText(topic) -> string`, `isStacked(topic) -> bool`, `title(topic) -> string`, `panelEmpty(topic) -> bool`, `rows(topic) -> Array<{ name: string|null, text: string, active: boolean }>`.

- [ ] **Step 1: Write the failing tests**

```js
// t = { sink: { name: 's', description: 'BlackShark V3 Pro PS USB' }, profiles: [p('a','Music',false), p('b','FPS',true)] }
test('the chip names the active profile in capitals', () => assert.equal(chipText(t), 'EQ FPS'));
test('no profile on reads EQ OFF', ...);                         // 'EQ OFF'
test('two on reads EQ ×2 and is stacked', ...);                  // 'EQ ×2', isStacked === true
test('the chip hides without profiles or without a sink', ...);  // chipVisible({sink, profiles: []}) === false; chipVisible({sink: null, profiles: []}) === false; null topic => false
test('the panel is empty but shown when the sink has no profiles', ...); // panelEmpty === true, title === 'EQ · BLACKSHARK V3 PRO PS USB'
test('rows end with OFF, active when nothing is on', ...);
// rows(t) => [{name:'a',text:'MUSIC',active:false},{name:'b',text:'FPS',active:true},{name:null,text:'OFF',active:false}]
// with every profile off, the OFF row is active
```

- [ ] **Step 2: Run to see them fail**

Run: `node --test shell/tests/audio-profiles.test.mjs`
Expected: FAIL, module not found.

- [ ] **Step 3: Implement `profiles.mjs`**, then the QML. Active rows show `▸` before and `ACTIVE` after the text (never colour alone); stacked uses the warn style the agents chip uses for waiting sessions. The chip's `implicitWidth` is 0 while `!chipVisible`. The panel never hides; with `panelEmpty` it shows the title and `NO EQ PROFILES`.

- [ ] **Step 4: Run the logic tests**

Run: `node --test 'shell/tests/*.test.mjs'`
Expected: PASS.

- [ ] **Step 5: Smoke-test the widget headless.** `scripts/audio-profiles-smoke.toml`: comment in the agents-smoke style, `[bar.audio_profiles] enabled = true`, and `[layout.views.v1]` with `default = 0` and `tabs = [{ widget = "audio-profiles", title = "EQ", settings = { style = "panel" } }, { widget = "uplink", title = "UPLINK" }]`.

Run: `make smoke-audio-profiles && make smoke`
Expected: both pass with no QML errors in the shell log.

- [ ] **Step 6: Commit**

```bash
git add widgets/audio-profiles shell/tests/audio-profiles.test.mjs scripts/audio-profiles-smoke.toml Makefile
git commit -m "feat(audio-profiles): add the EQ chip and panel"
```

### Task 5: Install, live check and README

**Files:**
- Modify: `README.md` (a "### EQ profiles (optional)" section after "### LLM agents (optional)", and a "### The EQ profiles feed" entry under Performance)

- [ ] **Step 1: Install and enable on the live desktop.** Run `scripts/install.sh`, add `[bar.audio_profiles]\nenabled = true` to `~/.config/ghost-shell/config.toml` (saving applies it), then `systemctl --user restart ghostd ghost-shell`.
Expected: the bar shows `EQ <current curve>`.

- [ ] **Step 2: Switch through the chip and confirm with PipeWire.** Pick each profile and OFF in the popup; after each, `pw-metadata -n filters` shows `"false"` under exactly the chosen capture node (none for OFF) and `"true"` under the others, and the chip follows. Put the user back on the curve they were on before Step 2.

- [ ] **Step 3: Measure** `ghostd` with `scripts/measure-cpu.sh`, one 60 s reading with the chip off and one with it on, as "The agents feeds" entry does, and record both plus the method in the new Performance entry.

- [ ] **Step 4: Write the README section**: what the chip and panel show, the config key, the panel's `tabs` entry `{ widget = "audio-profiles", title = "EQ", settings = { style = "panel" } }`, that profiles are the default output's WirePlumber smart filters named from the text in brackets of their `node.description`, and that the curve after a restart is whatever the PipeWire config enables.

- [ ] **Step 5: Commit**

```bash
git add README.md
git commit -m "docs(readme): document the EQ profiles chip and its cost"
```
