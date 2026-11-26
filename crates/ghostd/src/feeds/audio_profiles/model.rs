//! The smart-filter EQ profiles of the default audio output, derived from a PipeWire snapshot.

use std::collections::BTreeMap;

use ghost_proto::{AudioProfile, AudioProfiles, AudioSink};

const MEDIA_CLASS: &str = "media.class";
const SINK_CLASS: &str = "Audio/Sink";
const SMART: &str = "filter.smart";
const SMART_NAME: &str = "filter.smart.name";
const SMART_TARGET: &str = "filter.smart.target";
const SMART_DISABLED: &str = "filter.smart.disabled";
const NODE_NICK: &str = "node.nick";
const NODE_NAME: &str = "node.name";
const NODE_DESCRIPTION: &str = "node.description";
const TRUE: &str = "true";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: u32,
    pub serial: u64,
    pub props: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    /// `filter.smart.disabled` of the `filters` metadata, by subject node id.
    pub disabled: BTreeMap<u32, String>,
    /// The `name` of the `default.audio.sink` metadata value.
    pub default_sink: Option<String>,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("no default sink")]
    NoSink,
    #[error("{0:?} is not a profile of the default sink")]
    Unknown(String),
}

struct Filter<'a> {
    node: &'a Node,
    name: &'a str,
}

impl Node {
    fn prop(&self, key: &str) -> Option<&str> {
        self.props.get(key).map(String::as_str)
    }
}

fn default_sink(graph: &Graph) -> Option<&Node> {
    let name = graph.default_sink.as_deref()?;
    graph.nodes.iter().find(|node| {
        node.prop(MEDIA_CLASS) == Some(SINK_CLASS) && node.prop(NODE_NAME) == Some(name)
    })
}

/// Parses a flat SPA-JSON object, which is what PipeWire stores: keys bare or quoted, `=` or `:`
/// between key and value, commas optional, values quoted or bare. Nested values are rejected.
fn parse_spa_object(text: &str) -> Option<Vec<(String, String)>> {
    let mut rest = text.trim_start().strip_prefix('{')?;
    let mut entries = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        if let Some(after) = rest.strip_prefix('}') {
            return after.trim().is_empty().then_some(entries);
        }
        let (key, after) = spa_token(rest)?;
        rest = after.trim_start();
        rest = rest.strip_prefix(['=', ':'])?.trim_start();
        let (value, after) = spa_token(rest)?;
        entries.push((key, value));
        rest = after;
    }
}

fn spa_token(text: &str) -> Option<(String, &str)> {
    if let Some(quoted) = text.strip_prefix('"') {
        let mut token = String::new();
        let mut chars = quoted.char_indices();
        while let Some((index, c)) = chars.next() {
            match c {
                '"' => return Some((token, &quoted[index + 1..])),
                '\\' => token.push(chars.next()?.1),
                _ => token.push(c),
            }
        }
        return None;
    }
    let end = text
        .find(|c: char| c.is_whitespace() || matches!(c, ',' | '=' | ':' | '{' | '}' | '[' | ']'))
        .unwrap_or(text.len());
    (end > 0).then(|| (text[..end].to_owned(), &text[end..]))
}

fn targets(target: &str, sink: &Node) -> bool {
    parse_spa_object(target).is_some_and(|wanted| {
        wanted
            .iter()
            .all(|(key, value)| sink.prop(key) == Some(value.as_str()))
    })
}

/// The smart filters aimed at `sink`, ordered by smart name, then by node id.
fn filters_of<'a>(graph: &'a Graph, sink: &Node) -> Vec<Filter<'a>> {
    let mut filters: Vec<Filter> = graph
        .nodes
        .iter()
        .filter(|node| {
            node.prop(MEDIA_CLASS) == Some(SINK_CLASS)
                && node.prop(SMART) == Some(TRUE)
                && node
                    .prop(SMART_TARGET)
                    .is_some_and(|target| targets(target, sink))
        })
        .filter_map(|node| {
            Some(Filter {
                node,
                name: node.prop(SMART_NAME)?,
            })
        })
        .collect();
    filters.sort_by_key(|filter| (filter.name, filter.node.id));
    filters
}

/// As WirePlumber's filter-utils: metadata counts only as a JSON boolean, else the node property
/// read like `cutils.parseBool` ("true" in any case, or "1").
fn is_enabled(graph: &Graph, node: &Node) -> bool {
    let from_metadata = graph
        .disabled
        .get(&node.id)
        .and_then(|value| value.trim().parse::<bool>().ok());
    let disabled = from_metadata.unwrap_or_else(|| {
        node.prop(SMART_DISABLED)
            .is_some_and(|value| value.eq_ignore_ascii_case(TRUE) || value == "1")
    });
    !disabled
}

/// The last parenthesised text of the description, else the description, else the smart name.
fn label_of(filter: &Filter) -> String {
    let Some(description) = filter.node.prop(NODE_DESCRIPTION) else {
        return filter.name.to_owned();
    };
    description
        .strip_suffix(')')
        .and_then(|head| head.rsplit_once('('))
        .map(|(_, inner)| inner)
        .filter(|inner| !inner.trim().is_empty())
        .unwrap_or(description)
        .to_owned()
}

/// One filter per smart name, the highest serial, since that is the node a switch writes to.
fn newest_per_name(filters: Vec<Filter>) -> Vec<Filter> {
    let mut newest: Vec<Filter> = Vec::new();
    for filter in filters {
        match newest.last_mut() {
            Some(last) if last.name == filter.name => {
                if filter.node.serial > last.node.serial {
                    *last = filter;
                }
            }
            _ => newest.push(filter),
        }
    }
    newest
}

pub fn profiles(graph: &Graph) -> AudioProfiles {
    let Some(sink) = default_sink(graph) else {
        return AudioProfiles::default();
    };
    let description = sink
        .prop(NODE_NICK)
        .or_else(|| sink.prop(NODE_DESCRIPTION))
        .unwrap_or_default();
    AudioProfiles {
        sink: Some(AudioSink {
            name: sink.prop(NODE_NAME).unwrap_or_default().to_owned(),
            description: description.to_owned(),
        }),
        profiles: newest_per_name(filters_of(graph, sink))
            .iter()
            .map(|filter| AudioProfile {
                name: filter.name.to_owned(),
                label: label_of(filter),
                enabled: is_enabled(graph, filter.node),
            })
            .collect(),
    }
}

/// The `(node id, disabled)` writes that leave only `name` enabled, or nothing for `None`; every
/// disable comes before the enable so two curves never play at once.
pub fn switch_writes(graph: &Graph, name: Option<&str>) -> Result<Vec<(u32, bool)>, Refused> {
    let sink = default_sink(graph).ok_or(Refused::NoSink)?;
    let filters = filters_of(graph, sink);
    let chosen = match name {
        Some(name) => Some(
            filters
                .iter()
                .filter(|filter| filter.name == name)
                .max_by_key(|filter| filter.node.serial)
                .ok_or_else(|| Refused::Unknown(name.to_owned()))?
                .node
                .id,
        ),
        None => None,
    };
    let mut disables: Vec<u32> = filters
        .iter()
        .map(|filter| filter.node.id)
        .filter(|id| Some(*id) != chosen)
        .collect();
    disables.sort_unstable();
    let mut writes: Vec<(u32, bool)> = disables.into_iter().map(|id| (id, true)).collect();
    writes.extend(chosen.map(|id| (id, false)));
    Ok(writes)
}
