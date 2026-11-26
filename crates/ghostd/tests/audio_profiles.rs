use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ghost_proto::{AudioSink, ResolvedConfig, calls, topics};
use ghostd::feeds::audio_profiles::model::{Graph, Node, Refused, profiles, switch_writes};
use ghostd::feeds::audio_profiles::{Connection, RETRY_FIRST, feed_with};
use ghostd::server::{Call, FeedContext, Publisher};
use serde_json::{Value, json};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

const WAIT: Duration = Duration::from_secs(5);

const SINK_A: &str = "alsa_output.a";
const SINK_B: &str = "alsa_output.b";

fn node(id: u32, serial: u64, props: &[(&str, &str)]) -> Node {
    Node {
        id,
        serial,
        props: props
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn sink(id: u32, name: &str, nick: Option<&str>) -> Node {
    let mut sink = node(
        id,
        u64::from(id),
        &[
            ("media.class", "Audio/Sink"),
            ("node.name", name),
            ("node.description", "Described"),
            ("object.serial", &id.to_string()),
        ],
    );
    if let Some(nick) = nick {
        sink.props.insert("node.nick".to_owned(), nick.to_owned());
    }
    sink
}

fn filter(
    id: u32,
    serial: u64,
    smart_name: &str,
    description: Option<&str>,
    target_json: Option<&str>,
    disabled_prop: Option<&str>,
) -> Node {
    let mut filter = node(
        id,
        serial,
        &[
            ("media.class", "Audio/Sink"),
            ("filter.smart", "true"),
            ("filter.smart.name", smart_name),
        ],
    );
    for (key, value) in [
        ("node.description", description),
        ("filter.smart.target", target_json),
        ("filter.smart.disabled", disabled_prop),
    ] {
        if let Some(value) = value {
            filter.props.insert(key.to_owned(), value.to_owned());
        }
    }
    filter
}

fn target(sink: &str) -> String {
    format!(r#"{{ "node.name": "{sink}" }}"#)
}

fn graph(nodes: Vec<Node>, default_sink: Option<&str>) -> Graph {
    Graph {
        nodes,
        disabled: BTreeMap::new(),
        default_sink: default_sink.map(str::to_owned),
    }
}

fn simple(names: &[(u32, &str)]) -> Graph {
    let mut nodes = vec![sink(100, SINK_A, None)];
    nodes.extend(
        names
            .iter()
            .map(|(id, name)| filter(*id, u64::from(*id), name, None, Some(&target(SINK_A)), None)),
    );
    graph(nodes, Some(SINK_A))
}

#[test]
fn lists_only_the_filters_that_target_the_default_sink_sorted_by_smart_name() {
    let graph = graph(
        vec![
            sink(1, SINK_A, Some("Speakers")),
            sink(2, SINK_B, Some("Other")),
            filter(
                10,
                10,
                "b-eq",
                Some("EQ (FPS)"),
                Some(&target(SINK_A)),
                None,
            ),
            filter(
                11,
                11,
                "a-eq",
                Some("EQ (Music)"),
                Some(&target(SINK_A)),
                None,
            ),
            filter(
                12,
                12,
                "c-eq",
                Some("EQ (Other)"),
                Some(&target(SINK_B)),
                None,
            ),
            filter(13, 13, "d-eq", Some("EQ (None)"), None, None),
        ],
        Some(SINK_A),
    );
    let published = profiles(&graph);
    let names: Vec<_> = published.profiles.iter().map(|p| p.name.as_str()).collect();
    let labels: Vec<_> = published
        .profiles
        .iter()
        .map(|p| p.label.as_str())
        .collect();
    assert_eq!(names, ["a-eq", "b-eq"]);
    assert_eq!(labels, ["Music", "FPS"]);
    assert_eq!(
        published.sink,
        Some(AudioSink {
            name: SINK_A.to_owned(),
            description: "Speakers".to_owned()
        })
    );
}

#[test]
fn the_sink_description_falls_back_to_node_description_without_a_nick() {
    let published = profiles(&graph(vec![sink(1, SINK_A, None)], Some(SINK_A)));
    assert_eq!(published.sink.unwrap().description, "Described");
}

#[test]
fn metadata_overrides_the_node_property_and_absence_means_enabled() {
    let mut graph = graph(
        vec![
            sink(1, SINK_A, None),
            filter(10, 10, "a", None, Some(&target(SINK_A)), Some("true")),
            filter(11, 11, "b", None, Some(&target(SINK_A)), None),
            filter(12, 12, "c", None, Some(&target(SINK_A)), None),
        ],
        Some(SINK_A),
    );
    graph.disabled.insert(10, "false".to_owned());
    graph.disabled.insert(11, "true".to_owned());
    let enabled: Vec<_> = profiles(&graph)
        .profiles
        .iter()
        .map(|p| p.enabled)
        .collect();
    assert_eq!(enabled, [true, false, true]);
}

#[test]
fn unparseable_metadata_falls_back_to_the_node_property_which_reads_like_parse_bool() {
    let mut graph = graph(
        vec![
            sink(1, SINK_A, None),
            filter(10, 10, "a", None, Some(&target(SINK_A)), Some("true")),
            filter(11, 11, "b", None, Some(&target(SINK_A)), Some("1")),
            filter(12, 12, "c", None, Some(&target(SINK_A)), Some("yes")),
        ],
        Some(SINK_A),
    );
    graph.disabled.insert(10, "garbage".to_owned());
    let enabled: Vec<_> = profiles(&graph)
        .profiles
        .iter()
        .map(|p| p.enabled)
        .collect();
    assert_eq!(enabled, [false, false, true]);
}

#[test]
fn metadata_for_an_id_with_no_node_is_ignored() {
    let mut graph = graph(
        vec![
            sink(1, SINK_A, None),
            filter(5, 5, "a", None, Some(&target(SINK_A)), None),
        ],
        Some(SINK_A),
    );
    graph.disabled.insert(999, "true".to_owned());
    assert!(profiles(&graph).profiles[0].enabled);
}

#[test]
fn the_label_is_the_last_parenthesised_text_else_the_description_else_the_smart_name() {
    let described = |description| {
        let graph = graph(
            vec![
                sink(1, SINK_A, None),
                filter(5, 5, "smart", description, Some(&target(SINK_A)), None),
            ],
            Some(SINK_A),
        );
        profiles(&graph).profiles[0].label.clone()
    };
    assert_eq!(described(Some("BlackShark V3 Pro EQ (Music)")), "Music");
    assert_eq!(described(Some("Plain EQ")), "Plain EQ");
    assert_eq!(described(None), "smart");
    assert_eq!(described(Some("A (x) (Y)")), "Y");
    assert_eq!(described(Some("Plain EQ ()")), "Plain EQ ()");
}

#[test]
fn a_numeric_target_value_matches_as_a_string() {
    let mut speakers = sink(1, SINK_A, None);
    speakers
        .props
        .insert("object.serial".to_owned(), "79".to_owned());
    let graph = graph(
        vec![
            speakers,
            filter(5, 5, "a", None, Some("{ object.serial = 79 }"), None),
        ],
        Some(SINK_A),
    );
    assert_eq!(profiles(&graph).profiles.len(), 1);
}

#[test]
fn no_default_sink_publishes_a_null_sink_and_no_profiles() {
    let published = profiles(&graph(vec![sink(1, SINK_A, None)], None));
    assert_eq!(published.sink, None);
    assert!(published.profiles.is_empty());
}

#[test]
fn switching_disables_the_others_before_enabling_the_choice() {
    let graph = simple(&[(1, "a"), (2, "b"), (3, "c")]);
    assert_eq!(
        switch_writes(&graph, Some("b")),
        Ok(vec![(1, true), (3, true), (2, false)])
    );
}

#[test]
fn off_disables_every_profile() {
    let graph = simple(&[(1, "a"), (2, "b")]);
    assert_eq!(switch_writes(&graph, None), Ok(vec![(1, true), (2, true)]));
}

#[test]
fn a_name_that_is_not_a_profile_of_the_default_sink_is_refused() {
    let graph = graph(
        vec![
            sink(1, SINK_A, None),
            sink(2, SINK_B, None),
            filter(5, 5, "x", None, Some(&target(SINK_B)), None),
        ],
        Some(SINK_A),
    );
    assert_eq!(
        switch_writes(&graph, Some("x")),
        Err(Refused::Unknown("x".into()))
    );
    let no_sink = Graph::default();
    assert_eq!(switch_writes(&no_sink, None), Err(Refused::NoSink));
}

#[test]
fn a_duplicated_name_switches_only_the_node_with_the_highest_serial() {
    let graph = graph(
        vec![
            sink(1, SINK_A, None),
            filter(50, 50, "a-eq", None, Some(&target(SINK_A)), None),
            filter(153, 733, "a-eq", None, Some(&target(SINK_A)), None),
            filter(102, 102, "b-eq", None, Some(&target(SINK_A)), None),
        ],
        Some(SINK_A),
    );
    assert_eq!(
        switch_writes(&graph, Some("a-eq")),
        Ok(vec![(50, true), (102, true), (153, false)])
    );
}

#[test]
fn a_duplicated_name_is_listed_once_from_the_node_with_the_highest_serial() {
    let graph = graph(
        vec![
            sink(1, SINK_A, None),
            filter(
                153,
                50,
                "a-eq",
                Some("EQ (Old)"),
                Some(&target(SINK_A)),
                None,
            ),
            filter(
                40,
                733,
                "a-eq",
                Some("EQ (New)"),
                Some(&target(SINK_A)),
                Some("true"),
            ),
        ],
        Some(SINK_A),
    );
    let listed = profiles(&graph).profiles;
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].label.as_str(), listed[0].enabled),
        ("New", false)
    );
}

