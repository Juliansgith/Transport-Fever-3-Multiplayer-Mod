//! Native data for Steam Windows build 40464. See hooks.toml for identity.

/// The type selection call in RailroadCrossingComp's fifth lambda.
pub const CROSSING_ADD_CALL: &str = "RailroadCrossingComp/type selection Add call";
/// The constructor at 0x66bc10 constructs both maps with the same
/// allocator, at +0x90 and +0xd0. The profile checks both calls.
pub const MAPS_LAYOUT: &str = "StreetProposal/level crossing maps";
/// At 0x4a3d21b the window addresses +0xd0, passes a result pair and
/// a key and stores the type at +0x14 in the returned list node.
pub const MAP_INSERT_CALL: &str = "UpdateRailRoadCrossingProposal/crossing map insert";
pub const INSERT_HEAD: &[u8] = &[
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d,
    0x6c, 0x24, 0x30, 0x48, 0xc7, 0x45, 0xf8, 0xfe, 0xff, 0xff, 0xff, 0x4c, 0x89, 0xc3, 0x49, 0x89,
    0xd4, 0x48, 0x89, 0xcf,
];

/// Every offset read.
pub mod layout {
    /// `node2rcType`, node -> type index: what the game's Lua sets
    /// (`SimpleStreetProposal.node2rcType` converts to it) and what the
    /// window sets with a rebuild of the crossing's segments.
    pub const NODE_TYPES: usize = 0x90;
    /// Crossing entity -> type index, set by the window alone
    /// (`UpdateRailRoadCrossingProposal`, 0x28a42bc); no Lua binding.
    pub const CROSSING_TYPES: usize = 0xd0;
    /// The proposal's node configurations added and removed.
    pub const CONFIGS_ADDED: usize = 0x60;
    pub const CONFIGS_REMOVED: usize = 0x78;
    pub const CONFIG_SIZE: usize = 0x80;
    /// Where a configuration added names its node
    /// (`BaseNodeLaneConnectionAndEntity`, docs/HOOKS.md "Junction tools").
    pub const CONFIG_NODE: usize = 0x78;

    /// MSVC `std::unordered_map`: the list's sentinel node and its size
    /// (`sub_28b250`).
    pub const MAP_HEAD: usize = 0x08;
    pub const MAP_SIZE: usize = 0x10;
    /// A list node: next, previous, then the pair (`sub_567540`).
    pub const NODE_NEXT: usize = 0x00;
    pub const NODE_PREV: usize = 0x08;
    pub const NODE_KEY: usize = 0x10;
    pub const NODE_VALUE: usize = 0x14;
    pub const NODE_LEN: usize = 0x18;
}
