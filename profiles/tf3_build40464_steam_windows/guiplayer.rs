//! GUI-only reads in Steam Windows 40464. See hooks.toml for the callers.
use crate::guiplayer::{Kind, Reg, Site};

// The old getPlayer push isn't present in this build. The Lua GUI
// wrapper still supplies the company. Never install a legacy call site.
#[path = "../tf3_build40444_steam_windows/guiplayer.rs"]
#[allow(dead_code)]
mod legacy;
pub use legacy::{GET_PLAYER_PUSH, PUSH_BYTES};

pub const SITES: [Site; 15] = [
    Site {
        name: "view: HudIconManager::PreemptiveOctreeTraversal/player",
        expected: &[0x4C, 0x89, 0xBD, 0xF8, 0x00, 0x00, 0x00],
        reg: Reg::Rax,
        kind: Kind::Value,
        what: "the icons above the map's stations",
    },
    Site {
        name: "view: StationViewer::vf4/player",
        expected: &[0x4D, 0x8B, 0x75, 0x10, 0x4D, 0x8D, 0x66, 0x78],
        reg: Reg::Rdi,
        kind: Kind::Value,
        what: "the station viewer",
    },
    Site {
        name: "view: CSelector pick/player",
        expected: &[0x89, 0x85, 0x60, 0x01, 0x00, 0x00],
        reg: Reg::Rax,
        kind: Kind::Value,
        what: "the station selection",
    },
    Site {
        name: "view: ViewCreator::vf1/player",
        expected: &[0x48, 0x89, 0x44, 0x24, 0x30],
        reg: Reg::Rbx,
        kind: Kind::Value,
        what: "the selector's filter",
    },
    Site {
        name: "view: CatchmentAreaHelper/player",
        expected: &[0x89, 0x85, 0xF8, 0x00, 0x00, 0x00],
        reg: Reg::Rax,
        kind: Kind::Value,
        what: "the catchment overlay",
    },
    Site {
        name: "view: LayerManagerColorMap/player 1",
        expected: &[0x48, 0x8B, 0x56, 0x60, 0x4C, 0x8B, 0x46, 0x38],
        reg: Reg::Rax,
        kind: Kind::Value,
        what: "the map layers' colours",
    },
    Site {
        name: "view: LayerManagerColorMap/player 2",
        expected: &[0x4C, 0x8B, 0x6E, 0x38, 0x48, 0x8B, 0x5E, 0x30],
        reg: Reg::R12,
        kind: Kind::Value,
        what: "the map layers' colours",
    },
    Site {
        name: "view: LayerManagerColorMap/player 3",
        expected: &[0x4C, 0x8B, 0x66, 0x38, 0x4C, 0x8B, 0x6E, 0x30],
        reg: Reg::Rdi,
        kind: Kind::Value,
        what: "the map layers' colours",
    },
    Site {
        name: "view: LayerManager colour lambda/player",
        expected: &[0x4D, 0x8B, 0x06, 0x49, 0x8B, 0x56, 0x10],
        reg: Reg::Rax,
        kind: Kind::Value,
        what: "the map layers' colours",
    },
    Site {
        name: "view: LayerManager colour/owner test",
        expected: &[0x41, 0x3B, 0x86, 0x0C, 0x02, 0x00, 0x00],
        reg: Reg::Rax,
        kind: Kind::OwnerValue,
        what: "the map layers' lines and stations",
    },
    Site {
        name: "view: react RailroadCrossingComp/player",
        expected: &[0x89, 0x85, 0xF4, 0x01, 0x00, 0x00],
        reg: Reg::Rax,
        kind: Kind::Value,
        what: "the railroad crossing component",
    },
    Site {
        name: "view: HudIconManager icon pass/owner",
        expected: &[0x48, 0xC1, 0xE0, 0x02, 0x48, 0x03, 0x41, 0x68],
        reg: Reg::Rsi,
        kind: Kind::IconIndex,
        what: "the map's icons (dense)",
    },
    Site {
        name: "view: HudIconManager icon pass/paged owner",
        expected: &[0x48, 0x89, 0xD0, 0x48, 0x85, 0xC0],
        reg: Reg::Rsi,
        kind: Kind::IconPointer,
        what: "the map's icons (paged)",
    },
    Site {
        name: "view: findBestDepot depot owner test",
        expected: &[0x3B, 0x81, 0x0C, 0x02, 0x00, 0x00],
        reg: Reg::Rax,
        kind: Kind::OwnerValue,
        what: "the depot the line window's store buys at",
    },
    Site {
        name: "view: findBestDepot owner test",
        expected: &[0x3B, 0x81, 0x0C, 0x02, 0x00, 0x00],
        reg: Reg::Rax,
        kind: Kind::OwnerValue,
        what: "the line and depot the store chooses",
    },
];

pub const GUI_THREAD_ONLY_FROM: usize = 13;
pub const LAYER_OWNER_SITE: usize = 9;
pub const LINES_SITE: &str = "view: LineViewer lines of the player/call";
pub const LINES_CALLEE_BYTES: [u8; 12] = [
    0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0x41, 0x58, 0x89, 0xD1, 0xC1,
];
