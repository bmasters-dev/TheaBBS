//! The one place the board writes its activity log (M6 step 6.1,
//! data-model.md §3.11). Writing never stops what the caller is doing: a
//! failure is only noted in the server's own log.

use thea_store::Store;
pub use thea_store::activity::{Entry, Kind};
use tracing::warn;

/// Writes an entry, if the board keeps its kind.
pub async fn log(store: &Store, e: Entry) {
    if let Err(err) = store.log_activity(&e).await {
        warn!("activity log ({}): {err}", e.kind.name());
    }
}

/// The same, from code that cannot wait (sweeping parked sessions).
pub fn log_later(store: Store, e: Entry) {
    tokio::spawn(async move { log(&store, e).await });
}
