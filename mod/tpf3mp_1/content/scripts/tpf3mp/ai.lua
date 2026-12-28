-- tpf3mp/ai.lua -- the questions of the AI players this game drives
-- (docs/AI_PLAYERS.md, "What the driver's game does").
--
-- The room hands an AI seat to one member's game; that member's agent runs
-- the AI (crates/tpf3mp-ai) and asks this game about the world through the
-- hook (`aiAsk`, `aiAnswer`; tpf3mp_bridge::ai). The GUI answers here, a few
-- a frame within ai.BUDGET_MS:
--
--   "Company"                     the seat's company and what it owns
--   "Towns"                       the towns, largest first
--   { Streets = { at, radius } }  the street edges near a place
--   { Models = { mode } }         the vehicle models it may buy now
--   { RailPath = { nodes, exit } } one side of an owned passing loop
--   { Verdict = <action> }        the game's verdict on a build, as the
--                                 seat's company would build it, nothing
--                                 built (apply.proposalOf, makeProposalData)
--
-- Answers are tables in the game's units, positions in metres, as
-- tpf3mp_bridge::ai names their fields; every other number whole. Reads
-- only: nothing here sends a command or changes the world.
--
-- Pure Lua against the game's `api`; the tests give it a fake one.

local ai = {}

-- Older hooks and standalone Lua use the runtime's clock. In a game
-- the monotonic hook timer also measures fractions of a millisecond.
local function luaClock() return os.clock() end
local clock = luaClock
local costs

