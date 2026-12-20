//! Native data for Steam Windows build 40464. See hooks.toml for identity.

pub mod route_trace {
    pub const SITE: &str = "ecs::LineSystem::GetData/return";

    pub const EXPECTED: [u8; 10] = [0x48, 0x83, 0xc0, 0x18, 0x48, 0x83, 0xc4, 0x20, 0x5e, 0xc3];
}

pub mod land_vehicle {
    /// The shuffle seed is ready in ESI. The next two instructions
    /// initialise the counter and cursor from the start of the list.
    pub const SITE: &str = "ecs::LandVehicleMoveSystem::Update2/shuffle";
    pub const RECORDS: &str = "ecs::LandVehicleMoveSystem::Update2/records";
    pub const EXPECTED: [u8; 9] = [0x41, 0xbb, 0x01, 0x00, 0x00, 0x00, 0x4d, 0x89, 0xe2];
    pub const STEAL: usize = 6;
    pub const VEC_BEGIN: i64 = 0x10b0;
    pub const VEC_END: i64 = 0x10b8;
    pub const THIS: i64 = 0x1238;
    pub const ENTRY_LEN: u64 = 8;
    pub const RECORD_LEN: u64 = 20;
}

pub mod terminal {
    /// The getter is inline. Its map hit advances from the key to
    /// the vehicles vector. The miss jumps over this store entirely.
    pub const SITE: &str = "ecs::SimEntityAtTerminalSystem::Update/vehicles at stop";
    pub const GETTER: &str = "VehiclesAtLineStop/map hit";
    pub const EXPECTED: [u8; 14] = [
        0x48, 0x89, 0x85, 0x88, 0x01, 0x00, 0x00, 0x4c, 0x8b, 0xb5, 0xa0, 0x03, 0x00, 0x00,
    ];
    pub const STEAL: usize = 7;
}

pub mod platform {
    /// RDX indexes the node vector in R8. R13D holds the node count.
    pub const VISIT_SITE: &str = "ecs::TransportVehicleSystem::Update2/visit";
    pub const VISIT_EXPECTED: [u8; 15] = [
        0x49, 0x63, 0x44, 0xd0, 0x04, 0x4c, 0x8b, 0x31, 0x48, 0x69, 0xc0, 0xe8, 0x01, 0x00, 0x00,
    ];
    pub const VISIT_STEAL: usize = 5;
    /// The sort takes [R12, RDX). Each candidate has three dwords.
    pub const CANDIDATES_SITE: &str = "FindNextFreeTerminal/candidate sort";
    pub const CANDIDATES_EXPECTED: [u8; 10] =
        [0x49, 0x89, 0xd0, 0x4d, 0x29, 0xe0, 0x49, 0xc1, 0xf8, 0x02];
    pub const CANDIDATES_STEAL: usize = 6;
    /// No frame spill in this build. The visit reads R13D directly.
    pub const COUNT: i64 = 0;
    pub const RECORD_LEN: u64 = 8;
    pub const CANDIDATE_LEN: u64 = 12;
}

pub mod road {
    use super::measure;

    pub const ADD: &str = measure::EDGE_USE_ADD;

    pub const ADD_RANGE: &str = measure::EDGE_USE_ADD_RANGE;

    /// One entry: the entity id first.
    pub const ENTRY_LEN: u64 = 20;

    /// One edge's data: its length (a float), then the entries vector.
    pub const EDGE_DATA_LEN: u64 = 32;

    /// One edge entity's slot: its edges vector first.
    pub const SLOT_LEN: u64 = 72;

    /// An `EdgeId`: entity, index, direction.
    pub const EDGE_ID_LEN: u64 = 12;

    /// Where `Add`'s manager keeps its data (`EdgeUseManagerData*`).
    pub const MANAGER_DATA: u64 = 0x18;
}

pub mod measure {
    pub const RESERVE: &str = "transport::EdgeReservationManager::Reserve";

    pub const RESERVE_SIMPLE: &str = "transport::EdgeReservationManager::Reserve_simple";

    pub const EDGE_USE_ADD: &str = "transport::EdgeUseManager::Add";

    pub const EDGE_USE_ADD_RANGE: &str = "transport::EdgeUseManager::AddRange";

    pub const ENGINE_UPDATE: &str = "ecs::Engine::Update";

    /// One `EdgeId` on a path: entity, index, direction.
    pub const EDGE_LEN: u64 = 12;
}
