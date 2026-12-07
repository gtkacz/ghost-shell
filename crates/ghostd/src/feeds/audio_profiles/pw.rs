//! The PipeWire thread: a main loop of its own that keeps the nodes and the `filters` and
//! `default` metadata in a [`Graph`], and applies the writes the feed sends.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::io;
use std::rc::Rc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use pipewire as pw;
use pw::metadata::{Metadata, MetadataListener};
use pw::node::{NodeChangeMask, NodeListener};
use pw::types::ObjectType;
use serde_json::Value;
use tokio::sync::{mpsc, watch};
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use tracing::warn;

use super::model::{Graph, Node};

const THREAD_NAME: &str = "ghostd-audio-profiles";
const FILTERS: &str = "filters";
const DEFAULT: &str = "default";
const METADATA_NAME: &str = "metadata.name";
const OBJECT_SERIAL: &str = "object.serial";
const SMART_DISABLED: &str = "filter.smart.disabled";
const DEFAULT_SINK: &str = "default.audio.sink";
/// The id of the core object, whose errors mean the connection itself has failed.
const CORE_ID: u32 = 0;
/// A metadata property event for this subject, with no key, clears the property of every subject.
const ID_ANY: u32 = u32::MAX;
/// The subject WirePlumber keeps the `default` metadata's `default.*` keys under.
const DEFAULT_SUBJECT: u32 = 0;
/// Syncs before the graph is published: one after the registry dump, one after its bindings.
const INITIAL_ROUND_TRIPS: u32 = 2;
/// How long stopping waits for the thread. A PipeWire call stuck past it must not hang the
/// daemon, so such a thread is left to end on its own.
const STOP_GRACE: Duration = Duration::from_secs(1);

enum Command {
    /// `(node id, disabled)`, in the order to apply.
    Write(Vec<(u32, bool)>),
    Quit,
}

/// A running PipeWire thread: the graph it keeps, and the writes it applies in order.
pub struct Connection {
    pub graph: watch::Receiver<Graph>,
    pub writes: mpsc::UnboundedSender<Vec<(u32, bool)>>,
    /// Its receiver is held by the thread, so it closes when the thread ends.
    ended: mpsc::Sender<()>,
    running: Option<Running>,
}

/// What only a connection with a thread of its own has.
struct Running {
    commands: pw::channel::Sender<Command>,
    thread: JoinHandle<()>,
}

impl Connection {
    /// Starts the thread. Without PipeWire, the thread logs why and the connection ends at once.
    /// Must run inside the tokio runtime, which carries the writes to the thread.
    pub fn start() -> io::Result<Self> {
        let (graph_tx, graph) = watch::channel(Graph::default());
        let (writes, mut writes_rx) = mpsc::unbounded_channel::<Vec<(u32, bool)>>();
        let (ended, ended_rx) = mpsc::channel(1);
        let (commands, commands_rx) = pw::channel::channel();
        let thread = thread::Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || {
                let _ended = ended_rx;
                if let Err(error) = watch_graph(graph_tx, commands_rx) {
                    warn!(%error, "the PipeWire connection failed; audio.profiles stays empty");
                }
            })?;
        let forward = commands.clone();
        tokio::spawn(async move {
            while let Some(writes) = writes_rx.recv().await {
                if forward.send(Command::Write(writes)).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            graph,
            writes,
            ended,
            running: Some(Running { commands, thread }),
        })
    }

    /// A connection without a thread, which ends when the receiver of `ended` is dropped.
    pub fn detached(
        graph: watch::Receiver<Graph>,
        writes: mpsc::UnboundedSender<Vec<(u32, bool)>>,
        ended: mpsc::Sender<()>,
    ) -> Self {
        Self {
            graph,
            writes,
            ended,
            running: None,
        }
    }

    /// Resolves once the thread has ended.
    pub fn ended(&self) -> impl Future<Output = ()> + use<> {
        let ended = self.ended.clone();
        async move { ended.closed().await }
    }

    /// Quits the loop and joins the thread within [`STOP_GRACE`].
    pub async fn stop(self) {
        let Some(Running { commands, thread }) = self.running else {
            return;
        };
        // A loop that has already ended has nothing left to quit, and one the message cannot reach
        // is left behind by the bounded join below all the same.
        let _ = commands.send(Command::Quit);
        match timeout(STOP_GRACE, spawn_blocking(move || thread.join())).await {
            Err(_) => warn!("the PipeWire thread did not stop within {STOP_GRACE:?}; leaving it"),
            Ok(Ok(Err(_))) => warn!("the PipeWire thread panicked"),
            Ok(_) => {}
        }
    }
}

