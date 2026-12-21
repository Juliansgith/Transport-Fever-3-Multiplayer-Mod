//! Native data for Steam Windows build 40464. See hooks.toml for identity.

pub const APPLY: &str = "CommandApply::One";

pub const RETURN_SITE: &str = "CommandApply::One/return";

/// The common epilogue restores the 0x78 frame and eight saved registers.
pub const RETURN_SITE_AT: u64 = 0x71b;
pub const KIND_READ_AT: u64 = 0xf8;
pub const KIND_READ: [u8; 8] = [0x41, 0x0f, 0xb6, 0x80, 0xb8, 0x09, 0, 0];
pub const ENTRY_EXPECTED: [u8; 9] = [0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54];
pub const ENTRY_STEAL: usize = 5;
pub const RETURN_EXPECTED: [u8; 9] = [0x48, 0x83, 0xc4, 0x78, 0x5b, 0x5f, 0x5e, 0x41, 0x5c];
pub const RETURN_STEAL: usize = 5;
pub const FRAME: u64 = 0xb8;

/// The command's fields and the `GameState`'s.
pub const PAYLOAD_KIND: u64 = 0x9b8;

pub const ENTITIES: u64 = 8;

pub const RESULT: u64 = 0x30;

pub const ENTITY_ENTRY: u64 = 16;

pub const ENGINE: u64 = 0x18;

pub const GAME_TIME: u64 = 0x28;

/// The paths into `One` by their call sites.
pub const PATHS: [(u64, &str); 3] = [
    (0x11bf86, "queue"),
    (0x119a74, "script"),
    (0x11a88b, "direct"),
];
