//! The local music library. Reads music files, never writes to them:
//! everything it knows lives in its own SQLite database and artwork cache.

mod art;
mod db;
mod query;
mod scan;
mod tags;
mod text;
mod watch;

pub use db::{Library, Root};
pub use query::*;
pub use scan::ScanStatus;
pub use tags::{label_download, EXTENSIONS};
pub use watch::Watcher;
