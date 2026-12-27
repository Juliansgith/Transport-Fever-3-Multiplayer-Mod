-- Read only. Use console.ps1 -File in a paused local rig, build 40464.
-- A call is a station group, not a town name. Only count passenger
-- connections between operating lines without reported issues.
local ok, issue = pcall(function()
    local e, k = api.engine, api.type.ComponentType
    local u, s = e.util, e.system
    local t = e.getComponent(u.getWorld(), k.GAME_TIME).gameTime
    local m, f = api.util.getDefaultMonthDuration(), u.finance
    local script = s.gameScriptSystem.getEntityForGameScript('tpf3mp_1::/tpf3mp_sim/tpf3mp_sim.gs')
    local r = e.getComponent(script, k.GAME_SCRIPT).state.companies
    print('@@clock', t, m, u.getYear())
    local count = 0
    for _, c in ipairs(r.list) do
        local debt, payment = 0, 0
        for _, b in ipairs(r.loans) do
            if b.company == c.id then
                debt, payment = debt + b.remaining, payment + (b.payment or 0)
            end
        end
        local lines = s.lineSystem.getLinesForPlayer(c.entity)
        print('@@firm', c.id, c.name, f.getPlayersBalance(c.entity),
            e.getComponent(c.entity, k.ACCOUNT).loan, debt, payment, #lines)
        -- The company journal includes infrastructure and vehicles
        -- outside active lines. Use the same trailing year throughout.
        local a = math.max(0, t - 12*m)
        local function total(kind)
            return f.calculateBalance({c.entity}, a, t, true, kind)
        end
        local net, running, facilities, income, maintenance = total(), total(0), total(1), total(2), total(3)
        assert(net == running + facilities + income + maintenance, 'company journal differs')
        print('@@operations', c.id, net, running, facilities, income, maintenance)
        for _, l in ipairs(lines) do
            local x, y = 0, 0
            local fleet = s.transportVehicleSystem.getLineVehicles(l)
            local q = u.line.getMaxFrequency(l)
            for _, b in ipairs(u.line.getLineCapacityUsages(l, false)) do
                x, y = x + b.used, y + b.capacity
            end
            local calls = {}
            for _, stop in ipairs(e.getComponent(l, k.LINE).stops) do
                calls[#calls+1] = assert(stop.stationGroup)
            end
            local mode = 'empty'
            if #fleet > 0 then
                local v = e.getComponent(fleet[1], k.TRANSPORT_VEHICLE)
                mode = (v.config.capacities[1] or 0) > 0 and 'passengers' or 'cargo'
            end
            print('@@calls', c.id, l, mode, table.concat(calls, ','))
            print('@@line', c.id, l, e.getComponent(l, k.NAME).name, #fleet,
                f.calculateBalance({l}, a, t, true), f.calculateBalance({l}, a, t, true, 2),
                x, y, q > 0 and #fleet/q or 0, #u.line.getLineIssues(l, false))
            count = count + 1
        end
    end
    print('@@lines', count)
end)
if not ok then print('@@issue', issue) end
