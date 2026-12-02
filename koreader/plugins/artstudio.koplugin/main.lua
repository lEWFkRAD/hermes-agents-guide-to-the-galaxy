--[[--
Hermes Art Studio — draw sketches, generate artwork with Hermes image models,
and draw edits right on top of the generated image on Kindle Scribe.

Workflow:
  * Draw with the stylus (cycle Fine / Med / Bold / Shade / White brushes; use eraser tip)
  * Tap Make Art (or Prompt) -> Hermes generates artwork and shows it right on the canvas
  * Draw edits/circles/notes directly over the artwork -> tap Edit Art (or Prompt) -> Hermes revises and sends it back
  * Tap Gallery (in top-right menu) -> switch back to any earlier version
  * Tap Home (top-left) -> instant return to Hermes Deck / KOReader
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
local Size = require("ui/size")
local TextViewer = require("ui/widget/textviewer")
local TitleBar = require("ui/widget/titlebar")
local UIManager = require("ui/uimanager")
local VerticalGroup = require("ui/widget/verticalgroup")
local WidgetContainer = require("ui/widget/container/widgetcontainer")
local _ = require("gettext")
local T = require("ffi/util").template

local ArtCanvas = require("hermes_art_canvas")
local ArtHttp = require("hermes_art_http")

local Screen = Device.screen
local ART_DIR = "/mnt/us/koreader/artstudio"
local CURRENT_ART_PATH = ART_DIR .. "/current.png"
local COMPOSITE_PNG = ART_DIR .. "/sketch.png"
local STROKES_PNG = ART_DIR .. "/strokes.png"

local ART = WidgetContainer:extend{
    name = "artstudio",
    is_doc_only = false,
}

-- ---- ArtScreen top-level widget -------------------------------------------

local ArtScreen = InputContainer:extend{
    covers_fullscreen = true,
    plugin = nil,
}

function ArtScreen:init()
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
            self.plugin:showMenu()
        end,
    }

    local cfg = self.plugin:cfg()
    local initial_canvas_h = math.max(Screen:scaleBySize(240), H - self.title_bar:getHeight() - Screen:scaleBySize(90))
    self.canvas = ArtCanvas:new{
        width = W,
        height = initial_canvas_h,
        brush_index = cfg.brush_index,
        pen_enabled = true,
        artwork_path = self.plugin._artwork_file,
        dialog = self,
        on_change = function()
            self:refreshHeader()
        end,
    }

    self.toolbar = ButtonTable:new{
        width = W,
        sep_width = Size.line.thin,
        buttons = {
            {
                {
                    text = _("New"),
                    callback = function()
                        self.plugin:confirmNewCanvas()
                    end,
                },
                {
                    id = "brush_btn",
                    text_func = function()
                        local b = self.canvas and self.canvas:currentBrush()
                        return _("Brush: ") .. (b and b.label or "Med")
                    end,
                    callback = function()
                        if self.canvas then
                            local b = self.canvas:cycleBrush()
                            local c = self.plugin:cfg()
                            c.brush_index = self.canvas.brush_index
                            ArtHttp.save_art_state(c)
                            if self.toolbar and self.toolbar.button_by_id and self.toolbar.button_by_id.brush_btn then
                                local btn = self.toolbar.button_by_id.brush_btn
                                if btn.setText then btn:setText(_("Brush: ") .. b.label, btn.width) end
                            end
                            self:refreshHeader()
                        end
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
                    text = _("Prompt"),
                    callback = function()
                        self.plugin:openPromptDialog()
                    end,
                },
                {
                    text = _("Edit Art"),
                    callback = function()
                        self.plugin:submitArt("edit", "")
                    end,
                },
                {
                    text = _("Make Art"),
                    callback = function()
                        self.plugin:submitArt("generate", "")
                    end,
                },
            },
        },
    }

    local title_h = self.title_bar:getHeight()
    local bar_h = self.toolbar:getSize().h
    local divider_h = Size.line.medium
    local exact_canvas_h = math.max(Screen:scaleBySize(240), H - title_h - bar_h - divider_h)
    self.canvas.height = exact_canvas_h
    self.canvas.dimen = Geom:new{ x = 0, y = 0, w = W, h = exact_canvas_h }
    if self.plugin._artwork_file then
        self.canvas:setArtworkFile(self.plugin._artwork_file)
    end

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

function ArtScreen:computeTitle()
    local meta = self.plugin._artwork_meta
    if meta and meta.title and meta.title ~= "" then
        return meta.title
    end
    return _("Hermes Art Studio")
end

function ArtScreen:computeSubtitle()
    local cfg = self.plugin:cfg()
    if cfg.base == "" and cfg.lan_base == "" then
        return _("Not configured — open Bridge Settings")
    end
    local parts = {}
    if self.plugin._offline then
        parts[#parts + 1] = _("Offline")
    elseif self.canvas and self.canvas:hasArtwork() then
        parts[#parts + 1] = _("Artwork loaded")
    else
        parts[#parts + 1] = _("Blank canvas")
    end
    local b = self.canvas and self.canvas:currentBrush()
    if b then
        parts[#parts + 1] = _("Brush: ") .. b.label
    end
    local count = self.canvas and self.canvas:strokeCount() or 0
    if count > 0 then
        parts[#parts + 1] = string.format("%d %s", count, count == 1 and _("stroke") or _("strokes"))
    end
    return table.concat(parts, "  ·  ")
end

function ArtScreen:refreshHeader()
    if self.title_bar then
        if self.title_bar.setTitle then self.title_bar:setTitle(self:computeTitle(), true) end
        if self.title_bar.setSubTitle then self.title_bar:setSubTitle(self:computeSubtitle(), true) end
        UIManager:setDirty(self, "ui")
    end
end

function ArtScreen:applyArtwork(file_path, meta)
    self.plugin._artwork_file = file_path
    self.plugin._artwork_meta = meta
    if self.canvas then
        self.canvas:setArtworkFile(file_path)
    end
    self:refreshHeader()
    UIManager:setDirty(self, "full")
end

function ArtScreen:onShow()
    if self.canvas then self.canvas:attachStylus() end
end

function ArtScreen:onCloseWidget()
    if self.canvas then self.canvas:detachStylus() end
    if self.plugin and self.plugin._view == self then
        self.plugin._view = nil
    end
end

-- ---- Plugin lifecycle & config --------------------------------------------

function ART:cfg()
    -- Reload bridge URL/key fresh from shared notebook settings while keeping art session/brush.
    local loaded = ArtHttp.load_config()
    if self._cfg then
        loaded.session_id = self._cfg.session_id
        loaded.brush_index = self._cfg.brush_index
    end
    self._cfg = loaded
    return self._cfg
end

function ART:pauseStylus()
    if self._view and self._view.canvas then self._view.canvas:detachStylus() end
end

function ART:resumeStylus()
    if self._view and self._view.canvas then self._view.canvas:attachStylus() end
end

function ART:ensureOpen()
    if not self._view then
        local view = ArtScreen:new{ plugin = self }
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

function ART:closeStudio()
    if self._view then
        local view = self._view
        self._view = nil
        if view.canvas then view.canvas:detachStylus() end
        UIManager:close(view)
        UIManager:setDirty(nil, "partial")
    end
end

function ART:closeAndGoHome()
    self:closeStudio()
    if not (self.ui and self.ui.document) then
        UIManager:nextTick(function()
            UIManager:broadcastEvent(Event:new("HermesDeckOpen"))
        end)
    end
end

-- ---- Bridge sync, New Canvas, Gallery -------------------------------------

function ART:syncLatestArtwork(silent)
    local cfg = self:cfg()
    if cfg.base == "" and cfg.lan_base == "" then
        self._offline = true
        if self._view then self._view:refreshHeader() end
        return false
    end
    local state, err = ArtHttp.get_state(cfg)
    if not state then
        self._offline = true
        if self._view then self._view:refreshHeader() end
        if not silent then
            UIManager:show(InfoMessage:new{
                text = T(_("Could not sync Art Studio:\n%1"), tostring(err)),
                timeout = 4,
            })
        end
        return false
    end
    self._offline = false
    self._history = state.history or {}
    if state.artwork and state.artwork.hasImage then
        pcall(function() os.execute("mkdir -p " .. ART_DIR) end)
        local ok_dl = ArtHttp.download_artwork(cfg, CURRENT_ART_PATH, state.artwork.id)
        if ok_dl and self._view then
            self._view:applyArtwork(CURRENT_ART_PATH, state.artwork)
            return true
        end
    else
        if self._view then
            self._view:applyArtwork(nil, nil)
        end
    end
    return true
end

function ART:startNewCanvas()
    local cfg = self:cfg()
    cfg.session_id = ""
    ArtHttp.save_art_state(cfg)
    if cfg.base ~= "" or cfg.lan_base ~= "" then
        ArtHttp.new_canvas(cfg)
    end
    os.remove(CURRENT_ART_PATH)
    self._artwork_file = nil
    self._artwork_meta = nil
    self:ensureOpen()
    if self._view then
        if self._view.canvas then self._view.canvas:clearInk() end
        self._view:applyArtwork(nil, nil)
    end
end

function ART:confirmNewCanvas()
    local has_anything = self._view and self._view.canvas
        and (self._view.canvas:hasInk() or self._view.canvas:hasArtwork())
    if not has_anything then
        self:startNewCanvas()
        return
    end
    self:pauseStylus()
    UIManager:show(ConfirmBox:new{
        text = _("Start a fresh blank art canvas?\n(Previous artworks stay saved in Gallery.)"),
        ok_text = _("New Canvas"),
        ok_callback = function()
            self:startNewCanvas()
            self:resumeStylus()
        end,
        cancel_callback = function()
            self:resumeStylus()
        end,
    })
end

function ART:openGallery()
    self:pauseStylus()
    local cfg = self:cfg()
    local state, err = ArtHttp.get_state(cfg)
    local history = (state and state.history) or {}

    local menu
    local items = {
        {
            text = _("+ New Blank Canvas"),
            bold = true,
            callback = function()
                UIManager:close(menu)
                self:startNewCanvas()
            end,
        },
    }
    if #history > 0 then
        for _idx, art in ipairs(history) do
            items[#items + 1] = {
                text = (art.title and art.title ~= "" and art.title) or art.id,
                mandatory = art.ext and string.upper(art.ext) or "IMG",
                callback = function()
                    UIManager:close(menu)
                    local selected = ArtHttp.select_artwork(cfg, art.id)
                    if selected then
                        pcall(function() os.execute("mkdir -p " .. ART_DIR) end)
                        if ArtHttp.download_artwork(cfg, CURRENT_ART_PATH, art.id) then
                            if self._view and self._view.canvas then
                                self._view.canvas:clearInk()
                            end
                            if self._view then
                                self._view:applyArtwork(CURRENT_ART_PATH, selected)
                            end
                        end
                    end
                    self:resumeStylus()
                end,
            }
        end
    elseif err then
        items[#items + 1] = {
            text = T(_("Could not load gallery (%1)"), tostring(err)),
            callback = function()
                UIManager:close(menu)
                self:resumeStylus()
            end,
        }
    else
        items[#items + 1] = {
            text = _("No saved artworks yet."),
            callback = function()
                UIManager:close(menu)
                self:resumeStylus()
            end,
        }
    end

    menu = Menu:new{
        title = _("Art Studio Gallery"),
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

-- ---- Generating & Editing Art with Hermes ---------------------------------

local function read_file_b64(path)
    local f = io.open(path, "rb")
    if not f then return nil end
    local bytes = f:read("*a")
    f:close()
    os.remove(path)
    if not bytes or #bytes == 0 then return nil end
    return "data:image/png;base64," .. ArtHttp.b64encode(bytes)
end

function ART:openPromptDialog()
    self:pauseStylus()
    local W = Screen:getWidth()
    local has_art = self._view and self._view.canvas and self._view.canvas:hasArtwork()
    local dialog
    dialog = InputDialog:new{
        title = has_art and _("Edit Artwork or Generate New") or _("Describe Art for Hermes"),
        input_hint = has_art
            and _("Describe your edit (e.g. 'add a castle where I circled, woodcut ink style')…")
            or _("Describe the art or style (e.g. 'turn my sketch into dramatic sumi-e ink art')…"),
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
                    text = _("Make New Art"),
                    callback = function()
                        local txt = dialog:getInputText() or ""
                        UIManager:close(dialog)
                        self:submitArt("generate", txt)
                    end,
                },
                {
                    text = _("Edit Current"),
                    callback = function()
                        local txt = dialog:getInputText() or ""
                        UIManager:close(dialog)
                        self:submitArt("edit", txt)
                    end,
                },
            },
        },
    }
    UIManager:show(dialog)
    if dialog.onShowKeyboard then dialog:onShowKeyboard() end
end

function ART:submitArt(mode, prompt_text)
    if not self._view or not self._view.canvas then return end
    local cfg = self:cfg()
    if cfg.base == "" and cfg.lan_base == "" then
        UIManager:broadcastEvent(Event:new("NotebookOpenSettings"))
        return
    end

    local canvas = self._view.canvas
    local prompt = (prompt_text or ""):gsub("^%s+", ""):gsub("%s+$", "")
    local has_ink = canvas:hasInk()
    local has_art = canvas:hasArtwork()

    if mode == "edit" and not has_art and not has_ink and prompt == "" then
        UIManager:show(InfoMessage:new{
            text = _("Draw something or tap Prompt first to create artwork."),
            timeout = 3,
        })
        self:resumeStylus()
        return
    end
    if not has_ink and prompt == "" then
        UIManager:show(InfoMessage:new{
            text = _("Draw on the canvas or tap Prompt to tell Hermes what to make."),
            timeout = 3,
        })
        self:resumeStylus()
        return
    end

    local payload = {
        mode = mode or (has_art and "edit" or "generate"),
    }
    if prompt ~= "" then
        payload.prompt = prompt
    end

    if has_ink or has_art then
        pcall(function() os.execute("mkdir -p " .. ART_DIR) end)
        local ok_comp = canvas:exportCompositePNG(COMPOSITE_PNG)
        if ok_comp then
            payload.sketchDataUrl = read_file_b64(COMPOSITE_PNG)
        end
        if has_art and has_ink then
            local ok_str = canvas:exportStrokesPNG(STROKES_PNG)
            if ok_str then
                payload.strokesDataUrl = read_file_b64(STROKES_PNG)
            end
        end
    end

    self:pauseStylus()
    local busy = InfoMessage:new{
        text = mode == "edit"
            and _("Sending edits to Hermes… generating updated artwork.")
            or _("Hermes is creating your artwork… this can take a moment."),
        dismissable = false,
    }
    UIManager:show(busy)
    UIManager:forceRePaint()

    local data, err = ArtHttp.send_art(cfg, payload)
    UIManager:close(busy)

    if not data then
        UIManager:show(InfoMessage:new{
            text = T(_("Art Studio request failed:\n%1\n\nYour drawing is still on the canvas."), tostring(err)),
            timeout = 6,
        })
        self:resumeStylus()
        return
    end

    self._offline = false
    if data.sessionId and data.sessionId ~= "" then
        cfg.session_id = data.sessionId
        ArtHttp.save_art_state(cfg)
    end

    if data.imageChanged and data.artwork then
        pcall(function() os.execute("mkdir -p " .. ART_DIR) end)
        local ok_dl, dl_err = ArtHttp.download_artwork(cfg, CURRENT_ART_PATH, data.artwork.id)
        if ok_dl then
            canvas:clearInk()
            self._view:applyArtwork(CURRENT_ART_PATH, data.artwork)
            if data.text and data.text ~= "" then
                UIManager:show(InfoMessage:new{
                    text = data.text:sub(1, 240),
                    timeout = 4,
                })
            end
            self:resumeStylus()
            return
        else
            UIManager:show(InfoMessage:new{
                text = T(_("Artwork was created, but download failed:\n%1"), tostring(dl_err)),
                timeout = 5,
            })
            self:resumeStylus()
            return
        end
    end

    -- If Hermes replied with text/questions without producing an image yet, show reply cleanly.
    local tv
    tv = TextViewer:new{
        title = _("Hermes Art Studio"),
        text = (data.text and data.text ~= "" and data.text) or _("Hermes replied without an image."),
        width = Screen:getWidth(),
        height = Screen:getHeight(),
        buttons_table = {
            {
                {
                    text = _("Back to Canvas"),
                    callback = function()
                        UIManager:close(tv)
                        self:resumeStylus()
                    end,
                },
                {
                    text = _("Reply (Prompt)"),
                    callback = function()
                        UIManager:close(tv)
                        self:openPromptDialog()
                    end,
                },
            },
        },
    }
    UIManager:show(tv)
end

-- ---- Menu & KOReader registration -----------------------------------------

function ART:showMenu()
    self:pauseStylus()
    local dialog
    dialog = ButtonDialog:new{
        title = _("Hermes Art Studio"),
        buttons = {
            {
                {
                    text = _("Gallery (Past Versions)"),
                    callback = function()
                        UIManager:close(dialog)
                        self:openGallery()
                    end,
                },
            },
            {
                {
                    text = _("Refresh Artwork from Hermes"),
                    callback = function()
                        UIManager:close(dialog)
                        self:syncLatestArtwork(false)
                        self:resumeStylus()
                    end,
                },
            },
            {
                {
                    text = _("Bridge Settings"),
                    callback = function()
                        UIManager:close(dialog)
                        UIManager:broadcastEvent(Event:new("NotebookOpenSettings"))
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

function ART:init()
    self.ui.menu:registerToMainMenu(self)
    if Dispatcher and Dispatcher.registerAction then
        Dispatcher:registerAction("artstudio_open", {
            category = "none",
            event = "ArtStudioOpen",
            title = _("Open Hermes Art Studio"),
            general = true,
        })
    end
end

function ART:addToMainMenu(menu_items)
    menu_items.artstudio = {
        text = _("Hermes Art Studio"),
        sorting_hint = "tools",
        callback = function()
            self:onArtStudioOpen()
        end,
        keep_menu_open = false,
    }
end

function ART:onArtStudioOpen()
    local ok, err = pcall(function()
        self:ensureOpen()
        UIManager:scheduleIn(0.1, function()
            if self._view then
                self:syncLatestArtwork(true)
            end
        end)
    end)
    if not ok then
        UIManager:show(TextViewer:new{
            title = _("Hermes Art Studio Error"),
            text = tostring(err),
        })
    end
    return true
end

return ART
