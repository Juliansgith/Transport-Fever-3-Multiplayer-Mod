//! Native data for Steam Windows build 40464. See hooks.toml for identity.

/// The profile's name for `UI::StreetBuilder::UpdateEngine`'s call of
/// `CommandList::Add` (one click of the street or track tool). `Add`
/// returns 5 bytes past it.
pub const ADD_CALL: &str = "StreetBuilder::UpdateEngine/Add call";

/// The profile's name for `UpdateEngine` setting its busy byte and
/// building the click's callback, whose signature holds every offset of
/// the tool and of the callback's captures below.
pub const CAPTURE: &str = "StreetBuilder::UpdateEngine/capture";

/// The profile's name for the callback's scan of the built edges, whose
/// signature holds the result's layout below.
pub const RESULT_SCAN: &str = "StreetBuilder::UpdateEngine callback/result scan";

/// The profile's name for the callback's start of the next segment, whose
/// signature holds the start point's and the direction's layout below and
/// calls the edge revision reader.
pub const SNAP: &str = "StreetBuilder::UpdateEngine callback/snap";

/// 40464 inlines StartAt and calls the engine's revision reader directly.
pub const START_AT: &str = "StreetBuilder::UpdateEngine callback/edge revision";
pub const ENTITY_EXISTS: &str = "ecs::Engine::EntityExists";
pub const CAPTURE_TO_ADD_CALL: usize = 0x22a;
pub const SCAN_TO_SNAP: usize = 0x34b;
/// Both calls are relative to the inline snap in this build.
pub const SNAP_CALL: usize = 0x69;
pub const REVISION_EXISTS_CALL: usize = 0x4d;
pub const START_AT_REVISION_CALL: usize = 0;

/// The tool's busy byte: 1 from the click until its callback ran.
pub const BUSY: usize = 0x9b0;
/// Whether the tool has a start point.
pub const HAS_START: usize = 0x844;
/// Whether the tool drags a segment from its start point.
pub const DRAGGING: usize = 0xc0;
/// The tool's settings, which the click's callback reads.
pub const SETTINGS: usize = 0x930;
/// The settings' byte that lets the tool continue from a built segment.
pub const SETTINGS_CONTINUE: usize = 0xa00;
/// The tool's first parameter byte, which picks the network whose edges
/// the direction rule counts (street when set).
pub const KIND: usize = 0x118;
/// The tool's state provider, and its engine within it.
pub const PROVIDER: usize = 0x288;
pub const PROVIDER_ENGINE: usize = 0x18;

/// Where a `std::function` keeps its impl pointer (MSVC x64).
pub const FUNCTION_IMPL: usize = 0x38;
/// The click's functor, after its vftable: the tool, the start point the
/// next segment takes, the clicked end, and the two settings bytes.
pub const FUNCTOR_TOOL: usize = 0x8;
pub const FUNCTOR_START: usize = 0x10;
pub const FUNCTOR_END: usize = 0x1c;
pub const FUNCTOR_CONTINUE: usize = 0x28;
pub const FUNCTOR_DIRECTION: usize = 0x29;

/// The build's edges, a vector at this offset of the command's payload.
pub const RESULTS: usize = 0x18;
/// One edge of it: its size and fields.
pub const ENTRY_SIZE: usize = 0x350;
pub const ENTRY_EDGE: usize = 0x0;
pub const ENTRY_NODE0: usize = 0x8;
pub const ENTRY_NODE1: usize = 0xc;
pub const ENTRY_POS0: usize = 0x10;
pub const ENTRY_POS1: usize = 0x1c;
pub const ENTRY_TAN0: usize = 0x28;
pub const ENTRY_TAN1: usize = 0x34;