#[test]
fn the_live_spa_json_target_spread_over_lines_matches() {
    let live = format!("{{\n node.name = \"{SINK_A}\"\n }}");
    let graph = graph(
        vec![
            sink(1, SINK_A, None),
            filter(5, 5, "a", None, Some(&live), None),
            filter(
                6,
                6,
                "b",
                None,
                Some(&format!(r#"{{"node.name": "{SINK_A}"}}"#)),
                None,
            ),
        ],
        Some(SINK_A),
    );
    assert_eq!(profiles(&graph).profiles.len(), 2);
}

#[test]
fn an_unparseable_target_matches_nothing() {
    for broken in [
        "",
        "node.name = x",
        "{ node.name = ",
        "{ node.name }",
        "{ a = { b = c } }",
    ] {
        let graph = graph(
            vec![
                sink(1, SINK_A, None),
                filter(5, 5, "a", None, Some(broken), None),
            ],
            Some(SINK_A),
        );
        assert!(profiles(&graph).profiles.is_empty(), "{broken:?}");
    }
}
/// The test's ends of a fake connection: dropping `end` ends it.
struct Link {
    graph: watch::Sender<Graph>,
    writes: mpsc::UnboundedReceiver<Vec<(u32, bool)>>,
    end: mpsc::Receiver<()>,
}

fn link(initial: Graph) -> (Connection, Link) {
    let (graph_tx, graph) = watch::channel(initial);
    let (writes_tx, writes) = mpsc::unbounded_channel();
    let (end_tx, end) = mpsc::channel(1);
    (
        Connection::detached(graph, writes_tx, end_tx),
        Link {
            graph: graph_tx,
            writes,
            end,
        },
    )
}

/// The real feed on the connections the test hands out, one per start, and everything it publishes.
struct Running {
    published: mpsc::UnboundedReceiver<Value>,
    calls: broadcast::Sender<Call>,
    demand: watch::Sender<BTreeSet<String>>,
    starts: Arc<AtomicUsize>,
    _config: watch::Sender<ResolvedConfig>,
    _task: JoinHandle<()>,
}

impl Running {
    fn start(wanted: bool, connections: Vec<Connection>) -> Self {
        let (published_tx, published) = mpsc::unbounded_channel();
        let topics = if wanted {
            BTreeSet::from([topics::AUDIO_PROFILES.to_owned()])
        } else {
            BTreeSet::new()
        };
        let (demand, demand_rx) = watch::channel(topics);
        let (config_tx, config) = watch::channel(ResolvedConfig::default());
        let (calls, calls_rx) = broadcast::channel(64);
        let context = FeedContext {
            publisher: Publisher::new(move |topic, data| {
                assert_eq!(topic, topics::AUDIO_PROFILES);
                published_tx.send(data).unwrap();
            }),
            demand: demand_rx,
            config,
            calls: calls_rx,
            topics: broadcast::channel(1).1,
        };
        let starts = Arc::new(AtomicUsize::new(0));
        let queue = Mutex::new(VecDeque::from(connections));
        let counted = Arc::clone(&starts);
        let feed = feed_with(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            queue
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| io::Error::other("no more connections"))
        });
        Self {
            published,
            calls,
            demand,
            starts,
            _config: config_tx,
            _task: tokio::spawn(feed.run(context)),
        }
    }

    async fn next_published(&mut self) -> Value {
        timeout(WAIT, self.published.recv())
            .await
            .expect("nothing was published in time")
            .expect("the feed stopped")
    }

    fn call(&self, args: Value) {
        self.calls
            .send(Call {
                method: calls::AUDIO_PROFILE_SET.to_owned(),
                args,
            })
            .unwrap();
    }

    fn starts(&self) -> usize {
        self.starts.load(Ordering::SeqCst)
    }
}

