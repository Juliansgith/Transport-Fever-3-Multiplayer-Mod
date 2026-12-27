//! Steam 27439096 changed compiler and inlined several APIs. Check the
//! independent site list in CI and the exact binary when it is available.
//! Set TPF3MP_TF3_BUILD40464_EXE to the private archived executable.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use tpf3mp_hookcore::pe::PeHeaders;
use tpf3mp_hookcore::profile::{BuildIdentity, Profile};

#[allow(dead_code)]
#[path = "../../../profiles/tf3_build40464_steam_windows/persons.rs"]
mod persons;

#[allow(dead_code)]
#[path = "../../../profiles/tf3_build40464_steam_windows/wildlife.rs"]
mod wildlife;

const PROFILE: &str = include_str!("../../../profiles/tf3_build40464_steam_windows/hooks.toml");
const EXE_ENV: &str = "TPF3MP_TF3_BUILD40464_EXE";
const SHA256: &str = "9fd42e583faa20aab22bc4b3ebb2235604a56f23bff6091f9a27912c340d79c4";
const SIZE: u64 = 124_458_336;
const PE_TIMESTAMP: u32 = 0x6B22_6566;
const TARGETS: &[(&str, u64)] = &[
    ("GameSim::Step", 0x156920),
    ("GameSim::Step/inline speed", 0x156cc5),
    ("CGame::Step", 0x116890),
    ("CGame::Sync", 0x113aa0),
    ("CGame::Step/Sync call", 0x1168ec),
    ("UI::CGameUI::GameStep/CGame::Step call", 0x90352c),
    ("GameSim::Step/paused GameTime advance", 0x156e1f),
    ("CGameTime::Advance", 0x118b190),
    ("CGameTime::Advance/tick", 0x118b25a),
    ("luaB_print", 0x58cc6b0),
    ("lua_settop", 0x5430880),
    ("lua_tolstring", 0x5430c80),
    ("lua_rawgeti", 0x5431310),
    ("lua_rawset", 0x54316a0),
    ("lua_getfield", 0x5431220),
    ("lua_pcallk", 0x5431a70),
    ("luaL_ref", 0x542e1e0),
    ("lua_load", 0x5431cd0),
    ("luaL_checkstack", 0x542cf60),
    ("luaC_step", 0x57485a0),
    ("luaS_newlstr", 0x574b230),
    ("luaH_new", 0x574a1a0),
    ("luaH_resize", 0x5749a70),
    ("luaH_get", 0x574ab20),
    ("luaH_next", 0x57498c0),
    ("lua_loadfile", 0x54096c0),
    ("RegisterAppUsertypes", 0x15718f0),
    ("UI::CMenuUI::DoStep", 0x973090),
    ("UI::CMenuUI::DoStep/m_game test", 0x9730e2),
    ("UI::CMenuUI::DoStep/m_loadGameResult read", 0x973997),
    ("ecs::Engine::Update", 0x4ffb8e0),
    ("game_script_util::Update/lambda_1::_Do_call", 0x19aada0),
    ("game_script_util::PostUpdate/lambda_1::_Do_call", 0x19aaef0),
    (
        "game_script_util::HandleEvent/lambda_1/lambda_1::operator()",
        0x19ad6b0,
    ),
    ("CommandList::Add", 0xebd7f0),
    ("WorldBuildProposal apply", 0xed1130),
    ("ModuleBuilder::MousePressed/Add call", 0x73e765),
    ("ProposalAction::DoApply/Add call", 0x751577),
    ("ecs::LandVehicleMoveSystem::Update2/shuffle", 0x102274e),
    ("ecs::LandVehicleMoveSystem::Update2/records", 0x10229d1),
    (
        "ecs::SimEntityAtTerminalSystem::Update/vehicles at stop",
        0x109af1f,
    ),
    ("VehiclesAtLineStop/map hit", 0x109aeee),
    ("ecs::TransportVehicleSystem::Update2/visit", 0x113d7eb),
    ("FindNextFreeTerminal/candidate sort", 0x113ef71),
    ("ecs::LineSystem::GetData/return", 0x1049399),
    ("transport::EdgeReservationManager::Reserve", 0x4506c90),
    (
        "transport::EdgeReservationManager::Reserve_simple",
        0x45060d0,
    ),
    ("transport::EdgeUseManager::Add", 0x4507c10),
    ("transport::EdgeUseManager::AddRange", 0x4508350),
    ("EdgeUseManager::AddRange/complete", 0x45087f5),
    ("destination_util::GetTargetsByLandUse/candidates", 0xd54909),
    (
        "ecs::SimEntityAtBuildingSystem::Update2/leave batches",
        0x1091523,
    ),
    ("ecs::BoundingVolumeCollisionHandler::vf4/rect", 0x117df28),
    ("ecs::PersonMoveSystem::Update2/arrival batch", 0x106a9b5),
    ("ecs::SimEntityNeedsPathSystem::Update/list", 0x10b0839),
    (
        "ecs::SimEntityNeedsPathSystem::EntityToBeRemoved/data getter call",
        0x10b06a5,
    ),
    ("ecs::Engine::EndModification/free-id append", 0x4fefeba),
    ("SimEntityNeedsPath/release shared data", 0x3ae9e0),
    ("RailroadCrossingComp/type selection Add call", 0x4a3e856),
    (
        "UpdateRailRoadCrossingProposal/crossing map insert",
        0x4a3d22d,
    ),
    ("StreetProposal/level crossing maps", 0x66bc34),
    ("StreetTerminalBuilder::MousePressed/Add call", 0x7bf3d9),
    ("StreetTerminalBuilder::MousePressed/busy set", 0x7bf31c),
    ("StreetField::At", 0x4fa2870),
    ("StreetField::At/cache found", 0x4fa2909),
    ("simperf: EmissionGridSystem::Update", 0x1010160),
    ("simperf: EmissionEmitterSystem::Update2", 0x100a1f0),
    ("simperf: TownSystem::Update2", 0x111cb70),
    (
        "fast-component-index: Engine::GetComponentDataIndex",
        0x63170,
    ),
    ("fast-bitmap-span: BitmapRasterizable::Fill", 0xd9d510),
    ("CommandApply::One", 0xec3010),
    ("CommandApply::One/return", 0xec372b),
    ("save: PushCompressor level load", 0x40a04c),
    ("save: PushCompressor buffer size", 0x40a1a9),
    ("StreetBuilder::UpdateEngine/Add call", 0x7948c4),
    ("StreetBuilder::UpdateEngine/capture", 0x79469a),
    ("StreetBuilder::UpdateEngine callback/result scan", 0x7bac85),
    ("StreetBuilder::UpdateEngine callback/snap", 0x7bafd0),
    (
        "StreetBuilder::UpdateEngine callback/edge revision",
        0x64e80,
    ),
    ("ecs::Engine::EntityExists", 0x6c3b50),
    ("UI::StreetBuilder::ResetProposal", 0x77a4f0),
    ("StreetBuilder state swap/ResetProposal call", 0x7b2659),
    ("UI::StreetBuilder::Step", 0x77b820),
    ("UI::StreetBuilder ctor/player store", 0x774e32),
    ("UI::TrackModifier::Step", 0x7e4b20),
    ("UI::TrackModifier ctor/player store", 0x7e1851),
    ("UI::ConstructionBuilder::Step", 0x6eb3c0),
    ("UI::ConstructionBuilder ctor/player store", 0x6e15f1),
    ("UI::StreetTerminalBuilder::Step", 0x7c23b0),
    ("UI::StreetTerminalBuilder ctor/player store", 0x7bd597),
    ("UI::ModuleBuilder::Step", 0x73eb50),
    ("UI::ModuleBuilder ctor/player store", 0x73c987),
    ("UI::Bulldozer::Step", 0x664cc0),
    ("UI::Bulldozer ctor/player store", 0x661a95),
    ("UI::Bulldozer ctor/owner list", 0x661af5),
    ("UI::Bulldozer set owner list", 0x663e50),
    ("UI::Bulldozer ctor/filter", 0x661d66),
    (
        "view: HudIconManager::PreemptiveOctreeTraversal/player",
        0x946192,
    ),
    ("view: StationViewer::vf4/player", 0xc43774),
    ("view: CSelector pick/player", 0xc472dc),
    ("view: ViewCreator::vf1/player", 0xc8687c),
    ("view: CatchmentAreaHelper/player", 0xcb2754),
    ("view: LayerManagerColorMap/player 1", 0xcb7669),
    ("view: LayerManagerColorMap/player 2", 0xcb788f),
    ("view: LayerManagerColorMap/player 3", 0xcb7929),
    ("view: LayerManager colour lambda/player", 0xcbec65),
    ("view: LayerManager colour/owner test", 0xcc321c),
    ("view: react RailroadCrossingComp/player", 0x4a3ac1f),
    ("view: HudIconManager icon pass/owner", 0x947a7d),
    ("view: HudIconManager icon pass/paged owner", 0x947aac),
    ("view: findBestDepot depot owner test", 0x46cde2a),
    ("view: findBestDepot owner test", 0x46ce3a4),
    ("view: LineViewer lines of the player/call", 0xbdcf91),
    ("UI::RendererFactory::Create", 0xc2ad10),
    ("UI::BuilderRenderer::Clear", 0xb8ea10),
    ("UI::BuilderRenderer::vf0", 0xb9e520),
    ("builder_renderer_util::AddToRenderer", 0x838420),
    ("CreateProposalData", 0xf386e0),
    ("makeProposalData/CreateProposalData call", 0x447000c),
    ("UI::CGameUI::~CGameUI", 0x8ff570),
    ("UI::BuilderRenderer::EndHeightMod", 0xb92f10),
    ("terrain::ViewTerrain::ApplyBlocks", 0x4caa40),
    ("UI::CMenuUI::StartGame/CGameUI store", 0x96dbed),
    ("UI::CGameUI/RendererFactory read", 0x4cc5520),
    ("UI::CGameUI/mainView read", 0x8ff7fa),
    ("ProposalViewer/ModelData read", 0x4e08019),
    ("BuilderRenderer::EndHeightMod/upload flag", 0xb92f8e),
    ("ProposalViewer/append renderable", 0x4e08240),
    ("ProposalViewer/remove renderable", 0x4e06d0e),
    ("CRendererComponent/grow renderable list", 0x70650),
];

