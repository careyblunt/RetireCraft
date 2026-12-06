//! `retirecraft-store`: households as YAML files in the data root (docs/07 §8).
//!
//! - [`root`] finds the data root (the platform's Documents folder, or `RETIRECRAFT_DATA_DIR` / `--data-dir`) and
//!   notices a synced folder.
//! - [`format`] writes and reads the file text: shortest round-trip floats, size and depth caps, errors with the file
//!   and the YAML path, `schema_version` with migrations, and the refusal of a newer file (R7).
//! - [`Store`] loads, saves, keeps `.bak`, `.history/` and `.trash/`, and refuses a write when the file changed since
//!   it was loaded (R8). Writes are atomic (`craft-atomic`) and held under a lock that readers never take.
//!
//! The store names no country (R1): the validation a save runs is passed in.

pub mod error;
pub mod format;
mod guard;
pub mod history;
pub mod lock;
pub mod root;
pub mod store;

pub use error::StoreError;
pub use format::{CURRENT_SCHEMA_VERSION, Decoded, FIGURES_SCHEMA_VERSION, FileHash, MAX_FILE_BYTES, Migration};
pub use history::{MAX_HISTORY_YEARS, decode_history};
pub use root::{DATA_DIR_VAR, SyncService, locate};
pub use store::{FiguresFile, HISTORY_KEPT, Loaded, SaveNote, Saved, Store, check_id};