/// What the registry and the metadata have said so far, and where the graph made of it goes.
struct State {
    nodes: BTreeMap<u32, Node>,
    disabled: BTreeMap<u32, String>,
    default_sink: Option<String>,
    graph: watch::Sender<Graph>,
    /// Whether the initial registry dump and the bindings made from it have all been delivered;
    /// until then the graph is only partly known, so it is not published.
    synced: bool,
}

impl State {
    fn publish(&self) {
        if !self.synced {
            return;
        }
        let next = Graph {
            nodes: self.nodes.values().cloned().collect(),
            disabled: self.disabled.clone(),
            default_sink: self.default_sink.clone(),
        };
        self.graph.send_if_modified(|current| {
            if *current == next {
                return false;
            }
            *current = next;
            true
        });
    }
}

#[derive(Clone, Copy)]
enum Table {
    Filters,
    Default,
}

/// The nodes and metadata bound so far; the proxies must outlive their listeners' registration.
#[derive(Default)]
struct Bound {
    nodes: HashMap<u32, (pw::node::Node, NodeListener)>,
    metadata: HashMap<u32, (Metadata, MetadataListener)>,
    filters: Option<u32>,
}

impl Bound {
    fn filters(&self) -> Option<&Metadata> {
        self.metadata.get(&self.filters?).map(|(proxy, _)| proxy)
    }
}