#[test]
fn profile_pins_public_steam_build_40464_and_all_target_names() {
    let profile = Profile::from_toml(PROFILE).unwrap();
    assert_eq!(
        profile.name,
        "Transport Fever 3 Build 40464 (Steam, Windows x64)"
    );
    assert_eq!(profile.build.sha256, SHA256);
    assert_eq!(profile.build.size, Some(SIZE));
    assert_eq!(profile.build.pe_timestamp, Some(PE_TIMESTAMP));
    assert_eq!(profile.image_base, Some(0x0001_4000_0000));
    assert_eq!(profile.targets.len(), 130);
    assert_eq!(TARGETS.len(), 130);
    for &(name, _) in TARGETS {
        assert!(
            profile.targets.iter().any(|target| target.name == name),
            "missing profile target {name}"
        );
    }
}

fn target_rva(name: &str) -> u64 {
    TARGETS
        .iter()
        .find_map(|(target, rva)| (*target == name).then_some(*rva))
        .unwrap_or_else(|| panic!("no 40464 RVA recorded for {name}"))
}

fn rva_bytes<'a>(image: &'a [u8], pe: &PeHeaders, rva: u64, len: usize) -> &'a [u8] {
    let rva = u32::try_from(rva).expect("an RVA fits u32");
    let end = rva
        .checked_add(u32::try_from(len).expect("length fits u32"))
        .unwrap();
    let section = pe
        .sections
        .iter()
        .find(|section| {
            rva >= section.virtual_address
                && end
                    <= section
                        .virtual_address
                        .saturating_add(section.size_of_raw_data)
        })
        .unwrap_or_else(|| panic!("RVA {rva:#x} is not in a raw PE section"));
    let start = usize::try_from(rva - section.virtual_address).unwrap();
    section.raw(image).unwrap().get(start..start + len).unwrap()
}

