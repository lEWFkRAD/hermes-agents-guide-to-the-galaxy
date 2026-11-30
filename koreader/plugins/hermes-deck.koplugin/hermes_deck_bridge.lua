-- Lightweight bridge liveness probe shared by Hermes Deck.
-- Uses LuaSocket directly with short timeouts so the UI never shells out to curl.

local http = require("socket.http")
local ltn12 = require("ltn12")

local M = {}

function M.read_config()
    local stored = {}
    if G_reader_settings then
        local ok, s = pcall(function() return G_reader_settings:readSetting("notebook") end)
        if ok and type(s) == "table" then
            stored = s
        end
    end
    return {
        base = stored.base or "",
        lan_base = stored.lan_base or "",
        key = stored.key or "",
    }
end

local function probe_url(base, key, timeout)
    if not base or base == "" then return false end
    local prev_timeout = http.TIMEOUT
    http.TIMEOUT = timeout or 2
    local sink_buf = {}
    local headers = { ["accept"] = "application/json" }
    if key and key ~= "" then
        headers["x-diary-remote-key"] = key
    end
    local ok, code = http.request{
        url = base:gsub("/+$", "") .. "/api/config",
        method = "GET",
        headers = headers,
        sink = ltn12.sink.table(sink_buf),
    }
    http.TIMEOUT = prev_timeout
    local numeric = tonumber(code)
    -- Any valid HTTP status from the bridge confirms it is reachable.
    if ok and numeric and numeric > 0 then
        return true, numeric
    end
    return false, tostring(code or "unreachable")
end

function M.probe(cfg, timeout)
    cfg = cfg or M.read_config()
    local candidates = {}
    if cfg.base and cfg.base ~= "" then
        candidates[#candidates + 1] = cfg.base
    end
    if cfg.lan_base and cfg.lan_base ~= "" and cfg.lan_base ~= cfg.base then
        candidates[#candidates + 1] = cfg.lan_base
    end
    if #candidates == 0 then
        return nil, "not configured"
    end
    local last_err = "unreachable"
    for _, url in ipairs(candidates) do
        local up, info = probe_url(url, cfg.key, timeout or 2)
        if up then
            return url, info
        end
        last_err = info
    end
    return nil, last_err
end

return M
