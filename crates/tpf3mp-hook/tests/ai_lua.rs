//! The mod's answers to an AI player's questions (`tpf3mp/ai.lua`) read
//! back through the converter the hook uses (`tpf3mp_proto::lua::from_lua`):
//! the tables `ai.lua` writes are exactly what `tpf3mp_bridge::ai` names.
//! A stand-in for the game's API holds one company with a station, a depot,
//! a line and a bus; two towns; two streets; and two bus models.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use mlua::{Lua, Value};
use tpf3mp_bridge::ai::AiAnswer;
use tpf3mp_proto::lua::LuaValue;

fn tree(value: &Value) -> LuaValue {
    match value {
        Value::Nil => LuaValue::Nil,
        Value::Boolean(b) => LuaValue::Boolean(*b),
        Value::Integer(n) => LuaValue::Integer(*n),
        Value::Number(n) => LuaValue::Number(*n),
        Value::String(s) => LuaValue::String(s.as_bytes().to_vec()),
        Value::Table(t) => LuaValue::Table(
            t.pairs::<Value, Value>()
                .map(|pair| {
                    let (k, v) = pair.unwrap();
                    (tree(&k), tree(&v))
                })
                .collect(),
        ),
        other => panic!("not an answer table: {other:?}"),
    }
}

fn scripts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../mod/tpf3mp_1/content/scripts/tpf3mp")
}

const GAME: &str = r#"
    -- Each node's street edges.
    SEGMENTS = { [402] = { 410 }, [403] = { 410 }, [950] = { 900 }, [951] = { 900, 960 },
                 [952] = { 901, 961 }, [953] = { 901 }, [71] = { 970 }, [72] = { 971 } }
    local CT = { CONSTRUCTION = 1, STATION_GROUP = 2, STATION = 3, BASE_NODE = 4, LINE = 5, NAME = 6,
        TRANSPORT_VEHICLE = 7, TOWN_BUILDING = 8, TOWN = 9, BASE_EDGE = 10, BASE_EDGE_STREET = 11,
        PLAYER_OWNED = 12, EDGE_OBJECT = 13, BASE_NODE_CONFIG = 14, VEHICLE_DEPOT = 15, INDUSTRY = 16,
        GAME_TIME = 17, TRANSPORT_NETWORK = 18 }
    local COMP = {
        -- Two streets as the pathfinder names their edges: 310.4 and
        -- 95.5 m, and 120.25 m.
        [CT.TRANSPORT_NETWORK] = {
            [90] = { edges = { { geometry = { length = 310.4 } }, { geometry = { length = 95.5 } } } },
            [91] = { edges = { { geometry = { length = 120.25 } } } },
        },
        [CT.CONSTRUCTION] = {
            [300] = { fileName = "stations/street/small_stops/small_new_twosided.con",
                transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 100.5,200.25,10,1 }, stations = { 301 }, depots = {} },
            [1001] = { fileName = "::/industries/farm/farm.con", transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 6484,-6720,20,1 },
                stations = { 1003 } },
            [1011] = { fileName = "::/industries/livestock_farm/livestock_farm.con",
                transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 4964,-648,30,1 } },
            [400] = { fileName = "::/depots/road/road_depot/road_depot.con",
                transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 500,600,12,1 }, stations = {}, depots = { 401 },
                -- As the game has a road depot: its apron's inner end
                -- frozen, its frozen entrance edge from there to the
                -- entrance (build 40425).
                frozenNodes = { 402 }, frozenEdges = { 410 } },
        },
        [CT.STATION_GROUP] = { [310] = { stations = { 301 } }, [320] = { stations = { 321 } } },
        -- Its depot, and another company's.
        [CT.VEHICLE_DEPOT] = { [401] = {}, [431] = {} },
        [CT.INDUSTRY] = { [1000] = { construction = 1001, stockList = 1002 },
                          [1010] = { construction = 1011, stockList = 1012 } },
        [CT.STATION] = { [301] = { terminals = { {}, {} } }, [321] = { terminals = { {}, {} } },
            [1003] = { terminals = { {}, {} } } },
        -- A street stop: an object on its edge, in no construction.
        [CT.EDGE_OBJECT] = { [321] = { param = 0.5, transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 6267.5,-5560,8,1 } } },
        [CT.BASE_NODE] = { [402] = { position = { x = 500, y = 580, z = 12 } },
                           [403] = { position = { x = 500, y = 565, z = 12 } } },
        [CT.LINE] = { [500] = { stops = { { stationGroup = 310 }, { stationGroup = 310 } } } },
        [CT.NAME] = { [500] = { name = "Line 1" }, [700] = { name = "Didcot" }, [701] = { name = "Ely" } },
        -- Bought at 1 000 of the game's time, a model of lifespan 25: at 13 500,
        -- half its life gone.
        [CT.TRANSPORT_VEHICLE] = { [600] = { transportVehicleConfig = { vehicles = {
            { part = { modelId = 9 }, purchaseTime = 1000 } } },
            -- Its capacities by cargo, entry i the cargo i - 1: 20 passengers.
            config = { capacities = { 20, 0 } } } },
        [CT.GAME_TIME] = { [1] = { gameTime = 13500 } },
        [CT.TOWN_BUILDING] = { [800] = { town = 701 }, [801] = { town = 701 }, [802] = { town = 700 } },
        -- Ely's commercial buildings take goods.
        [CT.TOWN] = { [700] = {}, [701] = { cargoNeeds = { {}, { { 2, 1.0 } }, {} } } },
        [CT.BASE_EDGE] = {
            [410] = { node0 = 403, node1 = 402 },
            [900] = { position0 = { x = 0, y = 0, z = 1 }, position1 = { x = 30, y = 40, z = 1 }, node0 = 950, node1 = 951,
                roadTemplate = "::/street/town_small.street_template", objects = {}, type = 0 },
            [901] = { position0 = { x = 1000, y = 0, z = 0 }, position1 = { x = 1100, y = 0, z = 0 }, node0 = 952, node1 = 953,
                tangent0 = { x = 100, y = 80, z = 0 }, tangent1 = { x = 100, y = -80, z = 0 },
                roadTemplate = "::/street/country.street_template", objects = { {1, 0} }, type = 1 },
        },
        [CT.BASE_EDGE_STREET] = { [900] = {}, [901] = {} },
        -- Junctions with lane settings: 951, where only the town's edges
        -- meet; 952, where a company's (901) does.
        [CT.BASE_NODE_CONFIG] = { [951] = {}, [952] = {} },
        [CT.PLAYER_OWNED] = { [310] = { player = 77 }, [320] = { player = 77 }, [401] = { player = 77 },
            [901] = { player = 77 } },
    }
    local MODELS = {
        ["vehicle/bus/old.mdl"] = { id = 8, metadata = { transportVehicle = { transportModes = { 3 },
            compartments = { { loadConfigs = { { cargoEntry = { capacity = 20 } } } } } },
            availability = { yearFrom = 1900, yearTo = 1950 }, cost = { price = 30000 },
            maintenance = { runningCosts = 4000, lifespan = 20 }, roadVehicle = { topSpeed = 12.5 } } },
        ["vehicle/bus/new.mdl"] = { id = 9, metadata = { transportVehicle = { transportModes = { 3 },
            compartments = { { loadConfigs = { { cargoEntry = { capacity = 32 } } } } } },
            availability = { yearFrom = 1920, yearTo = 0 }, cost = { price = 52000 },
            maintenance = { runningCosts = 6000, lifespan = 25 }, roadVehicle = { topSpeed = 15 } } },
        ["vehicle/truck/t.mdl"] = { id = 10, metadata = { transportVehicle = { transportModes = { 4 },
            compartments = {} }, availability = { yearFrom = 1900, yearTo = 0 }, cost = { price = 1 },
            maintenance = {}, roadVehicle = { topSpeed = 10 } } },
        -- Trucks by cargo class, as the game's files give them.
        ["vehicle/truck/bulk.mdl"] = { id = 11, metadata = { transportVehicle = { transportModes = { 4 },
            compartments = { { loadConfigs = { { cargoEntry = { capacity = 12, cargoTypeSet = {
                cargoClassesIncluded = { "BULK" }, cargoClassesExcluded = {},
                cargoTypesIncluded = {}, cargoTypesExcluded = {} } } } } } } },
            availability = { yearFrom = 1900, yearTo = 0 }, cost = { price = 20000 },
            maintenance = { runningCosts = 3000, lifespan = 20 }, roadVehicle = { topSpeed = 8 } } },
        ["vehicle/truck/box.mdl"] = { id = 12, metadata = { transportVehicle = { transportModes = { 4 },
            compartments = { { loadConfigs = { { cargoEntry = { capacity = 9, cargoTypeSet = {
                cargoClassesIncluded = { "GOODS" }, cargoClassesExcluded = {},
                cargoTypesIncluded = {}, cargoTypesExcluded = {} } } } } } } },
            availability = { yearFrom = 1900, yearTo = 0 }, cost = { price = 21000 },
            maintenance = { runningCosts = 3000, lifespan = 20 }, roadVehicle = { topSpeed = 8 } } },
    }
    -- Cargo types: grain is bulk; goods are goods.
    local CARGOS = { [1] = { name = "::/cargos/grain/grain.cargo", classes = { "UNIVERSAL", "BULK" } },
                     [2] = { name = "::/cargos/goods/goods.cargo", classes = { "UNIVERSAL", "GOODS" } } }
    -- Industries: a farm that made 104 grain of 107, a livestock farm that
    -- takes grain; their stock lists by entity.
    STOCKS = { [1002] = { {}, { 1 } }, [1012] = { { 1 }, {} } }
    ROAD_JOINS = true
    api = {
        type = { ComponentType = CT, Vec2f = { new = function(x, y) return { x = x, y = y } end },
                 enum = { TransportMode = { BUS = 3, TRUCK = 4 } } },
        engine = {
            getEntitiesWithComponent = function(ct)
                if NO_SCAN and ct == CT.CONSTRUCTION then error("a scan of every construction") end
                local out = {}
                for e in pairs(COMP[ct] or {}) do out[#out + 1] = e end
                table.sort(out)
                return out
            end,
            getComponent = function(e, ct) return COMP[ct] and COMP[ct][e] end,
            util = {
                getYear = function() return 1925 end,
                getWorld = function() return 1 end,
                finance = { getPlayersBalance = function(e) return e == 77 and 1234567.6 or 0 end,
                    -- A line's earnings less its costs between two times.
                    -- Of journal kind 2, what it earned alone.
                    calculateBalance = function(list, from, to, maintenance, kind)
                        if kind == 2 then return 21000.6 end
                        BALANCE_ASKED = { list[1], from, to, maintenance }
                        return -98159.4
                    end },
                line = { getLineIssues = function() return { {}, {} } end,
                    -- Its sections' capacity and what of it is used.
                    getLineCapacityUsages = function()
                        return { { capacity = 24, used = 6 }, { capacity = 12, used = 3 } }
                    end },
                town = { getTownDistrictCenter = function(t, use)
                    return { x = t * 10 + use, y = 1, z = 2 } end },
                octree = { findEntitiesInCircle = function() return { 901, 900 } end,
                    -- Each place's network nodes: an industry's own (80,
                    -- no street of it) first, then a street's.
                    findTransportNetworkNodesInCircle = function(p)
                        return { { entity = 80 }, { entity = p.x > 5000 and 71 or 72 } } end },
                pathfinding = { findPathNodeToNode = function(a, b, modes)
                    -- A path only between street nodes.
                    for _, n in ipairs(a) do if n.entity == 80 then return {} end end
                    -- Each item an edge of a network and its direction.
                    if ROAD_JOINS and a[1].entity ~= b[1].entity and modes[1] == (BUS_ONLY and 3 or 4) then
                        return { { { entity = 90, index = 0 }, true }, { { entity = 90, index = 1 }, true },
                            { { entity = 91, index = 0 }, false } }
                    end
                    return {} end },
                getEntityName = function(e) return ({ [1000] = "Hunstanton Crop Farm",
                    [1010] = "Clun Livestock Farm" })[e] end,
                stock = {
                    getInputsOutputsFromRules = function(list) return STOCKS[list] end,
                    getCargoProducedPerYear = function(list, id) return list == 1002 and id == 1 and 104.4 or 0 end,
                    getCargoMaxProductionPerYear = function(list, id) return list == 1002 and id == 1 and 107 or 0 end,
                },
            },
            system = {
                -- Station 301 has an industry in its cargo catchment; the
                -- street stop's reaches none.
                catchmentAreaSystem = { getStationCatchables = function(s, cargo)
                    return cargo and s == 301 and { [1001] = true } or {} end },
                lineSystem = { getLinesForPlayer = function(e) return e == 77 and { 500 } or {} end },
                -- Ely was supplied 3.5 goods of the 40.2 it may take.
                townBuildingSystem = { getCargoSupplyAndLimit = function(t)
                    return t == 701 and { [2] = { 3.5, 40.2 }, [1] = { 0, 0 } } or {} end },
                transportVehicleSystem = {
                    getLineVehicles = function(l) return l == 500 and { 600 } or {} end,
                    getDepotVehicles = function() return {} end,
                },
                streetSystem = { getNodeSegments = function(n) return SEGMENTS[n] or {} end,
                    getNodeStreetSegments = function(n) return SEGMENTS[n] or {} end },
                -- The game's index of what construction holds a part.
                stationGroupSystem = { getStationGroup = function(s) return s == 1003 and 1004 or -1 end },
                -- Three passengers waiting at each stop, no cargo.
                simEntityAtTerminalSystem = { getLineStopSimEntities = function(l, stop, cargo)
                    return cargo == 0 and { 1, 2, 3 } or {} end },
                streetConnectorSystem = {
                    getConstructionEntityForDepot = function(d) return ({ [401] = 400, [431] = 430 })[d] or -1 end,
                    getConstructionEntityForStation = function(s) return s == 301 and 300 or -1 end,
                },
            },
        },
        util = { getDefaultMonthDuration = function() return 121750 end },
        res = { cargoTypeRep = {
            find = function(name) for id, c in pairs(CARGOS) do if c.name == name then return id end end return -1 end,
            get = function(id) return CARGOS[id] and { cargoClasses = CARGOS[id].classes } end,
            getName = function(id) return CARGOS[id] and CARGOS[id].name end,
        }, modelRep = {
            forEachModelWithMetadata = function(_, fn)
                local names = {}
                for name in pairs(MODELS) do names[#names + 1] = name end
                table.sort(names)
                for _, name in ipairs(names) do fn(name) end
            end,
            find = function(name) return MODELS[name] and MODELS[name].id end,
            get = function(id)
                for _, m in pairs(MODELS) do if m.id == id then return m end end
            end,
            getName = function(id)
                for name, m in pairs(MODELS) do if m.id == id then return name end end
            end,
        } },
    }
    SEAT = "747066336d702d61692d736561743a3a" .. string.rep("0", 31) .. "1"
    ROSTER = { next = 2, list = { { id = 0, entity = 25, name = "Company" },
        { id = 1, entity = 77, name = "Rossi Transport", founder = SEAT } },
        members = { { player = SEAT, company = 1 } },
        loanOffers = { { company = 1, availableLoans = {
            { type = "Small", amount = 500000, duration = 1.5768e10, percentage = 0.05 },
            { type = "Large", cooldownUntil = 99 },
            { type = "Medium", amount = 1000000.0, duration = 3.1536e10, percentage = 0.045 } } } },
        loans = { { company = 1, id = 1, type = "Large", amount = 27000000, remaining = 21408725, months = 144,
                    paid = 47, rate = 0.1 / 12, payment = 322672 },
                  { company = 2, id = 2 } } }
    REGISTRY = {
        groups = { bound = { { 4, 310 }, { 5, 320 }, { 9, 1004 } } },
        lines = { bound = { { 2, 500 } } },
        vehicles = { bound = { { 6, 600 } } },
        towns = { bound = { { 1, 700 }, { 2, 701 } } },
    }
    AI = ug_require("tpf3mp_1::/scripts/tpf3mp/ai.lua")
"#;

fn lua() -> Lua {
    let lua = Lua::new();
    let dir = scripts();
    let load = lua
        .create_function(move |lua, path: String| {
            let name = path
                .strip_prefix("tpf3mp_1::/scripts/tpf3mp/")
                .unwrap_or_else(|| panic!("{path}"));
            let source = std::fs::read_to_string(dir.join(name)).unwrap();
            lua.load(source).set_name(name).eval::<Value>()
        })
        .unwrap();
    lua.globals().set("load_module", load).unwrap();
    lua.load(
        r#"
        local loaded = {}
        function ug_require(path)
            if loaded[path] == nil then loaded[path] = load_module(path) end
            return loaded[path]
        end
        "#,
    )
    .exec()
    .unwrap();
    lua.load(GAME).exec().unwrap();
    lua
}

fn answer(lua: &Lua, question: &str) -> AiAnswer {
    let value: Value = lua
        .load(format!(
            "return AI.answer({{ id = 1, seat = SEAT, question = {question} }}, ROSTER, REGISTRY)"
        ))
        .eval()
        .unwrap_or_else(|error| panic!("{question}: {error}"));
    tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&value))
        .unwrap_or_else(|error| panic!("{question}: {error}"))
}

