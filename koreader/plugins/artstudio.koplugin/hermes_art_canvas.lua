-- Drawing & Artwork Editing Canvas for Hermes Art Studio (Kindle Scribe).
-- Supports multiple e-ink brushes (Fine, Medium, Bold, Shade, White),
-- hardware eraser, fast A2 incremental stroke rendering, aspect-fit artwork
-- display underneath your pen, and dual PNG export (composite + strokes-only).

local Blitbuffer = require("ffi/blitbuffer")
local Device = require("device")
local Font = require("ui/font")
local Geom = require("ui/geometry")
local ImageWidget = require("ui/widget/imagewidget")
local Input = require("device/input")
local InputContainer = require("ui/widget/container/inputcontainer")
local TextWidget = require("ui/widget/textwidget")
local UIManager = require("ui/uimanager")
local _ = require("gettext")

local Screen = Device.screen

local TOOL_ERASER = Input.TOOL_TYPE_ERASER or 2
local TOOL_HIGHLIGHTER = Input.TOOL_TYPE_HIGHLIGHTER or 3

local function make_brushes()
    return {
        { id = "fine",   label = "Fine",   size = math.max(2, Screen:scaleBySize(2)),  color = Blitbuffer.COLOR_BLACK },
        { id = "medium", label = "Med",    size = math.max(5, Screen:scaleBySize(5)),  color = Blitbuffer.COLOR_BLACK },
        { id = "bold",   label = "Bold",   size = math.max(11, Screen:scaleBySize(11)), color = Blitbuffer.COLOR_BLACK },
        { id = "shade",  label = "Shade",  size = math.max(15, Screen:scaleBySize(15)), color = Blitbuffer.COLOR_GRAY_9 or Blitbuffer.COLOR_GRAY },
        { id = "white",  label = "White",  size = math.max(10, Screen:scaleBySize(10)), color = Blitbuffer.COLOR_WHITE },
    }
end

local ArtCanvas = InputContainer:extend{
    width = nil,
    height = nil,
    brush_index = 2,
    pen_enabled = true,
    artwork_path = nil,
    dialog = nil,
    on_change = nil,
}

function ArtCanvas:init()
    self.width = self.width or Screen:getWidth()
    self.height = self.height or Screen:getHeight()
    self.dimen = Geom:new{ x = 0, y = 0, w = self.width, h = self.height }
    self.canvas_rect = Geom:new{ x = 0, y = 0, w = self.width, h = self.height }
    self.brushes = make_brushes()
    if self.brush_index < 1 or self.brush_index > #self.brushes then
        self.brush_index = 2
    end
    self.strokes = {}
    self._active_stroke = nil
    self._active_bbox = nil
    self._stylus_attached = false
    self._erase_radius = math.max(20, Screen:scaleBySize(24))
    self:setArtworkFile(self.artwork_path)
end

function ArtCanvas:getSize()
    return Geom:new{ x = 0, y = 0, w = self.width, h = self.height }
end

function ArtCanvas:currentBrush()
    return self.brushes[self.brush_index] or self.brushes[2]
end

