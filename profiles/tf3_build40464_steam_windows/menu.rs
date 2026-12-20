//! Native data for Steam Windows build 40464. See hooks.toml for identity.

use std::ffi::c_int;

/// The profile's name for the function that gives a Lua state `app`.
pub const REGISTER_APP_TARGET: &str = "RegisterAppUsertypes";

/// The profile's name for the main menu's per-frame update.
pub const MENU_STEP_TARGET: &str = "UI::CMenuUI::DoStep";

/// The profile's name for `DoStep`'s test of `CMenuUI::m_game`: `cmp
/// [r13+disp32], 0` (`49 83 BD`), whose displacement is the field's
/// offset.
pub const MENU_GAME_TARGET: &str = "UI::CMenuUI::DoStep/m_game test";

/// The bytes of that instruction before its displacement.
pub const MENU_GAME_OPCODE: [u8; 3] = [0x49, 0x83, 0xBD];

/// The profile's name for `DoStep`'s read of `CMenuUI::m_loadGameResult`:
/// `mov rsi, [r13+disp32]` (`49 8B B5`), whose displacement is the field's
/// offset.
pub const MENU_LOAD_TARGET: &str = "UI::CMenuUI::DoStep/m_loadGameResult read";

/// The bytes of that instruction before its displacement.
pub const MENU_LOAD_OPCODE: [u8; 3] = [0x49, 0x8B, 0xB5];

/// The profile's names for the Lua 5.2 functions only the menu needs.
pub const LOAD_TARGET: &str = "lua_load";

pub const PCALL_TARGET: &str = "lua_pcallk";

pub const REF_TARGET: &str = "luaL_ref";

/// Lua 5.2's `LUA_REGISTRYINDEX`.
pub const LUA52_REGISTRY: c_int = -1_001_000;

pub const TSTRING: c_int = 4;

pub const TFUNCTION: c_int = 6;
