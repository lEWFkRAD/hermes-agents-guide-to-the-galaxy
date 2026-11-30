--[[--
Hermes Deck — calm, e-ink-first home screen for Kindle Scribe.

Focused strictly on what matters:
  * New Paper / Open Hermes Notebook (write, chat, and build/edit HTML pages)
  * Continue Reading hero card (last book + progress bar, 1 tap to open)
  * Books & Library (stock KOReader file browser)
  * Quiet corner menu for Bridge status/settings, Stock KOReader, and Reboot

Verified against KOReader v2026.07.1 on Kindle Scribe.
--]]

local Blitbuffer = require("ffi/blitbuffer")
local ButtonDialog = require("ui/widget/buttondialog")
local ButtonTable = require("ui/widget/buttontable")
local CenterContainer = require("ui/widget/container/centercontainer")
local ConfirmBox = require("ui/widget/confirmbox")
local Device = require("device")
local Dispatcher = require("dispatcher")
local DocSettings = require("docsettings")
local Event = require("ui/event")
local Font = require("ui/font")
local FrameContainer = require("ui/widget/container/framecontainer")
local Geom = require("ui/geometry")
local GestureRange = require("ui/gesturerange")
local InfoMessage = require("ui/widget/infomessage")
local InputContainer = require("ui/widget/container/inputcontainer")
local LeftContainer = require("ui/widget/container/leftcontainer")
local LineWidget = require("ui/widget/linewidget")
local ProgressWidget = require("ui/widget/progresswidget")
local ReadHistory = require("readhistory")
local Size = require("ui/size")
local TextWidget = require("ui/widget/textwidget")
local TitleBar = require("ui/widget/titlebar")
local UIManager = require("ui/uimanager")
local VerticalGroup = require("ui/widget/verticalgroup")
local VerticalSpan = require("ui/widget/verticalspan")
local WidgetContainer = require("ui/widget/container/widgetcontainer")
local _ = require("gettext")
local T = require("ffi/util").template
local Bridge = require("hermes_deck_bridge")

local Screen = Device.screen

local DECK = WidgetContainer:extend{
    name = "hermes_deck",
    is_doc_only = false,
}

-- ---- helpers --------------------------------------------------------------

local function get_battery_text()
    local ok, pct = pcall(function()
        if Device.getPowerDevice then
            local powerd = Device:getPowerDevice()
            if powerd and powerd.getCapacity then
                return powerd:getCapacity()
            end
        end
        if Device.powerd and Device.powerd.getCapacity then
            return Device.powerd:getCapacity()
        end
        return nil
    end)
    if ok and type(pct) == "number" then
        return string.format("%d%%", pct)
    end
    return nil
end

local function is_readable_book(path)
    if type(path) ~= "string" or path == "" then return false end
    -- Skip launcher shell scripts like KOReader.sh or launch.sh
    if path:match("%.sh$") then return false end
    return true
end

local function get_recent_books(limit)
    limit = limit or 1
    local out = {}
    local hist = ReadHistory and ReadHistory.hist
    if type(hist) ~= "table" then return out end
    for _idx, item in ipairs(hist) do
        local file = item and item.file
        if is_readable_book(file) then
            local name = item.text
            if not name or name == "" then
                name = file:match("([^/]+)$") or file
            end
            name = name:gsub("%.epub$", ""):gsub("%.pdf$", ""):gsub("%.azw3$", "")
                       :gsub("%.mobi$", ""):gsub("%.cbz$", ""):gsub("%.txt$", "")
            local pct = nil
            pcall(function()
                if DocSettings and DocSettings.open then
                    local ds = DocSettings:open(file)
                    if ds and ds.readSetting then
                        pct = ds:readSetting("percent_finished")
                    end
                end
            end)
            out[#out + 1] = {
                file = file,
                title = name,
                percent = type(pct) == "number" and pct or nil,
            }
            if #out >= limit then break end
        end
    end
    return out
end