fn props_of(props: Option<&pw::spa::utils::dict::DictRef>) -> BTreeMap<String, String> {
    props
        .into_iter()
        .flat_map(|props| props.iter())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

fn sink_name(value: &str) -> Option<String> {
    let Value::Object(object) = serde_json::from_str(value).ok()? else {
        return None;
    };
    Some(object.get("name")?.as_str()?.to_owned())
}

fn on_property(
    state: &RefCell<State>,
    table: Table,
    subject: u32,
    key: Option<&str>,
    value: Option<&str>,
) {
    let mut state = state.borrow_mut();
    match (table, key) {
        (Table::Filters, Some(SMART_DISABLED)) => match value {
            Some(value) => {
                state.disabled.insert(subject, value.to_owned());
            }
            None => {
                state.disabled.remove(&subject);
            }
        },
        (Table::Filters, None) if subject == ID_ANY => state.disabled.clear(),
        (Table::Filters, None) => {
            state.disabled.remove(&subject);
        }
        (Table::Default, Some(DEFAULT_SINK)) if subject == DEFAULT_SUBJECT => {
            state.default_sink = value.and_then(sink_name);
        }
        // PipeWire clears a removed node's keys (a stream's `target.node`) with a key-less event
        // under that node's id, which must not touch the default sink.
        (Table::Default, None) if subject == DEFAULT_SUBJECT || subject == ID_ANY => {
            state.default_sink = None;
        }
        _ => return,
    }
    state.publish();
}

/// Keeps the graph current until `commands` quits the loop or PipeWire fails.
fn watch_graph(
    graph: watch::Sender<Graph>,
    commands: pw::channel::Receiver<Command>,
) -> Result<(), pw::Error> {
    pw::init();
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main_loop, None)?;
    let core = context.connect_rc(None)?;
    let state = Rc::new(RefCell::new(State {
        nodes: BTreeMap::new(),
        disabled: BTreeMap::new(),
        default_sink: None,
        graph,
        synced: false,
    }));
    let _core_listener = core
        .add_listener_local()
        // The first round-trip ends once the registry dump has been delivered, and with it the
        // bindings made from it; the second, once everything they report has been delivered too.
        .done({
            let core = core.downgrade();
            let state = Rc::clone(&state);
            let round_trips = Cell::new(0);
            move |id, _| {
                if id != CORE_ID || state.borrow().synced {
                    return;
                }
                round_trips.set(round_trips.get() + 1);
                if round_trips.get() < INITIAL_ROUND_TRIPS {
                    if let Some(Err(error)) = core.upgrade().map(|core| core.sync(0)) {
                        warn!(%error, "cannot sync with PipeWire; audio.profiles stays empty");
                    }
                    return;
                }
                let mut state = state.borrow_mut();
                state.synced = true;
                state.publish();
            }
        })
        .error({
            let main_loop = main_loop.clone();
            move |id, _, res, message| {
                warn!(id, res, message, "PipeWire reported an error");
                // Binding a node that is gone by the time the server sees it (a short notification
                // sound) fails on the core with ENOENT too; only a lost connection ends the loop.
                if id == CORE_ID && res == -nix::libc::EPIPE {
                    main_loop.quit();
                }
            }
        })
        .register();
    let registry = core.get_registry_rc()?;
    let bound = Rc::new(RefCell::new(Bound::default()));
    let _commands = commands.attach(main_loop.loop_(), {
        let main_loop = main_loop.clone();
        let bound = Rc::clone(&bound);
        move |command| match command {
            Command::Quit => main_loop.quit(),
            Command::Write(writes) => {
                let bound = bound.borrow();
                let Some(filters) = bound.filters() else {
                    warn!("no filters metadata; the profile switch did nothing");
                    return;
                };
                for (id, disabled) in writes {
                    let value = if disabled { "true" } else { "false" };
                    filters.set_property(id, SMART_DISABLED, None, Some(value));
                }
            }
        }
    });
    let _registry_listener = registry
        .add_listener_local()
        .global({
            let registry = registry.downgrade();
            let state = Rc::clone(&state);
            let bound = Rc::clone(&bound);
            move |global| match global.type_ {
                ObjectType::Node => {
                    let props = props_of(global.props);
                    let serial = props
                        .get(OBJECT_SERIAL)
                        .and_then(|serial| serial.parse().ok())
                        .unwrap_or_default();
                    {
                        let mut state = state.borrow_mut();
                        state.nodes.insert(
                            global.id,
                            Node {
                                id: global.id,
                                serial,
                                props,
                            },
                        );
                        state.publish();
                    }
                    let Some(registry) = registry.upgrade() else {
                        return;
                    };
                    // The registry only lists a node's whitelisted properties, which lack every
                    // `filter.smart*` one; the full set comes with the node's info.
                    let node: pw::node::Node = match registry.bind(global) {
                        Ok(node) => node,
                        Err(error) => {
                            warn!(%error, "cannot bind a PipeWire node");
                            return;
                        }
                    };
                    let listener = node
                        .add_listener_local()
                        .info({
                            let state = Rc::clone(&state);
                            let id = global.id;
                            move |info| {
                                if !info.change_mask().contains(NodeChangeMask::PROPS) {
                                    return;
                                }
                                let mut state = state.borrow_mut();
                                if let Some(node) = state.nodes.get_mut(&id) {
                                    node.props = props_of(info.props());
                                    state.publish();
                                }
                            }
                        })
                        .register();
                    bound.borrow_mut().nodes.insert(global.id, (node, listener));
                }
                ObjectType::Metadata => {
                    let table = match global.props.and_then(|props| props.get(METADATA_NAME)) {
                        Some(FILTERS) => Table::Filters,
                        Some(DEFAULT) => Table::Default,
                        _ => return,
                    };
                    let Some(registry) = registry.upgrade() else {
                        return;
                    };
                    let metadata: Metadata = match registry.bind(global) {
                        Ok(metadata) => metadata,
                        Err(error) => {
                            warn!(%error, "cannot bind the PipeWire metadata");
                            return;
                        }
                    };
                    let listener = metadata
                        .add_listener_local()
                        .property({
                            let state = Rc::clone(&state);
                            move |subject, key, _, value| {
                                on_property(&state, table, subject, key, value);
                                0
                            }
                        })
                        .register();
                    let mut bound = bound.borrow_mut();
                    if let Table::Filters = table {
                        bound.filters = Some(global.id);
                    }
                    bound.metadata.insert(global.id, (metadata, listener));
                }
                _ => {}
            }
        })
        .global_remove({
            let state = Rc::clone(&state);
            let bound = Rc::clone(&bound);
            move |id| {
                let filters_gone = {
                    let mut bound = bound.borrow_mut();
                    bound.nodes.remove(&id);
                    bound.metadata.remove(&id);
                    bound.filters.take_if(|filters| *filters == id).is_some()
                };
                let mut state = state.borrow_mut();
                if filters_gone {
                    state.disabled.clear();
                }
                if state.nodes.remove(&id).is_some() || filters_gone {
                    state.publish();
                }
            }
        })
        .register();
    core.sync(0)?;
    main_loop.run();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINK: &str = r#"{"name":"alsa_output.headset"}"#;

    fn synced_state() -> RefCell<State> {
        let (graph, _) = watch::channel(Graph::default());
        RefCell::new(State {
            nodes: BTreeMap::new(),
            disabled: BTreeMap::new(),
            default_sink: None,
            graph,
            synced: true,
        })
    }

    #[test]
    fn a_removed_stream_keeps_the_default_sink() {
        let state = synced_state();
        on_property(
            &state,
            Table::Default,
            DEFAULT_SUBJECT,
            Some(DEFAULT_SINK),
            Some(SINK),
        );
        on_property(&state, Table::Default, 165, Some("target.node"), Some("-1"));
        on_property(&state, Table::Default, 165, None, None);
        assert_eq!(
            state.borrow().default_sink.as_deref(),
            Some("alsa_output.headset")
        );
    }

    #[test]
    fn clearing_every_subject_drops_the_default_sink() {
        let state = synced_state();
        on_property(
            &state,
            Table::Default,
            DEFAULT_SUBJECT,
            Some(DEFAULT_SINK),
            Some(SINK),
        );
        on_property(&state, Table::Default, ID_ANY, None, None);
        assert_eq!(state.borrow().default_sink, None);
    }
}
