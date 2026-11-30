-- Faithful KOReader v2026.07.1 test harness stubs.
-- Enforces real KOReader API contracts so bogus widget/property calls fail loudly.

local M = {}

local function make_class(base)
    local cls = {}
    cls.__index = cls
    if base then
        setmetatable(cls, { __index = base })
    end
    function cls:extend(props)
        local sub = props or {}
        sub.__index = sub
        setmetatable(sub, { __index = self })
        return sub
    end
    function cls:new(o)
        o = o or {}
        setmetatable(o, self)
        if o.init then o:init() end
        return o
    end
    return cls
end

function M.install(opts)
    opts = opts or {}

    -- Reset previously loaded plugin modules so each test starts clean.
    for _, name in ipairs({
        "hermes_deck_bridge",
        "hermes_nb_http",
        "hermes_nb_canvas",
        "hermes_art_http",
        "hermes_art_canvas",
    }) do
        package.loaded[name] = nil
    end

    local log = {
        shown = {},
        closed = {},
        events = {},
        dirty = {},
        scheduled = {},
        next_ticks = {},
        reader_opened = {},
        fm_paths = {},
        http_requests = {},
        png_writes = {},
        refresh_calls = {},
        stylus_callback = nil,
    }

    local settings_store = opts.settings or {}
    _G.G_reader_settings = {
        _s = settings_store,
        readSetting = function(self, k, default)
            if self._s[k] == nil then return default end
            return self._s[k]
        end,
        saveSetting = function(self, k, v)
            self._s[k] = v
        end,
    }

    local Geom = make_class()
    function Geom:new(o)
        o = o or {}
        o.x = o.x or 0
        o.y = o.y or 0
        o.w = o.w or 0
        o.h = o.h or 0
        setmetatable(o, self)
        return o
    end
    package.loaded["ui/geometry"] = Geom

    -- Blitbuffer mock supporting paintRect, viewport, copy, writePNG
    local BB = make_class()
    function BB:new(w, h)
        local obj = { w = w or 1860, h = h or 2480, rects = {} }
        setmetatable(obj, self)
        return obj
    end
    function BB:paintRect(x, y, w, h, color)
        self.rects[#self.rects + 1] = { x = x, y = y, w = w, h = h, color = color }
    end
    function BB:viewport(x, y, w, h)
        local sub = BB:new(w, h)
        sub._from = { x = x, y = y, w = w, h = h }
        return sub
    end
    function BB:copy()
        local c = BB:new(self.w, self.h)
        c._copied = true
        return c
    end
    function BB:blitFrom() end
    function BB:writePNG(path)
        log.png_writes[#log.png_writes + 1] = { path = path, w = self.w, h = self.h, rects = #self.rects }
        local f = assert(io.open(path, "wb"))
        f:write("\137PNG\r\n\26\nMOCKPNG")
        f:close()
    end
    function BB:free() end

    local Blitbuffer = {
        COLOR_BLACK = "COLOR_BLACK",
        COLOR_WHITE = "COLOR_WHITE",
        COLOR_GRAY = "COLOR_GRAY",
        COLOR_DARK_GRAY = "COLOR_DARK_GRAY",
        COLOR_LIGHT_GRAY = "COLOR_LIGHT_GRAY",
        COLOR_GRAY_9 = "COLOR_GRAY_9",
        COLOR_GRAY_B = "COLOR_GRAY_B",
        COLOR_GRAY_E = "COLOR_GRAY_E",
        TYPE_BB8 = 8,
        new = function(w, h) return BB:new(w, h) end,
    }
    package.loaded["ffi/blitbuffer"] = Blitbuffer

    local screen_bb = BB:new(1860, 2480)
    local Screen = {
        bb = screen_bb,
        getWidth = function() return 1860 end,
        getHeight = function() return 2480 end,
        scaleBySize = function(_, n) return n end,
        refreshA2 = function(_, x, y, w, h)
            log.refresh_calls[#log.refresh_calls + 1] = { kind = "A2", x = x, y = y, w = w, h = h }
        end,
        refreshFast = function(_, x, y, w, h)
            log.refresh_calls[#log.refresh_calls + 1] = { kind = "fast", x = x, y = y, w = w, h = h }
        end,
    }
    local Device = {
        screen = Screen,
        getPowerDevice = function()
            return { getCapacity = function() return opts.battery or 84 end }
        end,
    }
    package.loaded["device"] = Device

    local Input = {
        TOOL_TYPE_FINGER = 0,
        TOOL_TYPE_PEN = 1,
        TOOL_TYPE_ERASER = 2,
        TOOL_TYPE_HIGHLIGHTER = 3,
        registerStylusCallback = function(_, cb)
            log.stylus_callback = cb
        end,
        unregisterStylusCallback = function()
            log.stylus_callback = nil
        end,
    }
    package.loaded["device/input"] = Input

    package.loaded["gettext"] = function(s) return s end
    package.loaded["ffi/util"] = {
        template = function(fmt, ...)
            local args = { ... }
            return (fmt:gsub("%%(%d+)", function(i) return tostring(args[tonumber(i)] or "") end))
        end,
    }
    package.loaded["ui/size"] = {
        border = { thin = 1, default = 2, window = 2, thick = 3 },
        line = { thin = 1, medium = 2, thick = 3 },
        padding = { small = 5, default = 10, large = 15 },
    }
    package.loaded["ui/font"] = {
        getFace = function(_, name, size) return { name = name, size = size or 20 } end,
    }

    local Event = make_class()
    function Event:new(name, ...)
        local e = { name = name, args = { ... } }
        setmetatable(e, self)
        return e
    end
    package.loaded["ui/event"] = Event

    local GestureRange = make_class()
    package.loaded["ui/gesturerange"] = GestureRange

    local Widget = make_class()
    function Widget:getSize()
        if self.dimen then return self.dimen end
        return Geom:new{ w = self.width or 100, h = self.height or 40 }
    end
    function Widget:paintTo() end
    function Widget:free() end

    local WidgetContainer = Widget:extend{}
    function WidgetContainer:getSize()
        if self.dimen then return self.dimen end
        if self[1] and self[1].getSize then return self[1]:getSize() end
        return Geom:new{ w = self.width or 100, h = self.height or 40 }
    end
    function WidgetContainer:paintTo(bb, x, y)
        if self[1] and self[1].paintTo then self[1]:paintTo(bb, x, y) end
    end
    package.loaded["ui/widget/container/widgetcontainer"] = WidgetContainer

    local InputContainer = WidgetContainer:extend{}
    package.loaded["ui/widget/container/inputcontainer"] = InputContainer

    local FrameContainer = WidgetContainer:extend{}
    function FrameContainer:init()
        -- Enforce valid Blitbuffer color/background (catch v3's `color = 0` / `background = true` bugs).
        if self.color ~= nil then
            assert(type(self.color) == "string", "FrameContainer.color must be a Blitbuffer color, got " .. type(self.color))
        end
        if self.background ~= nil then
            assert(type(self.background) == "string", "FrameContainer.background must be a Blitbuffer color, got " .. type(self.background))
        end
    end
    function FrameContainer:getSize()
        local inner = self[1] and self[1].getSize and self[1]:getSize() or Geom:new{ w = 0, h = 0 }
        local pad = (self.padding or 0) * 2
        return Geom:new{
            w = self.width or (inner.w + pad),
            h = self.height or (inner.h + pad),
        }
    end
    package.loaded["ui/widget/container/framecontainer"] = FrameContainer

    local function make_strict_container(name)
        local C = WidgetContainer:extend{}
        function C:init()
            assert(self.dimen ~= nil, name .. " requires a Geom dimen")
            assert(self.dimen_h == nil and self.dimen_v == nil, name .. " does not accept dimen_h/dimen_v")
        end
        return C
    end
    package.loaded["ui/widget/container/centercontainer"] = make_strict_container("CenterContainer")
    package.loaded["ui/widget/container/leftcontainer"] = make_strict_container("LeftContainer")
    package.loaded["ui/widget/container/rightcontainer"] = make_strict_container("RightContainer")

    local VerticalGroup = WidgetContainer:extend{}
    function VerticalGroup:getSize()
        local w, h = 0, 0
        for _, child in ipairs(self) do
            local sz = child.getSize and child:getSize() or Geom:new{ w = 0, h = 0 }
            if sz.w > w then w = sz.w end
            h = h + sz.h
        end
        return Geom:new{ w = w, h = h }
    end
    function VerticalGroup:paintTo(bb, x, y)
        local cy = y
        for _, child in ipairs(self) do
            local sz = child.getSize and child:getSize() or Geom:new{ w = 0, h = 0 }
            if child.paintTo then child:paintTo(bb, x, cy) end
            cy = cy + sz.h
        end
    end
    package.loaded["ui/widget/verticalgroup"] = VerticalGroup

    local HorizontalGroup = WidgetContainer:extend{}
    package.loaded["ui/widget/horizontalgroup"] = HorizontalGroup

    local VerticalSpan = Widget:extend{}
    function VerticalSpan:getSize() return Geom:new{ w = 0, h = self.width or 0 } end
    package.loaded["ui/widget/verticalspan"] = VerticalSpan

    local TextWidget = Widget:extend{}
    function TextWidget:getSize() return Geom:new{ w = math.min(self.max_width or 400, 400), h = 28 } end
    package.loaded["ui/widget/textwidget"] = TextWidget

    local LineWidget = Widget:extend{}
    package.loaded["ui/widget/linewidget"] = LineWidget

    local ProgressWidget = Widget:extend{}
    package.loaded["ui/widget/progresswidget"] = ProgressWidget

    local TitleBar = WidgetContainer:extend{}
    function TitleBar:getHeight() return 96 end
    function TitleBar:getSize() return Geom:new{ w = self.width or 1860, h = 96 } end
    function TitleBar:setTitle(t) self.title = t end
    function TitleBar:setSubTitle(st) self.subtitle = st end
    package.loaded["ui/widget/titlebar"] = TitleBar

    local ButtonTable = WidgetContainer:extend{}
    function ButtonTable:getSize() return Geom:new{ w = self.width or 1860, h = 76 * #(self.buttons or { {} }) } end
    package.loaded["ui/widget/buttontable"] = ButtonTable

    local ButtonDialog = WidgetContainer:extend{}
    package.loaded["ui/widget/buttondialog"] = ButtonDialog

    local ConfirmBox = WidgetContainer:extend{}
    package.loaded["ui/widget/confirmbox"] = ConfirmBox

    local InfoMessage = WidgetContainer:extend{}
    package.loaded["ui/widget/infomessage"] = InfoMessage

    local TextViewer = WidgetContainer:extend{}
    package.loaded["ui/widget/textviewer"] = TextViewer

    local InputDialog = WidgetContainer:extend{}
    function InputDialog:getInputText() return self._mock_input or "" end
    package.loaded["ui/widget/inputdialog"] = InputDialog

    local MultiInputDialog = WidgetContainer:extend{}
    function MultiInputDialog:getFields() return self._mock_fields or { "", "", "" } end
    package.loaded["ui/widget/multiinputdialog"] = MultiInputDialog

    local Menu = WidgetContainer:extend{}
    package.loaded["ui/widget/menu"] = Menu

    local ImageWidget = Widget:extend{}
    function ImageWidget:getSize() return Geom:new{ w = self.width or 800, h = self.height or 800 } end
    package.loaded["ui/widget/imagewidget"] = ImageWidget

    -- Enforce real KOReader ScrollHtmlWidget contract (`html_body`, not `html`).
    local ScrollHtmlWidget = WidgetContainer:extend{}
    function ScrollHtmlWidget:init()
        assert(type(self.html_body) == "string", "ScrollHtmlWidget requires html_body string")
        assert(self.width and self.height, "ScrollHtmlWidget requires width and height")
    end
    package.loaded["ui/widget/scrollhtmlwidget"] = ScrollHtmlWidget

    local UIManager = {
        show = function(_, w)
            log.shown[#log.shown + 1] = w
            return true
        end,
        close = function(_, w)
            log.closed[#log.closed + 1] = w
            if w and w.onCloseWidget then w:onCloseWidget() end
            return true
        end,
        setDirty = function(_, w, mode, region)
            log.dirty[#log.dirty + 1] = { widget = w, mode = mode, region = region }
        end,
        forceRePaint = function() end,
        nextTick = function(_, fn)
            log.next_ticks[#log.next_ticks + 1] = fn
            if opts.run_deferred then fn() end
        end,
        scheduleIn = function(_, delay, fn)
            log.scheduled[#log.scheduled + 1] = { delay = delay, fn = fn }
            if opts.run_deferred then fn() end
        end,
        broadcastEvent = function(_, ev)
            log.events[#log.events + 1] = ev
            if opts.on_broadcast then
                return opts.on_broadcast(ev)
            end
            return true
        end,
    }
    package.loaded["ui/uimanager"] = UIManager

    package.loaded["dispatcher"] = {
        actions = {},
        registerAction = function(self, id, def) self.actions[id] = def end,
    }

    package.loaded["readhistory"] = {
        hist = opts.history or {
            { file = "/mnt/us/books/Dune.epub", text = "Dune.epub", time = 1000 },
        },
    }
    package.loaded["docsettings"] = {
        open = function(_, file)
            return {
                readSetting = function(_, k)
                    if k == "percent_finished" then
                        return (opts.progress and opts.progress[file]) or 0.42
                    end
                    return nil
                end,
            }
        end,
    }
    package.loaded["apps/reader/readerui"] = {
        showReader = function(_, file)
            log.reader_opened[#log.reader_opened + 1] = file
        end,
    }
    package.loaded["apps/filemanager/filemanager"] = {
        instance = {
            file_chooser = {
                changeToPath = function(_, p)
                    log.fm_paths[#log.fm_paths + 1] = p
                end,
            },
        },
    }
    package.loaded["apps/filemanager/filemanagermenu"] = {
        getStartWithMenuTable = function()
            return {
                text_func = function() return "Start with: File browser" end,
                sub_item_table = {
                    { text = "File browser", radio = true },
                },
            }
        end,
    }

    -- Minimal ltn12 + socket.http mock
    package.loaded["ltn12"] = {
        sink = {
            table = function(t)
                return function(chunk)
                    if chunk then t[#t + 1] = chunk end
                    return 1
                end
            end,
        },
        source = {
            string = function(s)
                local done = false
                return function()
                    if done then return nil end
                    done = true
                    return s
                end
            end,
        },
    }
    package.loaded["socket.http"] = {
        TIMEOUT = 10,
        request = function(req)
            local req_body = nil
            if req.source then
                req_body = req.source()
            end
            log.http_requests[#log.http_requests + 1] = {
                url = req.url,
                method = req.method,
                headers = req.headers,
                body = req_body,
            }
            if opts.http_handler then
                local ok, code, resp_body = opts.http_handler(req.method, req.url, req.headers, req_body)
                if ok and resp_body and req.sink then
                    req.sink(resp_body)
                end
                return ok, code
            end
            return nil, "offline"
        end,
    }

    -- Minimal JSON encoder/decoder for Lua 5.1 tests
    local json = {}
    local function esc_str(s)
        return '"' .. s:gsub('\\', '\\\\'):gsub('"', '\\"'):gsub('\n', '\\n'):gsub('\r', '\\r') .. '"'
    end
    function json.encode(v)
        local t = type(v)
        if t == "string" then return esc_str(v)
        elseif t == "number" then return tostring(v)
        elseif t == "boolean" then return v and "true" or "false"
        elseif t == "table" then
            if #v > 0 then
                local parts = {}
                for i = 1, #v do parts[i] = json.encode(v[i]) end
                return "[" .. table.concat(parts, ",") .. "]"
            else
                local parts = {}
                for k, val in pairs(v) do
                    parts[#parts + 1] = esc_str(tostring(k)) .. ":" .. json.encode(val)
                end
                return "{" .. table.concat(parts, ",") .. "}"
            end
        end
        return "null"
    end
    function json.decode(str)
        if opts.json_decode then return opts.json_decode(str) end
        -- Simple recursive-descent JSON parser for test responses.
        local pos = 1
        local function skip() pos = str:match("^%s*()", pos) end
        local parse_val
        local function parse_str()
            pos = pos + 1
            local out = {}
            while pos <= #str do
                local c = str:sub(pos, pos)
                if c == '"' then pos = pos + 1; return table.concat(out)
                elseif c == '\\' then
                    local n = str:sub(pos + 1, pos + 1)
                    pos = pos + 2
                    if n == 'n' then out[#out + 1] = '\n'
                    elseif n == 'r' then out[#out + 1] = '\r'
                    elseif n == 't' then out[#out + 1] = '\t'
                    else out[#out + 1] = n end
                else
                    out[#out + 1] = c
                    pos = pos + 1
                end
            end
            error("unterminated string")
        end
        local function parse_obj()
            pos = pos + 1
            local obj = {}
            skip()
            if str:sub(pos, pos) == '}' then pos = pos + 1; return obj end
            while true do
                skip()
                local k = parse_str()
                skip()
                assert(str:sub(pos, pos) == ':')
                pos = pos + 1
                obj[k] = parse_val()
                skip()
                local c = str:sub(pos, pos)
                pos = pos + 1
                if c == '}' then return obj end
                assert(c == ',')
            end
        end
        local function parse_arr()
            pos = pos + 1
            local arr = {}
            skip()
            if str:sub(pos, pos) == ']' then pos = pos + 1; return arr end
            while true do
                arr[#arr + 1] = parse_val()
                skip()
                local c = str:sub(pos, pos)
                pos = pos + 1
                if c == ']' then return arr end
                assert(c == ',')
            end
        end
        parse_val = function()
            skip()
            local c = str:sub(pos, pos)
            if c == '"' then return parse_str()
            elseif c == '{' then return parse_obj()
            elseif c == '[' then return parse_arr()
            elseif str:sub(pos, pos + 3) == "true" then pos = pos + 4; return true
            elseif str:sub(pos, pos + 4) == "false" then pos = pos + 5; return false
            elseif str:sub(pos, pos + 3) == "null" then pos = pos + 4; return nil
            else
                local num, next_p = str:match("^(-?%d+%.?%d*)()", pos)
                assert(num, "invalid json at " .. pos)
                pos = next_p
                return tonumber(num)
            end
        end
        return parse_val()
    end
    package.loaded["json"] = json

    return log
end

return M
