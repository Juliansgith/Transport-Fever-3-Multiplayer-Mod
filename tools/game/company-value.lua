-- Read only. Use console.ps1 -File on a paused local rig, build 40464.
-- The headquarters helper has no player argument. Compare it with the
-- active company's asset sum before using that sum to compare AI seats.
local ok, issue = pcall(function()
    local e, k = api.engine, api.type.ComponentType
    local u = e.util
    local script = e.system.gameScriptSystem.getEntityForGameScript('tpf3mp_1::/tpf3mp_sim/tpf3mp_sim.gs')
    local roster = e.getComponent(script, k.GAME_SCRIPT).state.companies
    local ledgers = {}
    for _, c in ipairs(roster.list) do
        assert(c.entity and not ledgers[c.entity], 'ambiguous company')
        ledgers[c.entity] = {vehicles=0, fleet=0, buildings=0, works=0}
    end
    for _, kind in ipairs({k.CONSTRUCTION, k.TRANSPORT_VEHICLE}) do
        for _, v in ipairs(e.getEntitiesWithComponent(kind)) do
            local owner = e.getComponent(v, k.PLAYER_OWNED)
            local a = owner and ledgers[owner.player]
            if a then
                if kind == k.CONSTRUCTION then
                    local cost = assert(e.getComponent(v, k.BUILD_COST), 'missing construction cost')
                    a.buildings = a.buildings + 1
                    a.works = a.works + cost.buildCost
                else
                    a.vehicles = a.vehicles + 1
                    a.fleet = a.fleet + u.vehicle.getDepreciatedValue(v)
                end
            end
        end
    end
    local h, player = u.headquarters.getCompaniesValue(), u.getPlayer()
    local active = assert(ledgers[player], 'no active company')
    assert(h.totalAssets == active.works + active.fleet, 'active assets differ')
    local t = e.getComponent(u.getWorld(), k.GAME_TIME).gameTime
    print('@@time', t, api.util.getDefaultMonthDuration(), u.getYear())
    for _, c in ipairs(roster.list) do
        local a = ledgers[c.entity]
        local balance = u.finance.getPlayersBalance(c.entity)
        local debt = e.getComponent(c.entity, k.ACCOUNT).loan
        if c.entity == player then
            assert(h.debt == debt and h.balance == balance, 'active accounts differ')
            print('@@reference', c.id, h.totalAssets, h.balance, h.debt)
        end
        print('@@assets', c.id, balance, debt, a.vehicles, a.fleet, a.buildings, a.works, balance + a.works + a.fleet - debt)
    end
    print('@@complete', #roster.list)
end)
if not ok then print('@@issue', issue) end