#[test]
fn the_company_counts_depot_and_both_sides_of_street_stop_upkeep() {
    let lua = lua();
    lua.load(
        r#"
        NO_SCAN = true
        local k = api.type.ComponentType
        k.MAINTENANCE_COST = 50
        local get = api.engine.getComponent
        api.engine.getComponent = function(e, ct)
            if ct == k.MAINTENANCE_COST then
                local rate = ({ [300]=8000, [321]=5000, [322]=5000, [400]=30000, [430]=999999 })[e]
                if rate then return { maintenanceCost=rate, accumulatedCost=e==400 and {20,35} or {} } end
            elseif ct == k.STATION_GROUP and e==320 then return { stations={321,322} }
            elseif ct == k.EDGE_OBJECT and (e==321 or e==322) then
                return { edgeObjectConstruction="stop.con", transf=get(321,ct).transf }
            end
            return get(e,ct)
        end
        api.res.getBaseConfig = function()
            return { costs={infrastructureCostScale=1.5,infrastructureMaintenanceScale=0.5},
                treeCostYearMultipliers={} }
        end
        api.engine.util.construction = { getCostMultiplierForYear=function(_,year)
            assert(year==1925) return 3.2 end }
        api.res.constructionRep = {
            find=function(name) return name:find('small_new') and 1 or 2 end,
            get=function(id) return { costsYearProgression=id==2 } end,
        }
        "#,
    ).exec().unwrap();
    let AiAnswer::Company(company) = answer(&lua, "'Company'") else {
        panic!("not a company")
    };
    let costs = company.infrastructure.expect("the facility survey");
    assert_eq!(costs.annual, 4_000 + 16_000 + 48_000 + 55);
    assert_eq!(costs.construction_scale, 4800);
    assert_eq!(costs.maintenance_scale, 1600);
}

#[test]
fn the_company_answer_reads_as_the_ai_reads_it() {
    let lua = lua();
    let AiAnswer::Company(company) = answer(&lua, "'Company'") else {
        panic!("not a company")
    };
    assert_eq!(company.company, Some(1));
    assert_eq!(company.money, 1_234_568, "whole units, rounded");
    assert_eq!(company.year, 1925);
    assert_eq!(company.stations.len(), 2);
    let stop = &company.stations[1];
    assert_eq!(stop.id.0, 5);
    assert_eq!(
        (stop.pos.x, stop.pos.y),
        (6_267_500, -5_560_000),
        "a street stop by its edge object"
    );
    let station = &company.stations[0];
    assert_eq!(station.id.0, 4);
    assert_eq!(
        (station.pos.x, station.pos.y),
        (100_500, 200_250),
        "metres to mm"
    );
    assert_eq!(station.terminals, 2);
    assert_eq!(&station.catchables[..], &[1001]);
    assert!(stop.catchables.is_empty());
    assert_eq!(
        (station.reach, stop.reach),
        (Some(1), Some(0)),
        "what stands in each one's cargo catchment"
    );
    assert_eq!(company.depots.len(), 1);
    let depot = &company.depots[0];
    assert_eq!(
        depot.file.as_str(),
        "::/depots/road/road_depot/road_depot.con"
    );
    let gate = depot.entrance.unwrap();
    assert_eq!(
        (gate.x, gate.y),
        (500_000, 565_000),
        "its farthest frozen node"
    );
    assert!(!depot.connected, "only its own edge meets the entrance");
    // Snapped by the game's refresh: the entrance is a junction of the
    // street, its halves meeting the depot's own edge there. And read
    // without a scan of every construction: the game's index finds the
    // company's own (3,470 constructions took up to 18 ms, 2026-10-29).
    lua.load("SEGMENTS[403] = { 410, 411, 412 } NO_SCAN = true")
        .exec()
        .unwrap();
    let AiAnswer::Company(company) = answer(&lua, "'Company'") else {
        panic!("not a company")
    };
    let depot = &company.depots[0];
    assert!(depot.connected, "the street meets its entrance");
    let gate = depot.entrance.unwrap();
    assert_eq!((gate.x, gate.y), (500_000, 565_000), "where it meets it");
    assert_eq!(company.depots.len(), 1, "its own depot only");
    assert_eq!(
        (company.stations[0].pos.x, company.stations[0].pos.y),
        (100_500, 200_250),
        "a station by its construction"
    );
    let line = &company.lines[0];
    assert_eq!(line.id.0, 2);
    assert_eq!(line.name.as_str(), "Line 1");
    assert_eq!(line.stops.iter().map(|s| s.0).collect::<Vec<_>>(), [4, 4]);
    assert_eq!(line.vehicles.iter().map(|v| v.0).collect::<Vec<_>>(), [6]);
    assert_eq!(line.problems, 2);
    // Its year's earnings less its costs, how full it runs over its
    // sections, and the passengers waiting at its two stops.
    assert_eq!(line.profit, -98_159);
    assert_eq!(
        line.income,
        Some(21_001),
        "what it earned, its costs not off"
    );
    assert_eq!(line.recent, Some(-98_159), "its last three months");
    assert_eq!(line.load, 25, "9 of 36");
    assert_eq!(line.waiting, 6);
    assert_eq!(
        (company.stations[0].waiting, company.stations[1].waiting),
        (6, 0),
        "both calls queue at the first group, none at the unused stop"
    );
    let asked: (i64, f64, f64, bool) = lua
        .load("return BALANCE_ASKED[1], BALANCE_ASKED[2], BALANCE_ASKED[3], BALANCE_ASKED[4]")
        .eval()
        .unwrap();
    assert_eq!(
        asked,
        (500, 0.0, 13_500.0, true),
        "its last twelve months, from the game's start here"
    );
    assert_eq!(company.month, 121_750);
    let owed = &company.owed[0];
    assert_eq!(
        (owed.remaining, owed.payment, owed.months_left),
        (21_408_725, 322_672, 97)
    );
    assert_eq!(
        (owed.terms.id, owed.terms.amount),
        (Some(1), 27_000_000),
        "as paying it back names it"
    );
    assert_eq!(owed.terms.percentage, 100_000, "10 % a year, in millionths");
    assert_eq!(company.owed.len(), 1, "its own loans only");
    let offers: Vec<(&str, i64, i64)> = company
        .offers
        .iter()
        .map(|o| (o.kind.as_str(), o.amount, o.percentage))
        .collect();
    assert_eq!(
        offers,
        [("Small", 500_000, 50_000), ("Medium", 1_000_000, 45_000)],
        "the offers not cooling down, interest in millionths"
    );
    assert_eq!(company.loans, 1, "its own loans only");
    let bus = &company.vehicles[0];
    assert_eq!(bus.id.0, 6);
    assert_eq!(bus.line.map(|l| l.0), Some(2));
    assert_eq!(bus.model.as_str(), "vehicle/bus/new.mdl");
    assert_eq!(bus.worn, 50, "half its life gone");
}

#[test]
fn the_town_map_avoids_a_component_read_for_every_building() {
    let lua = lua();
    let usual = answer(&lua, "'Towns'");
    lua.load(
        r#"
        local before, CT = api.engine.getEntitiesWithComponent, api.type.ComponentType
        api.engine.getEntitiesWithComponent = function(kind)
            assert(kind ~= CT.TOWN_BUILDING, "world scan")
            return before(kind)
        end
        api.engine.system.townBuildingSystem.getTown2BuildingMap = function()
            return { [700] = {802}, [701] = {[1] = 801, [4] = 800} }
        end
    "#,
    )
    .exec()
    .unwrap();
    assert_eq!(answer(&lua, "'Towns'"), usual);
}

#[test]
fn towns_streets_and_models_read_as_the_ai_reads_them() {
    let lua = lua();
    let AiAnswer::Towns(towns) = answer(&lua, "'Towns'") else {
        panic!("not towns")
    };
    let names: Vec<&str> = towns.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Ely", "Didcot"], "the larger first");
    assert_eq!(towns[0].buildings, 2);
    assert_eq!(towns[0].centres.len(), 3);
    assert_eq!(towns[0].pos.x, 7_010_000);
    // What Ely needs, at its commercial centre; not grain, which it may not
    // take; Didcot needs nothing.
    assert_eq!(towns[0].needs.len(), 1, "{:?}", towns[0].needs);
    let goods = &towns[0].needs[0];
    assert_eq!(goods.cargo.as_str(), "::/cargos/goods/goods.cargo");
    assert_eq!((goods.supply, goods.limit), (3, 40));
    assert_eq!(goods.at.x, 7_011_000, "the commercial district's centre");
    assert!(towns[1].needs.is_empty());

    let AiAnswer::Streets(streets) = answer(
        &lua,
        "{ Streets = { at = { x = 0, y = 0, z = 0 }, radius = 2000 } }",
    ) else {
        panic!("not streets")
    };
    assert_eq!(streets.len(), 2);
    assert_eq!(
        streets[0].length, 50,
        "the nearer first, its length in metres"
    );
    assert_eq!(
        streets[0].template.as_str(),
        "::/street/town_small.street_template"
    );
    assert!(!streets[0].owned && !streets[0].structure);
    assert!(streets[1].owned && streets[1].structure);
    assert_eq!(streets[1].objects, 1);
    // A split of the town's edge rebuilds only the town's junction; of the
    // company's, a junction a company's edge meets.
    assert!(!streets[0].company_junction);
    assert!(streets[1].company_junction);
    // Its curve's middle, where a stop or a split goes: the chord's on a
    // straight edge, off it on a bent one (the Hermite curve at one half).
    assert_eq!(
        (streets[0].mid.x, streets[0].mid.y, streets[0].mid.z),
        (15_000, 20_000, 1_000)
    );
    assert_eq!(
        (streets[1].mid.x, streets[1].mid.y, streets[1].mid.z),
        (1_050_000, 20_000, 0)
    );

    let AiAnswer::Models(models) = answer(&lua, "{ Models = { mode = 'BUS' } }") else {
        panic!("not models")
    };
    let names: Vec<&str> = models.iter().map(|m| m.model.as_str()).collect();
    assert_eq!(
        names,
        ["vehicle/bus/new.mdl", "vehicle/bus/old.mdl"],
        "buses only, of this year"
    );
    assert_eq!((models[0].capacity, models[0].speed), (32, 54));
    assert_eq!(
        (models[0].price, models[0].running, models[0].lifespan),
        (52_000, 6_000, 25)
    );
}

#[test]
fn a_town_counts_other_companies_passenger_stops_and_the_towns_their_lines_join() {
    let lua = lua();
    // Didcot about the origin, Ely 5 km east. Another company's bus line
    // stops twice in Didcot, at one stop, and once in Ely; its truck line
    // stops in Didcot too; the AI's own line (500) stops in Didcot.
    lua.load(
        r#"
        api.engine.util.town.getTownDistrictCenter = function(t, use)
            return { x = (t - 700) * 5000 + use, y = 1, z = 2 } end
        api.engine.util.town.getSourceToDestinationCount = function(t)
            return { [1401 - t] = { count = 60, linesUseCount = 8 } } end
        api.engine.system.lineSystem.getLines = function() return { 500, 510, 520, 530 } end
        local vehicles = api.engine.system.transportVehicleSystem.getLineVehicles
        api.engine.system.transportVehicleSystem.getLineVehicles = function(l)
            return ({ [510] = { 610 }, [511] = { 611 }, [520] = { 620 }, [530] = {} })[l] or vehicles(l) end
        local CT = api.type.ComponentType
        local base = api.engine.getComponent
        local extra = {
            [CT.LINE] = { [510] = { stops = { { stationGroup = 330 }, { stationGroup = 340 },
                                              { stationGroup = 330 } } },
                          [511] = { stops = { { stationGroup = 340 }, { stationGroup = 330 } } },
                          [530] = { stops = { { stationGroup = 330 }, { stationGroup = 340 } } },
                          [520] = { stops = { { stationGroup = 350 }, { stationGroup = 340 } } } },
            [CT.TRANSPORT_VEHICLE] = { [610] = { config = { capacities = { 30, 0 } } },
                                       [611] = { config = { capacities = { 20, 0 } } },
                                       [620] = { config = { capacities = { 0, 12 } } } },
            [CT.STATION_GROUP] = { [330] = { stations = { 331 } }, [340] = { stations = { 341 } },
                                   [350] = { stations = { 351 } } },
            [CT.EDGE_OBJECT] = {
                [331] = { transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 100,50,0,1 } },
                [341] = { transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 5100,0,0,1 } },
                [351] = { transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, -200,0,0,1 } } },
        }
        api.engine.getComponent = function(e, ct)
            return (extra[ct] and extra[ct][e]) or base(e, ct)
        end
        "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Towns(towns) = answer(&lua, "'Towns'") else {
        panic!("not towns")
    };
    let (ely, didcot) = (&towns[0], &towns[1]);
    assert_eq!(didcot.name.as_str(), "Didcot");
    assert_eq!(
        didcot.rivals, 1,
        "its bus stop once; neither the trucks' nor the AI's own"
    );
    assert_eq!(ely.rivals, 1);
    assert_eq!(didcot.linked.iter().map(|t| t.0).collect::<Vec<_>>(), [2]);
    assert_eq!(ely.linked.iter().map(|t| t.0).collect::<Vec<_>>(), [1]);
    assert_eq!(didcot.travel[0].services, 1);
    assert_eq!(ely.travel[0].services, 1);
    // A second working line using exactly the same stops still competes
    // for the same riders. The unassigned line 530 does not.
    lua.load("api.engine.system.lineSystem.getLines = function() return {500,510,511,520,530} end")
        .exec()
        .unwrap();
    let AiAnswer::Towns(two) = answer(&lua, "'Towns'") else {
        panic!("not towns")
    };
    for t in two.iter() {
        assert_eq!((t.rivals, t.linked.len(), t.travel[0].services), (1, 1, 2));
    }
}

