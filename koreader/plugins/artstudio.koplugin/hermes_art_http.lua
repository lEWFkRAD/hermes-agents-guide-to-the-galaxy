-- HTTP client for Hermes Art Studio (KOReader).
-- Shares the same bridge URL/key saved in G_reader_settings["notebook"].

local http = require("socket.http")
local json = require("json")
local ltn12 = require("ltn12")

local M = {}

local B64CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"

function M.b64encode(data)
    if not data or data == "" then return "" end
    local out = {}
    local len = #data
    for i = 1, len, 3 do
        local a = data:byte(i)
        local b = data:byte(i + 1)
        local c = data:byte(i + 2)
        local n = a * 65536 + (b or 0) * 256 + (c or 0)
        local c1 = math.floor(n / 262144) % 64 + 1
        local c2 = math.floor(n / 4096) % 64 + 1
        local chunk = B64CHARS:sub(c1, c1) .. B64CHARS:sub(c2, c2)
        if b then
            local c3 = math.floor(n / 64) % 64 + 1
            chunk = chunk .. B64CHARS:sub(c3, c3)
            if c then
                local c4 = n % 64 + 1
                chunk = chunk .. B64CHARS:sub(c4, c4)
            else
                chunk = chunk .. "="
            end
        else
            chunk = chunk .. "=="
        end
        out[#out + 1] = chunk
    end
    return table.concat(out)
end

function M.load_config()
    local nb = {}
    local art = {}
    if G_reader_settings then
        local ok1, s1 = pcall(function() return G_reader_settings:readSetting("notebook") end)
        if ok1 and type(s1) == "table" then nb = s1 end
        local ok2, s2 = pcall(function() return G_reader_settings:readSetting("artstudio") end)
        if ok2 and type(s2) == "table" then art = s2 end
    end
    return {
        base = nb.base or "",
        lan_base = nb.lan_base or "",
        key = nb.key or "",
        session_id = art.session_id or "",
        brush_index = tonumber(art.brush_index) or 2,
    }
end

function M.save_art_state(cfg)
    if not G_reader_settings or type(cfg) ~= "table" then return end
    pcall(function()
        G_reader_settings:saveSetting("artstudio", {
            session_id = cfg.session_id or "",
            brush_index = cfg.brush_index or 2,
        })
    end)
end

local active_base = nil

function M.reset_active_base()
    active_base = nil
end

local function normalize_base(url)
    if type(url) ~= "string" then return "" end
    return (url:gsub("%s+", ""):gsub("/+$", ""))
end

local function probe_url(base, key, timeout)
    base = normalize_base(base)
    if base == "" then return false end
    local prev = http.TIMEOUT
    http.TIMEOUT = timeout or 3
    local sink_buf = {}
    local headers = { ["accept"] = "application/json" }
    if key and key ~= "" then headers["x-diary-remote-key"] = key end
    local ok, code = http.request{
        url = base .. "/api/config",
        method = "GET",
        headers = headers,
        sink = ltn12.sink.table(sink_buf),
    }
    http.TIMEOUT = prev
    local numeric = tonumber(code)
    return ok and numeric and numeric > 0
end

function M.resolve_base(cfg)
    local primary = normalize_base(cfg and cfg.base)
    local lan = normalize_base(cfg and cfg.lan_base)
    if primary == "" and lan == "" then
        return nil, "Bridge URL not configured. Open Bridge Settings first."
    end
    if active_base and (active_base == primary or active_base == lan) then
        return active_base
    end
    if primary ~= "" and probe_url(primary, cfg.key, 3) then
        active_base = primary
        return active_base
    end
    if lan ~= "" and lan ~= primary and probe_url(lan, cfg.key, 3) then
        active_base = lan
        return active_base
    end
    return primary ~= "" and primary or lan
end

function M.request(cfg, method, path, payload, timeout, accept)
    local base, cfg_err = M.resolve_base(cfg)
    if not base then return nil, nil, cfg_err end
    local prev = http.TIMEOUT
    http.TIMEOUT = timeout or 240
    local parts = {}
    local headers = {
        ["accept"] = accept or "application/json",
    }
    if cfg and cfg.key and cfg.key ~= "" then
        headers["x-diary-remote-key"] = cfg.key
    end
    local source = nil
    if payload ~= nil then
        local encoded = type(payload) == "string" and payload or json.encode(payload)
        headers["content-type"] = "application/json"
        headers["content-length"] = tostring(#encoded)
        source = ltn12.source.string(encoded)
    end
    local ok, code = http.request{
        url = base .. path,
        method = method,
        headers = headers,
        source = source,
        sink = ltn12.sink.table(parts),
    }
    http.TIMEOUT = prev
    if not ok then
        active_base = nil
        return nil, nil, tostring(code or "network error")
    end
    return table.concat(parts), tonumber(code) or code, nil
end

function M.get_state(cfg)
    local body, code, err = M.request(cfg, "GET", "/api/art/state", nil, 10)
    if not body or code ~= 200 then
        return nil, err or ("HTTP " .. tostring(code))
    end
    local ok, data = pcall(json.decode, body)
    if not ok or type(data) ~= "table" or not data.ok then
        return nil, "Invalid Art Studio state"
    end
    return data
end

function M.download_artwork(cfg, dest_path, art_id)
    local path = "/api/art/image"
    if art_id and art_id ~= "" then
        path = path .. "?id=" .. tostring(art_id)
    end
    local body, code, err = M.request(cfg, "GET", path, nil, 30, "image/*")
    if not body or code ~= 200 or #body == 0 then
        return false, err or ("HTTP " .. tostring(code))
    end
    local f, ferr = io.open(dest_path, "wb")
    if not f then
        return false, tostring(ferr)
    end
    f:write(body)
    f:close()
    return true
end

function M.new_canvas(cfg)
    local body, code, err = M.request(cfg, "POST", "/api/art/new", {}, 15)
    if not body or code ~= 200 then
        return nil, err or ("HTTP " .. tostring(code))
    end
    local ok, data = pcall(json.decode, body)
    if not ok or type(data) ~= "table" or not data.ok then
        return nil, "Could not reset Art Studio canvas"
    end
    return data
end

function M.select_artwork(cfg, art_id)
    local body, code, err = M.request(cfg, "POST", "/api/art/select", { id = art_id }, 15)
    if not body or code ~= 200 then
        return nil, err or ("HTTP " .. tostring(code))
    end
    local ok, data = pcall(json.decode, body)
    if not ok or type(data) ~= "table" or not data.ok then
        return nil, (data and data.error) or "Could not select artwork"
    end
    return data.artwork
end

function M.send_art(cfg, payload)
    local req = {}
    for k, v in pairs(payload or {}) do req[k] = v end
    if cfg and cfg.session_id and cfg.session_id ~= "" and not req.sessionId then
        req.sessionId = cfg.session_id
    end
    -- Image generation / editing can take 15-120+ seconds on local GPUs.
    local body, code, err = M.request(cfg, "POST", "/api/art/send", req, 300)
    if not body then
        return nil, "Network error: " .. tostring(err)
    end
    local ok, data = pcall(json.decode, body)
    if not ok or type(data) ~= "table" then
        return nil, "Invalid response (" .. tostring(code) .. ")"
    end
    if not data.ok then
        return nil, data.error or ("HTTP " .. tostring(code))
    end
    return data
end

return M
