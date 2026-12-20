-- Shared by the room picker and the hook's built-in Save Game guard.
-- Keep it self-contained. The pause menu runs in a separate Lua state.
local savefiles = {}

-- Whether the save `name` is one of the hook's own copies of a room's world
-- (docs/HOOKS.md, "The room's world"), which it removes once their game
-- ends: never a world to start a room from.
local function plainUint(value, maximum)
	return value ~= nil and value:match("^%d+$") ~= nil
		and (value == "0" or value:sub(1, 1) ~= "0")
		and (#value < #maximum or (#value == #maximum and value <= maximum))
end
local function hookCopy(name)
	if type(name) ~= "string" then return false end
	local pid = name:match("^tpf3mp_room_(%d+)$")
	if pid then return pid ~= "0" and plainUint(pid, "4294967295") and pid end
	local owner, event = name:match("^tpf3mp_(%d+)_(%d+)$")
	return owner ~= "0" and plainUint(owner, "4294967295")
		and plainUint(event, "18446744073709551615") and owner
end

-- Filtering before grouping keeps an internal copy from displacing the
-- player's save in either the room picker or the manual Save Game page.
function savefiles.visible(saves)
	local visible = {}
	for _, info in ipairs(saves) do
		if not hookCopy(info.saveName) then visible[#visible + 1] = info end
	end
	return visible
end

-- The game suggests the name of the loaded file. Accepting it after a
-- room transfer would put a manual save under a name the hook cleans up.
-- Keep explicit room saves (quick=true) and the map editor untouched.
-- The HUD and game bar see different tables. Guard each function that
-- exists in this state, including functions the game rebinds later.
local prepared = setmetatable({}, { __mode = "k" })
local function wrap(module, key, make)
	local original = module and module[key]
	-- Game bindings are callable tables, unlike the usual Lua functions.
	if not original or prepared[original] then return end
	local guarded = make(original)
	module[key] = guarded
	prepared[guarded] = true
end
function savefiles.protectSaves(link, game, app)
	wrap(game, "getDefaultSavegameId", function(default)
		return function(...)
			local name = default(...)
			local pid = hookCopy(name)
			if pid and link:room() then return "Multiplayer " .. pid end
			return name
		end
	end)
	wrap(app, "findAllSavegames", function(find)
		return function(...)
			if not link:room() then return find(...) end
			return savefiles.visible(find(...))
		end
	end)
	wrap(app, "saveGame", function(save)
		return function(name, ...)
			local _, editor, quick = ...
			if not editor and not quick and hookCopy(name) and link:room() then
				link:notify("Choose another save name. This one is reserved.")
				return
			end
			return save(name, ...)
		end
	end)
end

return savefiles
