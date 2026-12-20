//! Native data for Steam Windows build 40464. See hooks.toml for identity.

/// GameSim::Step calls Advance with R8B clear on the paused path.
pub const SITE: &str = "GameSim::Step/paused GameTime advance";
pub const ADVANCE: &str = "CGameTime::Advance";
pub const ADVANCE_TICK: &str = "CGameTime::Advance/tick";
/// inc [rdi+3c], test bl,bl, je +3, inc [rdi+40].
pub const TICK_BYTES: [u8; 10] = [0xff, 0x47, 0x3c, 0x84, 0xdb, 0x74, 3, 0xff, 0x47, 0x40];
pub const TICK_OFFSET: u64 = 0xca;
/// The getters are inline on this build. Read GameTime from the store.
pub const GET_TICK_COUNT: &str = "CGameTime::GetTickCount";
pub const GET_UPDATE_COUNT: &str = "CGameTime::GetUpdateCount";
