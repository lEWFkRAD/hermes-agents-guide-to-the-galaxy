-- HTTP and bridge API client for Hermes Notebook (KOReader).
-- Speaks the hermes-agents-guide-to-the-galaxy bridge contract (:8791).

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

-- ---- config ---------------------------------------------------------------

function M.load_config()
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
        session_id = stored.session_id or "",
        ruled_paper = stored.ruled_paper ~= false, -- default true
    }
end

function M.save_config(cfg)
    if not G_reader_settings or type(cfg) ~= "table" then return end
    pcall(function()
        G_reader_settings:saveSetting("notebook", {
            base = cfg.base or "",
            lan_base = cfg.lan_base or "",
            key = cfg.key or "",
            session_id = cfg.session_id or "",
            ruled_paper = cfg.ruled_paper ~= false,
        })
    end)
end

-- ---- transport & base fallback --------------------------------------------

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
    local prev_timeout = http.TIMEOUT
    http.TIMEOUT = timeout or 3
    local sink_buf = {}
    local headers = { ["accept"] = "application/json" }
    if key and key ~= "" then
        headers["x-diary-remote-key"] = key
    end
    local ok, code = http.request{
        url = base .. "/api/config",
        method = "GET",
        headers = headers,
        sink = ltn12.sink.table(sink_buf),
    }
    http.TIMEOUT = prev_timeout
    local numeric = tonumber(code)
    return ok and numeric and numeric > 0
end

function M.resolve_base(cfg)
    local primary = normalize_base(cfg and cfg.base)
    local lan = normalize_base(cfg and cfg.lan_base)
    if primary == "" and lan == "" then
        return nil, "Bridge URL not configured. Open menu -> Bridge Settings."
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
    -- If probe failed, still try primary directly so the caller gets the real error.
    return primary ~= "" and primary or lan
end

function M.request(cfg, method, path, payload, timeout)
    local base, cfg_err = M.resolve_base(cfg)
    if not base then
        return nil, nil, cfg_err
    end
    local prev_timeout = http.TIMEOUT
    http.TIMEOUT = timeout or 150
    local body_parts = {}
    local headers = {
        ["accept"] = "application/json, text/html;q=0.9",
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
        sink = ltn12.sink.table(body_parts),
    }
    http.TIMEOUT = prev_timeout

    if not ok then
        active_base = nil
        return nil, nil, tostring(code or "network error")
    end
    return table.concat(body_parts), tonumber(code) or code, nil
end

-- ---- Live Page HTML extraction --------------------------------------------