#[test]
fn bus_queues_use_counts_without_copying_every_waiting_passenger() {
    let lua = lua();
    lua.load(
        r#"
        local terminals = api.engine.system.simEntityAtTerminalSystem
        terminals.getLineStopSimEntities = function()
            COPIED = true
            error("queue should not be materialized")
        end
        terminals.getLineStopSimEntitiesCount = function(line, stop, cargo)
            if line == 500 and cargo == 0 then return stop == 0 and 17 or 0 end
            return 0
        end
    "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Company(company) = answer(&lua, "'Company'") else {
        panic!("not a company")
    };
    assert_eq!(company.lines[0].waiting, 17);
    assert_eq!(company.stations[0].waiting, 17);
    assert!(!lua.globals().get::<bool>("COPIED").unwrap());
}

#[test]
fn a_town_says_how_many_live_in_it_and_where_they_work_and_shop() {
    let lua = lua();
    // Ely (701) holds 365 people, 79 in 100 of them riding lines; of its
    // people 19 shop and 32 work in Didcot (700), 15 and 29 of them by a
    // line. Five of Didcot's work in Ely, by car.
    lua.load(
        r#"
        api.engine.system.townBuildingSystem.getLandUsePersonCapacities = function(t)
            return t == 701 and { 365, 184, 173 } or { 61, 72, 64 } end
        api.engine.util.town.getTownLineUsage = function(t) return t == 701 and 0.79 or 0 end
        api.engine.util.town.getSourceToDestinationCount = function(t, isTown, select)
            assert(isTown[700] and isTown[701], "every town is asked for")
            if t == 701 then
                return select == 1
                    and { [701] = { count = 32, linesUseCount = 8 }, [700] = { count = 19, linesUseCount = 15 } }
                    or { [701] = { count = 37, linesUseCount = 2 }, [700] = { count = 32, linesUseCount = 29 } }
            end
            return select == 2 and { [701] = { count = 5, linesUseCount = 0 } } or {}
        end
        "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Towns(towns) = answer(&lua, "'Towns'") else {
        panic!("not towns")
    };
    let (ely, didcot) = (&towns[0], &towns[1]);
    assert_eq!((ely.residents, ely.usage), (365, 79));
    assert_eq!((didcot.residents, didcot.usage), (61, 0));
    // These are already in the two public destination tables. Do not
    // use overall town ridership or count another town's commuters.
    assert_eq!(ely.local_travel, Some([24, 35]));
    assert_eq!(didcot.local_travel, None);
    // Its own town is no destination a line between towns carries to.
    let to = |t: &tpf3mp_bridge::ai::AiTown| -> Vec<(u32, u32, u32)> {
        t.travel
            .iter()
            .map(|t| (t.to.0, t.people, t.riding))
            .collect()
    };
    assert_eq!(to(ely), [(didcot.id.0, 51, 44)]);
    assert_eq!(to(didcot), [(ely.id.0, 5, 0)]);
}

#[test]
fn an_industry_counts_what_other_companies_have_at_it() {
    let lua = lua();
    // By the farm, another company's truck station (a construction), and
    // its truck line loading at the farm's own station; nothing by the
    // livestock farm. The AI's own line (500) stops nowhere near.
    lua.load(
        r#"
        api.engine.system.lineSystem.getLines = function() return { 500, 530 } end
        local vehicles = api.engine.system.transportVehicleSystem.getLineVehicles
        api.engine.system.transportVehicleSystem.getLineVehicles = function(l)
            return ({ [530] = { 630 } })[l] or vehicles(l) end
        local held = api.engine.system.streetConnectorSystem.getConstructionEntityForStation
        api.engine.system.streetConnectorSystem.getConstructionEntityForStation = function(s)
            if s == 1051 then return 1052 end
            return held(s)
        end
        local CT = api.type.ComponentType
        local base = api.engine.getComponent
        local extra = {
            [CT.LINE] = { [530] = { stops = { { stationGroup = 1004 }, { stationGroup = 320 } } } },
            [CT.TRANSPORT_VEHICLE] = { [630] = { config = { capacities = { 0, 12 } } } },
            [CT.STATION_GROUP] = { [1050] = { stations = { 1051 } } },
            [CT.PLAYER_OWNED] = { [1050] = { player = 88 } },
            [CT.CONSTRUCTION] = { [1052] = { fileName = "station/street/truck_station.con",
                transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 6500,-6600,20,1 } } },
        }
        local scan = api.engine.getEntitiesWithComponent
        api.engine.getEntitiesWithComponent = function(ct)
            local out = scan(ct)
            for e in pairs(extra[ct] or {}) do out[#out + 1] = e end
            table.sort(out)
            return out
        end
        api.engine.getComponent = function(e, ct)
            return (extra[ct] and extra[ct][e]) or base(e, ct)
        end
        "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Industries(industries) = answer(&lua, "'Industries'") else {
        panic!("not industries")
    };
    let farm = &industries[0];
    assert_eq!(farm.name.as_str(), "Hunstanton Crop Farm");
    assert_eq!(
        farm.carried, 2,
        "the other's station by it and its line at its own station"
    );
    assert_eq!(industries[1].carried, 0);
}

