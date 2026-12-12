pub mod auth;
pub mod db;
pub mod provider;
pub mod scanner;

pub use db::{new_id, Database};
pub use provider::{MetadataAggregator, MetadataProvider, TmdbProvider, TvMazeProvider};
pub use scanner::watcher::LibraryWatcher;
pub use scanner::{compute_blake3, inspect_file, LibraryScanner, ScannedMediaFile};