local function make_tappable_card(content, width, on_tap)
    local frame = FrameContainer:new{
        width = width,
        padding = Screen:scaleBySize(18),
        margin = 0,
        bordersize = Size.border.window,
        radius = Screen:scaleBySize(10),
        color = Blitbuffer.COLOR_BLACK,
        background = Blitbuffer.COLOR_WHITE,
        content,
    }
    local card = InputContainer:new{
        dimen = frame:getSize(),
        frame,
    }
    card._paint_rect = card.dimen
    function card:paintTo(bb, x, y)
        local sz = frame:getSize()
        self._paint_rect = Geom:new{ x = x, y = y, w = sz.w, h = sz.h }
        frame:paintTo(bb, x, y)
    end
    card.ges_events = {
        TapCard = {
            GestureRange:new{
                ges = "tap",
                range = function() return card._paint_rect end,
            },
        },
    }
    card.onTapCard = function()
        if on_tap then on_tap() end
        return true
    end
    return card
end

-- ---- DeckScreen top-level widget -----------------------------------------

local DeckScreen = InputContainer:extend{
    covers_fullscreen = true,
    deck = nil,
}

function DeckScreen:init()
    self.dimen = Geom:new{
        x = 0,
        y = 0,
        w = Screen:getWidth(),
        h = Screen:getHeight(),
    }
    self:buildLayout()
end