fn shown(graph: &Graph) -> Value {
    serde_json::to_value(profiles(graph)).unwrap()
}

#[tokio::test(start_paused = true)]
async fn publishes_the_model_while_wanted_and_republishes_on_change() {
    let a = simple(&[(1, "a")]);
    let b = simple(&[(1, "a"), (2, "b")]);
    let (connection, link) = link(a.clone());
    let mut running = Running::start(true, vec![connection]);

    assert_eq!(running.next_published().await, shown(&a));
    link.graph.send_replace(b.clone());
    assert_eq!(running.next_published().await, shown(&b));
}

#[tokio::test(start_paused = true)]
async fn does_not_connect_until_the_topic_is_wanted() {
    let (connection, _link) = link(simple(&[(1, "a")]));
    let mut running = Running::start(false, vec![connection]);

    sleep(Duration::from_secs(120)).await;
    assert_eq!(running.starts(), 0);

    running
        .demand
        .send_replace(BTreeSet::from([topics::AUDIO_PROFILES.to_owned()]));
    running.next_published().await;
    assert_eq!(running.starts(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_call_sends_the_writes_switch_writes_returns() {
    let (connection, mut link) = link(simple(&[(1, "a"), (2, "b"), (3, "c")]));
    let mut running = Running::start(true, vec![connection]);
    running.next_published().await;

    running.call(json!({"name": "b"}));

    let writes = timeout(WAIT, link.writes.recv()).await.unwrap().unwrap();
    assert_eq!(writes, [(1, true), (3, true), (2, false)]);
}

#[tokio::test(start_paused = true)]
async fn a_refused_call_sends_nothing() {
    let (connection, mut link) = link(simple(&[(1, "a"), (2, "b"), (3, "c")]));
    let mut running = Running::start(true, vec![connection]);
    running.next_published().await;

    running.call(json!({"name": "nope"}));
    running.call(json!({"name": 5}));
    running.call(json!({"name": "b"}));

    // The valid call comes last, so it being the first write shows the refused ones sent none.
    let writes = timeout(WAIT, link.writes.recv()).await.unwrap().unwrap();
    assert_eq!(writes, [(1, true), (3, true), (2, false)]);
    sleep(Duration::from_secs(1)).await;
    assert!(link.writes.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_call_without_a_name_sends_nothing() {
    let (connection, mut link) = link(simple(&[(1, "a"), (2, "b")]));
    let mut running = Running::start(true, vec![connection]);
    running.next_published().await;

    running.call(json!({}));

    sleep(Duration::from_secs(1)).await;
    assert!(link.writes.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_null_name_sends_the_writes_that_switch_everything_off() {
    let (connection, mut link) = link(simple(&[(1, "a"), (2, "b"), (3, "c")]));
    let mut running = Running::start(true, vec![connection]);
    running.next_published().await;

    running.call(json!({"name": null}));

    let writes = timeout(WAIT, link.writes.recv()).await.unwrap().unwrap();
    assert_eq!(writes, [(1, true), (2, true), (3, true)]);
}

#[tokio::test(start_paused = true)]
async fn reconnects_after_the_connection_ends() {
    let first_graph = simple(&[(1, "a")]);
    let second_graph = simple(&[(1, "a"), (2, "b")]);
    let (first, link_one) = link(first_graph.clone());
    let (second, _link_two) = link(second_graph.clone());
    let mut running = Running::start(true, vec![first, second]);
    assert_eq!(running.next_published().await, shown(&first_graph));
    assert_eq!(running.starts(), 1);

    drop(link_one.end);
    assert_eq!(running.next_published().await, shown(&Graph::default()));
    assert_eq!(running.starts(), 1);
    sleep(RETRY_FIRST * 2).await;
    assert_eq!(running.starts(), 2);
    assert_eq!(running.next_published().await, shown(&second_graph));
}