#[test]
fn supplied_40464_executable_has_the_exact_identity_and_all_sites() {
    let Some(exe) = std::env::var_os(EXE_ENV).map(PathBuf::from) else {
        eprintln!("skipping executable resolution: set {EXE_ENV} to the archived 40464 executable");
        return;
    };
    let profile = Profile::from_toml(PROFILE).unwrap();
    let identity = BuildIdentity::of_file(&exe)
        .unwrap_or_else(|error| panic!("read {}: {error}", exe.display()));
    assert_eq!(
        identity.sha256, SHA256,
        "{EXE_ENV} must point at the public Steam 40464 executable"
    );
    assert_eq!(
        identity.size,
        Some(SIZE),
        "{EXE_ENV} has the wrong file size"
    );
    assert_eq!(
        identity.pe_timestamp,
        Some(PE_TIMESTAMP),
        "{EXE_ENV} has the wrong PE timestamp"
    );
    profile
        .verify_identity(&identity)
        .expect("the supplied executable must match the pinned profile");

    let image =
        std::fs::read(&exe).unwrap_or_else(|error| panic!("read {}: {error}", exe.display()));
    let pe = PeHeaders::parse(&image).expect("a PE32+ executable");
    assert_eq!(pe.image_base, 0x0001_4000_0000);
    let text = pe
        .section(".text")
        .expect("the executable has a .text section");
    let text_bytes = text.raw(&image).expect(".text raw bytes");
    assert_eq!(profile.targets.len(), TARGETS.len());
    let text_rva = u64::from(text.virtual_address);
    for spec in &profile.targets {
        let address = target_rva(&spec.name);
        let target_index = usize::try_from(address - text_rva).unwrap();
        let match_index =
            usize::try_from(i64::try_from(target_index).unwrap() - spec.offset).unwrap();
        assert!(
            spec.pattern().matches_at(text_bytes, match_index),
            "{} signature does not match at its recorded RVA {address:#x}",
            spec.name
        );
        assert_eq!(
            i64::try_from(match_index).unwrap() + spec.offset,
            i64::try_from(target_index).unwrap(),
            "{} signature offset must resolve to its recorded RVA",
            spec.name
        );
        assert_eq!(
            text_bytes
                .get(target_index..target_index + spec.prologue.len())
                .unwrap(),
            spec.prologue,
            "{} prologue at {address:#x}",
            spec.name
        );
    }

    // Only the Lua proposal evaluation is redirected. The inlined
    // renderer registration must call the game's own vector allocator.
    for (name, offset, callee) in [
        (
            "makeProposalData/CreateProposalData call",
            0,
            "CreateProposalData",
        ),
        (
            "ProposalViewer/append renderable",
            0x4d,
            "CRendererComponent/grow renderable list",
        ),
        (
            "BuilderRenderer::EndHeightMod/upload flag",
            0x21,
            "terrain::ViewTerrain::ApplyBlocks",
        ),
        (
            "UI::CGameUI/RendererFactory read",
            7,
            "UI::RendererFactory::Create",
        ),
        (
            "ProposalViewer/ModelData read",
            0x3a,
            "builder_renderer_util::AddToRenderer",
        ),
    ] {
        let call = target_rva(name) + offset;
        let bytes = rva_bytes(&image, &pe, call, 5);
        assert_eq!(bytes[0], 0xe8);
        let rel = i32::from_le_bytes(bytes[1..].try_into().unwrap());
        assert_eq!(
            (call + 5).checked_add_signed(i64::from(rel)),
            Some(target_rva(callee)),
            "{name}"
        );
    }
    for (name, opcode, field) in [
        (
            "UI::CMenuUI::StartGame/CGameUI store",
            &[0x48, 0x89, 0x86][..],
            0x918,
        ),
        (
            "UI::CGameUI/RendererFactory read",
            &[0x48, 0x8b, 0x8b],
            0x7e8,
        ),
        ("UI::CGameUI/mainView read", &[0x49, 0x8b, 0x9e], 0xe48),
        ("ProposalViewer/ModelData read", &[0x48, 0x8b, 0x88], 0x798),
        (
            "BuilderRenderer::EndHeightMod/upload flag",
            &[0x80, 0xbb],
            0xe8,
        ),
        (
            "ProposalViewer/append renderable",
            &[0x49, 0x8b, 0x8f],
            0x788,
        ),
        (
            "ProposalViewer/remove renderable",
            &[0x49, 0x8b, 0x8f],
            0x788,
        ),
    ] {
        let bytes = rva_bytes(&image, &pe, target_rva(name), opcode.len() + 4);
        assert!(bytes.starts_with(opcode), "{name}");
        assert_eq!(
            u32::from_le_bytes(bytes[opcode.len()..].try_into().unwrap()),
            field,
            "{name}"
        );
    }

    let lines = target_rva("view: LineViewer lines of the player/call");
    let offset = i32::from_le_bytes(rva_bytes(&image, &pe, lines + 1, 4).try_into().unwrap());
    assert_eq!(
        (lines + 5).checked_add_signed(i64::from(offset)),
        Some(0x1049410)
    );
    assert_eq!(
        rva_bytes(&image, &pe, 0x1049410, 12),
        &[
            0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0x41, 0x58, 0x89, 0xD1, 0xC1
        ]
    );

    // Validate the frame layout and the rasterizer as well as the LEA.
    let site = target_rva(wildlife::SITE);
    assert_eq!(
        rva_bytes(&image, &pe, site, wildlife::EXPECTED.len()),
        wildlife::EXPECTED
    );
    for &(relative, bytes) in wildlife::CONTEXT {
        let at = site.checked_add_signed(relative).unwrap();
        assert_eq!(
            rva_bytes(&image, &pe, at, bytes.len()),
            bytes,
            "wildlife context at {at:#x}"
        );
    }
    assert_eq!(wildlife::RECT_AT_RSP, 0x20);
    assert_eq!(wildlife::SCALE, 0x18);
    assert_eq!(wildlife::OWNER, 8);
    assert_eq!(wildlife::WILDLIFE_GRIDS, 0x38);

    // A matched free-list append is insufficient. A stale frame layout used
    // to silently switch off the trace on this build.
    use persons::freed_ids as ids;
    let append = target_rva(ids::SITE);
    let head = append.checked_add_signed(ids::HEAD_FROM_SITE).unwrap();
    assert_eq!(head, 0x4fefcb0);
    assert_eq!(rva_bytes(&image, &pe, head, ids::HEAD.len()), ids::HEAD);
    assert_eq!(ids::RETURN_FROM_SITE, 8 * 8 + 0xc8);
    let engine = target_rva("GameSim::Step") + ids::STEP_ENGINE_CALL_AT;
    assert_eq!(engine, 0x156d3e);
    assert_eq!(
        rva_bytes(&image, &pe, engine, ids::STEP_ENGINE_CALL.len()),
        ids::STEP_ENGINE_CALL
    );
    let after_call = engine + ids::STEP_ENGINE_CALL.len() as u64 + 4;
    let distance = i32::from_le_bytes(
        rva_bytes(&image, &pe, after_call - 4, 4)
            .try_into()
            .unwrap(),
    );
    assert_eq!(
        after_call.checked_add_signed(i64::from(distance)),
        Some(target_rva("ecs::Engine::Update"))
    );

    // The paused path calls the function with the two counter increments.
    let site = target_rva("GameSim::Step/paused GameTime advance");
    let offset = i32::from_le_bytes(rva_bytes(&image, &pe, site + 1, 4).try_into().unwrap());
    assert_eq!(
        (site + 5).checked_add_signed(i64::from(offset)),
        Some(target_rva("CGameTime::Advance"))
    );
    assert_eq!(
        target_rva("CGameTime::Advance/tick"),
        target_rva("CGameTime::Advance") + 0xca
    );

    // Construction moved from command 52 to 53. Check the dispatch table,
    // independently of the function prologue on the destination.
    let table = 0x5ee0ed8;
    let branch = i32::from_le_bytes(
        rva_bytes(&image, &pe, table + 53 * 4, 4)
            .try_into()
            .unwrap(),
    );
    assert_eq!(table.checked_add_signed(i64::from(branch)), Some(0xec3166));
}