-- Milliseconds a frame the answers may take: the AI asks a few things a
-- second, and the game's frame keeps its pace.
ai.BUDGET_MS = 1.5
-- The most of each kind an answer lists (tpf3mp_bridge::ai's bounds).
ai.MAX_TOWNS = 160
ai.MAX_STREETS = 320
ai.MAX_MODELS = 48
ai.MAX_OWNED = 160
ai.MAX_VEHICLES = 1024
ai.MAX_MESSAGES = 8
ai.MAX_NEEDS = 4
ai.MAX_LAND = 24
ai.MAX_ENDS = 8
ai.MAX_CATCHABLES = 32

local function module(name)
	if ug_require then return ug_require("tpf3mp_1::/scripts/tpf3mp/" .. name .. ".lua") end
	return require("tpf3mp." .. name)
end

local function whole(x)
	if type(x) ~= "number" or x ~= x then return 0 end
	if x >= 0 then return math.floor(x + 0.5) end
	return -math.floor(-x + 0.5)
end

local function pos(p)
	return { x = p.x or p[1] or 0, y = p.y or p[2] or 0, z = p.z or p[3] or 0 }
end

local function text(s, limit)
	s = tostring(s or "")
	if #s > limit then s = s:sub(1, limit) end
	return s
end

local function component(entity, name)
	local ok, c = pcall(api.engine.getComponent, entity, api.type.ComponentType[name])
	if ok then return c end
	return nil
end

local function each(list, limit)
	local out = {}
	for i = 1, math.min(#(list or {}), limit) do out[i] = list[i] end
	return out
end

-- The company `seat` plays for (tpf3mp/companies.lua) in `roster`.
local function companyOf(roster, seat)
	local companies = module("companies")
	if type(roster) ~= "table" then return nil end
	return companies.of(roster, seat)
end

-- The construction origin of each station and depot, read once an answer.
-- The construction an entity is part of (a station, a depot), by the
-- game's own index, as its entity and component; nil where none is. Never
-- a scan of every construction: 3,470 on the big fixture took 3 to 18 ms a
-- question (2026-10-29), a stutter in the driving game.
local function constructionOf(entity, lookups)
	local system = api.engine.system and api.engine.system.streetConnectorSystem
	for _, lookup in ipairs(lookups) do
		local ok, con = pcall(function() return system[lookup](entity) end)
		if ok and type(con) == "number" and con >= 0 then
			local c = component(con, "CONSTRUCTION")
			if c and c.transf then return con, c end
		end
	end
	return nil
end

local function origin(c)
	local t = c.transf
	return { x = t[13], y = t[14], z = t[15] }
end

-- Where a station stands that no construction holds: a street stop is an
-- object on its street's edge (EDGE_OBJECT, its transform), seen on build
-- 40425; else the middle of its bounding box.
local function objectAt(station)
	local eo = component(station, "EDGE_OBJECT")
	if eo and eo.transf then return { x = eo.transf[13], y = eo.transf[14], z = eo.transf[15] } end
	local bv = component(station, "BOUNDING_VOLUME")
	if bv and bv.bbox then
		local a, b = bv.bbox.min, bv.bbox.max
		return { x = (a.x + b.x) / 2, y = (a.y + b.y) / 2, z = (a.z + b.z) / 2 }
	end
	return nil
end

-- A depot construction's entrance, and whether it reaches the street
-- network. A road depot's frozen nodes hold only its apron's inner end; its
-- frozen entrance edge runs from there to the entrance (build 40425, read
-- from the console). Where the game's refresh snapped it, that end is a
-- junction of the street, where edges not its own meet it: the entrance,
-- connected. Else the end of its own edges farthest from its origin (a road
-- depot's apron ends 35 m before it), a dead end.
local function entrance(c, origin)
	local streets = api.engine.system and api.engine.system.streetSystem
	local own, nodes, seen = {}, {}, {}
	local function add(node)
		if type(node) == "number" and not seen[node] then
			seen[node] = true
			nodes[#nodes + 1] = node
		end
	end
	for _, node in ipairs(c.frozenNodes or {}) do add(node) end
	for _, e in ipairs(c.frozenEdges or {}) do
		own[e] = true
		local edge = component(e, "BASE_EDGE")
		if edge then add(edge.node0) add(edge.node1) end
	end
	local best, bestD = nil, -1
	for _, node in ipairs(nodes) do
		local n = component(node, "BASE_NODE")
		if n and n.position then
			local p = { x = n.position.x, y = n.position.y, z = n.position.z }
			local ok, segments = pcall(function() return streets.getNodeSegments(node) end)
			for _, segment in ipairs(ok and segments or {}) do
				if not own[segment] then return p, true end
			end
			local dx, dy = p.x - origin.x, p.y - origin.y
			local d = dx * dx + dy * dy
			if d > bestD then best, bestD = p, d end
		end
	end
	return best, false
end

-- A rail station construction's track ends: each node one of its own
-- track edges ends in that is none of its frozen nodes, where the world's
-- track meets the station, and whether no edge of the world's meets it yet
-- (read from the fixture's stations: a cargo station's two ends, at local
-- (10, 40 s - 20) and (10, 40 e + 20) of its track modules, 2026-10-30).
local function trackEnds(c)
	local streets = api.engine.system and api.engine.system.streetSystem
	local frozen, own, out, seen = {}, {}, {}, {}
	for _, node in ipairs(c.frozenNodes or {}) do frozen[node] = true end
	for _, e in ipairs(c.frozenEdges or {}) do own[e] = true end
	for _, e in ipairs(c.frozenEdges or {}) do
		local edge = component(e, "BASE_EDGE")
		if edge and component(e, "BASE_EDGE_STREET") == nil then
			for _, node in ipairs({ edge.node0, edge.node1 }) do
				if type(node) == "number" and not frozen[node] and not seen[node] and #out < ai.MAX_ENDS then
					seen[node] = true
					local n = component(node, "BASE_NODE")
					if n and n.position then
						local open = true
						local ok, segments = pcall(function() return streets.getNodeTrackSegments(node) end)
						for _, segment in ipairs(ok and segments or {}) do
							if not own[segment] then open = false end
						end
						out[#out + 1] = { pos = { x = n.position.x, y = n.position.y, z = n.position.z }, open = open }
					end
				end
			end
		end
	end
	return out
end

-- Station and depot upkeep is charged to the company outside its
-- line journals. Use the same figures as the game's facility window
-- (gui/entity_window/entity_window_util.tl). Only visit assets already
-- being read, once per construction or per side of a street stop.
local function infrastructure(year)
	local base = api.res.getBaseConfig()
	local factor = api.engine.util.construction.getCostMultiplierForYear(base.treeCostYearMultipliers, year)
	local maintenance = base.costs.infrastructureMaintenanceScale or 1
	local purchase = base.costs.infrastructureCostScale or 1
	local out = { annual = 0, construction_scale = whole(purchase * factor * 1000),
		maintenance_scale = whole(maintenance * factor * 1000) }
	local seen, scales = {}, {}
	local function charge(id, file)
		if seen[id] then return end
		seen[id] = true
		local data = component(id, "MAINTENANCE_COST")
		if not data then return end
		if not file then
			local edge = component(id, "EDGE_OBJECT")
			file = edge and edge.edgeObjectConstruction
		end
		local scale = file and scales[file]
		if not scale then
			scale = maintenance
			if file then
				local rep = api.res.constructionRep
				local index = rep.find(file)
				local desc = index and index >= 0 and rep.get(index)
				if desc and desc.costsYearProgression then scale = scale * factor end
				scales[file] = scale
			end
		end
		out.annual = out.annual + whole((data.maintenanceCost or 0) * scale)
		for _, cost in pairs(data.accumulatedCost or {}) do out.annual = out.annual + whole(cost) end
	end
	return out, charge
end

local function entitiesOf(kind)
	local ids = {}
	for _, id in ipairs(api.engine.getEntitiesWithComponent(kind) or {}) do ids[#ids + 1] = id end
	return ids
end

-- Take one account and clock reading for the entire answer. Copy
-- numeric ids of the lines and depot vehicles, never engine views.
local function companySurvey(seat, roster, registry)
	local reg = type(registry) == "function" and registry() or registry
	local regmod = module("registry")
	local c = companyOf(roster, seat)
	local entity = c and c.entity
	local out = {
		money = 0,
		year = whole(api.engine.util.getYear and api.engine.util.getYear() or 0),
		stations = {}, depots = {}, lines = {}, vehicles = {}, offers = {}, loans = 0, owed = {}, month = 0,
	}
	pcall(function()
		local length = api.util.getDefaultMonthDuration()
		if type(length) == "number" and length > 0 and length < 4294967295 then out.month = whole(length) end
	end)
	if c and c.id ~= 0 then out.company = c.id end
	if entity == nil then return { out = out } end
	-- Its loan offers, those not cooling down, and its loans
	-- (tpf3mp/companies.lua, "loans").
	if c.id ~= 0 then
		for _, group in ipairs(roster.loanOffers or {}) do
			if group.company == c.id then
				for _, offer in ipairs(group.availableLoans or {}) do
					if type(offer) == "table" and offer.cooldownUntil == nil and type(offer.type) == "string"
						and type(offer.amount) == "number" and #out.offers < 8 then
						out.offers[#out.offers + 1] = { type = offer.type, amount = whole(offer.amount),
							duration = whole(offer.duration or 0), percentage = offer.percentage or 0 }
					end
				end
			end
		end
		-- Each loan with what is still owed and paid a month, by its id and
		-- amount as paying it back names it (companies.repay).
		local monthLength = out.month
		out.owed = {}
		for _, loan in ipairs(roster.loans or {}) do
			if loan.company == c.id and out.loans < 255 then
				out.loans = out.loans + 1
				if #out.owed < 8 and type(loan.amount) == "number" and type(loan.remaining) == "number" then
					local months, paid = loan.months or 0, loan.paid or 0
					out.owed[#out.owed + 1] = {
						terms = { type = loan.type or "Custom", amount = whole(loan.amount),
							duration = whole(loan.duration or months * monthLength),
							percentage = loan.percentage or (loan.rate or 0) * 12,
							id = loan.id, timesPaid = paid },
						remaining = whole(loan.remaining), payment = whole(loan.payment or 0),
						months_left = math.max(0, whole(months - paid)),
					}
				end
			end
		end
	end
	out.owed = out.owed or {}
	local finance = api.engine.util.finance
	out.money = whole(finance and finance.getPlayersBalance and finance.getPlayersBalance(entity) or 0)
	local companies = module("companies")
	local groupId = regmod.byEntity(reg, "groups")
	local lineId = regmod.byEntity(reg, "lines")
	local vehicleId = regmod.byEntity(reg, "vehicles")
	local now = 0
	pcall(function() now = component(api.engine.util.getWorld(), "GAME_TIME").gameTime end)
	return {
		out = out, entity = entity, now = now, groupId = groupId, lineId = lineId, vehicleId = vehicleId,
		companies = companies, groups = {}, nextGroup = 1, nextLine = 1, nextDepot = 1, seen = {},
		idle = {}, fleet = {}, assigned = {}, lifetimes = {}, nextVehicle = 1, nextIdle = 1,
		leaders = {}, names = {},
	}
end

-- A single interchange can contain several platforms. Keep the
-- member IDs and the plain station result, never a component view.
local function beginGroup(survey, g)
	local group = component(g, "STATION_GROUP")
	local stations = group and group.stations
	if not (stations and stations[1]) then return nil end
	local row = { id = survey.groupId[g], terminals = 0, waiting = 0, ends = {}, catchables = {} }
	return { row = row, stations = each(stations, #stations), index = 1 }
end

local function catchment(s, row)
	local caught = api.engine.system.catchmentAreaSystem.getStationCatchables(s, true)
	local n, ids = 0, row.catchables
	for key, value in pairs(caught or {}) do
		n = n + 1
		-- Local comparison with industry.stockList only. Some
		-- API versions return a set, 40464 returns a list.
		local id = value == true and key or value
		if #ids < ai.MAX_CATCHABLES and type(id) == "number"
			and id >= 0 and id <= 4294967295 and id % 1 == 0 then
			ids[#ids + 1] = id
		end
	end
	row.reach = math.min((row.reach or 0) + n, 65535)
end

local function readGroup(survey, g, deadline)
	local item = survey.group
	if item then
		local group = component(g, "STATION_GROUP")
		local live = group and group.stations
		if not live or #live ~= #item.stations then error("station group changed during survey", 0) end
		for i, s in ipairs(item.stations) do
			if live[i] ~= s then error("station group changed during survey", 0) end
		end
	else
		if survey.companies.ownerOf(api, g) ~= survey.entity then return true end
		item = beginGroup(survey, g)
		if not item then return true end
		survey.group = item
		if deadline and clock() >= deadline then return false end
	end
	local row = item.row
	for i = item.index, #item.stations do
		local s = item.stations[i]
		-- A group can combine street stops and a shared building.
		-- Charge each construction once, even without a usable map pin.
		local con, holder = constructionOf(s, { "getConstructionEntityForStation",
			"getConstructionEntityForSubconstruction" })
		survey.facility(con or s, holder and holder.fileName)
		if row.id then
			if not row.pos then
				local at = holder and origin(holder) or objectAt(s)
				if at then row.pos = pos(at) end
			end
			if holder and #row.ends == 0 and item.inspected ~= con then
				row.ends = trackEnds(holder)
				item.inspected = con
			end
			local station = component(s, "STATION")
			row.terminals = row.terminals + #((station and station.terminals) or {})
			if station then pcall(catchment, s, row) end
		end
		if i < #item.stations and deadline and clock() >= deadline then
			item.index = i+1
			return false
		end
	end
	survey.group = nil
	if not row.pos then return true end
	if #survey.out.stations >= ai.MAX_OWNED then error("company exceeds station limit", 0) end
	survey.groups[g] = row
	survey.out.stations[#survey.out.stations + 1] = row
	return true
end

-- Read capacities from the same component as the vehicle's age.
-- Index i is cargo i-1. Retain only the positive indices.
local function carried(tv)
	local capacities = tv and tv.config and tv.config.capacities
	local kinds = {}
	for i = 1, (capacities and #capacities or 0) do
		if capacities[i] > 0 then kinds[#kinds+1] = i-1 end
	end
	return kinds
end

-- A stop can handle many kinds of cargo. Resume at the next actual
-- (cargo, stop) pair, even on a line calling at one group twice.
local function waiting(survey, q, deadline)
	local kinds = q.kinds
	local at = api.engine.system.simEntityAtTerminalSystem
	for i = q.kind, #kinds do
		for j = q.stop, #q.groups do
			local count
			if at.getLineStopSimEntitiesCount then
				count = at.getLineStopSimEntitiesCount(q.line, j-1, kinds[i])
			else
				count = #(at.getLineStopSimEntities(q.line, j-1, kinds[i]) or {})
			end
			if type(count) ~= "number" or count < 0 or count % 1 ~= 0 then
				error("invalid waiting count", 0)
			end
			q.row.waiting = math.min(q.row.waiting + count, 4294967295)
			local group = survey.groups[q.groups[j]]
			if group then group.waiting = math.min(group.waiting + count, 4294967295) end
			if (j < #q.groups or i < #kinds) and deadline and clock() >= deadline then
				q.kind, q.stop = i, j+1
				return false
			end
		end
		q.stop = 1
	end
	return true
end

-- Reuse model names and lifetimes only inside this one company
-- answer. The age and oldest part still belong to each vehicle.
local function fleetModel(survey, tv)
	local id = tv.transportVehicleConfig.vehicles[1].part.modelId
	local known = survey.names[id]
	if known then return known end
	local name = text(api.res.modelRep.getName(id), 128)
	if name ~= "" then survey.names[id] = name end
	return name
end

local function fleetAge(survey, tv)
	local now, month, lifetimes = survey.now, survey.out.month, survey.lifetimes
	local worn, age = 0, 0
	local first, span
	for _, part in ipairs(tv.transportVehicleConfig.vehicles) do
		local key = part.part.modelId
		local life = lifetimes[key]
		if not life then
			life = api.res.modelRep.get(key).metadata.maintenance.lifespan * 1000
			lifetimes[key] = life
		end
		if first == nil or part.purchaseTime < first or (part.purchaseTime == first and life < span) then
			first, span = part.purchaseTime, life
		end
	end
	if first and span and span > 0 then
		worn = math.min(math.max(math.floor((now - first) / span * 100 + 0.5), 0), 65535)
	end
	-- How many of the game's months ago it was bought.
	if first and month > 0 then
		age = math.min(math.max(math.floor((now - first) / month), 0), 65535)
	end
	return worn, age
end

local function vehicleRow(survey, vid, tv, line)
	local named, model = pcall(fleetModel, survey, tv)
	local dated, worn, age = pcall(fleetAge, survey, tv)
	return { id = vid, line = line, model = named and model or "", idle = line == nil,
		worn = dated and worn or 0, age = dated and age or 0 }
end

local function readLine(survey, l)
	local id = survey.lineId[l]
	local line = component(l, "LINE")
	if not (id and line) then return nil end
	local out, now, month = survey.out, survey.now, survey.out.month
	local groupId, vehicleId = survey.groupId, survey.vehicleId
	local vehicles = api.engine.system.transportVehicleSystem
	if #out.lines >= ai.MAX_OWNED then error("company exceeds line limit", 0) end
	local stops, calls = {}, {}
	for i, s in ipairs(line.stops or {}) do
		-- Keep the game's stop index even for a missing group.
		calls[i] = s.stationGroup or false
		local sid = groupId[s.stationGroup]
		if sid and #stops < 32 then stops[#stops + 1] = sid end
	end
	local fleet = {}
	local assigned = vehicles.getLineVehicles(l) or {}
	for _, v in ipairs(assigned) do
		local vid = vehicleId[v]
		if vid and not survey.assigned[v] then
			if #survey.fleet >= ai.MAX_VEHICLES then error("company exceeds vehicle limit", 0) end
			survey.assigned[v] = id
			survey.fleet[#survey.fleet + 1] = v
		end
		if vid and #fleet < 64 then fleet[#fleet + 1] = vid end
	end
	local problems = 0
	pcall(function() problems = #(api.engine.util.line.getLineIssues(l, false) or {}) end)
	-- What it earned less what it cost over the last twelve months,
	-- as the game's line window reads it.
	local profit = 0
	pcall(function()
		profit = api.engine.util.finance.calculateBalance({ l }, math.max(0, now - 12 * month), now, true)
	end)
	-- What it earned over them, its costs not taken off: the journal's
	-- income, kind 2 (its profit is its vehicles' maintenance, kind 0,
	-- and this together, read from the console 2026-10-31); nil where
	-- the game does not say.
	local income
	pcall(function()
		local v = api.engine.util.finance.calculateBalance({ l }, math.max(0, now - 12 * month), now, true, 2)
		if type(v) == "number" then income = whole(v) end
	end)
	-- What it made over its last three months: how it does now.
	local recent
	pcall(function()
		local v = api.engine.util.finance.calculateBalance({ l }, math.max(0, now - 3 * month), now, true)
		if type(v) == "number" then recent = whole(v) end
	end)
	-- How full it runs: the capacity its sections use, as the line
	-- window's capacity chart (1 at least for a line with capacity,
	-- 0 where unknown).
	local load = 0
	pcall(function()
		local usages = api.engine.util.line.getLineCapacityUsages(l, false)
		local capacity, used = 0, 0
		for i = 1, #usages do
			capacity = capacity + usages[i].capacity
			used = used + usages[i].used
		end
		if capacity > 0 then load = math.max(1, math.min(100, whole(used * 100 / capacity))) end
	end)
	-- How long a vehicle takes round it: its vehicles over the
	-- frequency the game reckons for it (vehicles a second).
	local round = 0
	pcall(function()
		local frequency = api.engine.util.line.getMaxFrequency(l)
		local running = #assigned
		if type(frequency) == "number" and frequency > 0 and running > 0 then
			round = math.max(0, math.min(whole(running / frequency), 4294967295))
		end
	end)
	local name = component(l, "NAME")
	local row = {
		id = id, name = text(name and name.name, 64), stops = stops, vehicles = fleet,
		load = load, waiting = 0, profit = whole(profit), income = income, recent = recent,
		problems = math.min(problems, 65535), round = round,
	}
	out.lines[#out.lines+1] = row
	local first = assigned[1]
	if first and #calls > 0 then
		return {first = first, line = l, row = row, groups = calls, kind = 1, stop = 1,
			assigned = each(assigned, #assigned)}
	end
end

-- The game can remove a stop between frames. Never use an old stop
-- index with a new line. A failed view gets a fresh company survey.
local function sameCalls(q)
	local line = component(q.line, "LINE")
	local stops = line and line.stops
	if not stops or #stops ~= #q.groups then return false end
	for i, group in ipairs(q.groups) do
		if (stops[i].stationGroup or false) ~= group then return false end
	end
	-- An extra departure can change the purchase decision even
	-- if the lead vehicle still carries the same cargoes.
	local fleet = api.engine.system.transportVehicleSystem.getLineVehicles(q.line)
	if not fleet or #fleet ~= #q.assigned then return false end
	for i, v in ipairs(q.assigned) do
		if fleet[i] ~= v then return false end
	end
	return true
end

local function readQueues(survey, l, deadline)
	local q = survey.queue
	if q then
		if not sameCalls(q) then error("line changed during survey", 0) end
	else
		q = readLine(survey, l)
		if not q then return true end
		survey.queue = q
		if deadline and clock() >= deadline then return false end
	end
	if not q.kinds then
		local id = survey.vehicleId[q.first]
		local tv = component(q.first, "TRANSPORT_VEHICLE")
		if id and tv then
			survey.leaders[q.first] = vehicleRow(survey, id, tv, survey.assigned[q.first])
		end
		if not tv then error("vehicle changed during survey", 0) end
		q.kinds = carried(tv)
		if deadline and clock() >= deadline then return false end
	end
	-- Discard the whole private survey if a later call fails. Some
	-- of the counts may have reached both the line and station rows.
	if not waiting(survey, q, deadline) then return false end
	survey.queue = nil
	return true
end

function ai.company(seat, roster, registry, slice, deadline)
	local survey = slice and slice.survey or companySurvey(seat, roster, registry)
	local out, entity = survey.out, survey.entity
	if not entity then return { Company = out } end
	if slice and not slice.survey then
		slice.survey = survey
		if clock() >= deadline then return nil end
	end
	-- Reading GAME_SCRIPT can already take most of the frame on a
	-- large network. Carry the account and room ids, never the state
	-- itself, into the separate indexes of assets.
	if not survey.lines then
		local okCosts, costs, charge = pcall(infrastructure, out.year)
		if okCosts then out.infrastructure = costs end
		survey.facility = function(id, file)
			if out.infrastructure and not pcall(charge, id, file) then out.infrastructure = nil end
		end
		survey.lines = {}
		for _, l in ipairs(api.engine.system.lineSystem.getLinesForPlayer(entity) or {}) do
			survey.lines[#survey.lines + 1] = l
		end
		if deadline and clock() >= deadline then return nil end
	end
	if not survey.depots then
		local okKind, depotType = pcall(function() return api.type.ComponentType.VEHICLE_DEPOT end)
		survey.depots = okKind and depotType and entitiesOf(depotType) or {}
		if deadline and clock() >= deadline then return nil end
	end
	if not survey.stations then
		survey.stations = entitiesOf(api.type.ComponentType.STATION_GROUP)
		if deadline and clock() >= deadline then return nil end
	end
	local companies = survey.companies
	-- Take each depot construction once. Keep only the IDs between
	-- frames, and re-read entrance geometry when we get to that depot.
	for index = survey.nextDepot, #survey.depots do
		local d = survey.depots[index]
		if companies.ownerOf(api, d) == entity then
			local con, c = constructionOf(d, { "getConstructionEntityForDepot", "getConstructionEntityForSubconstruction" })
			if con and not survey.seen[con] then
				if #out.depots >= ai.MAX_OWNED then error("company exceeds depot limit", 0) end
				survey.seen[con] = true
				survey.facility(con, c.fileName)
				local at = origin(c)
				local gate, connected = entrance(c, at)
				out.depots[#out.depots + 1] = {
					file = text(c.fileName, 128), at = pos(at),
					entrance = gate and pos(gate) or nil, connected = connected,
				}
				for _, depot in ipairs(c.depots or {}) do
					if companies.ownerOf(api, depot) == entity then
						for _, v in ipairs(api.engine.system.transportVehicleSystem.getDepotVehicles(depot) or {}) do
							survey.idle[#survey.idle + 1] = v
						end
					end
				end
			end
		end
		survey.nextDepot = index + 1
		if deadline and clock() >= deadline then return nil end
	end
	-- Station groups: owned by the company, named by the room's ids.
	for index = survey.nextGroup, #survey.stations do
		local g = survey.stations[index]
		if not readGroup(survey, g, deadline) then return nil end
		survey.nextGroup = index + 1
		if deadline and clock() >= deadline then return nil end
	end
	for index = survey.nextLine, #survey.lines do
		if not readQueues(survey, survey.lines[index], deadline) then return nil end
		survey.nextLine = index + 1
		if deadline and clock() >= deadline then return nil end
	end
	-- Keep the order of the fleet, using the plain values already
	-- read for the first vehicle of each line.
	local function vehicle(v, line)
		local row = survey.leaders[v]
		if not row then
			local vid = survey.vehicleId[v]
			local tv = vid and component(v, "TRANSPORT_VEHICLE")
			if not tv then return end
			row = vehicleRow(survey, vid, tv, line)
		end
		if #out.vehicles >= ai.MAX_VEHICLES then error("company exceeds vehicle limit", 0) end
		out.vehicles[#out.vehicles+1] = row
	end
	for index = survey.nextVehicle, #survey.fleet do
		local v = survey.fleet[index]
		vehicle(v, survey.assigned[v])
		survey.nextVehicle = index + 1
		if deadline and clock() >= deadline then return nil end
	end
	for index = survey.nextIdle, #survey.idle do
		local v = survey.idle[index]
		if not survey.assigned[v] then vehicle(v, nil) end
		survey.nextIdle = index + 1
		if deadline and clock() >= deadline then return nil end
	end
	return { Company = out }
end

-- Find the first placeable platform. Some mixed groups start with
-- a station without a construction or a transform. Check the other
-- members before giving up on the survey. Only copy ids on a yield.
local function groupAt(g, row, deadline)
	local group = component(g, "STATION_GROUP")
	local members = group and group.stations
	if not members then error("rival's stop changed", 0) end
	if row.members then
		if #members ~= #row.members then error("rival's group changed", 0) end
		for i, id in ipairs(row.members) do
			if members[i] ~= id then error("rival's group changed", 0) end
		end
	elseif #members > 1 and deadline and clock() >= deadline then
		row.members = each(members, #members)
		return nil
	end
	for index = row.nextMember or 1, #members do
		local id = members[index]
		local _, c = constructionOf(id, { "getConstructionEntityForStation",
			"getConstructionEntityForSubconstruction" })
		local at = c and origin(c) or objectAt(id)
		if at then
			row.nextMember, row.members = nil, nil
			return at
		end
		if deadline and clock() >= deadline and index < #members then
			row.nextMember = index + 1
			row.members = row.members or each(members, #members)
			return nil
		end
	end
	error("no position for a rival's stop", 0)
end

-- Other companies' passenger lines in `towns` (bridge 36): each town's
-- stops of theirs within TOWN_REACH of one of its districts' centres, each
-- stop once, and the towns one of their lines joins it to. A line carries
-- passengers where its first vehicle has room for them (its capacities'
-- first entry, cargo 0). `me` is the asking company's entity: its own
-- lines are none of these.
ai.TOWN_REACH = 600
ai.MAX_LINKED = 8
-- Keep numeric ids only. Each resumed slice reads fresh components.
local function others(me)
	local system = api.engine.system.lineSystem
	local lines = {}
	local own = {}
	if me then
		for _, l in ipairs(system.getLinesForPlayer(me) or {}) do own[l] = true end
	end
	for _, l in ipairs(system.getLines and system.getLines() or {}) do
		if not own[l] then lines[#lines + 1] = l end
	end
	return lines
end

-- A survey can straddle frames. Copy just the group ids, never the
-- game's line, vehicle or stops. A failed read is not an empty market.
local function passengerGroups(l)
	local first = (api.engine.system.transportVehicleSystem.getLineVehicles(l) or {})[1]
	if not first then return nil end
	local tv = component(first, "TRANSPORT_VEHICLE")
	if not tv then error("rival's fleet changed", 0) end
	if (tv.config.capacities[1] or 0) <= 0 then return nil end
	local line = component(l, "LINE")
	if not line then error("rival's line changed", 0) end
	local groups = {}
	for i, stop in ipairs(line.stops or {}) do
		local id = stop.stationGroup
		if type(id) ~= "number" then error("no rival station group", 0) end
		groups[i] = id
	end
	return groups
end

-- Count every competitor on a passenger's journey, even when the
-- short list of linked towns is already full. Index the route once
-- instead of scanning the destination list for each pair of stops.
local function linkRival(towns, row, i)
	local town = towns[i]
	for _, trip in ipairs(town.travel) do
		if trip.to ~= town.id and row.seen[trip.to] then
			trip.services = math.min(255, trip.services + 1)
		end
	end
	local linked = town.linked
	for _, j in ipairs(row.on) do
		if #linked >= ai.MAX_LINKED then break end
		local known = i == j
		for _, id in ipairs(linked) do if id == towns[j].id then known = true break end end
		if not known then linked[#linked + 1] = towns[j].id end
	end
end

local function rivalLine(survey, l, townOf, deadline)
	local towns, at = survey.towns, survey.at
	local row = survey.rival
	if not row then
		local groups = passengerGroups(l)
		if not groups then return false end
		row = { groups = groups, nextGroup = 1, on = {}, seen = {}, nextTown = 1 }
		survey.rival = row
		if deadline and clock() >= deadline then return true end
	end
	for index = row.nextGroup, #row.groups do
		local g = row.groups[index]
		if at[g] == nil then
			local p = groupAt(g, row, deadline)
			if not p then return true end
			at[g] = townOf(p) or false
		end
		local i = at[g]
		if i then
			local town = towns[i]
			if not survey.counted[g] then
				survey.counted[g] = true
				town.rivals = math.min(town.rivals + 1, 65535)
			end
			if not row.seen[town.id] then
				row.seen[town.id] = true
				row.on[#row.on + 1] = i
			end
		end
		row.nextGroup = index + 1
		if deadline and clock() >= deadline then return true end
	end
	for index = row.nextTown, #row.on do
		linkRival(towns, row, row.on[index])
		row.nextTown = index + 1
		if deadline and clock() >= deadline then return true end
	end
	-- An edit during a sliced read invalidates the entire private
	-- survey. Retry from a fresh snapshot through the usual answer.
	if row.resumed then
		local live = passengerGroups(l)
		if not live or #live ~= #row.groups then error("rival's service changed", 0) end
		for i, g in ipairs(live) do
			if g ~= row.groups[i] then error("rival's route changed", 0) end
		end
	end
	survey.rival = nil
	return false
end

local function rivalsIn(survey, deadline)
	local towns = survey.towns
	if not survey.lines then
		survey.lines, survey.nextLine = others(survey.me), 1
		survey.counted, survey.at = {}, {}
		if deadline and clock() >= deadline then return true end
	end
	local reach2 = ai.TOWN_REACH * ai.TOWN_REACH
	local function townOf(at)
		for i, t in ipairs(towns) do
			for _, c in ipairs(t.centres) do
				local dx, dy = at.x - c.x, at.y - c.y
				if dx * dx + dy * dy <= reach2 then return i end
			end
		end
		return nil
	end
	for index = survey.nextLine, #survey.lines do
		if rivalLine(survey, survey.lines[index], townOf, deadline) then
			survey.rival.resumed = true
			return true
		end
		survey.nextLine = index + 1
		if deadline and clock() >= deadline then return true end
	end
end

-- Where `town`'s people work and shop in other towns (bridge 41): the town
-- window's destinations (gui/entity_window/town/town.tl), shops (1) and
-- workplaces (2) summed for each town, and those of them who go by a line;
-- the towns most go to first, MAX_TRAVEL of them. `isTown` marks every
-- town's entity; `idOf` gives a town's id in the room.
ai.MAX_TRAVEL = 8
-- Also keep the two in-town counts separate. Only a complete pair
-- of observations can say how many local journeys remain.
local function travelOf(town, isTown, idOf, district, deadline)
	local sums, localTrips = district.sums, district.localTrips
	for select = district.nextTrip, 2 do
		local ok, counts = pcall(api.engine.util.town.getSourceToDestinationCount, town, isTown, select)
		if ok and type(counts) == "table" then
			for to, count in pairs(counts) do
				if to == town then
					local total, riding = count.count, count.linesUseCount
					if type(total) == "number" and type(riding) == "number"
						and total >= 0 and total <= 4294967295 and riding >= 0 and riding <= total then
						localTrips[select] = whole(total - riding)
					end
				elseif isTown[to] and idOf[to] then
					local sum = sums[to] or { to = idOf[to], people = 0, riding = 0, services = 0 }
					sum.people = sum.people + whole(count.count or 0)
					sum.riding = sum.riding + whole(count.linesUseCount or 0)
					sums[to] = sum
				end
			end
		end
		district.nextTrip = select + 1
		if deadline and clock() >= deadline then return nil end
	end
	local travel = {}
	for _, sum in pairs(sums) do
		if sum.people > 0 then
			sum.riding = math.min(sum.riding, sum.people)
			travel[#travel + 1] = sum
		end
	end
	table.sort(travel, function(a, b)
		if a.people ~= b.people then return a.people > b.people end
		return a.to < b.to
	end)
	return each(travel, ai.MAX_TRAVEL), localTrips[1] and localTrips[2] and localTrips or nil
end

-- Count the same town membership as the world checks in lanes.lua.
-- Read the index once instead of resolving every building separately.
local function buildingCounts(entities)
	local ok, indexed = pcall(function()
		local map = api.engine.system.townBuildingSystem.getTown2BuildingMap()
		if not map then return nil end
		local counts = {}
		for _, t in ipairs(entities) do
			local n = 0
			for _ in pairs(map[t] or {}) do n = n + 1 end
			counts[t] = n
		end
		return counts
	end)
	if ok then return indexed end
end

-- Some builds have no town index. In that case visit buildings
-- once per answer and yield between them, even on a large map.
local function countBuildings(survey, deadline)
	if not survey.buildings then
		survey.buildings = buildingCounts(survey.entities)
		if not survey.buildings then
			survey.buildings, survey.nextBuilding = {}, 1
		end
		if deadline and clock() >= deadline then return false end
	end
	if not survey.nextBuilding then return true end
	if not survey.buildingIds then
		survey.buildingIds = entitiesOf(api.type.ComponentType.TOWN_BUILDING)
		if deadline and clock() >= deadline then return false end
	end
	local counts = survey.buildings
	for i = survey.nextBuilding, #survey.buildingIds do
		local tb = component(survey.buildingIds[i], "TOWN_BUILDING")
		if tb and tb.town then counts[tb.town] = (counts[tb.town] or 0) + 1 end
		survey.nextBuilding = i + 1
		if deadline and clock() >= deadline then return false end
	end
	survey.nextBuilding, survey.buildingIds = nil, nil
	return true
end

-- Keep only plain values across GUI frames. Never retain a component,
-- a map view or the game script's registry. A survey is advisory; the
-- street search and proposal still check the live world before building.
local function townSurvey(registry, seat, roster)
	local reg = type(registry) == "function" and registry() or registry
	local regmod = module("registry")
	local entities, isTown, idOf = {}, {}, regmod.byEntity(reg, "towns")
	for _, t in ipairs(api.engine.getEntitiesWithComponent(api.type.ComponentType.TOWN) or {}) do
		entities[#entities + 1] = t
		isTown[t] = true
	end
	local c = roster and companyOf(roster, seat)
	return { entities = entities, idOf = idOf,
		isTown = isTown, me = c and c.entity, towns = {}, nextTown = 1 }
end

function ai.towns(registry, seat, roster, slice, deadline)
	local survey = slice and slice.survey or townSurvey(registry, seat, roster)
	if slice and not slice.survey then
		slice.survey = survey
		if clock() >= deadline then return nil end
	end
	if not countBuildings(survey, deadline) then return nil end
	local towns, buildings, isTown, idOf = survey.towns, survey.buildings, survey.isTown, survey.idOf
	for index = survey.nextTown, #survey.entities do
		local t = survey.entities[index]
		local id = idOf[t]
		local district = survey.district or { centres = {}, centreOf = {}, nextUse = 0 }
		local centres, centreOf = district.centres, district.centreOf
		for landUse = district.nextUse, 2 do
			local ok, c = pcall(api.engine.util.town.getTownDistrictCenter, t, landUse)
			if ok and c then
				centres[#centres + 1] = pos(c)
				centreOf[landUse] = centres[#centres]
			end
			if deadline and clock() >= deadline then
				district.nextUse = landUse + 1
				survey.district = district
				return nil
			end
		end
		if id and #centres > 0 then
			if not district.town then
				local name = component(t, "NAME")
				district.town = {
					id = id, name = text(name and name.name, 48), pos = centres[1],
					buildings = buildings[t] or 0, centres = centres, needs = ai.needs(t, centreOf, centres[1]),
					rivals = 0, linked = {}, residents = 0, usage = 0, travel = {},
				}
				-- Keep only plain totals. Population, line usage and
				-- either destination query can exhaust the frame.
				district.nextUse, district.nextTrip = 3, 1
				district.sums, district.localTrips = {}, {}
				survey.district = district
				if deadline and clock() >= deadline then return nil end
			end
			local town = district.town
			if not district.populationRead then
				pcall(function()
					town.residents = whole(api.engine.system.townBuildingSystem.getLandUsePersonCapacities(t)[1] or 0)
				end)
				district.populationRead = true
				if deadline and clock() >= deadline then return nil end
			end
			if not district.usageRead then
				pcall(function()
					town.usage = math.max(0, math.min(100, whole((api.engine.util.town.getTownLineUsage(t) or 0) * 100)))
				end)
				district.usageRead = true
				if deadline and clock() >= deadline then return nil end
			end
			local ok, travel, localTrips = pcall(travelOf, t, isTown, idOf, district, deadline)
			if ok then
				if not travel then return nil end
				town.travel = travel
				if #centres == 3 then town.local_travel = localTrips end
			end
			towns[#towns + 1] = town
		end
		survey.district = nil
		survey.nextTown = index + 1
		if deadline and clock() >= deadline then return nil end
	end
	if rivalsIn(survey, deadline) then return nil end
	table.sort(towns, function(a, b)
		if a.buildings ~= b.buildings then return a.buildings > b.buildings end
		return a.id < b.id
	end)
	return { Towns = each(towns, ai.MAX_TOWNS) }
end

-- What `town` needs: each cargo its buildings take, how much it was
-- supplied and may take (the town window's cargo demand), at the centre of
-- the first district whose buildings take it (`TOWN.cargoNeeds`, one list a
-- district, residential first), the least supplied first.
function ai.needs(town, centreOf, centre)
	local ok, supply = pcall(api.engine.system.townBuildingSystem.getCargoSupplyAndLimit, town)
	if not ok or supply == nil then return {} end
	local useOf = {}
	local t = component(town, "TOWN")
	pcall(function()
		for landUse, cargos in ipairs(t.cargoNeeds) do
			for _, entry in ipairs(cargos) do
				if useOf[entry[1]] == nil then useOf[entry[1]] = landUse - 1 end
			end
		end
	end)
	local needs = {}
	for id, got in pairs(supply) do
		local name = api.res.cargoTypeRep.getName(id)
		if name and (got[2] or 0) >= 1 then
			needs[#needs + 1] = {
				cargo = text(name, 128), supply = math.floor(got[1] or 0), limit = math.floor(got[2]),
				at = centreOf[useOf[id]] or centre,
			}
		end
	end
	table.sort(needs, function(a, b)
		local ua, ub = a.limit - a.supply, b.limit - b.supply
		if ua ~= ub then return ua > ub end
		return a.cargo < b.cargo
	end)
	return each(needs, ai.MAX_NEEDS)
end

-- The land on a grid for a track's route (bridge AiQuestion::Land): each
-- cell's height at its centre, in centimetres, and what stands on it. A
-- construction, street or track whose bounds come within the cell's half
-- diagonal of its centre marks the cell, by the game's octree, which finds
-- a construction anywhere over its ground (2026-10-30: an industry from
-- 120 m off its origin). An edge with no street of its own is a track.
-- A 16 by 16 grid reads in about 7 ms on the rig's big fixture.
local LAND = { WATER = 1, BUILT = 2, STREET = 4, TRACK = 8, HOUSE = 16 }
function ai.land(at, cells, step, slice, deadline)
	cells, step = tonumber(cells), tonumber(step)
	if cells == nil or cells < 1 or cells > ai.MAX_LAND then error("a land grid of " .. tostring(cells) .. " cells", 0) end
	if step == nil or step < 5 or step > 400 then error("a land step of " .. tostring(step) .. " m", 0) end
	local V, CT = api.type.Vec2f.new, api.type.ComponentType
	local octree, terrain = api.engine.util.octree, api.engine.terrain
	local reach = step * 0.71
	-- Town houses' constructions: a cell built on by these alone a
	-- construction may clear (bridge 40).
	-- Keep only ordinary Lua values across frames. No component or
	-- resource reference survives the call that obtained it.
	local grid = slice and slice.grid
	if not grid then
		grid = { houses = {}, buildings = {}, nextBuilding = 1, heights = {}, flags = {} }
		for _, b in ipairs(api.engine.getEntitiesWithComponent(CT.TOWN_BUILDING) or {}) do
			grid.buildings[#grid.buildings + 1] = b
		end
		if slice then slice.grid = grid end
	end
	local houses = grid.houses
	for n = grid.nextBuilding, #grid.buildings do
		local b = grid.buildings[n]
		local tb = component(b, "TOWN_BUILDING")
		if tb and type(tb.construction) == "number" then houses[tb.construction] = b end
		grid.nextBuilding = n + 1
		if deadline and n % 32 == 0 and clock() >= deadline then return nil end
	end
	local heights, flags = grid.heights, grid.flags
	for index = #heights, cells * cells - 1 do
		local i, j = index % cells, math.floor(index / cells)
		local p = V(at.x + i * step, at.y + j * step)
		local f = 0
		heights[#heights + 1] = math.floor(terrain.getHeightAt(p) * 100 + 0.5)
		if terrain.isOnWater(p) then f = f + LAND.WATER end
		local built = octree.findEntitiesInCircle(p, reach, CT.CONSTRUCTION)
		if built and #built > 0 then
			f = f + LAND.BUILT
			local only = true
			for _, e in ipairs(built) do
				-- A house may have disappeared while the question
				-- waited. Treat an uncertain site as occupied.
				local tb = houses[e] and component(houses[e], "TOWN_BUILDING")
				if not tb or tb.construction ~= e then only = false break end
			end
			if only then f = f + LAND.HOUSE end
		end
		local street, track = false, false
		for _, e in ipairs(octree.findEntitiesInCircle(p, reach, CT.BASE_EDGE) or {}) do
			if component(e, "BASE_EDGE_STREET") then street = true else track = true end
		end
		if street then f = f + LAND.STREET end
		if track then f = f + LAND.TRACK end
		flags[#flags + 1] = f
		if deadline and clock() >= deadline then return nil end
	end
	return { Land = { heights = heights, flags = flags } }
end

-- Whether a company owns `edge`.
local function companys(edge)
	local owned = component(edge, "PLAYER_OWNED")
	return owned ~= nil and type(owned.player) == "number" and owned.player >= 0
end

-- Whether `node` has lane settings and a company's edge meets it: a split
-- of an edge ending there rebuilds the settings, and the room refuses that
-- where an edge they name is not the acting company's (D21,
-- junctions.into); the game's verdict, a preview, leaves them out.
local function companyJunction(node)
	if type(node) ~= "number" or component(node, "BASE_NODE_CONFIG") == nil then return false end
	local streets = api.engine.system and api.engine.system.streetSystem
	local ok, segments = pcall(function() return streets.getNodeSegments(node) end)
	for _, segment in ipairs(ok and segments or {}) do
		if companys(segment) then return true end
	end
	return false
end

function ai.streets(at, radius, slice, deadline)
	local C = api.type.ComponentType
	local survey = slice and slice.survey
	if not survey then
		local found = api.engine.util.octree.findEntitiesInCircle(api.type.Vec2f.new(at.x, at.y), radius, C.BASE_EDGE) or {}
		local ids = {}
		for _, id in ipairs(found) do ids[#ids+1] = id end
		survey = { ids = ids, streets = {}, nextEdge = 1 }
		if slice then
			slice.survey = survey
			if clock() >= deadline then return nil end
		end
	end
	local streets = survey.streets
	for i = survey.nextEdge, #survey.ids do
		local e = survey.ids[i]
		local edge = component(e, "BASE_EDGE")
		if edge and component(e, "BASE_EDGE_STREET") and edge.position0 and edge.position1 then
			local a, b = edge.position0, edge.position1
			local dx, dy, dz = b.x - a.x, b.y - a.y, b.z - a.z
			-- Its curve's middle (the Hermite curve at one half), where a
			-- split of it must lie; the chord's on an edge without tangents.
			local ta, tb = edge.tangent0, edge.tangent1
			local mid = { x = (a.x + b.x) / 2, y = (a.y + b.y) / 2, z = (a.z + b.z) / 2 }
			if ta and tb then
				mid = { x = mid.x + (ta.x - tb.x) / 8, y = mid.y + (ta.y - tb.y) / 8, z = mid.z + (ta.z - tb.z) / 8 }
			end
			local mx, my = (a.x + b.x) / 2 - at.x, (a.y + b.y) / 2 - at.y
			streets[#streets + 1] = {
				a = pos(a), b = pos(b), mid = pos(mid), template = text(edge.roadTemplate, 128),
				length = whole(math.sqrt(dx * dx + dy * dy + dz * dz)),
				owned = companys(e),
				objects = math.min(#(edge.objects or {}), 255),
				structure = edge.type ~= nil and edge.type ~= 0,
				company_junction = companyJunction(edge.node0) or companyJunction(edge.node1),
				d = mx * mx + my * my,
			}
		end
		survey.nextEdge = i+1
		if deadline and clock() >= deadline then return nil end
	end
	table.sort(streets, function(x, y) return x.d < y.d end)
	local out = each(streets, ai.MAX_STREETS)
	for _, s in ipairs(out) do s.d = nil end
	return { Streets = out }
end

-- The classes a cargo type is of (its file's cargoClasses), as a set.
local function cargoClasses(cargo)
	local set = {}
	local ok = pcall(function()
		local c = api.res.cargoTypeRep.get(api.res.cargoTypeRep.find(cargo))
		local list = c.cargoClasses
		for i = 1, #list do set[tostring(list[i])] = true end
	end)
	return ok and set or nil
end

-- Whether a load configuration's cargo set takes `cargo` (of `classes`):
-- named, or of a class included and not excluded.
local function takes(set, cargo, classes)
	if set == nil then return false end
	local function has(list, value)
		for i = 1, #(list or {}) do if tostring(list[i]) == value then return true end end
		return false
	end
	if has(set.cargoTypesExcluded, cargo) then return false end
	if has(set.cargoTypesIncluded, cargo) then return true end
	local excluded, included = false, false
	for class in pairs(classes) do
		if has(set.cargoClassesExcluded, class) then excluded = true end
		if has(set.cargoClassesIncluded, class) then included = true end
	end
	return included and not excluded
end

function ai.models(mode, cargo, slice, deadline)
	local wanted = api.type.enum and api.type.enum.TransportMode and api.type.enum.TransportMode[mode]
	if wanted == nil then error("no transport mode " .. tostring(mode), 0) end
	local classes = cargo and cargoClasses(cargo)
	if cargo and classes == nil then error("no cargo " .. tostring(cargo), 0) end
	local year = api.engine.util.getYear and api.engine.util.getYear() or 0
	local catalog = slice and slice.catalog
	if not catalog or catalog.year ~= year then
		catalog = { year = year, names = {}, nextModel = 1, out = {} }
		api.res.modelRep.forEachModelWithMetadata("transportVehicle", function(name)
			catalog.names[#catalog.names + 1] = name
		end)
		if slice then
			slice.catalog = catalog
			if clock() >= deadline then return nil end
		end
	end
	local out = catalog.out
	for i = catalog.nextModel, #catalog.names do
		if #out >= ai.MAX_MODELS then break end
		local name = catalog.names[i]
		local ok, entry = pcall(function()
			-- A purchase uses this exact ResName. Truncating a long mod
			-- path could name another vehicle or split a UTF-8 character.
			if type(name) ~= "string" or #name == 0 or #name > 128
					or name:find("%c") or name:find("\194[\128-\159]") then return nil end
			local model = api.res.modelRep.get(api.res.modelRep.find(name))
			local meta = model.metadata
			local tv = meta.transportVehicle
			local fits = false
			for _, m in ipairs(tv.transportModes or {}) do if m == wanted then fits = true end end
			if not fits then return nil end
			local available = meta.availability
			if available and ((available.yearFrom or 0) > year
					or ((available.yearTo or 0) ~= 0 and available.yearTo <= year)) then
				return nil
			end
			-- Its capacity: every compartment's first load, or with a cargo,
			-- each compartment's best load that takes it.
			local capacity = 0
			for _, compartment in ipairs(tv.compartments or {}) do
				local best = 0
				for k, config in ipairs(compartment.loadConfigs or {}) do
					local entry = config.cargoEntry
					local n = (entry and entry.capacity) or 0
					if cargo then
						if takes(entry and entry.cargoTypeSet, cargo, classes) and n > best then best = n end
					elseif k == 1 then
						best = n
					end
				end
				capacity = capacity + best
			end
			if cargo and capacity == 0 then return nil end
			-- TF3 keeps a road or rail vehicle's speed, weight and engines in
			-- `landVehicle`, its length in `extent`, as the game's vehicle
			-- store reads them (line_vehicle_mgmt/vehicle_store_util.tl).
			local land = meta.landVehicle or meta.roadVehicle or meta.railVehicle or meta.waterVehicle
				or meta.airVehicle
			local speed = land and land.topSpeed or 0
			local power, tractive, weight, length, electric = 0, 0, 0, 0, false
			pcall(function()
				local engine = meta.landVehicle.engines[1]
				if engine then
					power, tractive = engine.power or 0, engine.tractiveEffort or 0
					-- Engine type 2 is electric, as the game's trams and the
					-- C 6/8 have it (build 40425; 1 steam, 3 combustion, 0
					-- none): it runs only under catenary.
					electric = engine.type == 2
				end
			end)
			pcall(function() weight = (meta.landVehicle.weightEmpty or 0) / 1000 end)
			pcall(function() length = (meta.extent.bbMax.x - meta.extent.bbMin.x) * 10 end)
			-- Keep a malformed model from invalidating the entire answer.
			-- Explicit zero upkeep is valid. An absent price is not a gift.
			local price = meta.cost and meta.cost.price
			local running = meta.maintenance and meta.maintenance.runningCosts
			if type(price) ~= "number" or not (price >= 0.5 and price < 2^53)
					or type(running) ~= "number" or not (running >= 0 and running < 2^53) then return nil end
			local entry = {
				model = name, price = whole(price), running = whole(running),
				capacity = whole(capacity), speed = whole(speed * 3.6),
				lifespan = whole(meta.maintenance.lifespan or 0),
				power = whole(power), tractive = whole(tractive), weight = whole(weight), length = whole(length),
				electric = electric,
			}
			if not (entry.speed > 0) then return nil end
			for key, value in pairs(entry) do
				if type(value) == "number" and key ~= "price" and key ~= "running"
						and not (value >= 0 and value <= 4294967295) then return nil end
			end
			return entry
		end)
		if ok and entry then out[#out + 1] = entry end
		catalog.nextModel = i + 1
		if deadline and clock() >= deadline then return nil end
	end
	table.sort(out, function(a, b) return a.model < b.model end)
	return { Models = out }
end

-- The world's industries: where each stands, the cargo it takes, and what
-- it made over the last year and could make (the game's own industry
-- window reads the same, gui/main/cargo_react_util.tl). 94 on the big
-- fixture in 1 ms (2026-10-29).
ai.MAX_INDUSTRIES = 160
-- What other companies have at each of `industries` (bridge 37): their
-- station groups held by a construction within INDUSTRY_REACH of it, and
-- their cargo lines that stop at its own station group (`own`), each once.
-- A cargo line has room for a cargo other than passengers (its first
-- vehicle's capacities past the first entry). `me` is the asking company's
-- entity.
ai.INDUSTRY_REACH = 300
local function carriedAt(survey, deadline)
	local industries, me = survey.places, survey.me
	if not survey.groups then
		survey.groups, survey.nextGroup = entitiesOf(api.type.ComponentType.STATION_GROUP), 1
		if deadline and clock() >= deadline then return true end
	end
	local companies = module("companies")
	local reach2 = ai.INDUSTRY_REACH * ai.INDUSTRY_REACH
	for index = survey.nextGroup, #survey.groups do
		local g = survey.groups[index]
		local owner = companies.ownerOf(api, g)
		if owner ~= nil and owner ~= me then
			local group = component(g, "STATION_GROUP")
			local first = group and group.stations and group.stations[1]
			local c
			if first then
				local _, held = constructionOf(first, { "getConstructionEntityForStation",
					"getConstructionEntityForSubconstruction" })
				c = held
			end
			if c then
				local at = origin(c)
				for _, i in ipairs(industries) do
					local dx, dy = at.x - i.at.x, at.y - i.at.y
					if dx * dx + dy * dy <= reach2 then i.out.carried = math.min(i.out.carried + 1, 65535) end
				end
			end
		end
		survey.nextGroup = index + 1
		if deadline and clock() >= deadline then return true end
	end
	if not survey.lines then
		survey.lines, survey.nextLine = others(me), 1
		if deadline and clock() >= deadline then return true end
	end
	local byGroup = survey.byGroup
	for index = survey.nextLine, #survey.lines do
		local l = survey.lines[index]
		local cargo = false
		pcall(function()
			local first = (api.engine.system.transportVehicleSystem.getLineVehicles(l) or {})[1]
			local tv = first and component(first, "TRANSPORT_VEHICLE")
			for k, n in ipairs(tv and tv.config.capacities or {}) do
				if k > 1 and n > 0 then cargo = true end
			end
		end)
		local line = cargo and component(l, "LINE")
		local seen = {}
		for _, s in ipairs(line and line.stops or {}) do
			local i = byGroup[s.stationGroup]
			if i and not seen[i] then
				seen[i] = true
				i.out.carried = math.min(i.out.carried + 1, 65535)
			end
		end
		survey.nextLine = index + 1
		if deadline and clock() >= deadline then return true end
	end
end

local function cargoCount(read, list, id)
	if type(read) ~= "function" then return nil end
	local ok, count = pcall(read, list, id)
	if ok and type(count) == "number" and count >= 0 and count <= 4294967295 then return whole(count) end
end

-- The cargo lifetime window adjusts the target by year. Keep only
-- scalar results for this survey, including unavailable cargo types.
local function deliveryTime(survey, stock, id)
	local times = survey.deliveryTimes
	if times[id] == nil then
		local ok, n = pcall(stock.getAdjustedDeliveryTime, id)
		times[id] = ok and type(n) == "number" and n > 0 and n <= 4294967295 and n % 1 == 0 and n or false
	end
	return times[id] or nil
end

-- The industry window groups stocks by direction and cargo. A mixed
-- stock cannot be credited in full to every type it might contain.
local function outputStocks(stock, list)
	local kind = api.type["enum"].StockListType.OutputStock
	local counts = {}
	for _, group in ipairs(stock.getStockGroupsByTypeAndCargoTypes(list, true, false, false)) do
		local types, n = group[3], group[4]
		if group[1] == kind and #types == 1 and n >= 0 then
			counts[types[1]] = math.min((counts[types[1]] or 0) + whole(n), 4294967295)
		end
	end
	return counts
end

-- The industry list, nearby stations and public lines can each span
-- several frames. Keep the first view's canonical ids and plain values.
local function industrySurvey(registry, seat, roster)
	local reg = type(registry) == "function" and registry() or registry
	local c = roster and companyOf(roster, seat)
	return { entities = entitiesOf(api.type.ComponentType.INDUSTRY), nextStock = 1,
		groupId = module("registry").byEntity(reg, "groups"), me = c and c.entity,
		out = {}, places = {}, byGroup = {}, deliveryTimes = {} }
end

function ai.industries(registry, seat, roster, slice, deadline)
	local survey = slice and slice.survey or industrySurvey(registry, seat, roster)
	if slice and not slice.survey then
		slice.survey = survey
		if clock() >= deadline then return nil end
	end
	local stock = api.engine.util.stock
	local out, places = survey.out, survey.places
	for index = survey.nextStock, #survey.entities do
		local e = survey.entities[index]
		if #out >= ai.MAX_INDUSTRIES then break end
		pcall(function()
			local industry = component(e, "INDUSTRY")
			local c = industry and component(industry.construction, "CONSTRUCTION")
			if not (c and c.transf) then return end
			local io = stock.getInputsOutputsFromRules(industry.stockList)
			local inputs, outputs, room = {}, {}, {}
			local list = industry.stockList
			for _, id in ipairs(io[1] or {}) do
				if #inputs >= 8 then break end
				inputs[#inputs + 1] = text(api.res.cargoTypeRep.getName(id), 128)
				local most = cargoCount(stock.getCargoMaxConsumptionPerYear, list, id)
				local used = cargoCount(stock.getCargoConsumedPerYear, list, id)
				if most and used then room[#room + 1] = math.max(0, most - used) end
			end
			if #room ~= #inputs then room = {} end
			local counted, stocks = false, nil
			if io[2] and #io[2] > 0 then counted, stocks = pcall(outputStocks, stock, list) end
			for _, id in ipairs(io[2] or {}) do
				if #outputs < 8 then
					outputs[#outputs + 1] = {
						cargo = text(api.res.cargoTypeRep.getName(id), 128),
						index = id,
						shipped = cargoCount(stock.getCargoTypeShippedPerYear, list, id),
						stock = counted and (stocks[id] or 0) or nil,
						delivery_seconds = deliveryTime(survey, stock, id),
						per_year = whole(math.max(stock.getCargoProducedPerYear(industry.stockList, id) or 0, 0)),
						most = whole(math.max(stock.getCargoMaxProductionPerYear(industry.stockList, id) or 0, 0)),
					}
				end
			end
			-- Its own station, where a line loads and unloads its cargo.
			local station, terminals, ownGroup = nil, 0, nil
			local first = c.stations and c.stations[1]
			if first then
				local okg, group = pcall(api.engine.system.stationGroupSystem.getStationGroup, first)
				station = okg and survey.groupId[group] or nil
				if okg and type(group) == "number" and group >= 0 then ownGroup = group end
				local s = component(first, "STATION")
				terminals = math.min(#((s and s.terminals) or {}), 255)
			end
			local ok, name = pcall(api.engine.util.getEntityName, e)
			-- On water, as fishing grounds stand: no road or rail reaches it.
			local at = origin(c)
			local wet = false
			pcall(function() wet = api.engine.terrain.isOnWater(api.type.Vec2f.new(at.x, at.y)) == true end)
			-- What was carried away from it over the last year, by anyone.
			local shipped = 0
			pcall(function()
				shipped = math.max(0, math.min(whole(stock.getCargoShippedPerYear(industry.stockList) or 0), 4294967295))
			end)
			out[#out + 1] = { name = text(ok and name or "", 48), pos = pos(at), station = station,
				terminals = terminals, inputs = inputs, input_room = room, outputs = outputs,
				stock_list = type(list) == "number" and list >= 0 and list <= 4294967295 and list % 1 == 0 and list or nil,
				water = wet, carried = 0, shipped = shipped }
			places[#places + 1] = { out = out[#out], at = at }
			if ownGroup then survey.byGroup[ownGroup] = places[#places] end
		end)
		survey.nextStock = index + 1
		if deadline and clock() >= deadline then return nil end
	end
	local ok, more = pcall(carriedAt, survey, deadline)
	if ok and more then return nil end
	return { Industries = out }
end

-- Whether a truck or bus can drive between the streets by two places:
-- the game's pathfinder from the street nodes within 200 m of one to those
-- of the other. Street nodes only: about half of the network nodes by an
-- industry are its own (2026-10-30, 30 of 58 by a farm), from which no
-- truck path starts.
ai.ROUTE_REACH = 200
local function roadSurvey(from, to, mode)
	local octree, Vec2f = api.engine.util.octree, api.type.Vec2f
	local streets = api.engine.system.streetSystem
	-- All lanes on the same entity have the same street membership.
	-- Keep every node index for pathfinding but query membership once
	-- across both ends, including negative results. Never cache a
	-- native node or a street decision between questions.
	local start, member = clock(), {}
	local function near(p)
		local nodes = octree.findTransportNetworkNodesInCircle(Vec2f.new(p.x, p.y), ai.ROUTE_REACH) or {}
		local some = {}
		for i = 1, #nodes do
			if #some >= 8 then break end
			local node = nodes[i]
			local entity = node.entity
			if entity ~= nil and member[entity] == nil then
				local ok, segments = pcall(streets.getNodeStreetSegments, entity)
				member[entity] = ok and segments ~= nil and #segments > 0
			end
			if member[entity] then some[#some + 1] = node end
		end
		return some
	end
	local a, b = near(from), near(to)
	local found = clock()
	local path = #a > 0 and #b > 0 and api.engine.util.pathfinding.findPathNodeToNode(a, b, { mode }) or {}
	costs.pathPeak = math.max(costs.pathPeak, clock() - found)
	costs.nodesPeak = math.max(costs.nodesPeak, found - start)
	-- Keep only plain numbers across frames. Read each network once,
	-- even when several of its edges form part of the same route.
	local byEntity, networks = {}, {}
	for i = 1, #path do
		local edge = path[i][1]
		local id = edge.entity
		local group = byEntity[id]
		if not group then
			group = { id = id }
			byEntity[id] = group
			networks[#networks + 1] = group
		end
		group[#group+1] = edge.index + 1
	end
	return { networks = networks, edges = #path, nextNetwork = 1, length = 0 }
end

function ai.route(from, to, mode, slice, deadline)
	local survey = slice and slice.survey or roadSurvey(from, to, mode)
	if slice and not slice.survey then
		slice.survey = survey
		if clock() >= deadline then return nil end
	end
	for i = survey.nextNetwork, #survey.networks do
		local group = survey.networks[i]
		local network = component(group.id, "TRANSPORT_NETWORK")
		-- A demolished or unreadable edge must never turn a detour
		-- into an attractive short route. Ask again on a later survey.
		for _, index in ipairs(group) do
			local edge = network and network.edges and network.edges[index]
			local length = edge and edge.geometry and edge.geometry.length
			if type(length) ~= "number" or not (length >= 0 and length < math.huge) then
				return { Route = { connected = false, edges = 0, length = 0 } }
			end
			survey.length = survey.length + length
		end
		survey.nextNetwork = i+1
		if deadline and clock() >= deadline then return nil end
	end
	return { Route = { connected = survey.edges > 0 and survey.length > 0,
		edges = survey.edges, length = whole(survey.length) } }
end

-- The game's verdict on `action`, built as `seat`'s company would.
-- The last verdict's parts, for the cost log: making its proposal (and
-- apply's own parts of that) and the game's verdict on it.
ai.lastVerdict = nil

-- The networks' nodes the verdicts share, read whole at most once a while
-- (tpf3mp/apply.lua, `nodeCache`), and when.
ai.NODE_CACHE_FOR = 5
local nodeCache, nodeCacheAt = {}, nil

function ai.verdict(seat, action, roster)
	local c = companyOf(roster, seat)
	local apply = module("apply")
	local t0 = clock()
	if nodeCacheAt == nil or t0 - nodeCacheAt >= ai.NODE_CACHE_FOR then
		nodeCache, nodeCacheAt = {}, t0
	end
	local proposal, context = apply.proposalOf(action, { company = c and c.entity, roster = roster,
		nodeCache = nodeCache, aiVerdict = true })
	local t1 = clock()
	local made = { make = t1 - t0, parts = apply.costText and apply.costText(apply.lastCost) or "" }
	ai.lastVerdict = made
	if proposal == nil then
		return { Verdict = { ok = false, cost = 0, messages = { text(context, 160) }, collisions = 0 } }
	end
	local data = api.engine.util.proposal.makeProposalData(proposal, context)
	made.game = clock() - t1
	local state = data and data.errorState
	local messages = {}
	for _, m in ipairs(state and state.messages or {}) do
		if #messages < ai.MAX_MESSAGES then messages[#messages + 1] = text(m, 160) end
	end
	for _, m in ipairs(state and state.warnings or {}) do
		if #messages < ai.MAX_MESSAGES then messages[#messages + 1] = text("warning: " .. tostring(m), 160) end
	end
	-- What it collides with that stands: an entity of the world's, not one
	-- the proposal makes (a negative id). A depot's own street, split for its
	-- entrance, is always among the proposal's (2026-10-30, the fixture's
	-- towns: "Collision" said of every depot, built all the same, critical
	-- for none); another street, a track or an industry it reaches is not.
	local collisions = 0
	pcall(function()
		for _, e in ipairs(data.collisionInfo.collisionEntities or {}) do
			local ok, entity = pcall(function() return e.entity end)
			if not ok or entity == nil then entity = e end
			if type(entity) ~= "number" or entity >= 0 then collisions = collisions + 1 end
		end
	end)
	return { Verdict = {
		ok = not (state and state.critical) and data ~= nil,
		cost = whole(data and data.costs or 0),
		messages = messages,
		collisions = math.min(collisions, 65535),
	} }
end

-- The answer to one question, or an error.
function ai.answer(ask, roster, registry)
	local q = ask.question
	if q == "Company" then return ai.company(ask.seat, roster, registry) end
	if q == "Towns" then return ai.towns(registry, ask.seat, roster) end
	if type(q) == "table" and q.Streets then return ai.streets(q.Streets.at, q.Streets.radius) end
	if type(q) == "table" and q.Models then return ai.models(q.Models.mode, q.Models.cargo) end
	if q == "Industries" then return ai.industries(registry, ask.seat, roster) end
	if type(q) == "table" and q.Route then return ai.route(q.Route.from, q.Route.to, api.type.enum.TransportMode.TRUCK) end
	if type(q) == "table" and q.BusRoute then return ai.route(q.BusRoute.from, q.BusRoute.to, api.type.enum.TransportMode.BUS) end
	if type(q) == "table" and q.Land then return ai.land(q.Land.at, q.Land.cells, q.Land.step) end
	if type(q) == "table" and q.RailPath then
		local c = companyOf(roster, ask.seat)
		local ok, matches = pcall(module("apply").aiRailPath, q.RailPath, c and c.entity)
		return { RailPath = ok and matches or "Unknown" }
	end
	if type(q) == "table" and q.Verdict then return ai.verdict(ask.seat, q.Verdict, roster) end
	error("a question of no kind", 0)
end

-- What the answers cost the driving game, by kind of question, and its
-- slowest frame of them, logged once a minute while it answers: for the
-- driver's frame budget (docs/AI_PLAYERS.md, "The driver"), never for the
-- world. os.clock is the elapsed time on Windows.
ai.COSTS_EVERY = 60
local function newCosts(now)
	return { kinds = {}, order = {}, frames = 0, slowest = 0, since = now,
		surveys = 0, over = 0, surveyPeak = 0, surveyKind = "-",
		rosterPeak = 0, replyPeak = 0, lateReplies = 0, nodesPeak = 0, pathPeak = 0 }
end
costs = newCosts()

local function kindOf(ask)
	local q = type(ask) == "table" and ask.question
	if type(q) == "string" then return q end
	if type(q) == "table" then return tostring((next(q))) end
	return "?"
end

local function spent(kind, seconds, detail)
	local k = costs.kinds[kind]
	if k == nil then
		k = { n = 0, s = 0, max = 0 }
		costs.kinds[kind] = k
		costs.order[#costs.order + 1] = kind
	end
	k.n, k.s = k.n + 1, k.s + seconds
	if seconds > k.max then k.max, k.detail = seconds, detail end
end

local function report(link, now)
	if costs.since == nil then costs.since = now return end
	if now - costs.since < ai.COSTS_EVERY or costs.frames == 0 then return end
	local parts = {}
	for _, kind in ipairs(costs.order) do
		local k = costs.kinds[kind]
		parts[#parts + 1] = string.format("%s %d (mean %.1f ms, slowest %.1f ms%s)", kind, k.n,
			k.s * 1000 / k.n, k.max * 1000, k.detail and ("; " .. k.detail) or "")
	end
	if type(link.log) == "function" then
		pcall(link.log, link, string.format("ai: answers in %.0f s: %s; %d frame(s) answered, the slowest %.1f ms; "
			.. "survey frames %d, over budget %d, peak %.2f ms ending in %s; "
			.. "roster peak %.2f ms, reply peak %.2f ms, over while sending %d; "
			.. "road nodes peak %.2f ms, pathfinder peak %.2f ms",
			now - costs.since, table.concat(parts, ", "), costs.frames, costs.slowest * 1000,
			costs.surveys, costs.over, costs.surveyPeak * 1000, costs.surveyKind,
			costs.rosterPeak * 1000, costs.replyPeak * 1000, costs.lateReplies,
			costs.nodesPeak * 1000, costs.pathPeak * 1000))
	end
	costs = newCosts(now)
end

-- The native reader checks and copies every field. Split a large reply
-- into balanced slices of the plain tables the survey already made.
-- Never re-read the world or release a partial answer to the agent.
local pageSizes = { Towns = 20, Industries = 20, Streets = 48 }
local function pageCount(answer)
	local c = answer.Company
	if c then
		return math.ceil(math.max(#c.vehicles / 96, #c.stations / 18, #c.lines / 24, #c.depots / 24))
	end
	local k, rows = next(answer)
	if pageSizes[k] then return math.ceil(#rows / pageSizes[k]) end
	return 1
end

local function pageOf(answer, index, count)
	local function slice(rows)
		local part = {}
		local first = math.floor(#rows * (index - 1) / count)
		for j = first + 1, math.floor(#rows * index / count) do part[j-first] = rows[j] end
		return part
	end
	if answer.Company then
		local c = {}
		for k, v in pairs(answer.Company) do c[k] = v end
		c.vehicles, c.stations = slice(c.vehicles), slice(c.stations)
		c.lines, c.depots = slice(c.lines), slice(c.depots)
		return { Company = c }
	end
	local k, rows = next(answer)
	return { [k] = slice(rows) }
end

-- Answers the questions waiting, while the frame's budget lasts. `link` is
-- the hook's (tpf3mp/bridge.lua). The GUI supplies room.state for both
-- roster and registry. Tests may supply those separately.
-- The roster is the game script's whole
-- one (tpf3mp/companies.lua): the GUI's own copy keeps only the player's
-- company's loan offers.
-- The least time between two verdicts, in seconds, and a verdict alone in
-- its frame: each holds the driving game's frame for the game's own
-- verdict (about 8 ms, 2026-10-30), so several AIs' verdicts at once are
-- spread over frames rather than stacked in a row. A verdict waiting holds
-- the questions behind it, in their order.
ai.VERDICT_GAP = 0.25
local heldAsk, heldLink, lastVerdictAt, pending

function ai.serve(link, room, budget)
	if not (link and link.aiAsk) then return 0 end
	local timer = link.native and link.native.aiClock
	if type(timer) ~= "function" then timer = luaClock end
	if timer ~= clock then
		-- Do not compare timestamps from two different clocks.
		clock, lastVerdictAt, nodeCacheAt, costs = timer, nil, nil, newCosts()
	end
	local t0 = clock()
	local served, worked = 0, false
	local surveyKind
	-- A status refresh can have read the full ledger earlier in this
	-- same step. No native state is kept for the next step.
	local snapshot = room and room.snapshot
	-- A verdict can be waiting for its own frame even with no survey
	-- in progress. Never answer the old link's request on a new one.
	if heldLink and heldLink ~= link then heldAsk, heldLink, pending = nil, nil, nil end
	-- Do not start another item right at the limit. The current native
	-- read and sending the reply can still take a fraction of a ms.
	-- Keep measuring the whole frame against the original budget.
	local seconds = (budget or ai.BUDGET_MS) / 1000
	local limit = t0 + seconds
	-- Large live fleets took up to 0.62 ms to hand off a page.
	local deadline = limit - math.min(0.00065, seconds * 0.45)
	while clock() < deadline do
		local ask = heldAsk or link:aiAsk()
		heldAsk, heldLink = nil, nil
		if ask == nil then break end
		local q = ask.question
		local isVerdict = type(q) == "table" and q.Verdict ~= nil
		-- A loop check reads up to five local node sets. Give each side
		-- a frame to itself, without consuming the game's verdict quota.
		local isPath = type(q) == "table" and q.RailPath ~= nil
		-- The pathfinder and GAME_SCRIPT each require an indivisible
		-- engine call. Never start one on the tail of another answer.
		local road = type(q) == "table" and (q.Route or q.BusRoute)
		local needsOwner = q == "Company" or q == "Towns" or q == "Industries" or isVerdict or isPath
		local fresh = needsOwner and not pending and not snapshot and room and room.state
		if ((isVerdict or isPath or road or fresh) and served > 0)
			or (isVerdict and lastVerdictAt and clock() - lastVerdictAt < ai.VERDICT_GAP) then
			heldAsk, heldLink = ask, link
			break
		end
		local t1, ok, answer = clock()
		-- Reading the full company ledger is only necessary for
		-- questions about a specific owner.
		local roster, registry
		if needsOwner and not pending and room then
			if room.state then
				snapshot = snapshot or room.state()
				roster = snapshot and snapshot.companies
				registry = snapshot and snapshot.registry
			else
				roster, registry = room.roster, room.registry
				if type(roster) == "function" then roster = roster() end
			end
			if not isVerdict then costs.rosterPeak = math.max(costs.rosterPeak, clock() - t1) end
		end
		ai.lastVerdict, worked = nil, true
		-- Verdicts are indivisible and always have their own frame.
		surveyKind = not isVerdict and kindOf(ask)
		local elapsed = 0
		local models = type(q) == "table" and q.Models
		local land = type(q) == "table" and q.Land
		local streets = type(q) == "table" and q.Streets
		local sendingMore = pending and pending.reply
		if sendingMore then
			ok, answer = true, pending.reply
		elseif q == "Company" or q == "Towns" or q == "Industries" or models or land or streets or road then
			pending = pending or { elapsed = 0 }
			if models then
				ok, answer = pcall(ai.models, models.mode, models.cargo, pending, deadline)
			elseif land then
				ok, answer = pcall(ai.land, land.at, land.cells, land.step, pending, deadline)
			elseif streets then
				ok, answer = pcall(ai.streets, streets.at, streets.radius, pending, deadline)
			elseif road then
				local modes = api.type.enum.TransportMode
				ok, answer = pcall(ai.route, road.from, road.to, q.Route and modes.TRUCK or modes.BUS, pending, deadline)
			elseif q == "Company" then
				ok, answer = pcall(ai.company, ask.seat, roster, registry, pending, deadline)
			elseif q == "Industries" then
				ok, answer = pcall(ai.industries, registry, ask.seat, roster, pending, deadline)
			else
				ok, answer = pcall(ai.towns, registry, ask.seat, roster, pending, deadline)
			end
			if ok and answer == nil then
				pending.elapsed = pending.elapsed + (clock() - t1)
				heldAsk, heldLink = ask, link
				break
			end
			elapsed = pending.elapsed
			pending = nil
		else
			ok, answer = pcall(ai.answer, ask, roster, registry)
		end
		if not sendingMore then
			local v = ai.lastVerdict
			spent(surveyKind or "Verdict", elapsed + (clock() - t1), v and string.format("its proposal %.1f ms%s, the game's verdict %.1f ms",
				v.make * 1000, v.parts ~= "" and (" [" .. v.parts .. "]") or "", (v.game or 0) * 1000))
		end
		local sending = clock()
		local paged = false
		if ok and type(answer) == "table" then
			if not pending and link.native and type(link.native.aiPage) == "function" then
				local n = pageCount(answer)
				if n > 1 then pending = { reply = answer, index = 1, count = n } end
			end
			if pending then
				paged = true
				local i, n = pending.index, pending.count
				if link:aiAnswer(ask.id, true, pageOf(answer, i, n), i, n) and i < n then
					pending.index = i + 1
				else
					pending = nil
				end
			else
				link:aiAnswer(ask.id, true, answer)
			end
		else
			link:aiAnswer(ask.id, false, text(answer, 250))
		end
		if not isVerdict then
			local sent = clock()
			costs.replyPeak = math.max(costs.replyPeak, sent - sending)
			if sending <= limit and sent > limit then costs.lateReplies = costs.lateReplies + 1 end
		end
		if pending then
			heldAsk, heldLink = ask, link
			break
		end
		served = served + 1
		if isVerdict then lastVerdictAt = clock() end
		if paged or isVerdict or isPath then break end
	end
	local now = clock()
	if worked then
		costs.frames = costs.frames + 1
		local elapsed = now - t0
		if elapsed > costs.slowest then costs.slowest = elapsed end
		if surveyKind then
			costs.surveys = costs.surveys + 1
			if now > limit then costs.over = costs.over + 1 end
			if elapsed > costs.surveyPeak then
				costs.surveyPeak, costs.surveyKind = elapsed, surveyKind
			end
		end
	end
	report(link, now)
	return served
end

return ai