function ArtCanvas:cycleBrush()
    self.brush_index = (self.brush_index % #self.brushes) + 1
    if self.on_change then self.on_change() end
    return self:currentBrush()
end

function ArtCanvas:hasArtwork()
    return self._img_widget ~= nil
end

function ArtCanvas:hasInk()
    return #self.strokes > 0 or self._active_stroke ~= nil
end

function ArtCanvas:strokeCount()
    return #self.strokes
end

function ArtCanvas:setArtworkFile(file_path)
    if self._img_widget and self._img_widget.free then
        pcall(function() self._img_widget:free() end)
    end
    self._img_widget = nil
    self.artwork_path = nil

    if type(file_path) == "string" and file_path ~= "" then
        local f = io.open(file_path, "rb")
        if f then
            f:close()
            local ok, img = pcall(function()
                return ImageWidget:new{
                    file = file_path,
                    file_do_cache = false,
                    width = self.width,
                    height = self.height,
                }
            end)
            if ok and img then
                self._img_widget = img
                self.artwork_path = file_path
            end
        end
    end
end

function ArtCanvas:undo()
    if #self.strokes == 0 then return false end
    table.remove(self.strokes)
    if self.on_change then self.on_change() end
    UIManager:setDirty(self.dialog or self, "partial", self.canvas_rect)
    return true
end

function ArtCanvas:clearInk()
    self._active_stroke = nil
    self._active_bbox = nil
    if #self.strokes == 0 then return false end
    self.strokes = {}
    if self.on_change then self.on_change() end
    UIManager:setDirty(self.dialog or self, "partial", self.canvas_rect)
    return true
end

-- ---- drawing --------------------------------------------------------------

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

local function draw_stroke(bb, ox, oy, stroke, override_color)
    if not stroke or not stroke.points or #stroke.points == 0 then return end
    local pts = stroke.points
    local size = stroke.size or 5
    local color = override_color or stroke.color or Blitbuffer.COLOR_BLACK
    if #pts == 1 then
        local half = math.floor(size / 2)
        bb:paintRect(math.floor(ox + pts[1].x) - half, math.floor(oy + pts[1].y) - half, size, size, color)
        return
    end
    for i = 2, #pts do
        draw_segment(bb, ox, oy, pts[i - 1].x, pts[i - 1].y, pts[i].x, pts[i].y, size, color)
    end
end

function ArtCanvas:paintTo(bb, x, y)
    self.canvas_rect = Geom:new{ x = x, y = y, w = self.width, h = self.height }
    bb:paintRect(x, y, self.width, self.height, Blitbuffer.COLOR_WHITE)

    if self._img_widget then
        local sz = self._img_widget:getSize()
        local ix = x + math.max(0, math.floor((self.width - sz.w) / 2))
        local iy = y + math.max(0, math.floor((self.height - sz.h) / 2))
        self._img_widget:paintTo(bb, ix, iy)
    elseif not self:hasInk() then
        local hint = TextWidget:new{
            text = _("Draw a sketch or tap Prompt, then tap Make Art."),
            face = Font:getFace("smallinfofont", 16),
            fgcolor = Blitbuffer.COLOR_GRAY,
        }
        local sz = hint:getSize()
        local hx = x + math.max(Screen:scaleBySize(24), math.floor((self.width - sz.w) / 2))
        local hy = y + Screen:scaleBySize(22)
        hint:paintTo(bb, hx, hy)
        if hint.free then hint:free() end
    end

    for _idx, stroke in ipairs(self.strokes) do
        draw_stroke(bb, x, y, stroke)
    end
    if self._active_stroke then
        draw_stroke(bb, x, y, self._active_stroke)
    end
end

local function refresh_bbox_fast(x, y, w, h)
    if w <= 0 or h <= 0 then return end
    if Screen.refreshA2 then
        pcall(function() Screen:refreshA2(x, y, w, h) end)
    elseif Screen.refreshFast then
        pcall(function() Screen:refreshFast(x, y, w, h) end)
    end
end

function ArtCanvas:eraseAt(rx, ry)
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
        if self.on_change then self.on_change() end
        UIManager:setDirty(self.dialog or self, "partial", self.canvas_rect)
    end
    return removed
end

function ArtCanvas:handleStylusSlot(slot)
    if not self.pen_enabled or type(slot) ~= "table" then return false end
    local rect = self.canvas_rect

    if slot.id == nil or slot.id == -1 then
        if self._active_stroke then
            local finished = self._active_stroke
            local bbox = self._active_bbox
            self._active_stroke = nil
            self._active_bbox = nil
            self.strokes[#self.strokes + 1] = finished
            if self.on_change then self.on_change() end
            if bbox then
                local pad = (finished.size or 5) + 6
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
    if not sx or not sy then return self._active_stroke ~= nil end

    local in_canvas = sx >= rect.x and sx < (rect.x + rect.w)
                  and sy >= rect.y and sy < (rect.y + rect.h)
    if not in_canvas then
        if self._active_stroke then
            self.strokes[#self.strokes + 1] = self._active_stroke
            self._active_stroke = nil
            self._active_bbox = nil
            if self.on_change then self.on_change() end
        end
        return false
    end

    local rx = sx - rect.x
    local ry = sy - rect.y

    if slot.tool == TOOL_ERASER then
        self._active_stroke = nil
        self._active_bbox = nil
        self:eraseAt(rx, ry)
        return true
    end

    local brush = self:currentBrush()
    local thickness = brush.size
    local color = brush.color
    if slot.tool == TOOL_HIGHLIGHTER then
        thickness = math.max(14, Screen:scaleBySize(14))
        color = Blitbuffer.COLOR_GRAY_9 or Blitbuffer.COLOR_GRAY
    end

    local bb = Screen and Screen.bb
    if not self._active_stroke then
        local was_empty = (#self.strokes == 0 and not self._img_widget)
        self._active_stroke = {
            points = { { x = rx, y = ry } },
            size = thickness,
            color = color,
        }
        self._active_bbox = { min_x = sx, min_y = sy, max_x = sx, max_y = sy }
        if was_empty then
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

function ArtCanvas:attachStylus()
    if self._stylus_attached then return end
    local inp = (Device and Device.input) or Input
    if inp and inp.registerStylusCallback then
        inp:registerStylusCallback(function(_inp, slot)
            return self:handleStylusSlot(slot)
        end)
        self._stylus_attached = true
    end
end

function ArtCanvas:detachStylus()
    if not self._stylus_attached then return end
    local inp = (Device and Device.input) or Input
    if inp and inp.unregisterStylusCallback then
        pcall(inp.unregisterStylusCallback, inp)
    end
    self._stylus_attached = false
end

-- ---- PNG Exports ----------------------------------------------------------

function ArtCanvas:exportCompositePNG(path)
    if not path or path == "" then return false, "missing path" end
    os.remove(path)
    local w, h = self.width, self.height
    local rect = self.canvas_rect

    if self._img_widget and Screen and Screen.bb then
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
        return false, tostring(err_vp or "composite export failed")
    end

    return self:exportStrokesPNG(path)
end

function ArtCanvas:exportStrokesPNG(path)
    if not path or path == "" then return false, "missing path" end
    os.remove(path)
    local w, h = self.width, self.height
    local ok_bb, err_bb = pcall(function()
        local off = Blitbuffer.new(w, h, Blitbuffer.TYPE_BB8)
        off:paintRect(0, 0, w, h, Blitbuffer.COLOR_WHITE)
        for _idx, stroke in ipairs(self.strokes) do
            -- Render white-out strokes as dark gray on the isolated strokes sheet
            -- so edit masks remain visible against the white background.
            local color = (stroke.color == Blitbuffer.COLOR_WHITE)
                and (Blitbuffer.COLOR_DARK_GRAY or Blitbuffer.COLOR_BLACK)
                or stroke.color
            draw_stroke(off, 0, 0, stroke, color)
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
    return false, tostring(err_bb or "strokes export failed")
end

return ArtCanvas
