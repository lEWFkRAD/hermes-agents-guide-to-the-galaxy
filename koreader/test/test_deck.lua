-- Tests for koreader/plugins/hermes-deck.koplugin
package.path = "koreader/test/?.lua;koreader/plugins/hermes-deck.koplugin/?.lua;" .. package.path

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

test("meta-file-returns-valid-table", function()
    Stubs.install()
    local meta = assert(loadfile("koreader/plugins/hermes-deck.koplugin/_meta.lua"))()
    assert(type(meta) == "table" and meta.fullname == "Hermes Deck")
    assert(meta.name == nil, "name in _meta.lua is deprecated in KOReader")
end)

test("plugin-returns-subclass-with-new", function()
    Stubs.install()
    local DECK = assert(loadfile("koreader/plugins/hermes-deck.koplugin/main.lua"))()
    assert(type(DECK) == "table" and type(DECK.new) == "function",
        "PluginLoader requires plugin main.lua to return a WidgetContainer subclass with :new")
    assert(DECK.name == "hermes_deck")
end)

test("start-with-menu-patch-inserts-into-sub-item-table", function()
    Stubs.install{ settings = { start_with = "hermes_deck" } }
    assert(loadfile("koreader/plugins/hermes-deck.koplugin/main.lua"))()
    local FMMenu = require("apps/filemanager/filemanagermenu")
    local entry = FMMenu:getStartWithMenuTable()
    assert(entry.text_func() == "Start with: Hermes Deck")
    local found = false
    for _, it in ipairs(entry.sub_item_table) do
        if it.text == "Hermes Deck" then
            found = true
            assert(it.checked_func() == true)
        end
    end
    assert(found, "Hermes Deck missing from start_with sub_item_table")
end)

test("init-and-show-deck-async-bridge-probe", function()
    local log = Stubs.install{
        settings = {
            start_with = "hermes_deck",
            notebook = { base = "http://100.1.2.3:8791", key = "secret" },
        },
        run_deferred = true,
        http_handler = function(method, url, headers)
            assert(method == "GET")
            assert(url == "http://100.1.2.3:8791/api/config")
            assert(headers["x-diary-remote-key"] == "secret")
            return 1, 200, '{"ok":true}'
        end,
    }
    local DECK = assert(loadfile("koreader/plugins/hermes-deck.koplugin/main.lua"))()
    local d = DECK:new{ ui = { menu = { registerToMainMenu = function() end } } }
    d:init()
    assert(d._view ~= nil, "Deck should auto-open when start_with == hermes_deck")
    assert(d._view.covers_fullscreen == true)
    assert(d._view.bridge_label == "Hermes ready", "Expected async probe to set Hermes ready, got " .. tostring(d._view.bridge_label))
    assert(#log.shown >= 1)
    assert(#log.http_requests == 1)
end)

test("hero-card-opens-book-and-skips-shell-scripts", function()
    local log = Stubs.install{
        history = {
            { file = "/mnt/us/kmc/kpm/packages/koreader/launch.sh", text = "launch.sh" },
            { file = "/mnt/us/books/Dune.epub", text = "Dune.epub" },
        },
        run_deferred = true,
    }
    local DECK = assert(loadfile("koreader/plugins/hermes-deck.koplugin/main.lua"))()
    local d = DECK:new{ ui = { menu = { registerToMainMenu = function() end } } }
    d:showDeck()
    d:openBook("/mnt/us/books/Dune.epub")
    assert(d._view == nil, "Deck should close when opening a book")
    assert(log.reader_opened[1] == "/mnt/us/books/Dune.epub")
end)

test("notebook-and-art-studio-dispatch-events", function()
    local log = Stubs.install()
    local DECK = assert(loadfile("koreader/plugins/hermes-deck.koplugin/main.lua"))()
    local d = DECK:new{ ui = { menu = { registerToMainMenu = function() end } } }
    d:openNotebook()
    d:openNotebookNewPaper()
    d:openNotebookHistory()
    d:openArtStudio()
    assert(log.events[1].name == "NotebookOpen")
    assert(log.events[2].name == "NotebookNewPaper")
    assert(log.events[3].name == "NotebookOpenHistory")
    assert(log.events[4].name == "ArtStudioOpen")
end)

print(string.format("DECK TESTS: %d passed, %d failed", passed, failed))
os.exit(failed == 0 and 0 or 1)
