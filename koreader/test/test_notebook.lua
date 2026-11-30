-- Tests for koreader/plugins/notebook.koplugin
package.path = "koreader/test/?.lua;koreader/plugins/notebook.koplugin/?.lua;" .. package.path

local Stubs = require("stubs")

local passed, failed = 0, 0
local function test(name, fn)
    local ok, err = pcall(fn)
    if ok then
        passed = passed + 1
        print("PASS  " .. name)
    else
        failed = failed + 1
        print("FAIL  " .. name .. " -> " .. tostring(err))
    end
end

test("meta-file-and-plugin-return-valid-subclass", function()
    Stubs.install()
    local meta = assert(loadfile("koreader/plugins/notebook.koplugin/_meta.lua"))()
    assert(meta.fullname == "Hermes Notebook")
    local NB = assert(loadfile("koreader/plugins/notebook.koplugin/main.lua"))()
    assert(type(NB) == "table" and type(NB.new) == "function")
    assert(NB.name == "notebook")
end)

test("parse-live-html-distinguishes-blank-vs-content", function()
    Stubs.install()
    local Http = require("hermes_nb_http")
    local blank = Http.parse_live_html([[<!doctype html><html><head><title>Blank page</title></head><body><main class="board blank"></main></body></html>]])
    assert(blank.is_blank == true)

    local rich = Http.parse_live_html([[<!doctype html><html><head><title>Plan</title><style>h1 { color: black; }</style></head><body><h1>Today</h1><p>Ship it</p></body></html>]])
    assert(rich.is_blank == false)
    assert(rich.title == "Plan")
    assert(rich.body:find("<h1>Today</h1>", 1, true) ~= nil)
end)

test("http-client-falls-back-from-tailscale-to-lan-with-key", function()
    local log = Stubs.install{
        http_handler = function(method, url, headers)
            assert(headers["x-diary-remote-key"] == "test-key", "key must be passed during probe too")
            if url:find("100.1.1.1", 1, true) then
                return nil, "timeout"
            end
            if url:find("/api/config", 1, true) then
                return 1, 200, '{"ok":true}'
            end
            return 1, 200, '{"ok":true,"sessions":[]}'
        end,
    }
    local Http = require("hermes_nb_http")
    local cfg = { base = "http://100.1.1.1:8791", lan_base = "http://192.168.1.50:8791", key = "test-key" }
    local sessions, err = Http.list_sessions(cfg)
    assert(sessions and #sessions == 0, tostring(err))
    assert(log.http_requests[#log.http_requests].url == "http://192.168.1.50:8791/api/sessions")
end)

test("stylus-writes-dots-erases-and-passes-through-toolbar", function()
    local log = Stubs.install{
        settings = { notebook = { base = "http://127.0.0.1:8791", key = "k" } },
    }
    local NB = assert(loadfile("koreader/plugins/notebook.koplugin/main.lua"))()
    local nb = NB:new{ ui = { menu = { registerToMainMenu = function() end } } }
    nb:ensureOpen()
    local view = nb._view
    assert(view ~= nil)
    assert(log.stylus_callback ~= nil, "Stylus callback should attach when Notebook opens")

    -- Paint once so canvas_rect gets its real y offset below TitleBar + toolbar
    local Device = require("device")
    view:paintTo(Device.screen.bb, 0, 0)
    local top = view.canvas.canvas_rect.y
    assert(top > 100, "Canvas must sit below TitleBar + toolbar, got y=" .. tostring(top))

    -- 1) Touch in toolbar must return false (pass through to KOReader buttons)
    local dom_toolbar = log.stylus_callback(nil, { id = 1, x = 200, y = 20, tool = 1 })
    assert(dom_toolbar == false, "Toolbar stylus touches must not be swallowed")

    -- 2) Tap-dot inside canvas draws a dot stroke instead of closing pen mode
    assert(log.stylus_callback(nil, { id = 2, x = 300, y = top + 100, tool = 1 }) == true)
    assert(log.stylus_callback(nil, { id = -1, tool = 1 }) == true)
    assert(view.canvas:strokeCount() == 1, "Single tap should create a dot stroke, not exit")
    assert(log.stylus_callback ~= nil, "Stylus callback must remain active after pen lift")

    -- 3) Draw a second multi-point stroke
    assert(log.stylus_callback(nil, { id = 3, x = 500, y = top + 200, tool = 1 }) == true)
    assert(log.stylus_callback(nil, { id = 3, x = 540, y = top + 220, tool = 1 }) == true)
    assert(log.stylus_callback(nil, { id = -1, tool = 1 }) == true)
    assert(view.canvas:strokeCount() == 2)

    -- 4) Eraser removes the stroke under the tip
    assert(log.stylus_callback(nil, { id = 4, x = 510, y = top + 205, tool = 2 }) == true)
    assert(view.canvas:strokeCount() == 1, "Eraser should remove intersecting stroke")

    -- 5) Undo removes the remaining dot
    assert(view.canvas:undo() == true)
    assert(view.canvas:strokeCount() == 0)

    -- 6) Closing notebook detaches stylus callback cleanly
    nb:closeNotebook()
    assert(log.stylus_callback == nil, "Stylus callback must detach on close")
