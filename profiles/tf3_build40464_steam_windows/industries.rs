//! Keep the existing decoder and its tests. The 40464 profile supplies
//! no targets for this feature, so it remains unavailable on this build.
#[path = "../tf3_build40444_steam_windows/industries.rs"]
mod legacy;
pub use legacy::*;