local EINK_BASE_CSS = [[
body {
    margin: 0;
    padding: 16px 20px;
    color: #000000;
    background: #ffffff;
    font-family: Georgia, serif;
    line-height: 1.45;
}
h1, h2, h3, h4 { margin: 0.6em 0 0.35em 0; color: #000000; }
p { margin: 0.45em 0; }
ul, ol { margin: 0.4em 0 0.4em 1.2em; }
table { border-collapse: collapse; width: 100%; margin: 0.6em 0; }
th, td { border: 1px solid #333333; padding: 6px 8px; text-align: left; }
pre, code { font-family: monospace; background: #f2f2f2; }
blockquote { border-left: 3px solid #444444; margin: 0.5em 0; padding-left: 10px; }
hr { border: 0; border-top: 1px solid #555555; margin: 0.8em 0; }
]]

function M.parse_live_html(raw_html)
    if type(raw_html) ~= "string" or raw_html == "" then
        return { is_blank = true, body = "", css = EINK_BASE_CSS, title = "" }
    end
    local title = raw_html:match("<title[^>]*>(.-)</title>") or ""
    title = title:gsub("%s+", " "):gsub("^%s+", ""):gsub("%s+$", "")

    local css_chunks = { EINK_BASE_CSS }
    for style_block in raw_html:gmatch("<style[^>]*>(.-)</style>") do
        -- Strip CSS custom properties (:root { ... }) and media/var rules MuPDF/CRE dislikes.
        local cleaned = style_block:gsub("@media[^{]*%b{}", "")
        cleaned = cleaned:gsub("var%([^)]*%)", "#111111")
        css_chunks[#css_chunks + 1] = cleaned
    end

    local stripped = raw_html:gsub("<script[^>]*>.-</script>", "")
    stripped = stripped:gsub("<style[^>]*>.-</style>", "")
    stripped = stripped:gsub("<head[^>]*>.-</head>", "")
    local body = stripped:match("<body[^>]*>(.*)</body>") or stripped

    -- Detect empty template pages (e.g. `<main class="board blank" ...></main>`).
    local visible_text = body:gsub("<[^>]+>", " "):gsub("&nbsp;", " "):gsub("%s+", "")
    local has_media = body:find("<img", 1, true) ~= nil or body:find("<svg", 1, true) ~= nil
    local is_blank = (visible_text == "" and not has_media)

    return {
        is_blank = is_blank,
        body = body,
        css = table.concat(css_chunks, "\n"),
        title = title,
    }
end

-- ---- High-level bridge endpoints ------------------------------------------

function M.fetch_live_page(cfg)
    local meta = nil
    local meta_body, meta_code = M.request(cfg, "GET", "/api/live-page", nil, 8)
    if meta_body and meta_code == 200 then
        local ok, parsed = pcall(json.decode, meta_body)
        if ok and parsed and parsed.ok and type(parsed.page) == "table" then
            meta = parsed.page
        end
    end

    local html_body, html_code, html_err = M.request(cfg, "GET", "/api/live-page/content", nil, 10)
    if not html_body or html_code ~= 200 then
        return nil, html_err or ("HTTP " .. tostring(html_code))
    end

    local parsed_html = M.parse_live_html(html_body)
    return {
        title = (meta and meta.title and meta.title ~= "" and meta.title) or parsed_html.title or "",
        revision = (meta and meta.revision) or "",
        is_blank = parsed_html.is_blank,
        body = parsed_html.body,
        css = parsed_html.css,
    }
end

function M.create_blank_paper(cfg, base_revision)
    local payload = {
        confirm = "replace",
        template = "blank",
    }
    if base_revision and base_revision ~= "" then
        payload.baseRevision = base_revision
    end
    local body, code, err = M.request(cfg, "POST", "/api/live-page/template", payload, 15)
    if not body then
        return nil, err or "network error"
    end
    local ok, data = pcall(json.decode, body)
    if not ok or type(data) ~= "table" then
        return nil, "bad response (" .. tostring(code) .. ")"
    end
    if not data.ok then
        return nil, data.error or ("HTTP " .. tostring(code))
    end
    return data.page or { title = "Blank page", revision = "" }
end

function M.send_note(cfg, payload)
    local req = {}
    for k, v in pairs(payload or {}) do
        req[k] = v
    end
    if cfg and cfg.session_id and cfg.session_id ~= "" and not req.sessionId then
        req.sessionId = cfg.session_id
    end
    local body, code, err = M.request(cfg, "POST", "/api/send", req, 150)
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

function M.list_sessions(cfg)
    local body, code, err = M.request(cfg, "GET", "/api/sessions", nil, 10)
    if not body or code ~= 200 then
        return nil, err or ("HTTP " .. tostring(code))
    end
    local ok, data = pcall(json.decode, body)
    if not ok or type(data) ~= "table" then
        return nil, "Invalid sessions response"
    end
    return data.sessions or {}
end

function M.get_session(cfg, session_id)
    if not session_id or session_id == "" then
        return nil, "No active chat"
    end
    local body, code, err = M.request(cfg, "GET", "/api/sessions/" .. tostring(session_id), nil, 10)
    if not body or code ~= 200 then
        return nil, err or ("HTTP " .. tostring(code))
    end
    local ok, data = pcall(json.decode, body)
    if not ok or type(data) ~= "table" or type(data.session) ~= "table" then
        return nil, "Could not load chat"
    end
    return data.session
end

function M.format_transcript(messages)
    if type(messages) ~= "table" or #messages == 0 then
        return "No messages in this conversation yet.\n\nWrite on the paper or tap Type to talk with Hermes."
    end
    local blocks = {}
    for _, m in ipairs(messages) do
        if m.role == "user" then
            local txt = (m.transcription and m.transcription ~= "") and m.transcription or (m.text or "")
            if txt == "" and m.ink and m.ink ~= "" then
                txt = "[handwritten note]"
            end
            blocks[#blocks + 1] = "YOU:\n" .. txt
        elseif m.role == "assistant" then
            blocks[#blocks + 1] = "HERMES:\n" .. (m.text or "")
        end
    end
    return table.concat(blocks, "\n\n────────────────────────\n\n")
end

return M
