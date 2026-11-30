--[[--
Hermes Notebook — paper-first handwriting, chat, and Live HTML pages for Kindle Scribe.

Workflow:
  * Write directly on paper (or on top of a Live HTML page built by Hermes)
  * Tap Send -> Hermes reads your handwriting, replies cleanly, and renders any new/updated HTML page
  * Tap Edit Page -> send your ink annotations/markups with intent="redline" to revise the HTML page
  * Tap New Paper -> start a fresh blank paper sheet and new conversation
  * Tap Chat -> read the full back-and-forth conversation anytime
  * Tap Type -> send a quick typed note or HTML build/edit request
  * Tap Home (top-left) -> always 1 tap back out to Hermes Deck / KOReader

Verified against KOReader v2026.07.1 on Kindle Scribe.
--]]

local Blitbuffer = require("ffi/blitbuffer")
local ButtonDialog = require("ui/widget/buttondialog")
local ButtonTable = require("ui/widget/buttontable")
local ConfirmBox = require("ui/widget/confirmbox")
local Device = require("device")
local Dispatcher = require("dispatcher")
local Event = require("ui/event")
local FrameContainer = require("ui/widget/container/framecontainer")
local Geom = require("ui/geometry")
local InfoMessage = require("ui/widget/infomessage")
local InputContainer = require("ui/widget/container/inputcontainer")
local InputDialog = require("ui/widget/inputdialog")
local LineWidget = require("ui/widget/linewidget")
local Menu = require("ui/widget/menu")
local MultiInputDialog = require("ui/widget/multiinputdialog")
local Size = require("ui/size")
local TextViewer = require("ui/widget/textviewer")
local TitleBar = require("ui/widget/titlebar")
local UIManager = require("ui/uimanager")
local VerticalGroup = require("ui/widget/verticalgroup")
local WidgetContainer = require("ui/widget/container/widgetcontainer")
local _ = require("gettext")
local T = require("ffi/util").template

local Http = require("hermes_nb_http")
local InkCanvas = require("hermes_nb_canvas")

local Screen = Device.screen
local INK_DIR = "/mnt/us/koreader/notebook"
local INK_PATH = INK_DIR .. "/ink.png"

local NOTEBOOK = WidgetContainer:extend{
    name = "notebook",
    is_doc_only = false,
}

-- ---- NotebookScreen top-level widget --------------------------------------

local NotebookScreen = InputContainer:extend{
    covers_fullscreen = true,
    plugin = nil,
}

function NotebookScreen:init()
    local W = Screen:getWidth()
    local H = Screen:getHeight()
    self.dimen = Geom:new{ x = 0, y = 0, w = W, h = H }

    self.title_bar = TitleBar:new{
        width = W,
        fullscreen = true,
        align = "left",
        with_bottom_line = true,
        title = self:computeTitle(),
        subtitle = self:computeSubtitle(),
        left_icon = "home",
        left_icon_tap_callback = function()
            self.plugin:closeAndGoHome()
        end,
        right_icon = "appbar.menu",
        right_icon_tap_callback = function()
            self.plugin:showMoreMenu()
        end,
    }

    self.toolbar = ButtonTable:new{
        width = W,
        sep_width = Size.line.thin,
        buttons = {
            {
                {
                    text = _("New Paper"),
                    callback = function()
                        self.plugin:confirmNewPaper()
                    end,
                },
                {
                    text = _("Undo"),
                    callback = function()
                        if self.canvas then self.canvas:undo() end
                    end,
                },
                {
                    text = _("Clear"),
                    callback = function()
                        if self.canvas then self.canvas:clearInk() end
                    end,
                },
                {
                    text = _("Chat"),
                    callback = function()
                        self.plugin:openCurrentChat()
                    end,
                },
                {
                    text = _("Type"),
                    callback = function()
                        self.plugin:openTypeDialog()
                    end,
                },
                {
                    text = _("Edit Page"),
                    callback = function()
                        self.plugin:sendInk("redline")
                    end,
                },
                {
                    text = _("Send"),
                    callback = function()
                        self.plugin:sendInk(nil)
                    end,
                },
            },
        },
    }

    local title_h = self.title_bar:getHeight()
    local bar_h = self.toolbar:getSize().h
    local divider_h = Size.line.medium
    local canvas_h = math.max(Screen:scaleBySize(200), H - title_h - bar_h - divider_h)

    local cfg = self.plugin:cfg()
    self.canvas = InkCanvas:new{
        width = W,
        height = canvas_h,
        ruled_paper = cfg.ruled_paper,
        pen_enabled = true,
        page_data = self.plugin._page_data,
        dialog = self,
        on_strokes_changed = function()
            self:refreshHeader()
        end,
    }

    local layout = VerticalGroup:new{
        align = "center",
        self.title_bar,
        self.toolbar,
        LineWidget:new{
            dimen = Geom:new{ w = W, h = divider_h },
            background = Blitbuffer.COLOR_BLACK,
        },
        self.canvas,
    }

    self[1] = FrameContainer:new{
        width = W,
        height = H,
        padding = 0,
        margin = 0,
        bordersize = 0,
        background = Blitbuffer.COLOR_WHITE,
        layout,
    }
