-- Unified Paper + Live HTML + Direct Stylus Ink canvas for Kindle Scribe.
--
-- On Kindle Scribe (KOReader v2026.07.1), Input:registerStylusCallback receives
-- ONLY stylus events (TOOL_TYPE_PEN / ERASER / HIGHLIGHTER), while finger touch
-- flows normally to KOReader's gesture engine. This lets the user:
--   * Write & erase directly on blank paper OR on top of a Live HTML Page
--   * Tap top-bar buttons with either finger OR stylus (touches above canvas_y pass through)
--   * Scroll long HTML pages with finger swipes without leaving ink mode
--   * Dot "i"s and write periods naturally (no tap-to-exit trap)

local Blitbuffer = require("ffi/blitbuffer")
local Device = require("device")
local Font = require("ui/font")
local Geom = require("ui/geometry")
local Input = require("device/input")
local InputContainer = require("ui/widget/container/inputcontainer")
local ScrollHtmlWidget = require("ui/widget/scrollhtmlwidget")
local TextWidget = require("ui/widget/textwidget")
local UIManager = require("ui/uimanager")
local _ = require("gettext")

local Screen = Device.screen

local TOOL_PEN = Input.TOOL_TYPE_PEN or 1
local TOOL_ERASER = Input.TOOL_TYPE_ERASER or 2
local TOOL_HIGHLIGHTER = Input.TOOL_TYPE_HIGHLIGHTER or 3

local InkCanvas = InputContainer:extend{
    width = nil,
    height = nil,
    ruled_paper = true,
    pen_enabled = true,
    page_data = nil,          -- { is_blank, body, css, title, revision }
    dialog = nil,
    on_strokes_changed = nil, -- callback(count)
}

function InkCanvas:init()
    self.width = self.width or Screen:getWidth()
    self.height = self.height or Screen:getHeight()
    self.dimen = Geom:new{ x = 0, y = 0, w = self.width, h = self.height }
    self.canvas_rect = Geom:new{ x = 0, y = 0, w = self.width, h = self.height }
    self.strokes = {}
    self._active_stroke = nil
    self._active_bbox = nil
    self._stylus_attached = false
    self._pen_size = math.max(3, Screen:scaleBySize(3))
    self._hl_size = math.max(8, Screen:scaleBySize(10))
    self._erase_radius = math.max(18, Screen:scaleBySize(22))
    self:setPageData(self.page_data)
end

function InkCanvas:getSize()
    return Geom:new{ x = 0, y = 0, w = self.width, h = self.height }
end

function InkCanvas:isShowingHtml()
    return self.page_data ~= nil and not self.page_data.is_blank and self._html_widget ~= nil
end

function InkCanvas:setPageData(page_data)
    self.page_data = page_data
    if self._html_widget and self._html_widget.free then
        pcall(function() self._html_widget:free() end)
    end
    self._html_widget = nil
    self[1] = nil

    if page_data and not page_data.is_blank and page_data.body and page_data.body ~= "" then
        local ok, widget = pcall(function()
            return ScrollHtmlWidget:new{
                html_body = page_data.body,
                css = page_data.css,
                default_font_size = Screen:scaleBySize(22),
                width = self.width,
                height = self.height,
                dialog = self.dialog or self,
            }
        end)
        if ok and widget then
            self._html_widget = widget
            self[1] = widget
        end
    end
end

function InkCanvas:hasInk()
    return #self.strokes > 0 or self._active_stroke ~= nil
end

function InkCanvas:strokeCount()
    return #self.strokes
end

