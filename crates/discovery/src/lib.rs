//! Optional discovery of music that artists let people download for free.
//!
//! The Internet Archive is queried through its documented public endpoints.
//! Bandcamp has no public API, so it's used in the browser and its downloads
//! are brought in with `import`. Nothing here touches the player's core.

mod archive;
mod import;

pub use archive::*;
pub use import::*;