end)

test("send-ink-captures-png-and-reloads-html-when-page-changes", function()
    local sent_payload = nil
    local tmp_png = "/tmp/hermes_nb_test_ink.png"
    local log = Stubs.install{
        settings = { notebook = { base = "http://127.0.0.1:8791", key = "k" } },
        http_handler = function(method, url, headers, body)
            if url:find("/api/config", 1, true) then
                return 1, 200, '{"ok":true}'
            elseif url:find("/api/send", 1, true) then
                sent_payload = require("json").decode(body)
                return 1, 200, '{"ok":true,"text":"Built your schedule page.","sessionId":"sess_1","title":"Schedule","pageChanged":true,"page":{"title":"Daily Schedule","revision":"sha256:abcd"}}'
            elseif url:find("/api/live-page/content", 1, true) then
                return 1, 200, '<html><head><title>Daily Schedule</title></head><body><h1>Daily Schedule</h1><p>9am Coffee</p></body></html>'
            elseif url:find("/api/live-page", 1, true) then
                return 1, 200, '{"ok":true,"page":{"title":"Daily Schedule","revision":"sha256:abcd"}}'
            end
            return 1, 404, '{}'
        end,
    }
    local NB = assert(loadfile("koreader/plugins/notebook.koplugin/main.lua"))()
    local nb = NB:new{ ui = { menu = { registerToMainMenu = function() end } } }
    nb:ensureOpen()
    local view = nb._view
    local Device = require("device")
    view:paintTo(Device.screen.bb, 0, 0)
    local top = view.canvas.canvas_rect.y

    -- Draw a stroke on blank paper
    log.stylus_callback(nil, { id = 1, x = 200, y = top + 120, tool = 1 })
    log.stylus_callback(nil, { id = 1, x = 260, y = top + 140, tool = 1 })
    log.stylus_callback(nil, { id = -1, tool = 1 })
    assert(view.canvas:hasInk())

    -- Verify offscreen PNG export succeeds directly
    local ok_png, err_png = view.canvas:exportPNG(tmp_png, false)
    assert(ok_png, tostring(err_png))
    os.remove(tmp_png)

    -- Send note and verify pageChanged table is handled properly (never crashes on :gsub!)
    nb:sendPayload({ imageDataUrl = "data:image/png;base64,AAAA" }, true)
    assert(sent_payload ~= nil)
    assert(nb:cfg().session_id == "sess_1")
    assert(view.canvas:hasInk() == false, "Sent ink should be cleared after success")
    assert(view.canvas:isShowingHtml() == true, "Updated HTML page should now render in ScrollHtmlWidget")
    assert(view:computeTitle() == "Daily Schedule")
end)

test("new-paper-resets-template-and-clears-session", function()
    local template_called = false
    local log = Stubs.install{
        settings = { notebook = { base = "http://127.0.0.1:8791", key = "k", session_id = "old_sess" } },
        http_handler = function(method, url, headers, body)
            if url:find("/api/config", 1, true) then
                return 1, 200, '{"ok":true}'
            elseif url:find("/api/live-page/template", 1, true) then
                local payload = require("json").decode(body)
                assert(payload.confirm == "replace")
                assert(payload.template == "blank")
                template_called = true
                return 1, 201, '{"ok":true,"page":{"title":"Blank page","revision":"sha256:newblank"}}'
            end
            return 1, 404, '{}'
        end,
    }
    local NB = assert(loadfile("koreader/plugins/notebook.koplugin/main.lua"))()
    local nb = NB:new{ ui = { menu = { registerToMainMenu = function() end } } }
    nb:startNewPaper()
    assert(template_called == true)
    assert(nb:cfg().session_id == "")
    assert(nb._view ~= nil)
    assert(nb._view.canvas:isShowingHtml() == false)
    assert(log.stylus_callback ~= nil)
end)

print(string.format("NOTEBOOK TESTS: %d passed, %d failed", passed, failed))
os.exit(failed == 0 and 0 or 1)