end

function NotebookScreen:computeTitle()
    local page = self.plugin._page_data
    if page and not page.is_blank and page.title and page.title ~= "" then
        return page.title
    end
    return _("Hermes Paper")
end

function NotebookScreen:computeSubtitle()
    local cfg = self.plugin:cfg()
    local parts = {}
    if cfg.base == "" and cfg.lan_base == "" then
        return _("Not configured — tap menu -> Bridge Settings")
    end
    local page = self.plugin._page_data
    if self.plugin._offline then
        parts[#parts + 1] = _("Offline")
    elseif page and not page.is_blank then
        parts[#parts + 1] = _("HTML page")
    else
        parts[#parts + 1] = _("Blank paper")
    end
    local count = self.canvas and self.canvas:strokeCount() or 0
    if count > 0 then
        parts[#parts + 1] = string.format("%d %s", count, count == 1 and _("stroke") or _("strokes"))
    end
    if self.plugin._session_title and self.plugin._session_title ~= "" then
        parts[#parts + 1] = self.plugin._session_title
    elseif cfg.session_id ~= "" then
        parts[#parts + 1] = _("Chat active")
    else
        parts[#parts + 1] = _("New chat")
    end
    return table.concat(parts, "  ·  ")
end

function NotebookScreen:refreshHeader()
    if self.title_bar then
        if self.title_bar.setTitle then
            self.title_bar:setTitle(self:computeTitle(), true)
        end
        if self.title_bar.setSubTitle then
            self.title_bar:setSubTitle(self:computeSubtitle(), true)
        end
        UIManager:setDirty(self, "ui")
    end
end

function NotebookScreen:applyPageData(page_data)
    self.plugin._page_data = page_data
    if self.canvas then
        self.canvas:setPageData(page_data)
    end
    self:refreshHeader()
    UIManager:setDirty(self, "partial")
end

function NotebookScreen:onShow()
    if self.canvas then
        self.canvas:attachStylus()
    end
end

function NotebookScreen:onCloseWidget()
    if self.canvas then
        self.canvas:detachStylus()
    end
    if self.plugin and self.plugin._view == self then
        self.plugin._view = nil
    end
end

-- ---- plugin config & lifecycle --------------------------------------------

function NOTEBOOK:cfg()
    if not self._cfg then
        self._cfg = Http.load_config()
    end
    return self._cfg
end

function NOTEBOOK:save_cfg()
    Http.save_config(self:cfg())
end

function NOTEBOOK:pauseStylus()
    if self._view and self._view.canvas then
        self._view.canvas:detachStylus()
    end
end

function NOTEBOOK:resumeStylus()
    if self._view and self._view.canvas then
        self._view.canvas:attachStylus()
    end
end

function NOTEBOOK:ensureOpen()
    if not self._view then
        local view = NotebookScreen:new{ plugin = self }
        self._view = view
        UIManager:show(view)
        UIManager:setDirty(view, "full")
        view:onShow()
    else
        self:resumeStylus()
        self._view:refreshHeader()
        UIManager:setDirty(self._view, "partial")
    end
end

function NOTEBOOK:closeNotebook()
    if self._view then
        local view = self._view
        self._view = nil
        if view.canvas then view.canvas:detachStylus() end
        UIManager:close(view)
        UIManager:setDirty(nil, "partial")
    end
end

function NOTEBOOK:closeAndGoHome()
    self:closeNotebook()
    if not (self.ui and self.ui.document) then
        UIManager:nextTick(function()
            UIManager:broadcastEvent(Event:new("HermesDeckOpen"))
        end)
    end
end

-- ---- Live Page sync & New Paper -------------------------------------------

function NOTEBOOK:refreshLivePage(silent)
    local cfg = self:cfg()
    if cfg.base == "" and cfg.lan_base == "" then
        self._offline = true
        self._page_data = { is_blank = true, body = "", css = "", title = "" }
        if self._view then self._view:applyPageData(self._page_data) end
        return false
    end
    local page, err = Http.fetch_live_page(cfg)
    if page then
        self._offline = false
        self._page_data = page
        if self._view then
            self._view:applyPageData(page)
        end
        return true
    end
    self._offline = true
    if self._view then self._view:refreshHeader() end
    if not silent then
        UIManager:show(InfoMessage:new{
            text = T(_("Could not load Live Page:\n%1"), tostring(err)),
            timeout = 4,
        })
    end
    return false
end

function NOTEBOOK:startNewPaper()
    local cfg = self:cfg()
    cfg.session_id = ""
    self._session_title = ""
    self:save_cfg()

    local base_rev = self._page_data and self._page_data.revision or ""
    if cfg.base ~= "" or cfg.lan_base ~= "" then
        local page = Http.create_blank_paper(cfg, base_rev)
        self._page_data = {
            is_blank = true,
            body = "",
            css = "",
            title = (page and page.title) or "Blank page",
            revision = (page and page.revision) or "",
        }
        self._offline = (page == nil)
    else
        self._page_data = { is_blank = true, body = "", css = "", title = "", revision = "" }
    end

    self:ensureOpen()
    if self._view and self._view.canvas then
        self._view.canvas:clearInk()
        self._view:applyPageData(self._page_data)
    end
end

function NOTEBOOK:confirmNewPaper()
    local has_ink = self._view and self._view.canvas and self._view.canvas:hasInk()
    local has_html = self._view and self._view.canvas and self._view.canvas:isShowingHtml()
    if not has_ink and not has_html then
        self:startNewPaper()
        return
    end
    self:pauseStylus()
    UIManager:show(ConfirmBox:new{
        text = _("Start a fresh blank paper page?\n(Your previous page is saved in history.)"),
        ok_text = _("New Paper"),
        ok_callback = function()
            self:startNewPaper()
            self:resumeStylus()
        end,
        cancel_callback = function()
            self:resumeStylus()
        end,
    })
end

-- ---- Sending notes & showing replies --------------------------------------

function NOTEBOOK:sendPayload(payload, consume_ink)
    local cfg = self:cfg()
    if cfg.base == "" and cfg.lan_base == "" then
        self:openSettingsDialog()
        return
    end

    -- Include Live Page context whenever a page revision is loaded so Hermes
    -- knows it can build or edit HTML pages directly.
    if self._page_data then
        payload.source = "live-page"
        if self._page_data.revision and self._page_data.revision ~= "" then
            payload.livePageRevision = self._page_data.revision
        end
    end

    self:pauseStylus()
    local busy = InfoMessage:new{
        text = _("Sending to Hermes…"),
        dismissable = false,
    }
    UIManager:show(busy)
    UIManager:forceRePaint()

    local data, err = Http.send_note(cfg, payload)
    UIManager:close(busy)

    if not data then
        UIManager:show(InfoMessage:new{
            text = T(_("Could not reach Hermes:\n%1\n\nYour ink is still on the page."), tostring(err)),
            timeout = 6,
        })
        self:resumeStylus()
        return
    end

    self._offline = false
    if data.sessionId and data.sessionId ~= "" then
        cfg.session_id = data.sessionId
        self:save_cfg()
    end
    if data.title and data.title ~= "" then
        self._session_title = data.title
    end
    if consume_ink and self._view and self._view.canvas then
        self._view.canvas:clearInk()
    end

    -- When Hermes built or edited the HTML page, fetch the updated content
    -- immediately so it is ready as soon as the user closes the reply.
    local page_updated = (data.pageChanged == true) or (type(data.page) == "table")
    if page_updated then
        self:refreshLivePage(true)
    elseif self._view then
        self._view:refreshHeader()
    end

    self:showReply(data, page_updated)
end

function NOTEBOOK:sendInk(intent)
    if not self._view or not self._view.canvas then return end
    local canvas = self._view.canvas
    if not canvas:hasInk() then
        local msg = intent == "redline"
            and _("Circle or write your edits on the page first, then tap Edit Page.")
            or _("Write something on the paper first, then tap Send.")
        UIManager:show(InfoMessage:new{ text = msg, timeout = 3 })
        return
    end

    pcall(function() os.execute("mkdir -p " .. INK_DIR) end)
    local include_page = canvas:isShowingHtml()
    local ok_png, png_err = canvas:exportPNG(INK_PATH, include_page)
    if not ok_png then
        UIManager:show(InfoMessage:new{
            text = T(_("Could not capture handwriting:\n%1"), tostring(png_err)),
            timeout = 5,
        })
        return
    end

    local f = io.open(INK_PATH, "rb")
    if not f then
        UIManager:show(InfoMessage:new{ text = _("Could not read captured ink image."), timeout = 4 })
        return
    end
    local bytes = f:read("*a")
    f:close()
    os.remove(INK_PATH)

    local payload = {
        imageDataUrl = "data:image/png;base64," .. Http.b64encode(bytes),
    }
    if intent and intent ~= "" then
        payload.intent = intent
    end
    self:sendPayload(payload, true)
end

function NOTEBOOK:showReply(data, page_updated)
    self:pauseStylus()
    local title = page_updated and _("Hermes · Page Updated") or _("Hermes")
    local back_label = page_updated and _("View Updated Page") or _("Back to Paper")
    local tv
    tv = TextViewer:new{
        title = title,
        text = (data and data.text) or "",
        width = Screen:getWidth(),
        height = Screen:getHeight(),
        buttons_table = {
            {
                {
                    text = back_label,
                    callback = function()
                        UIManager:close(tv)
                        self:resumeStylus()
                        if self._view then
                            UIManager:setDirty(self._view, "partial")
                        end
                    end,
                },
                {
                    text = _("Reply (Type)"),
                    callback = function()
                        UIManager:close(tv)
                        self:openTypeDialog()
                    end,
                },
                {
                    text = _("Full Chat"),
                    callback = function()
                        UIManager:close(tv)
                        self:openCurrentChat()
                    end,
                },
            },
        },
    }
    UIManager:show(tv)
end

-- ---- Typing, Chat Transcript, and Past Chats ------------------------------

function NOTEBOOK:openTypeDialog()
    self:pauseStylus()
    local W = Screen:getWidth()
    local dialog
    dialog = InputDialog:new{
        title = _("Message Hermes"),
        input_hint = _("Write a note, ask a question, or ask Hermes to build/edit a page…"),
        width = W - Screen:scaleBySize(40),
        allow_newline = true,
        buttons = {
            {
                {
                    text = _("Cancel"),
                    id = "close",
                    callback = function()
                        UIManager:close(dialog)
                        self:resumeStylus()
                    end,
                },
                {
                    text = _("Send"),
                    callback = function()
                        local txt = dialog:getInputText() or ""
                        UIManager:close(dialog)
                        if txt:match("%S") then
                            self:sendPayload({ text = txt }, false)
                        else
                            self:resumeStylus()
                        end
                    end,
                },
            },
        },
    }
    UIManager:show(dialog)
    if dialog.onShowKeyboard then
        dialog:onShowKeyboard()
    end
end

function NOTEBOOK:openCurrentChat()
    local cfg = self:cfg()
    if cfg.session_id == "" then
        self:openHistoryMenu()
        return
    end
    self:openSessionTranscript(cfg.session_id)
end

function NOTEBOOK:openSessionTranscript(session_id)
    self:pauseStylus()
    local cfg = self:cfg()
    local session, err = Http.get_session(cfg, session_id)
    local title = (session and session.title and session.title ~= "" and session.title) or _("Hermes Chat")
    local text = session and Http.format_transcript(session.messages) or T(_("Could not load chat:\n%1"), tostring(err))

    local tv
    tv = TextViewer:new{
        title = title,
        text = text,
        width = Screen:getWidth(),
        height = Screen:getHeight(),
        buttons_table = {
            {
                {
                    text = _("Use This Chat"),
                    callback = function()
                        UIManager:close(tv)
                        cfg.session_id = session_id
                        self._session_title = title
                        self:save_cfg()
                        self:ensureOpen()
                    end,
                },
                {
                    text = _("Reply (Type)"),
                    callback = function()
                        UIManager:close(tv)
                        cfg.session_id = session_id
                        self._session_title = title
                        self:save_cfg()
                        self:openTypeDialog()
                    end,
                },
                {
                    text = _("All Chats"),
                    callback = function()
                        UIManager:close(tv)
                        self:openHistoryMenu()
                    end,
                },
                {
                    text = _("Back"),
                    callback = function()
                        UIManager:close(tv)
                        self:resumeStylus()
                    end,
                },
            },
        },
    }
    UIManager:show(tv)
end

function NOTEBOOK:openHistoryMenu()
    self:pauseStylus()
    local cfg = self:cfg()
    local sessions, err = Http.list_sessions(cfg)

    local menu
    local items = {
        {
            text = _("+ Start New Paper & Chat"),
            bold = true,
            callback = function()
                UIManager:close(menu)
                self:startNewPaper()
            end,
        },
    }
    if sessions then
        for _idx, s in ipairs(sessions) do
            items[#items + 1] = {
                text = (s.title and s.title ~= "" and s.title) or s.id,
                mandatory = string.format("%d msg", tonumber(s.count) or 0),
                callback = function()
                    UIManager:close(menu)
                    self:openSessionTranscript(s.id)
                end,
            }
        end
    else
        items[#items + 1] = {
            text = T(_("Could not load chats (%1)"), tostring(err)),
            callback = function()
                UIManager:close(menu)
                self:resumeStylus()
            end,
        }
    end

    menu = Menu:new{
        title = _("Hermes Chats & Pages"),
        item_table = items,
        width = Screen:getWidth(),
        height = Screen:getHeight(),
        single_line = false,
        close_callback = function()
            UIManager:close(menu)
            self:resumeStylus()
        end,
    }
    UIManager:show(menu)
end

-- ---- Menu & Settings ------------------------------------------------------

function NOTEBOOK:showMoreMenu()
    self:pauseStylus()
    local cfg = self:cfg()
    local dialog
    dialog = ButtonDialog:new{
        title = _("Hermes Notebook"),
        buttons = {
            {
                {
                    text = _("Refresh HTML Page"),
                    callback = function()
                        UIManager:close(dialog)
                        self:refreshLivePage(false)
                        self:resumeStylus()
                    end,
                },
            },
            {
                {
                    text = _("Past Chats & Pages"),
                    callback = function()
                        UIManager:close(dialog)
                        self:openHistoryMenu()
                    end,
                },
            },
            {
                {
                    text = cfg.ruled_paper and _("Switch to Blank Paper (No Lines)") or _("Switch to Ruled Paper"),
                    callback = function()
                        UIManager:close(dialog)
                        cfg.ruled_paper = not cfg.ruled_paper
                        self:save_cfg()
                        if self._view and self._view.canvas then
                            self._view.canvas.ruled_paper = cfg.ruled_paper
                            UIManager:setDirty(self._view, "partial")
                        end
                        self:resumeStylus()
                    end,
                },
            },
            {
                {
                    text = _("Bridge Settings"),
                    callback = function()
                        UIManager:close(dialog)
                        self:openSettingsDialog()
                    end,
                },
            },
            {
                {
                    text = _("Close Menu"),
                    callback = function()
                        UIManager:close(dialog)
                        self:resumeStylus()
                    end,
                },
            },
        },
    }
    UIManager:show(dialog)
end

function NOTEBOOK:openSettingsDialog()
    self:pauseStylus()
    local cfg = self:cfg()
    local dialog
    dialog = MultiInputDialog:new{
        title = _("Hermes Bridge Settings"),
        fields = {
            {
                description = _("Primary Bridge URL (Tailscale or LAN)"),
                text = cfg.base or "",
                hint = "http://100.x.y.z:8791",
            },
            {
                description = _("Fallback LAN URL (optional)"),
                text = cfg.lan_base or "",
                hint = "http://192.168.1.x:8791",
            },
            {
                description = _("Bridge Remote Key"),
                text = cfg.key or "",
                hint = _("x-diary-remote-key"),
            },
        },
        buttons = {
            {
                {
                    text = _("Cancel"),
                    id = "close",
                    callback = function()
                        UIManager:close(dialog)
                        self:resumeStylus()
                    end,
                },
                {
                    text = _("Save"),
                    is_enter_default = true,
                    callback = function()
                        local fields = dialog:getFields()
                        cfg.base = (fields[1] or ""):gsub("%s+", ""):gsub("/+$", "")
                        cfg.lan_base = (fields[2] or ""):gsub("%s+", ""):gsub("/+$", "")
                        cfg.key = (fields[3] or ""):gsub("^%s+", ""):gsub("%s+$", "")
                        self:save_cfg()
                        Http.reset_active_base()
                        UIManager:close(dialog)
                        if self._view then
                            self:refreshLivePage(true)
                            self:resumeStylus()
                        end
                        UIManager:show(InfoMessage:new{
                            text = _("Bridge settings saved."),
                            timeout = 2,
                        })
                    end,
                },
            },
        },
    }
    UIManager:show(dialog)
    if dialog.onShowKeyboard then
        dialog:onShowKeyboard()
    end
end

-- ---- KOReader integration & events ----------------------------------------

function NOTEBOOK:init()
    self.ui.menu:registerToMainMenu(self)
    if Dispatcher and Dispatcher.registerAction then
        Dispatcher:registerAction("notebook_open", {
            category = "none",
            event = "NotebookOpen",
            title = _("Open Hermes Notebook"),
            general = true,
        })
        Dispatcher:registerAction("notebook_new_paper", {
            category = "none",
            event = "NotebookNewPaper",
            title = _("Hermes: New Paper Page"),
            general = true,
        })
    end
end

function NOTEBOOK:addToMainMenu(menu_items)
    menu_items.notebook = {
        text = _("Hermes Notebook"),
        sorting_hint = "tools",
        callback = function()
            self:onNotebookOpen()
        end,
        keep_menu_open = false,
    }
end

function NOTEBOOK:onNotebookOpen()
    local ok, err = pcall(function()
        self:ensureOpen()
        UIManager:scheduleIn(0.1, function()
            if self._view then
                self:refreshLivePage(true)
            end
        end)
    end)
    if not ok then
        UIManager:show(TextViewer:new{
            title = _("Hermes Notebook Error"),
            text = tostring(err),
        })
    end
    return true
end

function NOTEBOOK:onNotebookNewPaper()
    local ok, err = pcall(function()
        self:startNewPaper()
    end)
    if not ok then
        UIManager:show(TextViewer:new{
            title = _("Hermes Notebook Error"),
            text = tostring(err),
        })
    end
    return true
end

function NOTEBOOK:onNotebookOpenHistory()
    local ok, err = pcall(function()
        self:ensureOpen()
        self:openHistoryMenu()
    end)
    if not ok then
        UIManager:show(TextViewer:new{
            title = _("Hermes Notebook Error"),
            text = tostring(err),
        })
    end
    return true
end

function NOTEBOOK:onNotebookOpenSettings()
    local ok, err = pcall(function()
        self:openSettingsDialog()
    end)
    if not ok then
        UIManager:show(TextViewer:new{
            title = _("Hermes Notebook Error"),
            text = tostring(err),
        })
    end
    return true
end

return NOTEBOOK