function DeckScreen:statusSubtitle()
    local parts = { os.date("%H:%M") }
    local batt = get_battery_text()
    if batt then parts[#parts + 1] = batt end
    local bridge_label = self.bridge_label or _("Checking Hermes…")
    parts[#parts + 1] = bridge_label
    return table.concat(parts, "  ·  ")
end

function DeckScreen:buildLayout()
    local W = Screen:getWidth()
    local H = Screen:getHeight()
    local side_pad = Screen:scaleBySize(28)
    local inner_w = W - side_pad * 2

    self.title_bar = TitleBar:new{
        width = W,
        fullscreen = true,
        align = "left",
        with_bottom_line = true,
        title = _("Hermes"),
        subtitle = self:statusSubtitle(),
        left_icon = "appbar.menu",
        left_icon_tap_callback = function()
            self.deck:showMenu()
        end,
        right_icon = "close",
        right_icon_tap_callback = function()
            self.deck:closeDeck()
        end,
    }

    local title_h = self.title_bar:getHeight()

    -- Section 1: Hermes Paper & Notebook (primary focus)
    local hermes_heading = LeftContainer:new{
        dimen = Geom:new{ w = inner_w, h = Screen:scaleBySize(28) },
        TextWidget:new{
            text = _("HERMES NOTEBOOK"),
            face = Font:getFace("smallinfofont", 15),
            bold = true,
        },
    }

    local hermes_card_inner = VerticalGroup:new{
        align = "left",
        TextWidget:new{
            text = _("Write notes, build HTML pages, or draw in Art Studio."),
            face = Font:getFace("cfont", 22),
            bold = true,
            max_width = inner_w - Screen:scaleBySize(44),
        },
        VerticalSpan:new{ width = Screen:scaleBySize(8) },
        TextWidget:new{
            text = _("Start on a fresh sheet of paper, open your current page, or make art with Hermes."),
            face = Font:getFace("smallinfofont", 16),
            max_width = inner_w - Screen:scaleBySize(44),
        },
        VerticalSpan:new{ width = Screen:scaleBySize(18) },
        ButtonTable:new{
            width = inner_w - Screen:scaleBySize(44),
            buttons = {
                {
                    {
                        text = _("New Paper"),
                        callback = function()
                            self.deck:openNotebookNewPaper()
                        end,
                    },
                    {
                        text = _("Builder"),
                        callback = function()
                            self.deck:openNotebook()
                        end,
                    },
                    {
                        text = _("Art Studio"),
                        callback = function()
                            self.deck:openArtStudio()
                        end,
                    },
                },
            },
        },
    }

    local hermes_card = FrameContainer:new{
        width = inner_w,
        padding = Screen:scaleBySize(20),
        margin = 0,
        bordersize = Size.border.thick,
        radius = Screen:scaleBySize(10),
        color = Blitbuffer.COLOR_BLACK,
        background = Blitbuffer.COLOR_WHITE,
        hermes_card_inner,
    }

    -- Section 2: Continue Reading
    local reading_heading = LeftContainer:new{
        dimen = Geom:new{ w = inner_w, h = Screen:scaleBySize(28) },
        TextWidget:new{
            text = _("READING"),
            face = Font:getFace("smallinfofont", 15),
            bold = true,
        },
    }

    local recent = get_recent_books(1)
    local book = recent[1]
    local reading_widget
    if book then
        local card_w = inner_w - Screen:scaleBySize(40)
        local book_group = VerticalGroup:new{
            align = "left",
            TextWidget:new{
                text = _("Continue reading"),
                face = Font:getFace("smallinfofont", 15),
                fgcolor = Blitbuffer.COLOR_DARK_GRAY,
            },
            VerticalSpan:new{ width = Screen:scaleBySize(6) },
            TextWidget:new{
                text = book.title,
                face = Font:getFace("cfont", 23),
                bold = true,
                max_width = card_w,
            },
        }
        if book.percent then
            table.insert(book_group, VerticalSpan:new{ width = Screen:scaleBySize(12) })
            table.insert(book_group, ProgressWidget:new{
                width = card_w,
                height = Screen:scaleBySize(10),
                percentage = math.max(0, math.min(1, book.percent)),
                margin_v = 0,
                margin_h = 0,
                bordersize = Size.border.thin,
                bgcolor = Blitbuffer.COLOR_WHITE,
                fillcolor = Blitbuffer.COLOR_BLACK,
            })
            table.insert(book_group, VerticalSpan:new{ width = Screen:scaleBySize(6) })
            table.insert(book_group, TextWidget:new{
                text = string.format("%d%% complete · Tap to open", math.floor(book.percent * 100 + 0.5)),
                face = Font:getFace("smallinfofont", 14),
                fgcolor = Blitbuffer.COLOR_DARK_GRAY,
            })
        else
            table.insert(book_group, VerticalSpan:new{ width = Screen:scaleBySize(6) })
            table.insert(book_group, TextWidget:new{
                text = _("Tap to resume"),
                face = Font:getFace("smallinfofont", 14),
                fgcolor = Blitbuffer.COLOR_DARK_GRAY,
            })
        end
        reading_widget = make_tappable_card(book_group, inner_w, function()
            self.deck:openBook(book.file)
        end)
    else
        local empty_group = VerticalGroup:new{
            align = "left",
            TextWidget:new{
                text = _("No recent book yet"),
                face = Font:getFace("cfont", 20),
                bold = true,
            },
            VerticalSpan:new{ width = Screen:scaleBySize(6) },
            TextWidget:new{
                text = _("Tap Books below to open your library."),
                face = Font:getFace("smallinfofont", 15),
                fgcolor = Blitbuffer.COLOR_DARK_GRAY,
            },
        }
        reading_widget = make_tappable_card(empty_group, inner_w, function()
            self.deck:openLibrary()
        end)
    end

    -- Section 3: Simple Bottom Navigation Bar
    local bottom_actions = ButtonTable:new{
        width = inner_w,
        buttons = {
            {
                {
                    text = _("Books & Library"),
                    callback = function()
                        self.deck:openLibrary()
                    end,
                },
                {
                    text = _("Chat History"),
                    callback = function()
                        self.deck:openNotebookHistory()
                    end,
                },
            },
        },
    }

    local body = VerticalGroup:new{
        align = "center",
        VerticalSpan:new{ width = Screen:scaleBySize(26) },
        hermes_heading,
        VerticalSpan:new{ width = Screen:scaleBySize(10) },
        hermes_card,
        VerticalSpan:new{ width = Screen:scaleBySize(34) },
        reading_heading,
        VerticalSpan:new{ width = Screen:scaleBySize(10) },
        reading_widget,
        VerticalSpan:new{ width = Screen:scaleBySize(28) },
        LineWidget:new{
            dimen = Geom:new{ w = inner_w, h = Size.line.thin },
            background = Blitbuffer.COLOR_GRAY,
        },
        VerticalSpan:new{ width = Screen:scaleBySize(20) },
        bottom_actions,
    }

    local root = VerticalGroup:new{
        align = "center",
        self.title_bar,
        CenterContainer:new{
            dimen = Geom:new{ w = W, h = H - title_h },
            body,
        },
    }

    self[1] = FrameContainer:new{
        width = W,
        height = H,
        padding = 0,
        margin = 0,
        bordersize = 0,
        background = Blitbuffer.COLOR_WHITE,
        root,
    }
end

function DeckScreen:updateBridgeLabel(label)
    self.bridge_label = label
    if self.title_bar and self.title_bar.setSubTitle then
        self.title_bar:setSubTitle(self:statusSubtitle(), true)
        UIManager:setDirty(self, "ui")
    end
end

function DeckScreen:onCloseWidget()
    if self.deck and self.deck._view == self then
        self.deck._view = nil
    end
end

-- ---- DECK actions ---------------------------------------------------------

function DECK:showDeck()
    if self._view then
        UIManager:setDirty(self._view, "ui")
        return
    end
    local view = DeckScreen:new{ deck = self }
    self._view = view
    UIManager:show(view)
    UIManager:setDirty(view, "full")

    -- Probe bridge asynchronously after the screen paints so boot never stalls.
    UIManager:scheduleIn(0.2, function()
        if self._view ~= view then return end
        local url, info = Bridge.probe(nil, 2)
        if self._view ~= view then return end
        if url then
            self._last_bridge_url = url
            view:updateBridgeLabel(_("Hermes ready"))
        elseif info == "not configured" then
            view:updateBridgeLabel(_("Setup needed"))
        else
            view:updateBridgeLabel(_("Hermes offline"))
        end
    end)
end

function DECK:closeDeck()
    if self._view then
        local view = self._view
        self._view = nil
        UIManager:close(view)
        UIManager:setDirty(nil, "partial")
    end
end

function DECK:openBook(file)
    if not file or file == "" then return end
    self:closeDeck()
    UIManager:nextTick(function()
        local ReaderUI = require("apps/reader/readerui")
        ReaderUI:showReader(file)
    end)
end

function DECK:openLibrary()
    self:closeDeck()
    UIManager:nextTick(function()
        local ok, FileManager = pcall(require, "apps/filemanager/filemanager")
        if ok and FileManager and FileManager.instance and FileManager.instance.file_chooser then
            local ok_lfs, lfs = pcall(require, "libs/libkoreader-lfs")
            if ok_lfs and lfs and lfs.attributes("/mnt/us/books", "mode") == "directory" then
                FileManager.instance.file_chooser:changeToPath("/mnt/us/books")
            end
        end
    end)
end

function DECK:dispatchNotebookEvent(event_name)
    local handled = UIManager:broadcastEvent(Event:new(event_name))
    if not handled then
        UIManager:show(InfoMessage:new{
            text = _("Hermes Notebook plugin is not loaded."),
            timeout = 4,
        })
    end
end

function DECK:openNotebook()
    self:dispatchNotebookEvent("NotebookOpen")
end

function DECK:openNotebookNewPaper()
    self:dispatchNotebookEvent("NotebookNewPaper")
end

function DECK:openNotebookHistory()
    self:dispatchNotebookEvent("NotebookOpenHistory")
end

function DECK:openArtStudio()
    local handled = UIManager:broadcastEvent(Event:new("ArtStudioOpen"))
    if not handled then
        UIManager:show(InfoMessage:new{
            text = _("Hermes Art Studio plugin is not loaded."),
            timeout = 4,
        })
    end
end

function DECK:showMenu()
    local dialog
    dialog = ButtonDialog:new{
        title = _("Hermes Deck"),
        buttons = {
            {
                {
                    text = _("Bridge Settings"),
                    callback = function()
                        UIManager:close(dialog)
                        self:dispatchNotebookEvent("NotebookOpenSettings")
                    end,
                },
            },
            {
                {
                    text = _("Test Hermes Connection"),
                    callback = function()
                        UIManager:close(dialog)
                        local url, info = Bridge.probe(nil, 4)
                        if url then
                            if self._view then
                                self._view:updateBridgeLabel(_("Hermes ready"))
                            end
                            UIManager:show(InfoMessage:new{
                                text = T(_("Connected to Hermes bridge:\n%1"), url),
                                timeout = 4,
                            })
                        else
                            if self._view then
                                self._view:updateBridgeLabel(_("Hermes offline"))
                            end
                            UIManager:show(InfoMessage:new{
                                text = T(_("Cannot reach Hermes bridge (%1).\nOpen Bridge Settings to check URL and key."), tostring(info)),
                                timeout = 5,
                            })
                        end
                    end,
                },
            },
            {
                {
                    text = _("Stock KOReader File Browser"),
                    callback = function()
                        UIManager:close(dialog)
                        self:closeDeck()
                    end,
                },
            },
            {
                {
                    text = _("Reboot Kindle"),
                    callback = function()
                        UIManager:close(dialog)
                        UIManager:show(ConfirmBox:new{
                            text = _("Cleanly reboot the Kindle?"),
                            ok_text = _("Reboot"),
                            ok_callback = function()
                                os.execute("lipc-set-prop com.lab126.powerd powerOff 1 2>/dev/null &")
                            end,
                        })
                    end,
                },
            },
        },
    }
    UIManager:show(dialog)
end

-- ---- KOReader integration -------------------------------------------------

function DECK:init()
    self.ui.menu:registerToMainMenu(self)
    if Dispatcher and Dispatcher.registerAction then
        Dispatcher:registerAction("hermes_deck_open", {
            category = "none",
            event = "HermesDeckOpen",
            title = _("Open Hermes Deck"),
            general = true,
        })
    end
    if G_reader_settings and G_reader_settings:readSetting("start_with") == "hermes_deck"
       and self.ui and not self.ui.document then
        UIManager:nextTick(function() self:showDeck() end)
    end
end

function DECK:onHermesDeckOpen()
    self:showDeck()
    return true
end

function DECK:addToMainMenu(menu_items)
    menu_items.hermes_deck = {
        text = _("Hermes Deck"),
        sorting_hint = "tools",
        callback = function() self:showDeck() end,
        keep_menu_open = false,
    }
end

-- Patch FileManagerMenu.getStartWithMenuTable so "Hermes Deck" appears cleanly
-- in KOReader's "Start with" radio menu.
local ok_menu, FileManagerMenu = pcall(require, "apps/filemanager/filemanagermenu")
if ok_menu and FileManagerMenu and FileManagerMenu.getStartWithMenuTable and not FileManagerMenu._hermes_deck_patched then
    FileManagerMenu._hermes_deck_patched = true
    local orig = FileManagerMenu.getStartWithMenuTable
    FileManagerMenu.getStartWithMenuTable = function(fm_self)
        local entry = orig(fm_self)
        local sub = entry and entry.sub_item_table
        if type(sub) == "table" then
            local exists = false
            for _idx, it in ipairs(sub) do
                if it.text == _("Hermes Deck") then
                    exists = true
                    break
                end
            end
            if not exists then
                table.insert(sub, {
                    text = _("Hermes Deck"),
                    checked_func = function()
                        return G_reader_settings:readSetting("start_with", "filemanager") == "hermes_deck"
                    end,
                    callback = function()
                        G_reader_settings:saveSetting("start_with", "hermes_deck")
                    end,
                    radio = true,
                })
            end
            local orig_text_func = entry.text_func
            entry.text_func = function()
                if G_reader_settings:readSetting("start_with") == "hermes_deck" then
                    return T(_("Start with: %1"), _("Hermes Deck"))
                end
                if orig_text_func then return orig_text_func() end
                return _("Start with")
            end
        end
        return entry
    end
end

-- Return the WidgetContainer subclass directly (required by KOReader PluginLoader).
return DECK