#[test]
fn the_registry_is_walked_once_per_kind_and_per_question() {
    let lua = lua();
    lua.load(
        r#"
        local mix = { Company = {"groups", "lines", "vehicles"}, Towns = {"towns"}, Industries = {"groups"} }
        local function check(q)
            local read, reg = 0, {}
            local kinds = mix[q]
            for _,kind in ipairs(kinds) do
                local entries = {}
                -- Travellers, traffic and construction in the rest of the map.
                for i = 1, 2000 do entries[i] = { 20000+i, 30000+i } end
                for _,p in ipairs(REGISTRY[kind].bound) do entries[#entries+1] = p end
                reg[kind] = { bound = {} }
                for _,entry in ipairs(entries) do
                    reg[kind].bound[#reg[kind].bound+1] = setmetatable({}, { __index = function(_,i)
                        if i == 2 then read = read + 1 end
                        return entry[i]
                    end })
                end
            end
            local answer = AI.answer({id = 92, seat = SEAT, question = q}, ROSTER, reg)
            if q == "Company" then
                assert(answer.Company.vehicles[1].id == 6 and answer.Company.lines[1].vehicles[1] == 6)
            elseif q == "Towns" then
                assert(#answer.Towns == 2)
            else
                assert(answer.Industries[1].station == 9)
            end
            assert(read <= 2006 * #kinds, q .. " reread registry entries " .. read .. " times")
        end
        check("Company")
        check("Towns")
        check("Industries")
        "#,
    ).exec().unwrap();
}

#[test]
fn long_public_surveys_yield_and_never_let_another_room_answer_them() {
    let lua = lua();
    lua.load(
        r#"
        local clock, stocks, lines, views = 0, 0, 0, 0
        os.clock = function() return clock end
        local stock = api.engine.util.stock
        local read = stock.getInputsOutputsFromRules
        stock.getInputsOutputsFromRules = function(list)
            stocks = stocks + 1
            clock = clock + 0.0016
            return read(list)
        end
        local system = api.engine.system
        system.lineSystem.getLines = function() return {500,501,502,503,504} end
        local vehicles = system.transportVehicleSystem.getLineVehicles
        system.transportVehicleSystem.getLineVehicles = function(id)
            assert(id ~= 500, "read our own line as a rival")
            lines = lines + 1
            clock = clock + 0.0016
            return vehicles(id)
        end
        local room = { state = function()
            views = views + 1
            return { companies = ROSTER, registry = REGISTRY }
        end }
        local function linkFor(q)
            local asks = {{ id = 1, seat = SEAT, question = q },
                          { id = 2, seat = SEAT, question = { Bogus = {} } }}
            local replies = {}
            local link = {
                aiAsk = function() return table.remove(asks, 1) end,
                aiAnswer = function(_,id,ok,answer)
                    assert(id == #replies + 1 and ok == (id == 1), tostring(answer))
                    replies[#replies+1] = answer
                end,
            }
            return link,replies
        end
        for _,q in ipairs({"Industries","Towns"}) do
            local link, replies = linkFor(q)
            stocks,lines,views = 0,0,0
            for _ = 1, 14 do
                local before = stocks+lines
                AI.serve(link, room)
                assert(stocks+lines-before <= 1, q .. " kept scanning after the deadline")
                if #replies > 1 then break end
            end
            assert(#replies == 2 and #replies[1][q] == 2)
            assert(views == 1 and lines == 4, "reread a finished stage")
            if q == "Industries" then
                assert(stocks == 2 and replies[1].Industries[1].station == 9)
            end
        end
        local old, replies = linkFor("Industries")
        assert(AI.serve(old, room) == 0)
        local new, fresh = linkFor("Towns")
        for _ = 1, 10 do AI.serve(new, room) end
        assert(#replies == 0 and #fresh == 2 and #fresh[1].Towns == 2)
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn a_held_verdict_belongs_only_to_its_original_link() {
    let lua = lua();
    lua.load(
        r#"
        local clock, on_first = 0, 0
        os.clock = function() return clock end
        local asks = {{id = 6, seat = SEAT, question = {Bogus = {}}},
                      {id = 7, seat = SEAT, question = {Verdict = {}}}}
        local first = { aiAsk = function() return table.remove(asks,1) end,
            aiAnswer = function() on_first = on_first + 1 end }
        AI.verdict = function() error("stale verdict") end
        local other = { aiAsk = function() end,
            aiAnswer = function() error("answered a different link") end }
        AI.serve(first, {roster = ROSTER})
        assert(on_first == 1 and #asks == 0)
        clock = clock + 1
        assert(AI.serve(other, {roster = ROSTER}) == 0)
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn the_company_can_yield_between_stations_lines_and_vehicle_records() {
    let lua = lua();
    let result: Value = lua
        .load(
            r#"
        local clock, calls, stateReads = 0, {}, 0
        os.clock = function() return clock end
        local function mark(k)
            calls[#calls+1] = k
            clock = clock + 0.0016
        end
        local util = api.engine.util
        local catch = api.engine.system.catchmentAreaSystem
        local read = catch.getStationCatchables
        catch.getStationCatchables = function(s,c)
            mark("station")
            return read(s,c)
        end
        util.line.getMaxFrequency = function()
            mark("line")
            return 0.01
        end
        local name = api.res.modelRep.getName
        api.res.modelRep.getName = function(k)
            mark("vehicle")
            return name(k)
        end
        local asks = {{ id=1, seat=SEAT, question="Company" },
                      { id=2, seat=SEAT, question={ Bogus = {} } }}
        local got = {}
        local link = {
            aiAsk = function() return table.remove(asks,1) end,
            aiAnswer = function(_,id,ok,answer)
                assert(id == #got+1 and ok == (id==1), tostring(answer))
                got[#got+1] = answer
            end,
        }
        local room = {state = function()
            stateReads = stateReads + 1
            return {companies=ROSTER,registry=REGISTRY}
        end}
        for _=1,24 do
            local before = #calls
            AI.serve(link,room)
            assert(#calls-before <= 1, "read beyond a completed group, line or vehicle")
            if #got==2 then break end
        end
        assert(stateReads == 1 and #got == 2 and #calls >= 4,table.concat(calls,","))
        return got[1]
    "#,
        )
        .eval()
        .unwrap();
    let finished = tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&result)).unwrap();
    assert_eq!(finished, answer(&lua, "'Company'"));
}

#[test]
fn the_next_depot_purchase_stays_visible_after_the_first_160_vehicles() {
    let lua = lua();
    lua.load(r#"
        local ct,get=api.type.ComponentType,api.engine.getComponent
        local systems=api.engine.system
        local lines,fleets={},{}
        REGISTRY.lines.bound={}
        REGISTRY.vehicles.bound={}
        for i=1,20 do
            local line=4000+i
            lines[i]=line
            REGISTRY.lines.bound[i]={i,line}
            fleets[line]={}
            for j=1,10 do
                local n=(i-1)*10+j
                REGISTRY.vehicles.bound[n]={n,5000+n}
                fleets[line][j]=5000+n
            end
        end
        REGISTRY.vehicles.bound[201]={201,5201}
        api.engine.getComponent=function(id,kind)
            if id>4000 and id<=4020 and (kind==ct.LINE or kind==ct.NAME) then return get(500,kind) end
            if id>5000 and id<=5201 and kind==ct.TRANSPORT_VEHICLE then return get(600,kind) end
            return get(id,kind)
        end
        systems.lineSystem.getLinesForPlayer=function()return lines end
        systems.transportVehicleSystem.getLineVehicles=function(l)return fleets[l] end
        systems.transportVehicleSystem.getDepotVehicles=function(d)return d==401 and {5201} or {} end
    "#).exec().unwrap();
    let AiAnswer::Company(c) = answer(&lua, "'Company'") else {
        panic!()
    };
    assert_eq!(c.lines.len(), 20);
    assert_eq!(c.vehicles.len(), 201);
    for line in c.lines.iter() {
        assert_eq!(line.vehicles.len(), 10);
        assert!(line.vehicles.iter().all(|id| {
            c.vehicles
                .iter()
                .any(|v| v.id == *id && v.line == Some(line.id))
        }));
    }
    assert!(
        c.vehicles
            .iter()
            .any(|v| v.id.0 == 201 && v.idle && v.line.is_none())
    );
}

#[test]
fn a_company_view_refuses_to_hide_an_extra_purchase() {
    let lua = lua();
    let bound = tpf3mp_bridge::ai::MAX_AI_VEHICLES;
    lua.globals().set("bound", bound).unwrap();
    lua.load(
        r#"
        local ct,get=api.type.ComponentType,api.engine.getComponent
        local systems=api.engine.system
        REGISTRY.vehicles.bound={}
        local idle={}
        for i=1,bound do
            REGISTRY.vehicles.bound[i]={i,5000+i}
            idle[i]=5000+i
        end
        api.engine.getComponent=function(id,kind)
            if id>5000 and kind==ct.TRANSPORT_VEHICLE then return get(600,kind) end
            return get(id,kind)
        end
        systems.lineSystem.getLinesForPlayer=function()return {} end
        systems.transportVehicleSystem.getDepotVehicles=function(d)return d==401 and idle or {} end
        function addPurchase()
            REGISTRY.vehicles.bound[bound+1]={bound+1,5001+bound}
            idle[bound+1]=5001+bound
        end
    "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Company(c) = answer(&lua, "'Company'") else {
        panic!()
    };
    assert_eq!(c.vehicles.len(), bound);
    lua.load(
        r#"
        addPurchase()
        local ok,why=pcall(AI.company,SEAT,ROSTER,REGISTRY)
        assert(not ok and tostring(why):match("vehicle limit"),"incomplete company")
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn large_interchanges_and_cargo_queues_do_not_share_one_frame() {
    let lua = lua();
    let result: Value = lua
        .load(
            r#"
        local now, lookups, calls, counts, result, reads = 0, 0, 0, 0, nil, 0
        local get, ct = api.engine.getComponent, api.type.ComponentType
        os.clock = function() return now end
        local hub, all = {}, {}
        for i = 1, 8 do hub[i] = 320 + i end
        for i = 1, 12 do all[i] = i == 6 and 0 or 10 end
        api.engine.getComponent = function(e,c)
            if c == ct.STATION_GROUP and e == 320 then return { stations = hub } end
            if c == ct.STATION and e > 321 and e <= 328 then return { terminals = {{}} } end
            if c == ct.TRANSPORT_VEHICLE and e == 600 then
                lookups = lookups + 1
                local t = get(e,c)
                t.config.capacities = all
                return t
            end
            return get(e,c)
        end
        api.engine.system.catchmentAreaSystem.getStationCatchables = function(s)
            calls, now = calls+1, now+.0003
            return { s+1, s+2 }
        end
        api.engine.system.simEntityAtTerminalSystem.getLineStopSimEntitiesCount = function(l,s,c)
            assert(l == 500 and (s == 0 or s == 1) and c ~= 5)
            counts, now = counts + 1, now+.00015
            return 2+s
        end
        local ask = { id=1, seat=SEAT, question="Company" }
        local link = {
            aiAsk = function() local q=ask ask=nil return q end,
            aiAnswer = function(_,id,ok,answer)
                assert(id == 1 and ok and not result, tostring(answer))
                result = answer
            end
        }
        local room = {state = function()
            reads = reads+1
            return {companies=ROSTER,registry=REGISTRY}
        end}
        local worst, frames = 0,0
        for i=1,25 do
            local before=now
            AI.serve(link,room)
            worst = math.max(worst,now-before)
            frames = i
            if result then break end
        end
        assert(result and reads == 1 and calls == 9 and counts == 22)
        local c = result.Company
        assert(c.lines[1].waiting == 55 and c.stations[1].waiting == 55)
        assert(c.stations[2].reach == 16 and #c.stations[2].catchables == 16)
        assert(#c.vehicles == 1 and c.vehicles[1].worn == 50)
        assert(worst <= .0015, string.format("slowest frame %.2f ms",worst*1000))
        assert(lookups == 1, "read the lead vehicle twice")
        return result
    "#,
        )
        .eval()
        .unwrap();
    let _ = tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&result)).unwrap();
}

#[test]
fn do_not_finish_an_old_queue_or_read_a_removed_platform_after_a_yield() {
    let lua = lua();
    let result: Value=lua.load(r#"
        local current, calls, stale, now = 1, 0, 0, 0
        local get, ct = api.engine.getComponent, api.type.ComponentType
        os.clock = function() return now end
        local split = "queue"
        local function run(kind)
            split = kind
            current, calls, stale, now = 1, 0, 0, 0
            api.engine.system.transportVehicleSystem.getLineVehicles = function()
                return { (split == "leader" and current == 2) and 601 or 600 }
            end
            api.engine.getComponent = function(e,c)
                if c == ct.TRANSPORT_VEHICLE and e == 601 then return get(600,c) end
                if c == ct.STATION_GROUP and e == 320 and split == "group" and current == 1 then
                    return { stations = { 321, 322 } }
                end
                if c == ct.STATION and e == 322 then
                    if current == 2 then stale = stale+1 end
                    return { terminals = {{}} }
                end
                if c == ct.LINE and e == 500 and current == 2 and split ~= "leader" then
                    return { stops = { { stationGroup = 320 } } }
                end
                return get(e,c)
            end
            api.engine.system.catchmentAreaSystem.getStationCatchables = function(s)
                if split == "group" and current == 1 and s == 321 then
                    now, calls = now+.001, calls+1
                end
                return {}
            end
            api.engine.system.simEntityAtTerminalSystem.getLineStopSimEntitiesCount = function(_,stop)
                if current == 2 and stop > 0 and split ~= "leader" then stale = stale+1 end
                if current == 1 and split ~= "group" then
                    now, calls = now+.001, calls+1
                end
                return 7
            end
            local asks = {{id=1,seat=SEAT,question="Company"},{id=2,seat=SEAT,question="Company"}}
            local failed, nextResult
            local link = {
                aiAsk = function() return table.remove(asks,1) end,
                aiAnswer = function(_,id,ok,answer)
                    if id == 1 then failed = not ok else assert(ok) nextResult=answer end
                end
            }
            local room = {roster=ROSTER,registry=REGISTRY}
            AI.serve(link,room)
            assert(calls==1 and failed==nil, "did not yield before next "..kind)
            current = 2
            for _=1,8 do if not nextResult then AI.serve(link,room) end end
            assert(stale==0 and failed and nextResult, "continued across a changed "..kind)
            local c=nextResult.Company
            if split == "leader" then
                assert(c.lines[1].waiting==14 and c.stations[1].waiting==14)
                assert(#c.lines[1].vehicles==0 and #c.vehicles==0)
            else
                assert(c.lines[1].waiting==7 and c.stations[1].waiting==0 and c.stations[2].waiting==7)
            end
            return nextResult
        end
        run("queue")
        run("leader")
        return run("group")
    "#).eval().unwrap();
    let _ = tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&result)).unwrap();
}

#[test]
fn share_model_names_only_inside_this_survey_and_never_share_vehicle_age() {
    let lua = lua();
    let result: Value=lua.load(r#"
        local lookups,names,round = 0,0,1
        local get,ct = api.engine.getComponent,api.type.ComponentType
        api.engine.getComponent = function(e,c)
            if c==ct.TRANSPORT_VEHICLE then
                lookups=lookups+1
                local tv=get(600,c)
                tv.transportVehicleConfig.vehicles[1].purchaseTime=e==600 and 1000 or 7500
                return tv
            end
            return get(e,c)
        end
        api.res.modelRep.getName = function(id)
            names=names+1
            return "shared" .. tostring(round) .. ".mdl"
        end
        api.engine.system.transportVehicleSystem.getLineVehicles=function() return {600,601} end
        api.engine.system.transportVehicleSystem.getDepotVehicles=function(d) return d==401 and {602} or {} end
        REGISTRY.vehicles.bound = { {6,600},{7,601},{8,602} }
        local got
        for pass=1,2 do
            round=pass
            got=AI.answer({id=pass,seat=SEAT,question="Company"},ROSTER,REGISTRY)
            local vs=got.Company.vehicles
            assert(#vs==3 and vs[1].id==6 and vs[2].id==7 and vs[3].id==8)
            assert(vs[1].worn==50 and vs[2].worn==24 and vs[3].idle)
            assert(names==pass and lookups==pass*3, "expected one model lookup and three vehicles per survey")
            for _,v in ipairs(vs) do assert(v.model=="shared"..pass..".mdl") end
        end
        return got
    "#).eval().unwrap();
    let _ = tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&result)).unwrap();
}

#[test]
fn the_town_reader_also_budgets_for_residents_and_transport_usage() {
    let lua = lua();
    lua.load(
        r#"
        local e=api.engine
        local now, replies, scans, homes, shares=0,0,0,0,0
        local system=e.system.townBuildingSystem
        local read=system.getCargoSupplyAndLimit
        system.getCargoSupplyAndLimit=function(t)
            scans,now=scans+1,now+.00069
            return read(t)
        end
        system.getLandUsePersonCapacities=function(t)
            homes,now=homes+1,now+.00069
            if t==700 then error("missing survey") end
            return {520}
        end
        e.util.town.getTownLineUsage=function(t)
            shares,now=shares+1,now+.00069
            return t==701 and .65 or .05
        end
        local queries={{id=8,seat=SEAT,question="Towns"}}
        local link={
            native={aiClock=function()return now end},
            aiAsk=function()return table.remove(queries,1)end,
            aiAnswer=function(_,id,ok,answer)
                assert(id==8 and ok and #answer.Towns==2)
                local total=0
                for _,t in ipairs(answer.Towns) do
                    assert(t.usage==(t.residents==520 and 65 or 5))
                    total=total+t.residents
                end
                assert(total==520)
                replies=replies+1
            end,
        }
        local peak=0
        for i=1,10 do
            local before=now
            AI.serve(link,{registry=REGISTRY,roster=ROSTER})
            peak=math.max(now-before,peak)
            if replies==1 then break end
        end
        assert(peak<=.0015,"stacked town lookups: "..tostring(peak))
        assert(replies==1 and scans==2 and homes==2 and shares==2,"replayed a town")
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn a_long_rival_line_yields_between_stops_and_cannot_mix_two_timetables() {
    for change in [
        "",
        "truck",
        "stop",
        "error",
        "member",
        "unplaced",
        "reordered",
    ] {
        let lua = lua();
        if !change.is_empty() {
            lua.globals().set("change", change).unwrap();
        }
        lua.load(
            r#"
        local clock, frame, reads, result, replies = 0, 0, 0, nil, 0
        local get, CT, s = api.engine.getComponent, api.type.ComponentType, api.engine.system
        api.engine.util.town.getTownDistrictCenter = function(t,use)
            return {x = (t-700)*5000 + use,y=1,z=2}
        end
        api.engine.util.town.getSourceToDestinationCount = function(t)
            return { [1401-t]={count=60,linesUseCount=8} }
        end
        s.lineSystem.getLines = function() return {500,510,511} end
        s.transportVehicleSystem.getLineVehicles = function(l)
            assert(l~=500,"our own line")
            if changed=="error" then error("temporarily unavailable") end
            return {changed=="truck" and 620 or 610}
        end
        api.engine.getComponent = function(id,ct)
            if ct==CT.TRANSPORT_VEHICLE then return {config={capacities={id==610 and 20 or 0}}} end
            if ct==CT.LINE and id~=500 then
                local made,stops=frame,{}
                for i=1,8 do
                    local group=330+i
                    if changed=="stop" and i==2 then group=331 end
                    stops[i]=setmetatable({},{__index=function(_,k)
                        assert(made==frame and k=="stationGroup","held a native stop")
                        return group
                    end})
                end
                stops[9]=stops[1]
                return {stops=stops}
            end
            if ct==CT.STATION_GROUP and id>=331 and id<=338 then
                clock,reads=clock+.00056,reads+1
                if id==332 and (change=="member" or change=="unplaced" or change=="reordered") then
                    if changed=="reordered" then return {stations={432,1700,1701,1702}} end
                    local last = change=="unplaced" and 1703 or 432
                    return {stations={1700,1701,1702,last}}
                end
                return {stations={id+100}}
            end
            if ct==CT.EDGE_OBJECT and id>=1700 then clock=clock+.00048 return nil end
            if ct==CT.EDGE_OBJECT and id>=431 and id<=438 then
                return {transf={[13]=100+(id%2)*5000,[14]=50,[15]=0}}
            end
            return get(id,ct)
        end
        local ask={id=41,seat=SEAT,question="Towns"}
        local link={
            native={aiClock=function()return clock end},
            aiAsk=function()local a=ask ask=nil return a end,
            aiAnswer=function(_,id,ok,answer)
                assert(id==41)
                replies,result=replies+1,ok and answer or false
            end,
        }
        local peak=0
        for i=1,24 do
            frame=i
            local before=clock
            AI.serve(link,{registry=REGISTRY,roster=ROSTER})
            peak=math.max(peak,clock-before)
            if replies>0 then break end
            if reads>0 then changed=change end
        end
        assert(peak<=.0015,"stops stacked in one frame: "..peak)
        assert(replies==1,"lost survey")
        if change and change~="member" then
            assert(result==false,"answered with a partial service")
        else
            assert(result,"a connected platform should locate this interchange")
            if not change then assert(reads==8,"looked up a stop twice") end
            for _,t in ipairs(result.Towns) do
                assert(t.rivals==4 and #t.linked==1 and t.travel[1].services==2)
            end
        end
        "#,
        )
        .exec()
        .unwrap();
    }
}

#[test]
fn the_game_bar_and_ai_share_one_ledger_read_only_in_the_current_frame() {
    let lua = lua();
    let plugin = scripts().join("../../gui/tpf3mp/tpf3mp.script.lua");
    lua.load(std::fs::read_to_string(plugin).unwrap())
        .exec()
        .unwrap();
    lua.load(r#"
        local frame, reads, step, asks, replies, failed = 0, 0, nil, {}, {}, false
        local function nothing() end
        local function ref(value)
            local function get() return value end
            return { old=get, get=get, set=function(_,v) value=v end }
        end
        local react = {
            useState=ref, useRef=ref, onStep=function(f) step=f end,
            RegisterPluginRecipe=function(_,_,f) return f end
        }
        local link = {
            log=nothing, world=nothing, poll=nothing, note=nothing, chat=function() return {} end,
            status=function() if failed then error("no status") end return {players={}} end,
            aiAsk=function() return table.remove(asks,1) end,
            aiAnswer=function(_,id,ok,answer) replies[id]=ok and answer end,
            native={aiClock=function() return 0 end}
        }
        local modules = {
            ai=AI, bridge={find=nothing,attach=function() return link end},
            guard={install=nothing},previews={take=nothing},progression={follow=nothing},
            companies={followPermits=nothing, followStations=function() return 0 end,
                scriptState=function()
                    reads=reads+1
                    return {companies={list={}, observed=frame}, registry={tick=frame}}
                end},
            follow={companyOf=nothing, install=nothing, noteCompany=nothing, noteCompanies=nothing}
        }
        function ug_require(path)
            if path=="::/gui/main/react.lua" then return react end
            if path=="::/gui/main/builtin.lua" then
                return { BoxLayout=nothing, type={Orientation={}} }
            end
            return modules[path:match("/tpf3mp/(%w+)%.lua$")] or {}
        end
        AI.company=function(_,companies,registry)
            return {seen=companies.observed, tick=registry.tick}
        end
        data().Tpf3mpPlugin()
        local function update(survey,expected)
            frame=frame+1
            if survey then asks[1]={id=frame, question="Company",seat=SEAT} end
            local before=reads
            step()
            if survey then
                local r=replies[frame]
                assert(r and r.seen==frame and r.tick==frame,"missing or stale ledger in frame "..frame)
            end
            assert(reads-before==expected, "ledger reads in frame "..frame..": "..(reads-before))
        end
        update(true,1) -- room and survey
        update(true,1) -- survey alone must get fresh data
        for i=3,15 do update(false,0) end
        update(false,1) -- room alone
        for i=17,30 do update(false,0) end
        failed=true
        update(true,1) -- do not pass an error message to the AI as a ledger
        failed=false
        for i=32,45 do update(false,0) end
        update(true,1)
    "#).exec().unwrap();
}

#[test]
fn keep_the_whole_interchange_even_if_only_a_later_platform_has_a_position() {
    let lua = lua();
    lua.load(
        r#"
        NO_SCAN = true
        local get, ct = api.engine.getComponent, api.type.ComponentType
        ct.MAINTENANCE_COST = 50
        local index = api.engine.system.streetConnectorSystem
        local holder = index.getConstructionEntityForStation
        index.getConstructionEntityForStation = function(s)
            if s==323 or s==324 then return 330 end
            return holder(s)
        end
        api.engine.getComponent = function(e,c)
            if c==ct.MAINTENANCE_COST and e>=321 and e<=330 then
                return { maintenanceCost = (e==330 and 8000 or 1000) }
            end
            if c==ct.CONSTRUCTION and e==330 then return get(300,c) end
            if c==ct.STATION_GROUP and e==320 then return { stations={322,321,323,324} } end
            if c==ct.STATION and e>=322 and e<=324 then return { terminals={{}} } end
            return get(e,c)
        end
        api.res.getBaseConfig = function() return {costs={}} end
        api.engine.util.construction = { getCostMultiplierForYear=function() return 1 end }
        api.res.constructionRep = {find=function() return -1 end}
        api.engine.system.catchmentAreaSystem.getStationCatchables = function(s) return {s} end
    "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Company(company) = answer(&lua, "'Company'") else {
        panic!("no company")
    };
    assert_eq!(company.stations.len(), 2);
    let g = &company.stations[1];
    assert_eq!((g.id.0, g.pos.x, g.pos.y), (5, 6_267_500, -5_560_000));
    assert_eq!(g.terminals, 5);
    assert_eq!(&g.catchables[..], &[322, 321, 323, 324]);
    assert_eq!(
        company.infrastructure.unwrap().annual,
        10_000,
        "one charge per street side or shared construction"
    );
}

#[test]
fn a_partial_queue_is_never_an_empty_or_complete_platform_count() {
    let lua = lua();
    lua.load(
        r#"
        local terminals = api.engine.system.simEntityAtTerminalSystem
        local valid = false
        terminals.getLineStopSimEntitiesCount = function(_,stop)
            if not valid and stop==1 then error("station being edited") end
            return 7+stop
        end
        local ok = pcall(AI.company, SEAT, ROSTER, REGISTRY)
        assert(not ok, "reported a partial queue")
        local count = terminals.getLineStopSimEntitiesCount
        for _,bad in ipairs({-1, 0.5, 0/0, math.huge, "7"}) do
            terminals.getLineStopSimEntitiesCount = function() return bad end
            assert(not pcall(AI.company, SEAT, ROSTER, REGISTRY))
        end
        terminals.getLineStopSimEntitiesCount = count
        valid = true
        local c = AI.company(SEAT, ROSTER, REGISTRY).Company
        assert(c.lines[1].waiting == 15 and c.stations[1].waiting == 15)
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn a_change_behind_the_lead_vehicle_invalidates_the_sliced_queue_too() {
    let lua = lua();
    lua.load(
        r#"
        local now, changed = 0, false
        os.clock = function() return now end
        api.engine.system.transportVehicleSystem.getLineVehicles = function()
            return changed and {600,601} or {600}
        end
        api.engine.system.simEntityAtTerminalSystem.getLineStopSimEntitiesCount = function()
            now=now+.001
            return 4
        end
        local slice={}
        assert(AI.company(SEAT, ROSTER, REGISTRY, slice, .0008)==nil)
        changed=true
        local ok=pcall(AI.company, SEAT, ROSTER, REGISTRY, slice, .003)
        assert(not ok, "continued with a different fleet")
        assert(AI.company(SEAT, ROSTER, REGISTRY).Company.lines[1].waiting == 8)
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn one_company_view_reads_clocks_and_each_models_lifetime_once() {
    let lua = lua();
    let reply: Value = lua
        .load(
            r#"
        local ct, get = api.type.ComponentType, api.engine.getComponent
        local parts = get(600,ct.TRANSPORT_VEHICLE).transportVehicleConfig.vehicles
        parts[2] = { part = { modelId = 9 }, purchaseTime = 500 }
        local times, months, prices, views, clock = 0, 0, 0, 0, 0
        os.clock = function() return clock end
        local model = api.res.modelRep.get
        api.engine.getComponent = function(e,c)
            if c == ct.GAME_TIME then times = times + 1 end
            return get(e,c)
        end
        api.util.getDefaultMonthDuration = function()
            clock = clock + 0.0016
            months = months + 1
            return 121750
        end
        api.res.modelRep.get = function(id) prices = prices + 1 return model(id) end
        local asks = { { id = 9, seat = SEAT, question = "Company" } }
        local result = nil
        local link = {
            aiAsk = function() return table.remove(asks, 1) end,
            aiAnswer = function(_,id,ok,answer)
                assert(id == 9 and ok)
                result = answer
            end,
        }
        local room = { state = function()
            views = views + 1
            return { companies = ROSTER, registry = REGISTRY }
        end }
        assert(AI.serve(link, room) == 0 and not result, "expensive account read should yield")
        assert(AI.serve(link, room) == 1)
        assert(result and result.Company.vehicles[1].worn == 52)
        assert(times == 1 and months == 1 and prices == 1 and views == 1)
        return result
    "#,
        )
        .eval()
        .unwrap();
    let result = tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&reply)).unwrap();
    assert_eq!(result, answer(&lua, "'Company'"));
}

#[test]
fn a_question_of_no_kind_is_an_error_not_an_answer() {
    let lua = lua();
    let err: String = lua
        .load(
            "local ok, why = pcall(AI.answer, { id = 1, seat = SEAT, question = 'Weather' }, ROSTER, REGISTRY) \
             return tostring(ok) .. ' ' .. tostring(why)",
        )
        .eval()
        .unwrap();
    assert_eq!(err, "false a question of no kind");
}

#[test]
fn the_town_survey_yields_between_towns_and_answers_in_order() {
    let lua = lua();
    let reply: Value = lua
        .load(
            r#"
        local clock, seen, t = 0, {}, api.engine.util.town
        os.clock = function() return clock end
        local centre = t.getTownDistrictCenter
        t.getTownDistrictCenter = function(id, use)
            clock = clock + 0.0007
            seen[id] = (seen[id] or 0) + 1
            return centre(id, use)
        end
        local asks = { { id = 31, seat = SEAT, question = "Towns" },
                       { id = 32, seat = SEAT, question = { Bogus = {} } } }
        local answers, result = {}, nil
        local link = {
            aiAsk = function() return table.remove(asks, 1) end,
            aiAnswer = function(_,id,ok,answer)
                answers[#answers+1] = id .. ":" .. tostring(ok)
                if id == 31 then result = answer end
            end,
        }
        local room = { roster = ROSTER, registry = REGISTRY }
        assert(AI.serve(link, room) == 0 and not result, "whole map in one frame")
        for _ = 1, 4 do AI.serve(link, room) end
        assert(table.concat(answers,",") == "31:true,32:false", "lost or overtaken answer")
        assert(seen[700] == 3 and seen[701] == 3, "reread a district")
        return result
    "#,
        )
        .eval()
        .unwrap();
    let result = tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&reply)).unwrap();
    assert_eq!(result, answer(&lua, "'Towns'"));
}

#[test]
fn a_modded_catalog_keeps_exact_purchase_ids_and_requires_real_prices() {
    let lua = lua();
    lua.load(
        r#"
        local rep=api.res.modelRep
        local good=rep.get(9).metadata
        local names = {
            string.rep("a",124)..".mdl", string.rep("b",125)..".mdl",
            "without-cost.mdl", "without-bills.mdl", "zero-bills.mdl",
            "zero-speed.mdl", "unreadable.mdl", "bad"..string.char(0).."name.mdl",
            "overflow.mdl",
        }
        rep.forEachModelWithMetadata=function(_, cb) for _,n in ipairs(names) do cb(n) end end
        rep.find=function(n) for i,x in ipairs(names) do if x==n then return i end end end
        rep.get=function(i)
            if i==7 then error("model unavailable") end
            local meta={}
            for k,v in pairs(good) do meta[k]=v end
            if i==3 then meta.cost=nil end
            if i==4 then meta.maintenance={} end
            if i==5 then meta.maintenance={runningCosts=0} end
            if i==6 then meta.roadVehicle={topSpeed=0} end
            if i==9 then meta.maintenance={runningCosts=math.huge} end
            return {metadata=meta}
        end
    "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Models(models) = answer(&lua, "{ Models = { mode = 'BUS' } }") else {
        panic!("not models")
    };
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].model.as_str(), format!("{}.mdl", "a".repeat(124)));
    assert_eq!(models[1].model.as_str(), "zero-bills.mdl");
    assert_eq!(models[1].running, 0);
}

#[test]
fn the_catalog_resumes_in_order_with_current_models_and_no_company_read() {
    let lua = lua();
    let reply: Value = lua
        .load(
            r#"
        local clock, scans, reads, result = 0, 0, 0, nil
        local rep = api.res.modelRep
        local each, get = rep.forEachModelWithMetadata, rep.get
        os.clock = function() return clock end
        rep.forEachModelWithMetadata = function(k,cb)
            scans = scans + 1
            return each(k, cb)
        end
        rep.get = function(id)
            clock = clock + 0.0016
            reads = reads + 1
            return get(id)
        end
        local asks = { { id = 9, seat = SEAT, question = { Models = { mode = "BUS" } } },
                       { id = 10, seat = SEAT, question = { Bogus = {} } } }
        local answers = {}
        local link = {
            aiAsk = function() return table.remove(asks, 1) end,
            aiAnswer = function(_,id,ok,answer)
                answers[#answers+1] = id .. ":" .. tostring(ok)
                if id == 9 then result = answer end
            end,
        }
        local rosterReads = 0
        local room = { roster = function() rosterReads = rosterReads + 1 return ROSTER end }
        assert(AI.serve(link, room) == 0 and not result, "whole catalog in one frame")
        assert(reads == 1, "read beyond the budget")
        -- A year change invalidates a partial catalog.
        api.engine.util.getYear = function() return 1926 end
        for _ = 1, 25 do AI.serve(link, room) end
        assert(table.concat(answers,",") == "9:true,10:false", "lost or overtaken answer")
        assert(scans == 2, "one scan in each year")
        assert(rosterReads == 0, "data independent of company")
        return result
    "#,
        )
        .eval()
        .unwrap();
    let result = tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&reply)).unwrap();
    assert_eq!(result, answer(&lua, "{ Models = { mode = 'BUS' } }"));
}

#[test]
fn serving_answers_each_question_and_logs_what_the_answers_cost() {
    let lua = lua();
    let (answered, logged): (String, String) = lua
        .load(
            r#"
            local asks = { { id = 7, seat = SEAT, question = "Towns" },
                           { id = 8, seat = SEAT, question = { Bogus = {} } } }
            local answered, logged = {}, {}
            local link = {
                aiAsk = function(self) return table.remove(asks, 1) end,
                aiAnswer = function(self, id, ok) answered[#answered + 1] = id .. ":" .. tostring(ok) end,
                log = function(self, line) logged[#logged + 1] = line end,
            }
            AI.COSTS_EVERY = 0
            local room = { roster = function() return ROSTER end, registry = REGISTRY }
            -- The first call starts the count, the second reports it.
            AI.serve(link, room, 1000)
            AI.serve(link, room, 1000)
            return table.concat(answered, ","), table.concat(logged, "|")
            "#,
        )
        .eval()
        .unwrap();
    assert_eq!(
        answered, "7:true,8:false",
        "an answer, then why there is none"
    );
    assert!(
        logged.starts_with("ai: answers in ")
            && logged.contains("Towns 1 (mean ")
            && logged.contains("Bogus 1 (mean ")
            && logged.contains("1 frame(s) answered, the slowest "),
        "{logged}"
    );
}

#[test]
fn station_catchment_includes_real_stock_list_ids_and_is_bounded() {
    let lua = lua();
    lua.load(
        r#"
        api.engine.system.catchmentAreaSystem.getStationCatchables = function(s, cargo)
            if not cargo or s ~= 301 then return {} end
            local ids = {1002}
            for i = 1, 50 do ids[#ids+1] = 2000+i end
            return ids
        end
    "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Company(c) = answer(&lua, "'Company'") else {
        panic!("no company")
    };
    let station = c.stations.iter().find(|s| s.reach == Some(51)).unwrap();
    assert_eq!(
        station.catchables.len(),
        tpf3mp_bridge::ai::MAX_AI_CATCHABLES
    );
    assert!(station.catchables.contains(&1002));
    assert!(!station.catchables.contains(&1));
}

#[test]
fn industry_survey_refreshes_the_delivery_target_by_cargo_once_each_survey() {
    let lua = lua();
    lua.load(
        r#"
        STOCKS[1002][2] = { 1, 2 }
        STOCKS[1012][2] = { 1, 2 }
        CALLS = 0
        YEAR_LIMIT = 1438
        api.engine.util.stock.getAdjustedDeliveryTime = function(id)
            CALLS = CALLS + 1
            if id == 1 then return YEAR_LIMIT end
            if id == 2 then error("no time for this cargo") end
        end
    "#,
    )
    .exec()
    .unwrap();
    let observe = |expected| {
        let AiAnswer::Industries(places) = answer(&lua, "'Industries'") else {
            panic!("industries")
        };
        assert_eq!(places.len(), 2);
        for place in places.iter() {
            assert_eq!(place.outputs.len(), 2);
            assert_eq!(place.outputs[0].delivery_seconds, expected);
            assert_eq!(place.outputs[1].delivery_seconds, None);
        }
    };
    observe(Some(1438));
    assert_eq!(lua.globals().get::<u32>("CALLS").unwrap(), 2);
    lua.load("YEAR_LIMIT=1286").exec().unwrap();
    observe(Some(1286));
    assert_eq!(lua.globals().get::<u32>("CALLS").unwrap(), 4);
    for value in [
        "0",
        "-1",
        "1.5",
        "false",
        "'123'",
        "0/0",
        "1/0",
        "4294967296",
    ] {
        lua.load(format!("YEAR_LIMIT={value}")).exec().unwrap();
        observe(None);
    }
    lua.load("api.engine.util.stock.getAdjustedDeliveryTime=nil")
        .exec()
        .unwrap();
    observe(None);
}

#[test]
fn industry_survey_separates_stock_from_shipments_and_free_input_capacity() {
    let lua = lua();
    lua.load(r#"
        api.type["enum"] = { StockListType = { OutputStock = 1 } }
        local s = api.engine.util.stock
        s.getCargoShippedPerYear = function() return 132 end
        s.getCargoTypeShippedPerYear = function(list, id) return list == 1002 and id == 1 and 44 or 0 end
        s.getCargoConsumedPerYear = function(list, id) return 68 end
        s.getCargoMaxConsumptionPerYear = function(list, id) return 193 end
        s.getStockGroupsByTypeAndCargoTypes = function(list, sort, empty, produced)
            return {
                {0, {1}, {1}, 100},
                {1, {2}, {1}, 180},
                {1, {3}, {1}, 120},
                {1, {4}, {1,2}, 50},
                {1, {5}, {2}, 200}
            }
        end
    "#).exec().unwrap();
    let AiAnswer::Industries(places) = answer(&lua, "'Industries'") else {
        panic!("no industries")
    };
    assert_eq!(places[0].shipped, 132);
    assert_eq!(places[0].outputs[0].shipped, Some(44));
    assert_eq!(places[0].outputs[0].stock, Some(300));
    assert_eq!(&places[1].input_room[..], &[125]);
    lua.load(
        r#"
        local s = api.engine.util.stock
        s.getCargoTypeShippedPerYear = function() return -1 end
        s.getStockGroupsByTypeAndCargoTypes = function() error("unknown") end
        s.getCargoConsumedPerYear = nil
    "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Industries(missing) = answer(&lua, "'Industries'") else {
        panic!("no industries")
    };
    assert_eq!(missing.len(), 2);
    assert_eq!(missing[0].outputs[0].shipped, None);
    assert_eq!(missing[0].outputs[0].stock, None);
    assert!(missing[1].input_room.is_empty());
}

#[test]
fn checking_three_districts_and_the_building_fallback_can_span_frames() {
    let lua = lua();
    let expected = answer(&lua, "'Towns'");
    let result: Value = lua
        .load(
            r#"
        local now, result, reads, scans, centres, stats = 0,nil,0,0,0,""
        local e, k = api.engine, api.type.ComponentType
        local get,centre=e.getComponent,e.util.town.getTownDistrictCenter
        e.getComponent=function(id,kind)
            if kind==k.TOWN_BUILDING then
                scans,now=scans+1,now+.00069
            end
            return get(id,kind)
        end
        e.util.town.getTownDistrictCenter=function(id,landUse)
            centres,now=centres+1,now+.00069
            return centre(id,landUse)
        end
        local room={state=function()
            now,reads=now+.00116,reads+1
            return {companies=ROSTER,registry=REGISTRY}
        end}
        AI.COSTS_EVERY=0
        local questions={{id=38,seat=SEAT,question="Towns"}}
        local link={
            native={aiClock=function()return now end},
            aiAsk=function()return table.remove(questions,1)end,
            aiAnswer=function(_,id,ok,answer)
                assert(id==38 and ok)
                result=answer
            end,
            log=function(_,s)stats=stats..s end
        }
        for i=1,10 do
            local before=now
            AI.serve(link,room)
            if i==1 then assert(scans==0,"started a world scan after reading a large roster") end
            assert(now-before<=.0015,"too many district or fallback reads in one frame")
            if result then break end
        end
        assert(result and reads==1 and scans==3 and centres==6)
        assert(stats:find("over budget 0",1,true))
        return result
    "#,
        )
        .eval()
        .unwrap();
    assert_eq!(
        tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&result)).unwrap(),
        expected
    );
}

#[test]
fn a_long_roster_read_defers_the_company_asset_index() {
    let lua = lua();
    let expected = answer(&lua, "'Company'");
    let result: Value = lua
        .load(
            r#"
        local now,result,reads,scans=0,nil,0,0
        local e,k=api.engine,api.type.ComponentType
        local list=e.getEntitiesWithComponent
        e.getEntitiesWithComponent=function(kind)
            if kind==k.STATION_GROUP or kind==k.VEHICLE_DEPOT then
                scans,now=scans+1,now+.0006
            end
            return list(kind)
        end
        local room={state=function()
            now,reads=now+.00116,reads+1
            return {companies=ROSTER,registry=REGISTRY}
        end}
        local questions={{id=39,seat=SEAT,question="Company"}}
        local link={
            native={aiClock=function()return now end},
            aiAsk=function()return table.remove(questions,1)end,
            aiAnswer=function(_,id,ok,answer)
                assert(id==39 and ok)
                result=answer
            end
        }
        assert(AI.serve(link,room)==0)
        assert(scans==0,"started an asset scan after a long roster read")
        for _=1,4 do AI.serve(link,room) end
        assert(reads==1 and scans==2)
        return result
    "#,
        )
        .eval()
        .unwrap();
    assert_eq!(
        tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&result)).unwrap(),
        expected
    );
}

#[test]
fn a_large_company_report_crosses_frames_once_in_order_without_repeating_the_survey() {
    let lua = lua();
    lua.load(r#"
        local bridge=ug_require("tpf3mp_1::/scripts/tpf3mp/bridge.lua")
        local now,reads,surveys,n,frame,last,done,after=0,0,0,0,0,0,false,false
        local room={state=function()
            reads=reads+1
            return {companies=ROSTER,registry=REGISTRY}
        end}
        AI.company=function()
            surveys=surveys+1
            local c={money=94,stations={},lines={},vehicles={},depots={},loans=0}
            for i=1,959 do c.vehicles[i]={id=i} end
            for i=1,119 do c.lines[i]={id=i} end
            for i=1,13 do c.stations[i]={id=i} end
            return {Company=c}
        end
        local questions={{id=18,seat=SEAT,question="Company"},{id=19,seat=SEAT,question="Company"}}
        local counts={vehicles=0,lines=0,stations=0,depots=0}
        local native=setmetatable({
            version=bridge.VERSION,
            aiClock=function()return now end,
            aiAsk=function()return table.remove(questions,1)end,
            aiAnswer=function()error("sent a large report in a single frame")end,
            aiPage=function(id,i,total,answer)
                if id==19 then after=true return false,"refused" end
                assert(id==18 and i==n+1 and last~=frame)
                n,last=n+1,frame
                assert(answer.Company.money==94 and #answer.Company.vehicles<=128)
                for k,v in pairs(counts) do
                    for _,row in ipairs(answer.Company[k]) do
                        counts[k]=counts[k]+1
                        assert(row.id==counts[k])
                    end
                end
                now=now+.00036
                done=i==total
                return true
            end
        },{__index=function()return function()end end})
        local link=assert(bridge.attach(native))
        for i=1,20 do
            frame=i
            local before=now
            local sent=AI.serve(link,room)
            if done then assert(sent==1) break end
            assert(sent==0 and now-before<=.0015,"blocked one frame or sent a partial answer")
            assert(#questions==1 and not after)
        end
        assert(done and n>1 and reads==1 and surveys==1,"report not sliced or survey repeated")
        assert(counts.lines==119 and counts.vehicles==959 and counts.stations==13 and counts.depots==0)
        frame=frame+1
        AI.serve(link,room)
        AI.serve(link,room)
        assert(after and reads==2 and surveys==2,"failed page was retried")
    "#).exec().unwrap();
}

#[test]
fn survey_pages_keep_their_kind_and_are_discarded_on_link_change() {
    let lua = lua();
    lua.load(
        r#"
        local f=0
        local function answer(k,n)
            return function()
                local a={}
                for i=1,n do a[i]=i end
                return {[k]=a}
            end
        end
        AI.towns=answer("Towns",160)
        AI.industries=answer("Industries",160)
        AI.streets=answer("Streets",320)
        local function test(q,k,n,id,interrupt)
            local p,at,done=0,0,false
            local next={id=id,seat=SEAT,question=q}
            local link={native={aiPage=function()end,aiClock=function()return 0 end},
                aiAsk=function() local ask=next next=nil return ask end,
                aiAnswer=function(_,a,ok,data,page,pages)
                    assert(a==id and ok and page==p+1 and pages>1)
                    p=p+1
                    for _,v in ipairs(data[k]) do at=at+1 assert(v==at) end
                    done=p==pages
                    return true
                end}
            for _=1,20 do
                local sent=AI.serve(link,{})
                if interrupt then assert(sent==0 and p==1) return end
                if done then assert(sent==1) break end
                assert(sent==0)
            end
            assert(done and at==n)
        end
        test("Towns","Towns",160,21,true)
        test("Industries","Industries",160,22)
        test({Streets={}},"Streets",320,23)
        test("Towns","Towns",160,24)
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn the_survey_report_includes_time_to_read_the_roster_and_send_the_answer() {
    let lua = lua();
    lua.load(r#"
        local now, report = 0, ""
        local room = {state=function()
            now=now+.00045
            return {companies=ROSTER,registry=REGISTRY}
        end}
        local asks={{id=40,seat=SEAT,question="Company"}}
        local link={
            native={aiClock=function()return now end},
            aiAsk=function()return table.remove(asks,1)end,
            aiAnswer=function(_,id,ok)assert(id==40 and ok) now=now+.00116 end,
            log=function(_,s)report=s end
        }
        AI.COSTS_EVERY=0
        assert(AI.serve(link,room)==1)
        AI.serve(link,room)
        assert(report:find("survey frames 1, over budget 1",1,true),report)
        assert(report:find("roster peak 0.45 ms, reply peak 1.16 ms, over while sending 1",1,true),report)
    "#).exec().unwrap();
}

#[test]
fn the_pathfinder_and_a_fresh_game_snapshot_get_the_start_of_a_frame() {
    let lua = lua();
    lua.load(
        r#"
        local road={from={x=6484,y=-6720,z=0}, to={x=4964,y=-648,z=0}}
        local asks={
            {id=71,question={Bogus={}}},
            {id=72,seat=SEAT,question={Route=road}},
            {id=73,seat=SEAT,question={BusRoute=road}},
            {id=74,seat=SEAT,question="Company"},
        }
        local now, replies, paths, reads=0,0,0,0
        local pf = api.engine.util.pathfinding
        local find = pf.findPathNodeToNode
        pf.findPathNodeToNode=function(...)
            paths=paths+1
            now=now+.00116
            return find(...)
        end
        local room={state=function()
            now,reads=now+.00110,reads+1
            return {companies=ROSTER,registry=REGISTRY}
        end}
        local link={
            native={aiClock=function()return now end},
            aiAsk=function()return table.remove(asks,1)end,
            aiAnswer=function(_,id,ok,answer)
                assert(id==71+replies and ok==(id~=71))
                now,replies=now+.00052,replies+1
            end,
        }
        for i=1,10 do
            local before=now
            AI.serve(link,room)
            assert(now-before<=.0015, "started a path or a snapshot in a partly spent frame "..i)
            if replies==4 then break end
        end
        assert(paths==2 and reads==1 and replies==4)
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn leave_time_to_hand_over_the_fleet_after_the_last_survey_item() {
    let lua = lua();
    lua.load(
        r#"
        local now,answers,lookups=0,0,0
        local m=api.res.modelRep
        local f=m.get
        m.get=function(id)
            lookups=lookups+1
            now=now+.00091
            return f(id)
        end
        local q={{id=71,seat=SEAT,question="Company"}}
        local link={
            native={aiClock=function()return now end},
            aiAsk=function()return table.remove(q,1)end,
            aiAnswer=function(_,id,ok,answer)
                assert(id==71 and ok)
                now,answers=now+.00062,answers+1
            end,
        }
        for i=1,8 do
            local start=now
            AI.serve(link,{roster=ROSTER,registry=REGISTRY})
            assert(now-start<=.0015,"too little time left to hand over the fleet")
            if answers>0 then break end
        end
        assert(answers==1 and lookups>0)
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn a_slow_company_snapshot_leaves_room_before_starting_the_depots() {
    let lua = lua();
    lua.load(
        r#"
        local now, lookups, views, result, stats = 0, 0, 0, nil, ""
        local streets = api.engine.system.streetConnectorSystem
        local get = streets.getConstructionEntityForDepot
        streets.getConstructionEntityForDepot = function(d)
            now, lookups = now + .0007, lookups + 1
            return get(d)
        end
        local questions = { { id=9, seat=SEAT, question="Company" } }
        AI.COSTS_EVERY = 0
        local link = {
            native = { aiClock = function() return now end },
            aiAsk = function() return table.remove(questions, 1) end,
            aiAnswer = function(_,id,ok,answer)
                assert(id == 9 and ok)
                result = answer
            end,
            log = function(_,s) stats=s end,
        }
        local room = { state = function()
            views, now = views + 1, now + .00115
            return { companies=ROSTER, registry=REGISTRY }
        end }
        assert(AI.serve(link, room)==0 and not result)
        assert(lookups==0, "started a depot lookup with only 350 microseconds left")
        assert(AI.serve(link, room)==1)
        assert(views==1 and lookups==1 and #result.Company.depots==1)
        assert(stats:find("survey frames 2, over budget 0",1,true), stats)
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn near_the_frame_limit_the_next_survey_waits_for_a_new_frame() {
    let lua = lua();
    lua.load(
        r#"
        local now, count = 0, 0
        local asks = {{id=1, question={Bogus={}}}, {id=2,question={Bogus={}}}}
        local link = {
            native = { aiClock = function() return now end },
            aiAsk = function() return table.remove(asks, 1) end,
            aiAnswer = function(_,id)
                now, count = now + .00112, count + 1
                assert(id==count)
            end,
        }
        assert(AI.serve(link,{})==1 and count==1)
        assert(AI.serve(link,{})==1 and count==2)
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn the_drivers_frame_budget_uses_fractional_milliseconds_when_available() {
    let lua = lua();
    lua.load(
        r#"
        local now, replies, report = 0, {}, ""
        os.clock = function() return 0 end
        AI.COSTS_EVERY = 0
        local asks = { { id=1, question={ Bogus={} } }, { id=2, question={ Bogus={} } } }
        local link = {
            native = { aiClock = function() return now end },
            aiAsk = function() return table.remove(asks, 1) end,
            aiAnswer = function(_,id)
                replies[#replies+1] = id
                now = now + 0.00155
            end,
            log = function(_, s) report = s end,
        }
        assert(AI.serve(link, {}) == 1 and replies[1] == 1)
        assert(AI.serve(link, {}) == 1 and replies[2] == 2)
        assert(report:find("survey frames 2, over budget 2", 1, true), report)
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn survey_each_street_entity_once_without_losing_node_indices() {
    let lua = lua();
    lua.load(
        r#"
        local e=api.engine
        local q={x=5700,y=0}
        local r={x=3500,y=0}
        local calls={}
        e.util.octree.findTransportNetworkNodesInCircle=function(p)
            local id=p.x>5000 and 71 or 72
            local out={}
            for i=1,36 do out[i]={entity=80,index=i} end
            for i=1,10 do out[#out+1]={entity=id,index=i} end
            return out
        end
        local get=e.system.streetSystem.getNodeStreetSegments
        e.system.streetSystem.getNodeStreetSegments=function(n)
            calls[n]=(calls[n] or 0)+1
            if n==80 then error("no street") end
            return get(n)
        end
        local find=e.util.pathfinding.findPathNodeToNode
        e.util.pathfinding.findPathNodeToNode=function(a,b,modes)
            assert(#a==8 and #b==8)
            for i=1,8 do assert(a[i].index==i and b[i].index==i) end
            return find(a,b,modes)
        end
        for i=1,2 do
            local path=AI.route(q,r,4).Route
            assert(path.connected and path.edges==3)
            assert(calls[80]==i and calls[71]==i and calls[72]==i,"repeated node or stale decision")
        end
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn a_large_town_can_split_work_and_shopping_queries_across_frames() {
    let lua = lua();
    lua.load(
        r#"
        local e=api.engine
        local now, replies, scans, calls=0,0,0,0
        local system=e.system.townBuildingSystem
        local read=system.getCargoSupplyAndLimit
        system.getCargoSupplyAndLimit=function(t)
            scans,now=scans+1,now+.00069
            return read(t)
        end
        e.util.town.getSourceToDestinationCount=function(t,areas,why)
            calls,now=calls+1,now+.00069
            local other=t==701 and 700 or 701
            return { [other]={count=20*why,linesUseCount=why}, [t]={count=5*why,linesUseCount=1} }
        end
        local queries={{id=8,seat=SEAT,question="Towns"}}
        local link={
            native={aiClock=function()return now end},
            aiAsk=function()return table.remove(queries,1)end,
            aiAnswer=function(_,id,ok,answer)
                assert(id==8 and ok and #answer.Towns==2)
                for _,t in ipairs(answer.Towns) do
                    assert(t.local_travel[1]==4 and t.local_travel[2]==9)
                    assert(#t.travel==1 and t.travel[1].people==60 and t.travel[1].riding==3)
                end
                replies=replies+1
            end,
        }
        for i=1,10 do
            local before=now
            AI.serve(link,{registry=REGISTRY,roster=ROSTER})
            assert(now-before<=.0015,"too many indivisible district calls")
            if replies==1 then break end
        end
        assert(replies==1 and calls==4 and scans==2,"replayed a partial town")
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn an_unreadable_network_must_not_make_a_road_look_shorter() {
    let lua = lua();
    lua.load(
        r#"
        local e, kind = api.engine, api.type.ComponentType
        local get = e.getComponent
        e.getComponent = function(id, t)
            if t == kind.TRANSPORT_NETWORK and id == 91 then return nil end
            return get(id, t)
        end
        local a, b = { x=6484, y=-6720 }, { x=4964, y=-648 }
        for _, mode in ipairs({ 4, 3 }) do
            BUS_ONLY = mode == 3
            local r = AI.route(a, b, mode).Route
            assert(not r.connected and r.length == 0 and r.edges == 0, "priced a partial path")
        end
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn road_surveys_resume_without_retaining_engine_views_or_repeating_the_path_search() {
    let lua = lua();
    lua.load(
        r#"
        local clock, frame = 0, 0
        os.clock = function() return clock end
        local e, kind = api.engine, api.type.ComponentType
        local get = e.getComponent
        local streets, networks, paths, answers = 0, 0, 0, {}
        e.getComponent = function(id, t)
            if t == kind.BASE_EDGE and id >= 900 then
                streets = streets + 1
                clock = clock + 0.0016
            elseif t == kind.TRANSPORT_NETWORK then
                networks = networks + 1
                clock = clock + 0.0016
            end
            return get(id,t)
        end
        local pf = e.util.pathfinding
        local find = pf.findPathNodeToNode
        pf.findPathNodeToNode = function(...)
            paths = paths + 1
            local result, generation = find(...), frame
            for _, item in ipairs(result) do
                local id = item[1]
                item[1] = setmetatable({}, { __index = function(_, k)
                    assert(generation == frame, "retained a path component across frames")
                    return id[k]
                end })
            end
            clock = clock + 0.0016
            return result
        end
        local road = {from={x=6484,y=-6720,z=0}, to={x=4964,y=-648,z=0}}
        local asks = {
            {id=31, seat=SEAT, question={Streets={at={x=0,y=0,z=0},radius=1200}}},
            {id=32, seat=SEAT, question={Route=road}},
            {id=33, seat=SEAT, question={BusRoute=road}},
        }
        local link = {
            aiAsk = function() return table.remove(asks, 1) end,
            aiAnswer = function(_,id,ok,answer)
                assert(ok and id == 31+#answers)
                answers[#answers+1] = answer
                if id == 32 then BUS_ONLY = true end
            end,
        }
        for i = 1, 16 do
            frame = i
            local before = networks + paths
            AI.serve(link, {})
            if frame == 1 then assert(streets == 1 and #answers == 0, "unsliced kerb search") end
            assert(networks + paths <= before + 1, "kept reading after the time budget")
        end
        assert(paths == 2 and networks == 4 and #answers == 3)
        assert(#answers[1].Streets == 2 and answers[1].Streets[1].length == 50)
        assert(answers[2].Route.length == 526 and answers[3].Route.length == 526)
    "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn industries_routes_and_trucks_by_cargo_read_as_the_ai_reads_them() {
    let lua = lua();
    let AiAnswer::Industries(industries) = answer(&lua, "'Industries'") else {
        panic!("not industries")
    };
    assert_eq!(industries.len(), 2);
    let farm = &industries[0];
    assert_eq!(farm.name.as_str(), "Hunstanton Crop Farm");
    assert_eq!((farm.pos.x, farm.pos.y), (6_484_000, -6_720_000));
    assert!(farm.inputs.is_empty());
    assert_eq!(
        farm.outputs[0].cargo.as_str(),
        "::/cargos/grain/grain.cargo"
    );
    assert_eq!(farm.stock_list, Some(1002));
    assert_eq!(farm.outputs[0].index, 1, "the game's number for grain");
    assert_eq!(
        (farm.station.map(|s| s.0), farm.terminals),
        (Some(9), 2),
        "its own station, by the room's id for its group"
    );
    assert_eq!(industries[1].station, None, "no station of its own");
    assert_eq!(
        (farm.outputs[0].per_year, farm.outputs[0].most),
        (104, 107),
        "made over the last year, and at most"
    );
    assert_eq!(
        industries[1].inputs[0].as_str(),
        "::/cargos/grain/grain.cargo",
        "the livestock farm takes grain"
    );

    // Joined by road for trucks, by the pathfinder from the nodes by each.
    let route =
        "{ Route = { from = { x = 6484, y = -6720, z = 0 }, to = { x = 4964, y = -648, z = 0 } } }";
    let AiAnswer::Route(joined) = answer(&lua, route) else {
        panic!("not a route")
    };
    assert!(joined.connected && joined.edges == 3);
    assert_eq!(joined.length, 526, "its edges' lengths together, in metres");
    let bus = route.replace("Route", "BusRoute");
    assert!(matches!(answer(&lua,&bus), AiAnswer::Route(r) if !r.connected));
    lua.load("BUS_ONLY = true").exec().unwrap();
    assert!(matches!(answer(&lua,&bus), AiAnswer::Route(r) if r.connected && r.length == 526));
    assert!(matches!(answer(&lua,route), AiAnswer::Route(r) if !r.connected));
    lua.load("BUS_ONLY = nil; ROAD_JOINS = false")
        .exec()
        .unwrap();
    let AiAnswer::Route(apart) = answer(&lua, route) else {
        panic!("not a route")
    };
    assert!(!apart.connected && apart.edges == 0 && apart.length == 0);

    // Trucks for grain: those whose load takes a class of grain's.
    let AiAnswer::Models(trucks) = answer(
        &lua,
        "{ Models = { mode = 'TRUCK', cargo = '::/cargos/grain/grain.cargo' } }",
    ) else {
        panic!("not models")
    };
    let names: Vec<(&str, u32)> = trucks
        .iter()
        .map(|m| (m.model.as_str(), m.capacity))
        .collect();
    assert_eq!(
        names,
        [("vehicle/truck/bulk.mdl", 12)],
        "the bulk truck only"
    );
    let AiAnswer::Models(trucks) = answer(
        &lua,
        "{ Models = { mode = 'TRUCK', cargo = '::/cargos/goods/goods.cargo' } }",
    ) else {
        panic!("not models")
    };
    assert_eq!(trucks[0].model.as_str(), "vehicle/truck/box.mdl");
    assert_eq!(trucks.len(), 1);
}

#[test]
fn verdicts_are_answered_alone_in_their_frame_and_spaced_apart() {
    let lua = lua();
    let answered: String = lua
        .load(
            r#"
            CLOCK = 100
            os.clock = function() return CLOCK end
            AI.verdict = function() return { Verdict = { ok = true, cost = 1, messages = {}, collisions = 0 } } end
            local asks = { { id = 1, seat = SEAT, question = "Towns" },
                           { id = 2, seat = SEAT, question = { Verdict = {} } },
                           { id = 3, seat = SEAT, question = { Verdict = {} } },
                           { id = 4, seat = SEAT, question = "Towns" },
                           { id = 5, seat = SEAT, question = { RailPath = { nodes = {} } } },
                           { id = 6, seat = SEAT, question = { RailPath = { nodes = {} } } },
                           { id = 7, seat = SEAT, question = "Towns" } }
            local answered = {}
            local link = {
                aiAsk = function(self) return table.remove(asks, 1) end,
                aiAnswer = function(self, id) answered[#answered + 1] = tostring(id) end,
            }
            local room = { roster = function() return ROSTER end, registry = REGISTRY }
            local frames = {}
            local function frame() AI.serve(link, room, 1000) frames[#frames + 1] = table.concat(answered, ",") end
            frame()              -- the towns; the verdict waits for a frame of its own
            frame()              -- the first verdict, alone
            CLOCK = CLOCK + 0.1
            frame()              -- too soon for the second
            CLOCK = CLOCK + 0.2
            frame()              -- the second verdict, alone
            frame()              -- then the towns behind it
            frame()              -- the two sides of the loop, each alone
            frame()
            frame()              -- finally the towns
            return table.concat(frames, " | ")
            "#,
        )
        .eval()
        .unwrap();
    assert_eq!(
        answered,
        "1 | 1,2 | 1,2 | 1,2,3 | 1,2,3,4 | 1,2,3,4,5 | 1,2,3,4,5,6 | 1,2,3,4,5,6,7"
    );
}

/// The land on a grid: each cell's height in centimetres, water where the
/// game says, and what the octree finds within the cell's half diagonal:
/// a construction, a street (an edge with a street of its own) or a track.
#[test]
fn the_land_reads_cell_by_cell_as_a_route_needs_it() {
    let lua = lua();
    lua.load(
        r#"
        api.engine.terrain = {
            getHeightAt = function(p) return 10 + p.x / 10 end,
            isOnWater = function(p) return p.x < 0 end,
        }
        api.engine.util.octree.findEntitiesInCircle = function(p, r, ct)
            assert(math.abs(r - 40 * 0.71) < 1e-6, "the half diagonal")
            -- Row 2 built on by a town house (1002), row 1 by something else.
            if ct == api.type.ComponentType.CONSTRUCTION then
                if p.y > 60 then return { 1002 } end
                return p.y > 30 and { 1001 } or {}
            end
            if ct == api.type.ComponentType.BASE_EDGE then
                if p.x == 0 and p.y == 0 then return { 900 } end
                if p.x == 40 and p.y == 0 then return { 410 } end
            end
            return {}
        end
        local CT = api.type.ComponentType
        local scan, base = api.engine.getEntitiesWithComponent, api.engine.getComponent
        api.engine.getEntitiesWithComponent = function(ct)
            local out = scan(ct)
            if ct == CT.TOWN_BUILDING then out[#out + 1] = 803 end
            return out
        end
        api.engine.getComponent = function(e, ct)
            if ct == CT.TOWN_BUILDING and e == 803 then return { town = 700, construction = 1002 } end
            return base(e, ct)
        end
        "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Land(land) = answer(
        &lua,
        "{ Land = { at = { x = -40, y = 0, z = 0 }, cells = 3, step = 40 } }",
    ) else {
        panic!("not land")
    };
    let heights: Vec<i32> = land.heights.iter().copied().collect();
    assert_eq!(
        heights,
        [600, 1_000, 1_400, 600, 1_000, 1_400, 600, 1_000, 1_400]
    );
    // Row 0: water, a street, a track; rows 1 and 2 built on (water still
    // in the first column), row 2 by a town house only (16).
    let flags: Vec<u8> = land.flags.iter().copied().collect();
    assert_eq!(flags, [1, 4, 8, 3, 2, 2, 19, 18, 18]);
    let sliced: Value = lua
        .load(
            r#"
        local clock, cells, result = 0, 0, nil
        local terrain = api.engine.terrain
        local height = terrain.getHeightAt
        os.clock = function() return clock end
        terrain.getHeightAt = function(p)
            clock = clock + 0.0007
            cells = cells + 1
            return height(p)
        end
        local asks = { { id = 7, seat = SEAT, question = {
            Land = { at = { x = -40, y = 0, z = 0 }, cells = 3, step = 40 } } } }
        local link = {
            aiAsk = function() return table.remove(asks, 1) end,
            aiAnswer = function(_,id,ok,answer)
                assert(id == 7 and ok, tostring(answer))
                result = answer
            end,
        }
        local room = { roster = function() error("land needs no company") end }
        assert(AI.serve(link, room) == 0 and not result, "whole grid in one frame")
        assert(cells > 0 and cells <= 3)
        for _ = 1, 10 do AI.serve(link, room) end
        assert(cells == 9)
        return result
    "#,
        )
        .eval()
        .unwrap();
    assert_eq!(
        tpf3mp_proto::lua::from_lua::<AiAnswer>(&tree(&sliced)).unwrap(),
        AiAnswer::Land(land)
    );
    // Too large a grid is refused, not read.
    let value: Result<Value, _> = lua
        .load("return AI.answer({ id = 1, seat = SEAT, question = { Land = { at = { x = 0, y = 0, z = 0 }, cells = 40, step = 40 } } }, ROSTER, REGISTRY)")
        .eval();
    assert!(value.is_err());
}

/// A train engine's power, tractive effort, weight and length, as the
/// game's vehicle store reads them (`landVehicle`, `extent`); a rail
/// station's track ends, open where no track of the world's meets them.
#[test]
fn engines_and_rail_station_ends_read_as_the_ai_reads_them() {
    let engines = lua();
    engines.load(
        r#"
        api.type.enum.TransportMode.TRAIN = 7
        local models = {}
        api.res.modelRep.forEachModelWithMetadata = function(_, fn) fn("vehicle/train/engine.mdl") end
        api.res.modelRep.find = function() return 20 end
        api.res.modelRep.get = function() return { metadata = {
            transportVehicle = { transportModes = { 7 }, compartments = { { loadConfigs = { { cargoEntry = { capacity = 0 } } } } } },
            availability = { yearFrom = 1900, yearTo = 0 }, cost = { price = 1500000 },
            maintenance = { runningCosts = 60000, lifespan = 30 },
            landVehicle = { topSpeed = 25, weightEmpty = 81000, engines = { { power = 620, tractiveEffort = 130, type = 2 } } },
            extent = { bbMin = { x = -9.2 }, bbMax = { x = 9.0 } },
        } } end
        "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Models(models) = answer(&engines, "{ Models = { mode = 'TRAIN' } }") else {
        panic!("not models")
    };
    let engine = &models[0];
    assert_eq!(
        (engine.power, engine.tractive, engine.weight, engine.length),
        (620, 130, 81, 182)
    );
    assert_eq!(engine.speed, 90);
    assert!(engine.electric, "engine type 2");

    // A rail station of the company's: its construction's own track edges
    // 341 and 344 from its frozen node 342 out to 343 (open) and 345, where
    // the world's track 999 meets it.
    let lua = lua();
    lua.load(
        r#"
        local CT = api.type.ComponentType
        local get = api.engine.getComponent
        local extra = {
            [CT.CONSTRUCTION] = { [340] = { fileName = "::/stations/rail/modular_station/modular_station.con",
                transf = { 1,0,0,0, 0,1,0,0, 0,0,1,0, 2000,3000,5,1 }, stations = { 331 }, depots = {},
                frozenNodes = { 342 }, frozenEdges = { 341, 344 } } },
            [CT.STATION_GROUP] = { [330] = { stations = { 331 } } },
            [CT.STATION] = { [331] = { terminals = { {} } } },
            [CT.BASE_EDGE] = { [341] = { node0 = 342, node1 = 343 }, [344] = { node0 = 342, node1 = 345 } },
            [CT.BASE_NODE] = { [342] = { position = { x = 2000, y = 3000, z = 5 } },
                [343] = { position = { x = 2010, y = 2940, z = 5 } }, [345] = { position = { x = 2010, y = 3060, z = 5 } } },
            [CT.PLAYER_OWNED] = { [330] = { player = 77 } },
        }
        api.engine.getComponent = function(e, ct)
            if extra[ct] and extra[ct][e] then return extra[ct][e] end
            return get(e, ct)
        end
        local list = api.engine.getEntitiesWithComponent
        api.engine.getEntitiesWithComponent = function(ct)
            local out = list(ct)
            if ct == CT.STATION_GROUP then out[#out + 1] = 330 end
            return out
        end
        local con = api.engine.system.streetConnectorSystem.getConstructionEntityForStation
        api.engine.system.streetConnectorSystem.getConstructionEntityForStation = function(s)
            if s == 331 then return 340 end
            return con(s)
        end
        api.engine.system.streetSystem.getNodeTrackSegments = function(n)
            return ({ [343] = { 341 }, [345] = { 344, 999 } })[n] or {}
        end
        REGISTRY.groups.bound[#REGISTRY.groups.bound + 1] = { 12, 330 }
        "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Company(company) = answer(&lua, "'Company'") else {
        panic!("not a company")
    };
    let rail = company
        .stations
        .iter()
        .find(|s| s.id.0 == 12)
        .expect("the rail station");
    let ends: Vec<(i32, bool)> = rail.ends.iter().map(|e| (e.pos.y, e.open)).collect();
    assert_eq!(ends, [(2_940_000, true), (3_060_000, false)]);
    // A street stop has none.
    assert!(
        company
            .stations
            .iter()
            .filter(|s| s.id.0 != 12)
            .all(|s| s.ends.is_empty())
    );
}

#[test]
fn a_verdict_counts_what_stands_in_the_way_not_what_the_build_makes() {
    // A road depot's verdict, as the game gave it in the fixture's towns:
    // "Collision", not critical, its own street's new halves (negative ids)
    // among what it touches, and here another street and an industry too.
    let lua = lua();
    lua.load(
        r#"
        local real = ug_require
        ug_require = function(path)
            if path:find("/apply.lua", 1, true) then
                return { proposalOf = function() return {}, {} end, costText = function() return "" end }
            end
            return real(path)
        end
        api.engine.util.proposal = { makeProposalData = function()
            return { costs = 212997.4, errorState = { critical = false, messages = { "Collision" } },
                collisionInfo = { collisionEntities = { { entity = -2 }, { entity = -2 }, { entity = 200845 },
                    { entity = -4 }, { entity = 162464 } } } }
        end }
        "#,
    )
    .exec()
    .unwrap();
    let AiAnswer::Verdict(verdict) = answer(&lua, "{ Verdict = {} }") else {
        panic!("not a verdict")
    };
    assert!(verdict.ok, "not critical: the game builds it");
    assert_eq!(verdict.cost, 212_997);
    assert_eq!(verdict.collisions, 2, "the street and the industry");
    assert_eq!(verdict.messages[0].as_str(), "Collision");
}

#[test]
fn passing_tracks_require_unique_owned_edges_and_the_exact_exit() {
    let lua = lua();
    lua.load(r#"
        local C = api.type.ComponentType
        C.BASE_NODE, C.SIGNAL_LIST, C.TRANSPORT_NETWORK = 901, 902, 903
        api.type.Vec3f = { new = function(x,y,z) return {x,y,z} end }
        api.type.Box3 = { new = function(a,b) return {a,b} end }
        api.type.enum.EdgeObjectType = { SIGNAL = 5 }
        api.type.enum.BaseEdgeType = { NORMAL = 0 }
        api.type.Signal = { Type = { SIGNAL=0, ONE_WAY_SIGNAL=1, WAYPOINT=2 } }
        tangent = {-1, 0, 0}
        api.type.EdgeGeometry = { calcPos = function() return {{},tangent,{}} end }
        governsReverse = true
        api.engine.system.signalSystem = { getSignal = function(edge, reversed)
            if edge.entity == 102 and edge.index == 0 and reversed == governsReverse then
                return {entity=201,index=0}
            end
        end }
        api.engine.system.octreeSystem = { findIntersectingEntities = function(_, f)
            f(101) f(102)
        end }
        api.engine.system.streetSystem = { getNodeTrackSegments = function(n)
            if duplicate then return {101,102,103} end
            if n==1 and joined then return {101,104,105} end
            if n==3 and joined and not broken then return {102,106,107} end
            return {101,102}
        end }
        local t = { 100,0,0 }
        local a = { node0=1, node1=2, tangent0=t, tangent1=t, type=0, objects={} }
        -- The last edge runs against the query. Invert both side and position.
        b = { node0=3, node1=2, tangent0=t, tangent1=t, type=0, objects={} }
        owner = {player=77}
        signal = { param=0.75, edgeObjectConstruction="::/path.con" }
        kind = {type=1, edgePr={{entity=102,index=0}, true}}
        local data = {
            [C.BASE_EDGE] = { [101]=a, [102]=b, [103]=b },
            [C.BASE_NODE] = { { position={0,0,0} }, { position={100,0,0} }, { position={200,0,0} } },
            [C.PLAYER_OWNED] = { [101]={player=77}, [102]=owner, [201]={player=77} },
            [C.EDGE_OBJECT] = { [201]=signal },
            [C.SIGNAL_LIST] = { [201]={signals={kind}} },
            [C.TRANSPORT_NETWORK] = { [102]={edges={{geometry={}}}} }
        }
        api.engine.getComponent = function(e,c) return data[c] and data[c][e] end
        path = {nodes={{x=0,y=0,z=0},{x=100,y=0,z=0},{x=200,y=0,z=0}}}
    "#).exec().unwrap();
    use tpf3mp_bridge::ai::AiRailPath;
    let state = || answer(&lua, "{ RailPath = path }");
    let unknown = AiAnswer::RailPath(AiRailPath::Unknown);
    assert_eq!(state(), AiAnswer::RailPath(AiRailPath::Single));
    lua.load("joined=true").exec().unwrap();
    assert_eq!(state(), AiAnswer::RailPath(AiRailPath::Joined));
    for (change, restore) in [
        ("broken=true", "broken=false"),
        ("owner.player=88", "owner.player=77"),
        ("b.type=1", "b.type=0"),
        ("duplicate=true", "duplicate=false"),
        ("path.nodes[3].z=5", "path.nodes[3].z=0"),
    ] {
        lua.load(change).exec().unwrap();
        assert_eq!(state(), unknown, "{change}");
        lua.load(restore).exec().unwrap();
    }
    lua.load("b.objects={{201,5}}").exec().unwrap();
    assert_eq!(state(), unknown);
    lua.load("path.exit={'path.con',{left=false,at=0.25}}")
        .exec()
        .unwrap();
    assert_eq!(state(), AiAnswer::RailPath(AiRailPath::Signalled));
    for (change, restore) in [
        ("governsReverse=false", "governsReverse=true"),
        ("kind.type=0", "kind.type=1"),
        ("tangent={1,0,0}", "tangent={-1,0,0}"),
        ("kind.type=2", "kind.type=1"),
        ("signal.param=0.25", "signal.param=0.75"),
        ("kind.edgePr=nil", "kind.edgePr={{entity=102,index=0},true}"),
        ("path.exit[1]='other.con'", "path.exit[1]='path.con'"),
        ("joined=false", "joined=true"),
        ("api.engine.system.octreeSystem=nil", ""),
    ] {
        lua.load(change).exec().unwrap();
        assert_eq!(state(), unknown, "{change}");
        lua.load(restore).exec().unwrap();
    }
}

/// Test the rig's read-only comparison on the same one-line input
/// console.ps1 sends. One player has a building and a depreciated bus,
/// one has only debt. A public construction contributes to neither.
#[test]
fn the_rig_checks_the_active_company_before_valuing_the_opponents() {
    let lua = Lua::new();
    lua.load(
        r#"
        local k={GAME_SCRIPT=1, CONSTRUCTION=2, TRANSPORT_VEHICLE=3,
                 PLAYER_OWNED=4, BUILD_COST=5, GAME_TIME=6, ACCOUNT=7}
        local companies={list={{id=1,entity=100},{id=0,entity=200}}}
        local parts={
            [1]={[1]={state={companies=companies}}},
            [4]={[5]={player=200},[6]={player=200}},
            [5]={[5]={buildCost=500},[7]={buildCost=750}},
            [6]={[2]={gameTime=100}},
            [7]={[100]={loan=40}, [200]={loan=25}}
        }
        total=550
        rows={}
        function print(...) rows[#rows+1]=table.concat({...},' ') end
        api={
            type={ ComponentType=k }, util={getDefaultMonthDuration=function() return 125 end},
            engine={
                system={gameScriptSystem={getEntityForGameScript=function() return 1 end}},
                getEntitiesWithComponent=function(kind) return kind==2 and {5,7} or {6} end,
                getComponent=function(e,kind) return parts[kind][e] end,
                util={
                    getYear=function() return 1960 end,
                    getPlayer=function() return 200 end, getWorld=function() return 2 end,
                    vehicle={getDepreciatedValue=function(v) assert(v==6) return 50 end},
                    finance={getPlayersBalance=function(e) return e==100 and 30 or 20 end},
                    headquarters={getCompaniesValue=function()
                        return {totalAssets=total,balance=20,debt=25}
                    end}
                }
            }
        }
        function remove_cost() parts[5][5]=nil end
    "#,
    )
    .exec()
    .unwrap();
    let script = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/game/company-value.lua"),
    )
    .unwrap();
    let line = script
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("--"))
        .collect::<Vec<_>>()
        .join(" ");
    let run = || {
        lua.load("rows={}").exec().unwrap();
        lua.load(&line).exec().unwrap();
        lua.load("return table.concat(rows,'|')")
            .eval::<String>()
            .unwrap()
    };
    assert_eq!(
        run(),
        "@@time 100 125 1960|@@assets 1 30 40 0 0 0 0 -10|@@reference 0 550 20 25|@@assets 0 20 25 1 50 1 500 545|@@complete 2"
    );
    lua.load("total=551").exec().unwrap();
    assert!(run().starts_with("@@issue"));
    lua.load("total=550 remove_cost()").exec().unwrap();
    assert!(run().starts_with("@@issue"));
}

/// Exercise the rig's read-only network report as a single console line.
/// Repeated calls and empty services remain visible to the scorer.
#[test]
fn the_line_report_records_real_calls_and_rejects_an_incomplete_read() {
    let lua = Lua::new();
    lua.load(r#"
        local k={GAME_TIME=1,GAME_SCRIPT=2,ACCOUNT=3,LINE=4,TRANSPORT_VEHICLE=5,NAME=6}
        local r={list={{id=1,entity=2,name='South'}},loans={{company=1,remaining=40,payment=5}}}
        local parts={
            [1]={[1]={gameTime=3000}},[2]={[1]={state={companies=r}}},[3]={[2]={loan=40}},
            [4]={[4]={stops={{stationGroup=3},{stationGroup=7},{stationGroup=3}}},
                [5]={stops={{stationGroup=7}}}},
            [5]={[6]={config={capacities={8}}}},
            [6]={[4]={name='Long'},[5]={name='Parked'}}
        }
        function remove_stop() parts[4][4].stops[1]={} end
        rows={}
        function print(...) rows[#rows+1]=table.concat({...},' ') end
        api={
            type={ ComponentType=k },util={getDefaultMonthDuration=function() return 125 end},
            engine={
                system={
                    gameScriptSystem={getEntityForGameScript=function() return 1 end},
                    lineSystem={getLinesForPlayer=function(e) assert(e==2) return {4,5} end},
                    transportVehicleSystem={getLineVehicles=function(l) return l==4 and {6} or {} end}
                },
                getComponent=function(e,c) return parts[c][e] end,
                util={
                    getYear=function() return 1960 end,getWorld=function() return 1 end,
                    finance={
                        getPlayersBalance=function() return 400 end,
                        calculateBalance=function(ids,a,b,active,kind)
                            assert(a==1500 and b==3000 and active)
                            if ids[1]==2 then
                                if kind==nil then return balance or -4 end
                                return ({[0]=-46,[1]=-36,[2]=80,[3]=-2})[kind]
                            end
                            return ids[1]==4 and (kind==2 and 80 or 35) or 0
                        end
                    },
                    line={
                        getMaxFrequency=function(l) return l==4 and 0.125 or 0 end,
                        getLineIssues=function(l) return l==5 and {1} or {} end,
                        getLineCapacityUsages=function(l) return l==4 and {{used=7,capacity=8}} or {} end
                    }
                }
            }
        }
    "#).exec().unwrap();
    let script = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/game/company-lines.lua"),
    )
    .unwrap();
    let line = script
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("--"))
        .collect::<Vec<_>>()
        .join(" ");
    let run = || {
        lua.load("rows={}").exec().unwrap();
        lua.load(&line).exec().unwrap();
        lua.load("return table.concat(rows,'|')")
            .eval::<String>()
            .unwrap()
    };
    let rows = run();
    assert!(rows.contains("@@operations 1 -4 -46 -36 80 -2"));
    assert!(rows.contains("@@calls 1 4 passengers 3,7,3|@@line 1 4 Long 1 35 80 7 8 8"));
    assert!(rows.contains("@@calls 1 5 empty 7|@@line 1 5 Parked 0 0 0 0 0 0 1|@@lines 2"));
    lua.load("balance=0").exec().unwrap();
    let rows = run();
    assert!(rows.contains("@@issue") && !rows.contains("@@lines"));
    lua.load("balance=nil remove_stop()").exec().unwrap();
    let rows = run();
    assert!(rows.contains("@@issue") && !rows.contains("@@lines"));
}
