//! Vermeil's playback core.
//!
//! `source` decodes, `queue` decides what plays next, `output` talks to the
//! operating system, and `engine` ties them together on its own thread.
//! Samples travel as left-aligned 32-bit integers, so integer sources up to
//! 32 bits reach the driver without ever being rounded.

pub mod engine;
pub mod output;
pub mod queue;
pub mod source;
pub mod types;

pub use engine::{Event, Player, PlayerState};
pub use queue::{Queue, Repeat};
pub use types::*;