function InkCanvas:undo()
    if #self.strokes == 0 then return false end
    table.remove(self.strokes)
    if self.on_strokes_changed then
        self.on_strokes_changed(#self.strokes)
    end
    UIManager:setDirty(self.dialog or self, "partial", self.canvas_rect)
    return true
end

function InkCanvas:clearInk()
    self._active_stroke = nil
    self._active_bbox = nil
    if #self.strokes == 0 then return false end
    self.strokes = {}
    if self.on_strokes_changed then
        self.on_strokes_changed(0)
    end
    UIManager:setDirty(self.dialog or self, "partial", self.canvas_rect)
    return true
end

-- ---- drawing helpers ------------------------------------------------------

local function draw_segment(bb, ox, oy, x1, y1, x2, y2, thickness, color)
    local half = math.floor(thickness / 2)
    local dx = x2 - x1
    local dy = y2 - y1
    local steps = math.max(1, math.floor(math.max(math.abs(dx), math.abs(dy))))
    for s = 0, steps do
        local t = s / steps
        local px = math.floor(ox + x1 + dx * t) - half
        local py = math.floor(oy + y1 + dy * t) - half
        bb:paintRect(px, py, thickness, thickness, color)
    end
end

local function draw_stroke(bb, ox, oy, stroke)
    if not stroke or not stroke.points or #stroke.points == 0 then return end
    local pts = stroke.points
    local size = stroke.size or 3
    local color = stroke.color or Blitbuffer.COLOR_BLACK
    if #pts == 1 then
        local half = math.floor(size / 2)
        bb:paintRect(math.floor(ox + pts[1].x) - half, math.floor(oy + pts[1].y) - half, size, size, color)
        return
    end
    for i = 2, #pts do
        draw_segment(bb, ox, oy, pts[i - 1].x, pts[i - 1].y, pts[i].x, pts[i].y, size, color)
    end
end

local function paint_paper_background(bb, x, y, w, h, ruled, show_hint)
    bb:paintRect(x, y, w, h, Blitbuffer.COLOR_WHITE)
    if ruled then
        local step = Screen:scaleBySize(44)
        local top_margin = Screen:scaleBySize(56)
        local pad_x = Screen:scaleBySize(28)
        local line_w = math.max(1, w - pad_x * 2)
        local line_color = Blitbuffer.COLOR_GRAY_E or Blitbuffer.COLOR_LIGHT_GRAY
        for ly = top_margin, h - Screen:scaleBySize(24), step do
            bb:paintRect(x + pad_x, y + ly, line_w, 1, line_color)
        end
    end
    if show_hint then
        local hint = TextWidget:new{
            text = _("Write anywhere on the paper, then tap Send."),
            face = Font:getFace("smallinfofont", 16),
            fgcolor = Blitbuffer.COLOR_GRAY,
        }
        local sz = hint:getSize()
        local hx = x + math.max(Screen:scaleBySize(28), math.floor((w - sz.w) / 2))
        local hy = y + Screen:scaleBySize(16)
        hint:paintTo(bb, hx, hy)
        if hint.free then hint:free() end
    end
end

function InkCanvas:paintTo(bb, x, y)
    self.canvas_rect = Geom:new{ x = x, y = y, w = self.width, h = self.height }
    if self._html_widget then
        bb:paintRect(x, y, self.width, self.height, Blitbuffer.COLOR_WHITE)
        self._html_widget:paintTo(bb, x, y)
    else
        paint_paper_background(bb, x, y, self.width, self.height, self.ruled_paper, not self:hasInk())
    end
    for _idx, stroke in ipairs(self.strokes) do
        draw_stroke(bb, x, y, stroke)
    end
    if self._active_stroke then
        draw_stroke(bb, x, y, self._active_stroke)
    end
end

-- ---- fast live ink & eraser -----------------------------------------------

local function refresh_bbox_fast(x, y, w, h)
    if w <= 0 or h <= 0 then return end
    if Screen.refreshA2 then
        pcall(function() Screen:refreshA2(x, y, w, h) end)
    elseif Screen.refreshFast then
        pcall(function() Screen:refreshFast(x, y, w, h) end)
    end
end

function InkCanvas:eraseAt(rx, ry)
    local r2 = self._erase_radius * self._erase_radius
    local removed = false
    for i = #self.strokes, 1, -1 do
        local pts = self.strokes[i].points
        local hit = false
        for _idx, pt in ipairs(pts) do
            local dx = pt.x - rx
            local dy = pt.y - ry
            if (dx * dx + dy * dy) <= r2 then
                hit = true
                break
            end
        end
        if hit then
            table.remove(self.strokes, i)
            removed = true
        end
    end
    if removed then
        if self.on_strokes_changed then
            self.on_strokes_changed(#self.strokes)
        end
        UIManager:setDirty(self.dialog or self, "partial", self.canvas_rect)
    end
    return removed
end

function InkCanvas:handleStylusSlot(slot)
    if not self.pen_enabled or type(slot) ~= "table" then
        return false
    end

    local rect = self.canvas_rect
    -- Pen lift (id == nil or id == -1)
    if slot.id == nil or slot.id == -1 then
        if self._active_stroke then
            local finished = self._active_stroke
            local bbox = self._active_bbox
            self._active_stroke = nil
            self._active_bbox = nil
            self.strokes[#self.strokes + 1] = finished
            if self.on_strokes_changed then
                self.on_strokes_changed(#self.strokes)
            end
            if bbox then
                local pad = (finished.size or 3) + 6
                local region = Geom:new{
                    x = math.max(rect.x, bbox.min_x - pad),
                    y = math.max(rect.y, bbox.min_y - pad),
                    w = math.min(rect.w, (bbox.max_x - bbox.min_x) + pad * 2),
                    h = math.min(rect.h, (bbox.max_y - bbox.min_y) + pad * 2),
                }
                UIManager:setDirty(self.dialog or self, "fast", region)
            else
                UIManager:setDirty(self.dialog or self, "partial", rect)
            end
            return true
        end
        return false
    end

    local sx, sy = slot.x, slot.y
    if not sx or not sy then
        return self._active_stroke ~= nil
    end

    -- Let stylus taps in the header / toolbar pass through to normal KOReader buttons!
    local in_canvas = sx >= rect.x and sx < (rect.x + rect.w)
                  and sy >= rect.y and sy < (rect.y + rect.h)
    if not in_canvas then
        if self._active_stroke then
            -- Lift cleanly if user drags off the canvas into the toolbar.
            self.strokes[#self.strokes + 1] = self._active_stroke
            self._active_stroke = nil
            self._active_bbox = nil
            if self.on_strokes_changed then
                self.on_strokes_changed(#self.strokes)
            end
        end
        return false
    end

    local rx = sx - rect.x
    local ry = sy - rect.y

    -- Eraser end / eraser button removes strokes under the tip.
    if slot.tool == TOOL_ERASER then
        self._active_stroke = nil
        self._active_bbox = nil
        self:eraseAt(rx, ry)
        return true
    end

    local is_hl = (slot.tool == TOOL_HIGHLIGHTER)
    local thickness = is_hl and self._hl_size or self._pen_size
    local color = is_hl and (Blitbuffer.COLOR_GRAY_B or Blitbuffer.COLOR_LIGHT_GRAY) or Blitbuffer.COLOR_BLACK

    local bb = Screen and Screen.bb
    if not self._active_stroke then
        local was_empty = (#self.strokes == 0 and not self._html_widget)
        self._active_stroke = {
            points = { { x = rx, y = ry } },
            size = thickness,
            color = color,
        }
        self._active_bbox = { min_x = sx, min_y = sy, max_x = sx, max_y = sy }
        if was_empty then
            -- Clear the gentle hint line on first pen touch.
            UIManager:setDirty(self.dialog or self, "partial", rect)
        elseif bb then
            local half = math.floor(thickness / 2)
            bb:paintRect(math.floor(sx) - half, math.floor(sy) - half, thickness, thickness, color)
            refresh_bbox_fast(math.floor(sx) - half - 2, math.floor(sy) - half - 2, thickness + 4, thickness + 4)
        end
        return true
    end

    local pts = self._active_stroke.points
    local last = pts[#pts]
    if math.abs(rx - last.x) >= 2 or math.abs(ry - last.y) >= 2 then
        pts[#pts + 1] = { x = rx, y = ry }
        if sx < self._active_bbox.min_x then self._active_bbox.min_x = sx end
        if sy < self._active_bbox.min_y then self._active_bbox.min_y = sy end
        if sx > self._active_bbox.max_x then self._active_bbox.max_x = sx end
        if sy > self._active_bbox.max_y then self._active_bbox.max_y = sy end
        if bb then
            draw_segment(bb, rect.x, rect.y, last.x, last.y, rx, ry, thickness, color)
            local x1 = math.min(rect.x + last.x, sx) - thickness
            local y1 = math.min(rect.y + last.y, sy) - thickness
            local x2 = math.max(rect.x + last.x, sx) + thickness
            local y2 = math.max(rect.y + last.y, sy) + thickness
            refresh_bbox_fast(
                math.max(rect.x, math.floor(x1)),
                math.max(rect.y, math.floor(y1)),
                math.max(1, math.ceil(x2 - x1)),
                math.max(1, math.ceil(y2 - y1))
            )
        end
    end
    return true
end

function InkCanvas:attachStylus()
    if self._stylus_attached then return end
    local inp = (Device and Device.input) or Input
    if inp and inp.registerStylusCallback then
        inp:registerStylusCallback(function(_inp, slot)
            return self:handleStylusSlot(slot)
        end)
        self._stylus_attached = true
    end
end

function InkCanvas:detachStylus()
    if not self._stylus_attached then return end
    local inp = (Device and Device.input) or Input
    if inp and inp.unregisterStylusCallback then
        pcall(inp.unregisterStylusCallback, inp)
    end
    self._stylus_attached = false
end

-- ---- PNG export (captures ink cleanly BEFORE any modal/overlay opens) -----

function InkCanvas:exportPNG(path, include_page)
    if not path or path == "" then return false, "missing path" end
    os.remove(path)

    local w = self.width
    local h = self.height
    local rect = self.canvas_rect

    -- When annotating a rendered HTML page, capture the exact canvas viewport
    -- from the live framebuffer (HTML + ink together, zero toolbar chrome).
    if include_page and self:isShowingHtml() and Screen and Screen.bb then
        local ok_vp, err_vp = pcall(function()
            self:paintTo(Screen.bb, rect.x, rect.y)
            local crop
            if Screen.bb.viewport then
                crop = Screen.bb:viewport(rect.x, rect.y, w, h):copy()
            else
                crop = Blitbuffer.new(w, h, Blitbuffer.TYPE_BB8)
                crop:blitFrom(Screen.bb, 0, 0, rect.x, rect.y, w, h)
            end
            crop:writePNG(path)
            if crop.free then crop:free() end
        end)
        if ok_vp then
            local f = io.open(path, "rb")
            if f then f:close(); return true end
        end
        return false, tostring(err_vp or "viewport capture failed")
    end

    -- Blank paper mode: render strokes onto a crisp pure-white offscreen buffer
    -- (no faint ruled lines -> cleaner, smaller PNG for vision OCR).
    local ok_bb, err_bb = pcall(function()
        local off = Blitbuffer.new(w, h, Blitbuffer.TYPE_BB8)
        off:paintRect(0, 0, w, h, Blitbuffer.COLOR_WHITE)
        for _idx, stroke in ipairs(self.strokes) do
            draw_stroke(off, 0, 0, stroke)
        end
        if self._active_stroke then
            draw_stroke(off, 0, 0, self._active_stroke)
        end
        off:writePNG(path)
        if off.free then off:free() end
    end)
    if ok_bb then
        local f = io.open(path, "rb")
        if f then f:close(); return true end
    end
    return false, tostring(err_bb or "offscreen PNG capture failed")
end

return InkCanvas
