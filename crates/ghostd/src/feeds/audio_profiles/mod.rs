//! The `audio.profiles` topic and its `audio.profile_set` call: the smart-filter EQ curves of the
//! default audio output, read from PipeWire and switched through the `filters` metadata.
//!
//! Only while some client wants the topic does a thread of its own watch PipeWire; it is stopped
//! as soon as no client wants it. Without PipeWire the feed logs each time it fails to connect,
//! and retries with a backoff while the topic stays wanted. The call is served for the feed's
//! whole life, but with no connection it can do nothing, so it is dropped with a warning. Calls
//! the model refuses are dropped with a warning too.

pub mod model;
mod pw;

use std::future::{Future, pending};
use std::io;
use std::pin::pin;
use std::time::Duration;

use ghost_proto::{AudioProfiles, calls, topics};
use serde::Deserialize;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::{Instant, sleep};
use tracing::warn;

use self::model::{profiles, switch_writes};
pub use self::pw::Connection;
use super::{until_unwanted, until_wanted};
use crate::server::{Call, Demand, Feed, FeedContext, Publisher};

/// The wait before the first retry after a connection ends.
pub const RETRY_FIRST: Duration = Duration::from_secs(1);
/// The longest wait between retries, so a PipeWire that stays down logs at most twice a minute.
const RETRY_CAP: Duration = Duration::from_secs(30);

/// Why [`serve`] returned.
enum Stop {
    /// No client wants the topic any more.
    Released,
    /// The connection ended on its own.
    Ended,
}

#[derive(Deserialize)]
struct SetArgs {
    /// `None` switches every profile off; the key itself must be present.
    #[serde(deserialize_with = "Option::deserialize")]
    name: Option<String>,
}

pub fn feed() -> Feed {
    feed_with(Connection::start)
}

/// As [`feed`], connecting with `start`.
pub fn feed_with(start: impl FnMut() -> io::Result<Connection> + Send + 'static) -> Feed {
    Feed::new(topics::AUDIO_PROFILES, |context| run(context, start))
}

async fn run(context: FeedContext, mut start: impl FnMut() -> io::Result<Connection>) {
    let FeedContext {
        publisher,
        mut demand,
        mut calls,
        ..
    } = context;
    loop {
        dropping_calls(
            &mut calls,
            until_wanted(&mut demand, topics::AUDIO_PROFILES),
        )
        .await;
        connect_while_wanted(&publisher, &mut demand, &mut calls, &mut start).await;
    }
}

/// Connects with `start` until the topic is no longer wanted. A connection that ends or fails to
/// start before then is retried after [`RETRY_FIRST`], doubling up to [`RETRY_CAP`]; one that
/// lived longer than [`RETRY_CAP`] starts the waits over.
async fn connect_while_wanted(
    publisher: &Publisher,
    demand: &mut Demand,
    calls: &mut broadcast::Receiver<Call>,
    start: &mut impl FnMut() -> io::Result<Connection>,
) {
    let mut delay = RETRY_FIRST;
    loop {
        let started = Instant::now();
        match start() {
            Ok(mut connection) => {
                let stop = serve(&mut connection, publisher, demand, calls).await;
                connection.stop().await;
                // The hub replays the last value to the next subscriber, which must not be a
                // sink that has gone since.
                publisher.publish(topics::AUDIO_PROFILES, &AudioProfiles::default());
                if let Stop::Released = stop {
                    return;
                }
                if started.elapsed() > RETRY_CAP {
                    delay = RETRY_FIRST;
                }
            }
            Err(error) => {
                warn!(%error, "cannot start the PipeWire thread; audio.profiles stays empty");
            }
        }
        let released = dropping_calls(calls, async {
            tokio::select! {
                () = until_unwanted(demand, topics::AUDIO_PROFILES) => true,
                () = sleep(delay) => false,
            }
        })
        .await;
        if released {
            return;
        }
        delay = (delay * 2).min(RETRY_CAP);
    }
}

/// Publishes the model each time it differs from the last published, and serves the calls, until
/// the topic is released or the connection ends.
async fn serve(
    connection: &mut Connection,
    publisher: &Publisher,
    demand: &mut Demand,
    calls: &mut broadcast::Receiver<Call>,
) -> Stop {
    let ended = connection.ended();
    let mut ended = pin!(ended);
    let mut published: Option<AudioProfiles> = None;
    loop {
        let snapshot = {
            let graph = connection.graph.borrow_and_update();
            // PipeWire always has nodes, so a graph without any is the thread's placeholder
            // from before its first sync, not something to show.
            (!graph.nodes.is_empty()).then(|| profiles(&graph))
        };
        if let Some(snapshot) = snapshot.filter(|snapshot| published.as_ref() != Some(snapshot)) {
            publisher.publish(topics::AUDIO_PROFILES, &snapshot);
            published = Some(snapshot);
        }
        tokio::select! {
            biased;
            () = until_unwanted(demand, topics::AUDIO_PROFILES) => return Stop::Released,
            () = &mut ended => return Stop::Ended,
            call = next_call(calls) => switch(&call, Some(connection)),
            changed = connection.graph.changed() => {
                if changed.is_err() {
                    return Stop::Ended;
                }
            }
        }
    }
}

/// Runs `until`, dropping every call that arrives meanwhile.
async fn dropping_calls<T>(
    calls: &mut broadcast::Receiver<Call>,
    until: impl Future<Output = T>,
) -> T {
    let mut until = pin!(until);
    loop {
        tokio::select! {
            output = &mut until => return output,
            call = next_call(calls) => switch(&call, None),
        }
    }
}

/// The next call, whatever its method; it waits for ever if the hub is gone.
async fn next_call(calls: &mut broadcast::Receiver<Call>) -> Call {
    loop {
        match calls.recv().await {
            Ok(call) => return call,
            Err(RecvError::Lagged(missed)) => {
                warn!(missed, "audio calls were dropped: the feed fell behind");
            }
            Err(RecvError::Closed) => pending::<()>().await,
        }
    }
}

/// Hands the writes that leave only the named profile enabled to `connection`; without one, or
/// when the model refuses, warns and does nothing.
fn switch(call: &Call, connection: Option<&Connection>) {
    if call.method != calls::AUDIO_PROFILE_SET {
        return;
    }
    let Some(connection) = connection else {
        warn!(
            method = call.method,
            "no PipeWire connection; the call did nothing"
        );
        return;
    };
    let args = match serde_json::from_value::<SetArgs>(call.args.clone()) {
        Ok(args) => args,
        Err(error) => {
            warn!(method = call.method, %error, "refused: the arguments are not {{\"name\": string | null}}");
            return;
        }
    };
    let writes = switch_writes(&connection.graph.borrow(), args.name.as_deref());
    match writes {
        Ok(writes) => {
            // The thread is gone only once the connection has ended, which the feed is about to see.
            let _ = connection.writes.send(writes);
        }
        Err(refused) => warn!(method = call.method, %refused, "refused"),
    }
}
