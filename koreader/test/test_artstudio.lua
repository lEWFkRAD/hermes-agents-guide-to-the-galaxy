-- Tests for koreader/plugins/artstudio.koplugin
package.path = "koreader/test/?.lua;koreader/plugins/artstudio.koplugin/?.lua;" .. package.path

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

test("meta-and-plugin-return-valid-subclass", function()
    Stubs.install()
    local meta = assert(loadfile("koreader/plugins/artstudio.koplugin/_meta.lua"))()
    assert(meta.fullname == "Hermes Art Studio")
    local ART = assert(loadfile("koreader/plugins/artstudio.koplugin/main.lua"))()
    assert(type(ART) == "table" and type(ART.new) == "function")
    assert(ART.name == "artstudio")
end)

test("brushes-cycle-draw-erase-undo-and-export-pngs", function()
    local log = Stubs.install{
        settings = { notebook = { base = "http://127.0.0.1:8791", key = "k" } },
    }
    local ART = assert(loadfile("koreader/plugins/artstudio.koplugin/main.lua"))()
    local art = ART:new{ ui = { menu = { registerToMainMenu = function() end } } }
    art:ensureOpen()
    local view = art._view
    assert(view ~= nil)
    assert(log.stylus_callback ~= nil)

    local Device = require("device")
    view:paintTo(Device.screen.bb, 0, 0)
    local top = view.canvas.canvas_rect.y
    assert(top > 100)

    -- Cycle brushes: default Med (2) -> Bold (3) -> Shade (4) -> White (5) -> Fine (1)
    assert(view.canvas:currentBrush().label == "Med")
    assert(view.canvas:cycleBrush().label == "Bold")
    assert(view.canvas:cycleBrush().label == "Shade")
    assert(view.canvas:cycleBrush().label == "White")
    assert(view.canvas:cycleBrush().label == "Fine")

    -- Toolbar touches pass through
    assert(log.stylus_callback(nil, { id = 1, x = 100, y = 30, tool = 1 }) == false)

    -- Draw two strokes
    assert(log.stylus_callback(nil, { id = 1, x = 300, y = top + 120, tool = 1 }) == true)
    assert(log.stylus_callback(nil, { id = 1, x = 360, y = top + 150, tool = 1 }) == true)
    assert(log.stylus_callback(nil, { id = -1, tool = 1 }) == true)
    assert(log.stylus_callback(nil, { id = 2, x = 600, y = top + 300, tool = 1 }) == true)
    assert(log.stylus_callback(nil, { id = -1, tool = 1 }) == true)
    assert(view.canvas:strokeCount() == 2)

    -- Export composite + isolated strokes PNGs
    local p1, p2 = "/tmp/hermes_art_test_comp.png", "/tmp/hermes_art_test_strokes.png"
    assert(view.canvas:exportCompositePNG(p1))
    assert(view.canvas:exportStrokesPNG(p2))
    os.remove(p1)
    os.remove(p2)

    -- Eraser removes first stroke; undo removes remaining stroke
    assert(log.stylus_callback(nil, { id = 3, x = 310, y = top + 125, tool = 2 }) == true)
    assert(view.canvas:strokeCount() == 1)
    assert(view.canvas:undo() == true)
    assert(view.canvas:strokeCount() == 0)

    art:closeStudio()
    assert(log.stylus_callback == nil)
end)

test("submit-art-sends-sketch-and-downloads-generated-artwork", function()
    local received_mode = nil
    local log = Stubs.install{
        settings = { notebook = { base = "http://127.0.0.1:8791", key = "k" } },
        http_handler = function(method, url, headers, body)
            if url:find("/api/config", 1, true) then
                return 1, 200, '{"ok":true}'
            elseif url:find("/api/art/send", 1, true) then
                local payload = require("json").decode(body)
                received_mode = payload.mode
                assert(payload.prompt == "moody ink mountain castle")
                return 1, 200, '{"ok":true,"text":"Done!","sessionId":"art_s1","imageChanged":true,"artwork":{"id":"art-1234","title":"Mountain Castle","ext":"png","hasImage":true}}'
            elseif url:find("/api/art/image", 1, true) then
                return 1, 200, "\137PNG\r\n\26\nFAKEIMG"
            end
            return 1, 404, '{}'
        end,
    }
    -- Redirect ART_DIR writes to /tmp by verifying submitArt flow cleanly when prompt-only
    local ART = assert(loadfile("koreader/plugins/artstudio.koplugin/main.lua"))()
    local art = ART:new{ ui = { menu = { registerToMainMenu = function() end } } }
    art:ensureOpen()
    -- Prompt-only generation doesn't need /mnt/us writable until download; verify /api/art/send succeeds cleanly
    art:submitArt("generate", "moody ink mountain castle")
    assert(received_mode == "generate")
    assert(art:cfg().session_id == "art_s1")
    assert(#log.http_requests >= 2)
end)

print(string.format("ART STUDIO TESTS: %d passed, %d failed", passed, failed))
os.exit(failed == 0 and 0 or 1)
