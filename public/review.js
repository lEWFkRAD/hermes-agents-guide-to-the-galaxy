(function () {
  var SVG_NS = "http://www.w3.org/2000/svg";
  var authTok = "";
  var remoteKey = "";

  (function readAccess() {
    var search = window.location.search || "";
    var authMatch = search.match(/[?&]k=([^&#]+)/);
    var remoteQuery = search.match(/[?&]rk=([^&#]+)/);
    var remotePath = (window.location.pathname || "").match(/^\/remote\/([^/]+)(?:\/(?:live|review))?\/?$/);
    if (remoteQuery) remoteKey = decodeURIComponent(remoteQuery[1]);
    else if (remotePath) remoteKey = decodeURIComponent(remotePath[1]);
    try {
      if (authMatch) {
        authTok = decodeURIComponent(authMatch[1]);
        window.localStorage.setItem("diaryAuth", authTok);
      } else {
        authTok = window.localStorage.getItem("diaryAuth") || "";
      }
    } catch (error) {}
  }());

  function add(element, name, handler) {
    if (!element) return;
    if (element.addEventListener) element.addEventListener(name, handler, false);
    else if (element.attachEvent) element.attachEvent("on" + name, handler);
  }

  function setText(element, value) {
    if (!element) return;
    var text = value == null ? "" : String(value);
    if (typeof element.textContent !== "undefined") element.textContent = text;
    else element.innerText = text;
  }

  function stopEvent(event) {
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    event.returnValue = false;
    return false;
  }

  // Kindle Silk + touch release tap helper (identical reliability pattern to live.js)
  function addTap(element, handler) {
    if (!element) return;
    var downOnButton = false;
    var firedAt = 0;
    function fire(event, how) {
      if (how !== "click") firedAt = (new Date()).getTime();
      handler(event);
    }
    function down() { downOnButton = true; }
    function up(event) {
      if (!downOnButton) return;
      downOnButton = false;
      if (element.disabled) return;
      if (event && event.pointerType === "mouse") return;
      fire(event, event && event.type);
    }
    function cancel() { downOnButton = false; }
    if (window.PointerEvent) {
      add(element, "pointerdown", down);
      add(element, "pointerup", up);
      add(element, "pointercancel", cancel);
    } else if ("ontouchstart" in window) {
      add(element, "touchstart", down);
      add(element, "touchend", up);
      add(element, "touchcancel", cancel);
    }
    add(element, "click", function (event) {
      if ((new Date()).getTime() - firedAt < 800) return;
      fire(event, "click");
    });
  }

  function setAuth(xhr) {
    if (authTok) {
      try { xhr.setRequestHeader("x-diary-auth", authTok); } catch (error) {}
    }
    if (remoteKey) {
      try { xhr.setRequestHeader("x-diary-remote-key", remoteKey); } catch (error) {}
    }
  }

  function authQuerySuffix(prefix) {
    var parts = [];
    if (remoteKey) parts.push("rk=" + encodeURIComponent(remoteKey));
    if (authTok) parts.push("k=" + encodeURIComponent(authTok));
    if (!parts.length) return "";
    return (prefix || "?") + parts.join("&");
  }

  function apiRequest(method, url, body, callback) {
    var xhr = new XMLHttpRequest();
    xhr.open(method, url, true);
    setAuth(xhr);
    if (body !== null && body !== undefined) {
      xhr.setRequestHeader("content-type", "application/json");
    }
    xhr.onreadystatechange = function () {
      if (xhr.readyState !== 4) return;
      var parsed = null;
      try { parsed = JSON.parse(xhr.responseText || "null"); } catch (error) {}
      if (xhr.status >= 200 && xhr.status < 300) {
        callback(null, parsed || {}, xhr.status);
      } else {
        var msg = (parsed && parsed.error) ? parsed.error : ("HTTP " + xhr.status);
        callback(new Error(msg), parsed, xhr.status);
      }
    };
    xhr.onerror = function () {
      callback(new Error("Network request failed"), null, 0);
    };
    xhr.send(body !== null && body !== undefined ? JSON.stringify(body) : null);
  }

  // DOM refs
  var titleEl = document.getElementById("reviewPacketTitle");
  var routeStateEl = document.getElementById("reviewRouteState");
  var prevBtn = document.getElementById("prevPageBtn");
  var indexToggleBtn = document.getElementById("indexToggleBtn");
  var nextBtn = document.getElementById("nextPageBtn");
  var penBtn = document.getElementById("penToolBtn");
  var eraserBtn = document.getElementById("eraserToolBtn");
  var undoBtn = document.getElementById("undoBtn");
  var handBtn = document.getElementById("handBtn");
  var sendBtn = document.getElementById("sendReviewBtn");
  var moreBtn = document.getElementById("moreBtn");
  var moreMenu = document.getElementById("moreMenu");
  var clearPageBtn = document.getElementById("clearPageBtn");
  var zoomOutBtn = document.getElementById("zoomOutBtn");
  var zoomFitBtn = document.getElementById("zoomFitBtn");
  var zoomInBtn = document.getElementById("zoomInBtn");
  var downloadPdfBtn = document.getElementById("downloadPdfBtn");
  var switchPacketBtn = document.getElementById("switchPacketBtn");
  var backToLiveBtn = document.getElementById("backToLiveBtn");

  var surfaceEl = document.getElementById("reviewSurface");
  var stageEl = document.getElementById("reviewStage");
  var sheetWrapEl = document.getElementById("sheetWrap");
  var sheetImageEl = document.getElementById("sheetImage");
  var displayEl = document.getElementById("reviewInkDisplay");
  var canvasEl = document.getElementById("reviewInk");
  var panDockEl = document.getElementById("panDock");
  var dockZoomOut = document.getElementById("dockZoomOut");
  var dockZoomFit = document.getElementById("dockZoomFit");
  var dockZoomIn = document.getElementById("dockZoomIn");
  var panStepBtns = document.getElementsByClassName("panStepBtn");
  var messageEl = document.getElementById("reviewMessage");

  var indexPanel = document.getElementById("indexPanel");
  var indexHeading = document.getElementById("indexHeading");
  var indexList = document.getElementById("indexList");
  var filterMarkedBtn = document.getElementById("filterMarkedBtn");
  var indexCloseBtn = document.getElementById("indexCloseBtn");

  var packetPanel = document.getElementById("packetPanel");
  var packetList = document.getElementById("packetList");
  var packetCloseBtn = document.getElementById("packetCloseBtn");

  var submitPanel = document.getElementById("submitPanel");
  var submitCloseBtn = document.getElementById("submitCloseBtn");
  var submitSummary = document.getElementById("submitSummary");
  var submitMarkedList = document.getElementById("submitMarkedList");
  var submitNoteInput = document.getElementById("submitNoteInput");
  var confirmSubmitBtn = document.getElementById("confirmSubmitBtn");
  var submitStatus = document.getElementById("submitStatus");

  // App state
  var packets = [];
  var packet = null;
  var currentPage = 1;
  var strokes = [];
  var currentStroke = null;
  var currentDisplayGroup = null;
  var drawing = false;
  var toolMode = "pen"; // "pen" | "eraser"
  var handMode = false;
  var filterMarkedOnly = false;
  var saveTimer = null;
  var dirty = false;
  var saving = false;
  var submitBusy = false;
  var strokeSeq = 0;

  // View zoom / pan
  var ZOOM_STEPS = [1, 1.4, 1.85, 2.4];
  var viewZoom = 1;
  var viewX = 0;
  var viewY = 0;
  var panning = false;
  var panStart = null;

  function nextStrokeId() {
    strokeSeq += 1;
    return "rs-" + (new Date()).getTime().toString(36) + "-" + strokeSeq;
  }

  function currentPageMeta() {
    if (!packet || !packet.pages) return null;
    for (var i = 0; i < packet.pages.length; i += 1) {
      if (Number(packet.pages[i].page) === currentPage) return packet.pages[i];
    }
    return packet.pages[0] || null;
  }

  function countMarkedPages() {
    if (!packet || !packet.pages) return 0;
    var count = 0;
    for (var i = 0; i < packet.pages.length; i += 1) {
      if (Number(packet.pages[i].strokeCount) > 0) count += 1;
    }
    return count;
  }

  function updateHeaderStatus(statusWord) {
    if (!packet) return;
    var meta = currentPageMeta();
    var routeText = meta ? meta.route : ("Page " + currentPage);
    if (meta && meta.sheetTotal > 1) {
      routeText += " (" + meta.sheetIndex + "/" + meta.sheetTotal + ")";
    }
    if (statusWord) routeText += " · " + statusWord;
    setText(routeStateEl, routeText);
    setText(indexToggleBtn, currentPage + " / " + packet.pageCount);
    prevBtn.disabled = currentPage <= 1;
    nextBtn.disabled = currentPage >= packet.pageCount;

    var marked = countMarkedPages();
    setText(sendBtn, marked > 0 ? ("Send Edits (" + marked + ")") : "Send Edits");
    sendBtn.disabled = submitBusy || marked === 0;
    undoBtn.disabled = strokes.length === 0;
    clearPageBtn.disabled = strokes.length === 0;
  }

  function updateToolButtons() {
    penBtn.className = "toolPill" + (!handMode && toolMode === "pen" ? " activeTool" : "");
    penBtn.setAttribute("aria-pressed", !handMode && toolMode === "pen" ? "true" : "false");
    eraserBtn.className = "toolPill" + (!handMode && toolMode === "eraser" ? " activeTool" : "");
    eraserBtn.setAttribute("aria-pressed", !handMode && toolMode === "eraser" ? "true" : "false");
    handBtn.className = "toolPill" + (handMode ? " activeTool" : "");
    handBtn.setAttribute("aria-pressed", handMode ? "true" : "false");
    document.body.className = handMode ? "reviewPage handMode" : "reviewPage";
    panDockEl.hidden = !(handMode || viewZoom !== 1);
  }

  function sizeSheetBox() {
    var rect = surfaceEl.getBoundingClientRect();
    var availW = Math.max(120, rect.width - 16);
    var availH = Math.max(120, rect.height - 16);
    var meta = currentPageMeta();
    var aspectW = (meta && meta.width) ? Number(meta.width) : 1488;
    var aspectH = (meta && meta.height) ? Number(meta.height) : 1984;
    var ratio = aspectW / Math.max(1, aspectH);
    var boxW = availW;
    var boxH = boxW / ratio;
    if (boxH > availH) {
      boxH = availH;
      boxW = boxH * ratio;
    }
    boxW = Math.max(120, Math.floor(boxW));
    boxH = Math.max(120, Math.floor(boxH));
    sheetWrapEl.style.width = boxW + "px";
    sheetWrapEl.style.height = boxH + "px";
    canvasEl.width = boxW;
    canvasEl.height = boxH;
    redrawInk();
    applyView();
  }

  function clampView() {
    var rect = surfaceEl.getBoundingClientRect();
    var maxShiftX = Math.max(0, (rect.width * (viewZoom - 1)) / 2 + 80);
    var maxShiftY = Math.max(0, (rect.height * (viewZoom - 1)) / 2 + 80);
    if (viewZoom <= 1) {
      viewX = 0;
      viewY = 0;
      return;
    }
    viewX = Math.max(-maxShiftX, Math.min(maxShiftX, viewX));
    viewY = Math.max(-maxShiftY, Math.min(maxShiftY, viewY));
  }

  function applyView() {
    clampView();
    var pct = Math.round(viewZoom * 100) + "%";
    setText(dockZoomFit, pct);
    setText(zoomFitBtn, "Fit (" + pct + ")");
    if (viewZoom === 1 && viewX === 0 && viewY === 0) {
      stageEl.style.transform = "";
      stageEl.style.webkitTransform = "";
    } else {
      var rect = surfaceEl.getBoundingClientRect();
      var cx = rect.width / 2;
      var cy = rect.height / 2;
      var tx = Math.round(cx - cx * viewZoom + viewX);
      var ty = Math.round(cy - cy * viewZoom + viewY);
      var tf = "translate(" + tx + "px," + ty + "px) scale(" + viewZoom + ")";
      stageEl.style.transform = tf;
      stageEl.style.webkitTransform = tf;
    }
    panDockEl.hidden = !(handMode || viewZoom !== 1);
  }

  function stepZoom(delta) {
    var idx = 0;
    for (var i = 0; i < ZOOM_STEPS.length; i += 1) {
      if (Math.abs(ZOOM_STEPS[i] - viewZoom) < Math.abs(ZOOM_STEPS[idx] - viewZoom)) idx = i;
    }
    idx = Math.max(0, Math.min(ZOOM_STEPS.length - 1, idx + delta));
    viewZoom = ZOOM_STEPS[idx];
    if (viewZoom === 1) { viewX = 0; viewY = 0; }
    applyView();
  }

  function resetView() {
    viewZoom = 1;
    viewX = 0;
    viewY = 0;
    applyView();
  }

  function panStep(dir) {
    var step = 180;
    if (dir === "left") viewX += step;
    else if (dir === "right") viewX -= step;
    else if (dir === "up") viewY += step;
    else if (dir === "down") viewY -= step;
    applyView();
  }

  // ---------- Ink SVG Rendering (white halo + bold dark ink so it pops over B&W photos on e-ink) ----------

  function pathDataForPoints(points) {
    var w = Math.max(1, canvasEl.width);
    var h = Math.max(1, canvasEl.height);
    if (!points || !points.length) return "";
    var d = "M" + (points[0].x * w).toFixed(1) + " " + (points[0].y * h).toFixed(1);
    if (points.length === 2) {
      return d + " L" + (points[1].x * w).toFixed(1) + " " + (points[1].y * h).toFixed(1);
    }
    for (var i = 1; i < points.length - 1; i += 1) {
      var p = points[i];
      var n = points[i + 1];
      var mx = ((p.x + n.x) / 2) * w;
      var my = ((p.y + n.y) / 2) * h;
      d += " Q" + (p.x * w).toFixed(1) + " " + (p.y * h).toFixed(1) + " " + mx.toFixed(1) + " " + my.toFixed(1);
    }
    var last = points[points.length - 1];
    d += " L" + (last.x * w).toFixed(1) + " " + (last.y * h).toFixed(1);
    return d;
  }

  function appendStrokeElement(stroke) {
    var pts = stroke && stroke.points ? stroke.points : [];
    if (!pts.length) return null;
    var g = document.createElementNS(SVG_NS, "g");
    if (pts.length === 1) {
      var cx = (pts[0].x * canvasEl.width).toFixed(1);
      var cy = (pts[0].y * canvasEl.height).toFixed(1);
      var haloDot = document.createElementNS(SVG_NS, "circle");
      haloDot.setAttribute("cx", cx);
      haloDot.setAttribute("cy", cy);
      haloDot.setAttribute("r", "4");
      haloDot.setAttribute("fill", "#ffffff");
      var dot = document.createElementNS(SVG_NS, "circle");
      dot.setAttribute("cx", cx);
      dot.setAttribute("cy", cy);
      dot.setAttribute("r", "2.4");
      dot.setAttribute("fill", "#b81d24");
      g.appendChild(haloDot);
      g.appendChild(dot);
      displayEl.appendChild(g);
      return g;
    }
    var d = pathDataForPoints(pts);
    var halo = document.createElementNS(SVG_NS, "path");
    halo.setAttribute("d", d);
    halo.setAttribute("fill", "none");
    halo.setAttribute("stroke", "#ffffff");
    halo.setAttribute("stroke-width", "6.5");
    halo.setAttribute("stroke-linecap", "round");
    halo.setAttribute("stroke-linejoin", "round");
    var main = document.createElementNS(SVG_NS, "path");
    main.setAttribute("d", d);
    main.setAttribute("fill", "none");
    main.setAttribute("stroke", "#b81d24");
    main.setAttribute("stroke-width", "3.4");
    main.setAttribute("stroke-linecap", "round");
    main.setAttribute("stroke-linejoin", "round");
    g.appendChild(halo);
    g.appendChild(main);
    displayEl.appendChild(g);
    return g;
  }

  function redrawInk() {
    while (displayEl.firstChild) displayEl.removeChild(displayEl.firstChild);
    displayEl.setAttribute("viewBox", "0 0 " + canvasEl.width + " " + canvasEl.height);
    displayEl.setAttribute("preserveAspectRatio", "none");
    for (var i = 0; i < strokes.length; i += 1) {
      appendStrokeElement(strokes[i]);
    }
    if (drawing && currentStroke) currentDisplayGroup = displayEl.lastChild;
  }

  function pointFromEvent(event) {
    var rect = canvasEl.getBoundingClientRect();
    var src = event.touches && event.touches[0] ? event.touches[0] : event;
    if (event.changedTouches && event.changedTouches[0]) src = event.changedTouches[0];
    return {
      x: Math.max(0, Math.min(1, (src.clientX - rect.left) / Math.max(1, rect.width))),
      y: Math.max(0, Math.min(1, (src.clientY - rect.top) / Math.max(1, rect.height)))
    };
  }

  function clientXY(event) {
    var src = event.touches && event.touches[0] ? event.touches[0] : event;
    if (event.changedTouches && event.changedTouches[0]) src = event.changedTouches[0];
    return { x: Number(src.clientX) || 0, y: Number(src.clientY) || 0 };
  }

  // ---------- Persistence ----------

  function syncLocalPageCount() {
    var meta = currentPageMeta();
    if (meta) meta.strokeCount = strokes.length;
  }

  function scheduleSave(immediate, done) {
    if (!packet) { if (done) done(); return; }
    dirty = true;
    syncLocalPageCount();
    updateHeaderStatus("Saving…");
    if (saveTimer) {
      window.clearTimeout(saveTimer);
      saveTimer = null;
    }
    if (immediate) {
      flushSave(done);
    } else {
      saveTimer = window.setTimeout(function () {
        saveTimer = null;
        flushSave(done);
      }, 250);
    }
  }

  function flushSave(done) {
    if (!packet || !dirty) {
      if (done) done();
      return;
    }
    var targetPacketId = packet.id;
    var targetPage = currentPage;
    var snapshot = strokes.slice();
    dirty = false;
    saving = true;
    var url = "/api/review/packets/" + encodeURIComponent(targetPacketId) + "/pages/" + targetPage + "/ink";
    apiRequest("PUT", url, { strokes: snapshot }, function (err) {
      saving = false;
      if (err) {
        dirty = true;
        updateHeaderStatus("Save error");
      } else if (packet && packet.id === targetPacketId && currentPage === targetPage) {
        updateHeaderStatus(snapshot.length ? (snapshot.length + " strokes saved") : "Saved");
      }
      if (done) done(err);
    });
  }

  // ---------- Pen / Eraser / Hand Input ----------

  function eraseNear(pt) {
    var removed = false;
    for (var i = strokes.length - 1; i >= 0; i -= 1) {
      var pts = strokes[i].points || [];
      var hit = false;
      for (var j = 0; j < pts.length; j += 1) {
        if (Math.abs(pts[j].x - pt.x) < 0.025 && Math.abs(pts[j].y - pt.y) < 0.025) {
          hit = true;
          break;
        }
      }
      if (hit) {
        strokes.splice(i, 1);
        removed = true;
      }
    }
    if (removed) {
      redrawInk();
      scheduleSave(false);
    }
  }

  function startInput(event) {
    if (!packet || submitBusy) return true;
    moreMenu.hidden = true;
    moreBtn.setAttribute("aria-expanded", "false");

    if (handMode) {
      var p = clientXY(event);
      panning = true;
      panStart = { x: p.x, y: p.y, vx: viewX, vy: viewY };
      if (event.pointerId !== undefined && canvasEl.setPointerCapture) {
        try { canvasEl.setPointerCapture(event.pointerId); } catch (error) {}
      }
      return stopEvent(event);
    }

    if (toolMode === "eraser") {
      drawing = true;
      eraseNear(pointFromEvent(event));
      return stopEvent(event);
    }

    if (drawing && currentStroke) commitStroke();
    if (event.pointerId !== undefined && canvasEl.setPointerCapture) {
      try { canvasEl.setPointerCapture(event.pointerId); } catch (error) {}
    }
    var pt = pointFromEvent(event);
    currentStroke = {
      id: nextStrokeId(),
      createdAt: (new Date()).getTime(),
      points: [pt]
    };
    strokes.push(currentStroke);
    drawing = true;
    currentDisplayGroup = appendStrokeElement(currentStroke);
    syncLocalPageCount();
    updateHeaderStatus("Drawing");
    return stopEvent(event);
  }

  function appendPoint(event) {
    var pt = pointFromEvent(event);
    var prev = currentStroke.points[currentStroke.points.length - 1];
    if (currentStroke.points.length < 1400 && Math.abs(pt.x - prev.x) + Math.abs(pt.y - prev.y) > 0.0014) {
      currentStroke.points.push(pt);
      return true;
    }
    return false;
  }

  function moveInput(event) {
    if (panning && panStart) {
      var p = clientXY(event);
      viewX = panStart.vx + (p.x - panStart.x);
      viewY = panStart.vy + (p.y - panStart.y);
      applyView();
      return stopEvent(event);
    }
    if (!drawing) return true;
    if (toolMode === "eraser") {
      eraseNear(pointFromEvent(event));
      return stopEvent(event);
    }
    if (!currentStroke) return stopEvent(event);
    var samples = [event];
    if (typeof event.getCoalescedEvents === "function") {
      try {
        var coalesced = event.getCoalescedEvents();
        if (coalesced && coalesced.length) samples = coalesced;
      } catch (error) {}
    }
    var changed = false;
    for (var i = 0; i < samples.length && currentStroke.points.length < 1400; i += 1) {
      if (appendPoint(samples[i])) changed = true;
    }
    if (changed) {
      if (currentStroke.points.length === 2 || !currentDisplayGroup || currentDisplayGroup.childNodes.length < 2 || currentDisplayGroup.childNodes[0].tagName !== "path") {
        redrawInk();
      } else {
        var d = pathDataForPoints(currentStroke.points);
        currentDisplayGroup.childNodes[0].setAttribute("d", d);
        currentDisplayGroup.childNodes[1].setAttribute("d", d);
      }
    }
    return stopEvent(event);
  }

  function commitStroke() {
    drawing = false;
    currentStroke = null;
    currentDisplayGroup = null;
    scheduleSave(false);
  }

  function endInput(event) {
    if (panning) {
      panning = false;
      panStart = null;
      return stopEvent(event);
    }
    if (!drawing) return true;
    if (toolMode === "eraser") {
      drawing = false;
      return stopEvent(event);
    }
    var hasFinal = event && (typeof event.clientX === "number" || (event.changedTouches && event.changedTouches[0]));
    if (hasFinal && currentStroke) appendPoint(event);
    commitStroke();
    return stopEvent(event);
  }

  if (window.PointerEvent) {
    add(canvasEl, "pointerdown", startInput);
    add(canvasEl, "pointermove", moveInput);
    add(canvasEl, "pointerup", endInput);
    add(canvasEl, "pointercancel", endInput);
    add(document, "pointerup", endInput);
  } else if ("ontouchstart" in window) {
    add(canvasEl, "touchstart", startInput);
    add(canvasEl, "touchmove", moveInput);
    add(canvasEl, "touchend", endInput);
    add(canvasEl, "touchcancel", endInput);
  } else {
    add(canvasEl, "mousedown", startInput);
    add(canvasEl, "mousemove", moveInput);
    add(canvasEl, "mouseup", endInput);
    add(document, "mouseup", endInput);
  }

  // ---------- Page & Packet Loading ----------

  function pageImageUrl(packetId, pageNum) {
    return "/api/review/packets/" + encodeURIComponent(packetId) + "/page/" + pageNum + ".png" + authQuerySuffix("?");
  }

  function preloadPage(pageNum) {
    if (!packet || pageNum < 1 || pageNum > packet.pageCount) return;
    var img = new Image();
    img.src = pageImageUrl(packet.id, pageNum);
  }

  function openPage(pageNum) {
    if (!packet) return;
    var clamped = Math.max(1, Math.min(packet.pageCount, Number(pageNum) || 1));
    if (drawing && currentStroke) commitStroke();

    function proceed() {
      currentPage = clamped;
      strokes = [];
      resetView();
      redrawInk();
      updateHeaderStatus("Loading…");
      messageEl.hidden = false;
      setText(messageEl, "Loading sheet " + clamped + "…");

      var imgUrl = pageImageUrl(packet.id, clamped);
      sheetImageEl.onload = function () {
        messageEl.hidden = true;
        sizeSheetBox();
        preloadPage(clamped + 1);
      };
      sheetImageEl.onerror = function () {
        setText(messageEl, "Could not load sheet " + clamped);
      };
      sheetImageEl.src = imgUrl;

      var inkUrl = "/api/review/packets/" + encodeURIComponent(packet.id) + "/pages/" + clamped + "/ink";
      apiRequest("GET", inkUrl, null, function (err, data) {
        if (!packet || currentPage !== clamped) return;
        if (!err && data && data.strokes) {
          strokes = data.strokes;
          syncLocalPageCount();
          redrawInk();
          updateHeaderStatus(strokes.length ? (strokes.length + " strokes") : "Ready");
        } else {
          updateHeaderStatus("Ready");
        }
      });

      try { window.localStorage.setItem("reviewLastPage:" + packet.id, String(clamped)); } catch (error) {}
    }

    if (dirty) flushSave(proceed);
    else proceed();
  }

  function loadPacket(packetId) {
    setText(messageEl, "Loading site review packet…");
    messageEl.hidden = false;
    apiRequest("GET", "/api/review/packets/" + encodeURIComponent(packetId), null, function (err, data) {
      if (err || !data || !data.packet) {
        setText(messageEl, err ? err.message : "Could not open packet");
        return;
      }
      packet = data.packet;
      setText(titleEl, packet.title || packet.id);
      downloadPdfBtn.disabled = !packet.pdfFile;
      var savedPage = 1;
      try {
        var raw = Number(window.localStorage.getItem("reviewLastPage:" + packet.id) || "1");
        if (raw >= 1 && raw <= packet.pageCount) savedPage = raw;
      } catch (error) {}
      openPage(savedPage);
    });
  }

  function loadPacketList(autoOpen) {
    apiRequest("GET", "/api/review/packets", null, function (err, data) {
      if (err) {
        setText(messageEl, "Unable to load packets: " + err.message);
        messageEl.hidden = false;
        return;
      }
      packets = (data && data.packets) ? data.packets : [];
      if (!packets.length) {
        setText(titleEl, "SITE REVIEW");
        setText(routeStateEl, "No packets published yet");
        setText(messageEl, "No site review packets published yet. Run send-site-to-scribe to publish one.");
        messageEl.hidden = false;
        return;
      }
      renderPacketList();
      if (autoOpen) {
        var qMatch = (window.location.search || "").match(/[?&]packet=([^&#]+)/);
        var wanted = qMatch ? decodeURIComponent(qMatch[1]) : packets[0].id;
        loadPacket(wanted);
      }
    });
  }

  // ---------- Index & Packet Overlays ----------

  function renderIndex() {
    if (!packet) return;
    while (indexList.firstChild) indexList.removeChild(indexList.firstChild);
    var markedTotal = countMarkedPages();
    setText(indexHeading, "Sheets (" + packet.pageCount + " total · " + markedTotal + " marked)");
    var shown = 0;
    for (var i = 0; i < packet.pages.length; i += 1) {
      (function (pg) {
        if (filterMarkedOnly && !(Number(pg.strokeCount) > 0)) return;
        shown += 1;
        var btn = document.createElement("button");
        btn.type = "button";
        btn.className = "indexItem" + (Number(pg.page) === currentPage ? " currentItem" : "");

        var left = document.createElement("span");
        left.className = "indexItemLeft";
        var routeSpan = document.createElement("span");
        routeSpan.className = "indexRoute";
        var label = "p." + pg.page + "  " + pg.route;
        if (pg.sheetTotal > 1) label += " (" + pg.sheetIndex + "/" + pg.sheetTotal + ")";
        setText(routeSpan, label);

        var metaSpan = document.createElement("span");
        metaSpan.className = "indexMeta";
        setText(metaSpan, pg.sourceFile ? (pg.title + " · " + pg.sourceFile) : (pg.title || ""));
        left.appendChild(routeSpan);
        left.appendChild(metaSpan);

        var badge = document.createElement("span");
        var sc = Number(pg.strokeCount) || 0;
        badge.className = sc > 0 ? "indexBadge markedBadge" : "indexBadge";
        setText(badge, sc > 0 ? ("MARKED (" + sc + ")") : "CLEAN");

        btn.appendChild(left);
        btn.appendChild(badge);
        addTap(btn, function () {
          indexPanel.hidden = true;
          indexToggleBtn.setAttribute("aria-expanded", "false");
          openPage(pg.page);
        });
        indexList.appendChild(btn);
      }(packet.pages[i]));
    }
    if (!shown) {
      var empty = document.createElement("p");
      setText(empty, "No sheets have ink markings yet.");
      indexList.appendChild(empty);
    }
  }

  function renderPacketList() {
    while (packetList.firstChild) packetList.removeChild(packetList.firstChild);
    for (var i = 0; i < packets.length; i += 1) {
      (function (item) {
        var btn = document.createElement("button");
        btn.type = "button";
        btn.className = "indexItem" + (packet && packet.id === item.id ? " currentItem" : "");
        var left = document.createElement("span");
        left.className = "indexItemLeft";
        var titleSpan = document.createElement("span");
        titleSpan.className = "indexRoute";
        setText(titleSpan, item.title || item.id);
        var metaSpan = document.createElement("span");
        metaSpan.className = "indexMeta";
        setText(metaSpan, (item.siteUrl || "") + " · " + item.routeCount + " routes · " + item.pageCount + " sheets");
        left.appendChild(titleSpan);
        left.appendChild(metaSpan);

        var badge = document.createElement("span");
        badge.className = item.markedPages > 0 ? "indexBadge markedBadge" : "indexBadge";
        setText(badge, item.markedPages + " MARKED");
        btn.appendChild(left);
        btn.appendChild(badge);
        addTap(btn, function () {
          packetPanel.hidden = true;
          loadPacket(item.id);
        });
        packetList.appendChild(btn);
      }(packets[i]));
    }
  }

  function openSubmitPanel() {
    if (!packet) return;
    if (dirty) {
      flushSave(openSubmitPanel);
      return;
    }
    while (submitMarkedList.firstChild) submitMarkedList.removeChild(submitMarkedList.firstChild);
    var marked = [];
    for (var i = 0; i < packet.pages.length; i += 1) {
      if (Number(packet.pages[i].strokeCount) > 0) marked.push(packet.pages[i]);
    }
    setText(
      submitSummary,
      "Ready to send " + marked.length + " marked sheet" + (marked.length === 1 ? "" : "s") +
      " from " + (packet.title || packet.id) + " back for implementation."
    );
    for (var j = 0; j < marked.length; j += 1) {
      var row = document.createElement("div");
      row.className = "submitMarkedRow";
      var left = document.createElement("span");
      var m = marked[j];
      setText(left, "p." + m.page + " — " + m.route + (m.sheetTotal > 1 ? (" (" + m.sheetIndex + "/" + m.sheetTotal + ")") : ""));
      var right = document.createElement("span");
      setText(right, m.strokeCount + " strokes");
      row.appendChild(left);
      row.appendChild(right);
      submitMarkedList.appendChild(row);
    }
    setText(submitStatus, "");
    confirmSubmitBtn.disabled = marked.length === 0 || submitBusy;
    submitPanel.hidden = false;
  }

  function doSubmitEdits() {
    if (!packet || submitBusy) return;
    submitBusy = true;
    confirmSubmitBtn.disabled = true;
    sendBtn.disabled = true;
    setText(submitStatus, "Compositing redlines and reading handwriting… please wait.");

    var url = "/api/review/packets/" + encodeURIComponent(packet.id) + "/submit";
    var note = submitNoteInput ? String(submitNoteInput.value || "").trim() : "";
    apiRequest("POST", url, { note: note }, function (err, data) {
      submitBusy = false;
      updateHeaderStatus("Ready");
      if (err || !data || !data.ok) {
        confirmSubmitBtn.disabled = false;
        setText(submitStatus, "Failed to send edits: " + (err ? err.message : "Unknown error"));
        return;
      }
      var count = data.result ? data.result.markedCount : 0;
      var retId = data.result ? data.result.returnId : "";
      setText(
        submitStatus,
        "Sent " + count + " marked sheet" + (count === 1 ? "" : "s") +
        " back (" + retId + "). Your redlines and edit sheet are saved and ready to apply."
      );
      if (submitNoteInput) submitNoteInput.value = "";
      confirmSubmitBtn.disabled = false;
    });
  }

  // ---------- Wire Controls ----------

  addTap(prevBtn, function () { if (packet && currentPage > 1) openPage(currentPage - 1); });
  addTap(nextBtn, function () { if (packet && currentPage < packet.pageCount) openPage(currentPage + 1); });

  addTap(indexToggleBtn, function () {
    moreMenu.hidden = true;
    renderIndex();
    indexPanel.hidden = false;
    indexToggleBtn.setAttribute("aria-expanded", "true");
  });
  addTap(indexCloseBtn, function () {
    indexPanel.hidden = true;
    indexToggleBtn.setAttribute("aria-expanded", "false");
  });
  addTap(filterMarkedBtn, function () {
    filterMarkedOnly = !filterMarkedOnly;
    filterMarkedBtn.setAttribute("aria-pressed", filterMarkedOnly ? "true" : "false");
    renderIndex();
  });

  addTap(penBtn, function () {
    handMode = false;
    toolMode = "pen";
    updateToolButtons();
  });
  addTap(eraserBtn, function () {
    handMode = false;
    toolMode = "eraser";
    updateToolButtons();
  });
  addTap(handBtn, function () {
    handMode = !handMode;
    updateToolButtons();
  });

  addTap(undoBtn, function () {
    if (!strokes.length) return;
    strokes.pop();
    redrawInk();
    scheduleSave(true);
  });

  addTap(clearPageBtn, function () {
    moreMenu.hidden = true;
    moreBtn.setAttribute("aria-expanded", "false");
    if (!strokes.length) return;
    strokes = [];
    redrawInk();
    scheduleSave(true);
  });

  addTap(moreBtn, function () {
    var open = moreMenu.hidden;
    moreMenu.hidden = !open;
    moreBtn.setAttribute("aria-expanded", open ? "true" : "false");
  });

  addTap(zoomOutBtn, function () { moreMenu.hidden = true; stepZoom(-1); });
  addTap(zoomInBtn, function () { moreMenu.hidden = true; stepZoom(1); });
  addTap(zoomFitBtn, function () { moreMenu.hidden = true; resetView(); });
  addTap(dockZoomOut, function () { stepZoom(-1); });
  addTap(dockZoomIn, function () { stepZoom(1); });
  addTap(dockZoomFit, function () { resetView(); });
  for (var pi = 0; pi < panStepBtns.length; pi += 1) {
    (function (btn) {
      addTap(btn, function () { panStep(btn.getAttribute("data-pan")); });
    }(panStepBtns[pi]));
  }

  addTap(downloadPdfBtn, function () {
    moreMenu.hidden = true;
    if (!packet || !packet.pdfFile) return;
    window.location.href = "/api/review/packets/" + encodeURIComponent(packet.id) + "/pdf" + authQuerySuffix("?");
  });

  addTap(switchPacketBtn, function () {
    moreMenu.hidden = true;
    loadPacketList(false);
    packetPanel.hidden = false;
  });
  addTap(packetCloseBtn, function () { packetPanel.hidden = true; });

  addTap(backToLiveBtn, function () {
    if (remoteKey) {
      window.location.href = "/remote/" + encodeURIComponent(remoteKey) + "/live";
    } else {
      window.location.href = "/live";
    }
  });

  addTap(sendBtn, openSubmitPanel);
  addTap(submitCloseBtn, function () { submitPanel.hidden = true; });
  addTap(confirmSubmitBtn, doSubmitEdits);

  add(window, "resize", sizeSheetBox);
  add(window, "beforeunload", function () { if (dirty) flushSave(); });

  updateToolButtons();
  loadPacketList(true);
}());
