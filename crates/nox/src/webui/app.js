// Rookparcel's Web UI: the µTorrent 2.2.1 main window on the native session protocol
// (docs/WEBUI.md). The page holds only the visible window of rows; the server runs the
// filtered, sorted list and sends formatted cells, and the detail pane's tab content the
// same way. Commands are POSTs to the native endpoints (pa/...) with JSON bodies; the compat
// shim (api/v2/...) is used only for the login and for reads the native API has no need of
// yet (the context menu's check marks).
"use strict";
(() => {
  const ROW_H = 22; // must match --row-h in style.css (set below so they cannot drift)
  const PHONE_ROW_H = 60; // a phone row's height, --phone-row-h (set below too)
  // the phone list's cells: Name over the progress bar, then status, speeds and ETA
  const PHONE_COLS = ["name", "done", "status", "down_speed", "up_speed", "eta"];
  const PHONE = matchMedia("(max-width: 767px)"); // the same query as style.css
  const LONG_PRESS_MS = 450;
  const OVERSCAN = 10;
  const MAX_WINDOW = 200;
  const LIMITS = [0, 10, 25, 50, 100, 250, 500, 1000, 2500, 5000]; // kB/s, 0 = unlimited
  // frontend::detail::PRIORITIES: the menu's order (string table keys) and the engine's values
  const PRIORITIES = [
    ["PrioHighItem", 7],
    ["PrioNormalItem", 4],
    ["PrioLowItem", 1],
    ["PrioDontDownload", 0],
  ];
  const GATE = location.hash === "#gate";
  const $ = (id) => document.getElementById(id);

  // ---- the browser's time zone ---------------------------------------------------------
  // The server formats the dates it sends (Added On, RSS times, status lines) in the zone the
  // rp_tz cookie names, in seconds east of UTC; without it, in the server's own. Set before
  // the first request (the default path: this page's folder, as its requests); a WebSocket
  // reads it when it connects, so a change (daylight saving) connects the socket again.
  let tzSent = null;
  /// True when the cookie changed.
  function setTzCookie() {
    const off = -new Date().getTimezoneOffset() * 60;
    if (off === tzSent) return false;
    document.cookie = "rp_tz=" + off + "; SameSite=Strict";
    tzSent = off;
    return true;
  }
  setTzCookie();

  // ---- the string table (lang.js: frontend::lang in the server's language) -----------------
  // T(key) is a text, T(key, {name: value}) fills its {name} placeholders. Texts the server
  // sends (cells, columns, the General tab, Preferences) come translated already.
  const LANG = (window.PA_LANG && window.PA_LANG.t) || {};
  // an Arabic, Hebrew or Persian table mirrors the page (dir="rtl"): drags and menus follow
  const RTL = !!(window.PA_LANG && window.PA_LANG.dir === "rtl");
  function T(key, args) {
    const s = LANG[key] === undefined ? key : LANG[key]; // an unknown key shows itself: a bug
    return args ? s.replace(/\{([a-z0-9_]+)\}/g, (m, n) => (n in args ? String(args[n]) : m)) : s;
  }
  /// The static page's texts: data-t is an element's text, data-t-title, data-t-aria and
  /// data-t-ph its title, aria-label and placeholder.
  function translatePage() {
    if (window.PA_LANG) document.documentElement.lang = window.PA_LANG.code;
    document.documentElement.dir = RTL ? "rtl" : "ltr";
    for (const el of document.querySelectorAll("[data-t]")) el.textContent = T(el.dataset.t);
    for (const el of document.querySelectorAll("[data-t-title]")) el.title = T(el.dataset.tTitle);
    for (const el of document.querySelectorAll("[data-t-aria]")) el.setAttribute("aria-label", T(el.dataset.tAria));
    for (const el of document.querySelectorAll("[data-t-ph]")) el.placeholder = T(el.dataset.tPh);
    $("tb-prefs").title = T("ToolPreferences") + " (" + T("KeyCtrl") + "+P)";
  }
  translatePage();

  const store = {
    get(key, fallback) {
      try {
        const v = localStorage.getItem(key);
        return v === null ? fallback : JSON.parse(v);
      } catch (e) {
        return fallback;
      }
    },
    set(key, value) {
      try {
        localStorage.setItem(key, JSON.stringify(value));
      } catch (e) {
        /* private mode or full: the layout just does not persist */
      }
    },
    remove(key) {
      try {
        localStorage.removeItem(key);
      } catch (e) {
        /* nothing kept, nothing to remove */
      }
    },
  };

  // ---- theme (D63) ----------------------------------------------------------------------
  // A theme is one CSS file of custom properties after style.css (themes/<id>.css); "system"
  // is no file: the browser's light or dark setting. The browser's own choice (pa.theme, from
  // Preferences > UI Settings or the phone's More menu) wins over the server's (webui.theme,
  // carried by hello and cached here so a reload paints the right colours before the socket).
  let serverTheme = store.get("pa.themeServer", "system");
  let themeLink = null;
  const redraws = []; // canvases that paint again when the colours change
  function effectiveTheme() {
    return store.get("pa.theme", "") || serverTheme || "system";
  }
  function themeChanged() {
    const hdr = getComputedStyle(document.documentElement).getPropertyValue("--hdr").trim();
    if (hdr) for (const m of document.querySelectorAll('meta[name="theme-color"]')) m.content = hdr;
    for (const f of redraws) f();
  }
  function applyTheme() {
    const id = effectiveTheme();
    const href = id === "system" ? "" : "themes/" + encodeURIComponent(id) + ".css";
    if (!href) {
      if (themeLink) themeLink.remove();
      themeLink = null;
      themeChanged();
      return;
    }
    if (themeLink && themeLink.getAttribute("href") === href) return;
    const link = document.createElement("link");
    link.rel = "stylesheet";
    link.href = href;
    link.onload = () => {
      // the old sheet goes only once the new one is in, so nothing flashes unthemed
      if (themeLink && themeLink !== link) themeLink.remove();
      themeLink = link;
      themeChanged();
    };
    link.onerror = () => {
      // a third-party file since removed: back to the server's choice, then to System
      link.remove();
      if (store.get("pa.theme", "")) store.set("pa.theme", "");
      else if (serverTheme !== "system") serverTheme = "system";
      applyTheme();
    };
    document.head.appendChild(link);
  }
  function setBrowserTheme(id) {
    store.set("pa.theme", id || "");
    applyTheme();
  }
  function setServerTheme(id) {
    serverTheme = id || "system";
    store.set("pa.themeServer", serverTheme);
    applyTheme();
  }
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", themeChanged);
  applyTheme();

  // ---- state ---------------------------------------------------------------------------
  let ws = null;
  let closing = false; // a deliberate close (logout): no reconnect
  let backoff = 1000;
  let reconnectTimer = 0;
  let countdownTimer = 0;
  let hello = null; // {version, columns, categories, labels}
  const colById = new Map();
  let layout = store.get("pa.columns", { order: [], widths: {}, hidden: null });
  let sort = store.get("pa.sort", ["name", false]);
  // one of: a category, a label (not null), a tag (not null; "" for No Tag, D76)
  let filter = store.get("pa.filter", { category: "all", label: null, tag: null });
  if (filter.tag === undefined) filter.tag = null;
  let search = "";
  let total = 0;
  let winFirst = 0;
  let ids = []; // the window's ids, in view order
  let cells = new Map(); // id -> {v, c, done, state}
  let sentWindow = null; // [first, count] of the last view sent
  let colsGen = 0; // bumped when the visible columns change, so rows refill
  let sel = new Set();
  let selAll = false;
  let anchor = -1; // selection anchor, an index in the view
  let cur = -1; // the focused row, an index in the view
  let pendingCur = -1; // a focus moved outside the window, applied when its row arrives
  let detailTab = store.get("pa.tab", "general");
  let detailId = null;
  // the Files tab's Show Piece Bars (D84), off by default, kept per browser: the server sends
  // our pieces with the files only while it is on (`bars` in the subscription)
  let filesBars = store.get("pa.filesPieceBars", false) === true;
  // the Peers tab's Show Port Column (issue #18), on by default, kept per browser: off, the
  // IP column shows each address with its port (the row's `a`)
  let peersPort = store.get("pa.peersPort", true) !== false;
  // and its Show Peer Download Speed (issue #17), on by default, kept per browser
  let peersDl = store.get("pa.peersDl", true) !== false;
  /// Subscribes to the focused torrent's tab (`detailId` null: none).
  function sendDetail() {
    send({ t: "detail", id: detailId, tab: detailTab, bars: detailTab === "files" && filesBars });
  }
  let labels = [];
  let labelCounts = new Map(); // label ("" for none) to its torrent count
  let tags = []; // the known tags (D76), in the server's order
  let tagCounts = new Map(); // tag ("" for none) to its torrent count
  let pool = [];
  let scrollRaf = 0;
  let hidden = document.hidden;
  let phone = PHONE.matches;
  let rowH = phone ? PHONE_ROW_H : ROW_H;
  let selecting = false; // the phone's selection mode: a tap toggles a row
  let sheetOpen = false; // the phone's detail sheet

  const list = $("list");
  const body = $("body");
  const spacer = $("spacer");
  const hdrRow = $("hdr-row");

  // ---- the gate panel (#gate): what the page itself measures ----------------------------
  const gate = {
    tStart: performance.now(),
    tLogin: 0,
    tPaint: 0,
    rowsBytes: 0,
    ticks: 0,
    tickBytes: 0,
    tickMin: Infinity,
    tickMax: 0,
    tickChanged: 0,
    hiddenMsgs: 0,
    hiddenSince: 0,
    hiddenSecs: 0,
    msgs: 0,
    stages: [], // [name, ms since login or load]
  };
  function stage(name) {
    if (GATE) gate.stages.push([name, performance.now() - (gate.tLogin || gate.tStart)]);
  }
  function gateMsg(data, m) {
    gate.msgs++;
    if (hidden) gate.hiddenMsgs++;
    if (!GATE) return;
    const n = new TextEncoder().encode(data).length;
    if (m.t === "rows" && !gate.rowsBytes) gate.rowsBytes = n;
    if (m.t === "tick") {
      gate.ticks++;
      gate.tickBytes = n;
      if (m.cells || m.ids) gate.tickChanged++;
      else {
        gate.tickMin = Math.min(gate.tickMin, n);
        gate.tickMax = Math.max(gate.tickMax, n);
      }
    }
    gateRender();
  }
  function gateRender() {
    if (!GATE) return;
    const el = $("gate");
    el.hidden = false;
    const since = gate.tPaint ? (gate.tPaint - (gate.tLogin || gate.tStart)).toFixed(0) + " ms" : "…";
    el.textContent =
      `${gate.tLogin ? "login" : "load"} to first painted list: ${since}\n` +
      `first rows: ${gate.rowsBytes} B (${ids.length} rows, ${viewColumns().length} cols)\n` +
      `ticks: ${gate.ticks}, last ${gate.tickBytes} B, idle min/max ${gate.tickMin === Infinity ? "-" : gate.tickMin}/${gate.tickMax} B, with changes ${gate.tickChanged}\n` +
      `messages while hidden: ${gate.hiddenMsgs} over ${gate.hiddenSecs.toFixed(0)} s hidden\n` +
      `total ${total}, window [${winFirst}, ${ids.length}]
` +
      `stages: ${gate.stages.map(([n, ms]) => n + " " + ms.toFixed(0)).join(", ")}`;
    // the window title too, so a script can read the numbers off a browser it cannot see into
    document.title =
      `Rookparcel gate | paint ${since} | rows ${gate.rowsBytes} B/${ids.length} | tick ${gate.tickBytes} B x${gate.ticks} ` +
      `(changed ${gate.tickChanged}) | hidden ${gate.hiddenMsgs} msgs/${gate.hiddenSecs.toFixed(0)} s | total ${total}`;
  }

  // ---- the native commands (docs/WEBUI.md "Commands") --------------------------------------
  // A JSON POST with the CSRF header; 204 on success, else {"error"} shown in the status bar.
  // `body` may be a FormData (the uploads) instead of an object.
  // Batch requests collect errors in one place. Authentication still runs as usual.
  let pendingWrites = 0;
  async function pa(path, body, quiet = false) {
    // A language update must not interrupt a submitted edit or a file upload.
    if (body === undefined) return request(path, body, quiet);
    pendingWrites++;
    try {
      return await request(path, body, quiet);
    } finally {
      pendingWrites--;
    }
  }
  async function request(path, body, quiet) {
    const opts = { method: body === undefined ? "GET" : "POST", credentials: "same-origin", headers: { "X-Requested-With": "Rookparcel" } };
    if (body instanceof FormData) opts.body = body;
    else if (body !== undefined) {
      opts.headers["Content-Type"] = "application/json";
      opts.body = JSON.stringify(body);
    }
    if (path === "batch-add" || path === "batch-preview" || (path === "add" && body === undefined)) {
      opts.signal = AbortSignal.timeout?.(30000);
    }
    const r = await fetch("pa/" + path, opts);
    if (r.status === 403) {
      let msg = "";
      try {
        msg = (await r.json()).error || "";
      } catch (e) {
        /* no body */
      }
      if (msg === "forbidden") {
        showLogin();
        throw new Error("forbidden");
      }
      if (!quiet) flash(path + ": " + (msg || "forbidden"));
      throw Object.assign(new Error(path + ": " + msg), { status: 403, msg });
    }
    if (!r.ok) {
      let msg = "";
      try {
        msg = (await r.json()).error || "";
      } catch (e) {
        /* no body */
      }
      if (!quiet) flash(path + ": " + (msg || "HTTP " + r.status));
      const err = new Error(path + ": HTTP " + r.status);
      err.msg = msg; // the server's {"error"} text, for a dialog that shows it in place
      err.status = r.status;
      throw err;
    }
    return r.status === 204 ? null : r.json();
  }

  // ---- shim calls (login, and reads) ------------------------------------------------------
  async function api(path, form, raw) {
    const opts = { method: form ? "POST" : "GET", credentials: "same-origin" };
    if (form) opts.body = form instanceof FormData ? form : new URLSearchParams(form);
    const r = await fetch("api/v2/" + path, opts);
    if (r.status === 403) {
      showLogin();
      throw new Error("forbidden");
    }
    if (!r.ok) {
      const text = await r.text();
      flash(path + ": " + (text || "HTTP " + r.status));
      throw new Error(path + ": HTTP " + r.status);
    }
    return raw ? r : r.text();
  }

  let flashTimer = 0;
  function flash(text) {
    const el = $("st-conn");
    el.textContent = text;
    el.classList.add("bad");
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => {
      if (el.textContent === text) el.textContent = ws && ws.readyState === 1 ? "" : el.textContent;
      el.classList.remove("bad");
    }, 4000);
  }

  // ---- columns -------------------------------------------------------------------------
  function visibleColumns() {
    if (!hello) return [];
    const hiddenSet = new Set(layout.hidden || []);
    return layout.order.filter((id) => colById.has(id) && !hiddenSet.has(id));
  }
  // The phone has no headers. Sorting by a size also shows it beside the status.
  function phoneSize() {
    return sort[0] === "size" || sort[0] === "selected_size" ? sort[0] : null;
  }
  function viewColumns() {
    if (!hello) return [];
    if (!phone) return visibleColumns();
    const cols = PHONE_COLS.filter((id) => colById.has(id));
    const size = phoneSize();
    if (size) cols.push(size);
    return cols;
  }
  function widthOf(id) {
    const w = layout.widths[id];
    return typeof w === "number" && w >= 20 ? w : colById.get(id).width;
  }
  function saveLayout() {
    store.set("pa.columns", layout);
  }
  function mergeColumns(columns) {
    colById.clear();
    for (const c of columns) colById.set(c.id, c);
    // the saved order first (dropping ids the server no longer knows), then new columns
    const order = (layout.order || []).filter((id) => colById.has(id));
    const fresh = [];
    for (const c of columns) {
      if (!order.includes(c.id)) {
        order.push(c.id);
        fresh.push(c);
      }
    }
    layout.order = order;
    if (!layout.widths) layout.widths = {};
    if (!Array.isArray(layout.hidden)) {
      layout.hidden = columns.filter((c) => !c.visible).map((c) => c.id);
    } else {
      // a column this saved layout has not seen yet (a newer server's, as Tags was) starts as
      // the server has it: hidden unless shown by default
      for (const c of fresh) if (!c.visible && !layout.hidden.includes(c.id)) layout.hidden.push(c.id);
    }
    if (!colById.has(sort && sort[0])) sort = ["name", false];
  }

  /// Sets the grid template, the header cells and the pool rows' cells for the visible
  /// columns; `resubscribe` says whether the column list changed (widths alone do not).
  function applyColumns(resubscribe) {
    const cols = visibleColumns();
    const widths = cols.map(widthOf);
    const sum = widths.reduce((a, b) => a + b, 0);
    list.style.setProperty("--cols", widths.map((w) => w + "px").join(" "));
    list.style.setProperty("--cols-w", sum + "px");
    // header
    hdrRow.textContent = "";
    for (const id of cols) {
      const c = colById.get(id);
      const h = document.createElement("div");
      h.className = "hc" + (c.align === "right" ? " r" : "");
      h.dataset.col = id;
      h.tabIndex = 0;
      h.setAttribute("role", "button");
      h.addEventListener("keydown", (ev) => {
        if (ev.key !== "Enter" && ev.key !== " ") return;
        ev.preventDefault();
        clickSort(id);
        [...hdrRow.children].find((item) => item.dataset.col === id)?.focus();
      });
      h.textContent = c.title;
      // the whole title (a narrow column clips it), and what a click and a right-click do
      h.title = c.title + "\n" + T("HeaderTip");
      if (sort && sort[0] === id) h.classList.add("sort", sort[1] ? "desc" : "asc");
      const rs = document.createElement("div");
      rs.className = "rs";
      h.appendChild(rs);
      hdrRow.appendChild(h);
    }
    if (resubscribe) {
      colsGen++;
      for (const el of pool) buildCells(el, viewColumns());
      sentWindow = null;
      sendView();
    }
    gateRender();
  }
  function buildCells(row, cols) {
    row.textContent = "";
    row.classList.toggle("prow", phone);
    row._gen = colsGen;
    row._id = null;
    if (phone) {
      // Name / the bar with the percentage / status, speeds and ETA; the actions button
      const name = document.createElement("div");
      name.className = "pn";
      const bar = document.createElement("div");
      bar.className = "bar";
      bar.append(document.createElement("i"), document.createElement("span"));
      const info = document.createElement("div");
      info.className = "pi";
      const mb = document.createElement("button");
      mb.type = "button";
      const actions = document.createElement("div");
      actions.className = "mb";
      actions.appendChild(mb);
      mb.tabIndex = -1;
      mb.setAttribute("aria-label", T("WebActions"));
      mb.textContent = "⋯";
      for (const cell of [name, bar, info, actions]) cell.setAttribute("role", "gridcell");
      row.append(name, bar, info, actions);
      return;
    }
    for (const id of cols) {
      const c = colById.get(id);
      const cell = document.createElement("div");
      cell.setAttribute("role", "gridcell");
      cell.className = "cell" + (c.align === "right" ? " r" : "") + (id === "name" ? " nm" : "");
      if (id === "done") {
        cell.classList.add("done");
        const bar = document.createElement("div");
        bar.className = "bar";
        bar.appendChild(document.createElement("i"));
        cell.appendChild(bar);
        cell.appendChild(document.createElement("span"));
      }
      row.appendChild(cell);
    }
    row._id = null;
    row._gen = colsGen;
  }

  // ---- the WebSocket session -----------------------------------------------------------
  function wsUrl() {
    const proto = location.protocol === "https:" ? "wss:" : "ws:";
    let path = location.pathname;
    if (!path.endsWith("/")) path = path.slice(0, path.lastIndexOf("/") + 1);
    return proto + "//" + location.host + path + "pa/ws";
  }
  function send(obj) {
    if (ws && ws.readyState === 1) ws.send(JSON.stringify(obj));
  }
  function connect() {
    clearTimeout(reconnectTimer);
    clearInterval(countdownTimer);
    closing = false;
    setConn(T("WebConnecting"));
    setTzCookie();
    const sock = new WebSocket(wsUrl());
    ws = sock;
    sock.onopen = () => stage("open");
    sock.onmessage = (ev) => {
      let m;
      try {
        m = JSON.parse(ev.data);
      } catch (e) {
        return;
      }
      gateMsg(ev.data, m);
      if (!gate.tPaint && (m.t === "hello" || m.t === "rows")) stage(m.t);
      switch (m.t) {
        case "hello":
          onHello(m);
          break;
        case "rows":
          onRows(m);
          break;
        case "tick":
          onTick(m);
          break;
        case "detail":
          onDetail(m);
          break;
        case "error":
          flash(m.msg || "error");
          break;
        default:
          break;
      }
    };
    sock.onclose = () => {
      if (ws !== sock) return;
      ws = null;
      if (closing) return;
      scheduleReconnect();
    };
    sock.onerror = () => {};
  }
  // the zone changed (daylight saving, a trip): the socket's dates follow on a new socket
  setInterval(() => {
    if (setTzCookie() && ws && !closing) {
      const old = ws;
      ws = null; // its onclose schedules nothing
      old.close();
      connect();
    }
  }, 60000);
  function scheduleReconnect() {
    const delay = backoff;
    backoff = Math.min(backoff * 2, 30000);
    let left = Math.ceil(delay / 1000);
    setConn(T("WebReconnecting", { secs: left }), true);
    clearInterval(countdownTimer);
    countdownTimer = setInterval(() => {
      left--;
      if (left > 0) setConn(T("WebReconnecting", { secs: left }), true);
    }, 1000);
    reconnectTimer = setTimeout(async () => {
      clearInterval(countdownTimer);
      // the session may have ended: a 403 means the login form, not another socket
      try {
        const r = await fetch("api/v2/app/version", { credentials: "same-origin" });
        if (r.status === 403) {
          showLogin();
          return;
        }
      } catch (e) {
        scheduleReconnect();
        return;
      }
      connect();
    }, delay);
  }
  function setConn(text, bad) {
    const el = $("st-conn");
    el.textContent = text;
    el.classList.toggle("bad", !!bad);
  }

  function onHello(m) {
    hello = m;
    $("tb-donate").hidden = !m.donate_url;
    if (!m.donate_url) closeDonate();
    setDonationMethods(m.donate_url ? m.donation_methods || [] : []);
    // as µTorrent's window title did: the name and the version
    document.title = "Rookparcel " + m.version;
    backoff = 1000;
    setConn("");
    labels = m.labels || [];
    labelCounts = new Map();
    tags = m.tags || [];
    tagCounts = new Map();
    // the stored filter names a tag or label the server no longer has (deleted while this page
    // was closed): show every torrent, as when it goes away while the page is open
    if ((filter.tag && !tags.includes(filter.tag)) || (filter.label && !labels.includes(filter.label))) {
      filter = { category: "all", label: null, tag: null };
      store.set("pa.filter", filter);
    }
    confirmDelete = m.confirm_delete !== false;
    setServerTheme(m.theme);
    updateNotice(m.update);
    mergeColumns(m.columns);
    saveLayout();
    renderTree();
    applyColumns(false);
    for (const el of pool) buildCells(el, viewColumns());
    sentWindow = null;
    if (hidden) send({ t: "idle" });
    else sendView();
    // a fresh socket: the server sends the tab whole again, into a fresh view
    clearDetail();
    if (detailId) sendDetail();
    // after an update, what it brought (D105); once answered the server says no more
    if (m.whats_new) openWhatsNew(false);
  }

  /// The view subscription for what the list shows right now. `window` follows the scroll
  /// position; it is sent only when the visible rows are not covered by the last one.
  function sendView() {
    if (!hello) return;
    const [first, count] = neededWindow();
    sentWindow = [first, count];
    send({ t: "view", filter: viewFilter(), sort, columns: viewColumns(), window: [first, count] });
  }
  function neededWindow() {
    const visFirst = Math.floor(body.scrollTop / rowH);
    const visCount = Math.ceil(body.clientHeight / rowH) + 1;
    const first = Math.max(0, visFirst - OVERSCAN);
    const count = Math.min(MAX_WINDOW, visCount + 2 * OVERSCAN);
    return [first, count];
  }
  function windowCovers(first, count) {
    if (!sentWindow) return false;
    const [sf, sc] = sentWindow;
    const visFirst = Math.floor(body.scrollTop / rowH);
    const visLast = visFirst + Math.ceil(body.clientHeight / rowH);
    const margin = Math.floor(OVERSCAN / 2);
    const lo = sf === 0 ? 0 : sf + margin;
    const hi = sf + sc - margin;
    return visFirst >= lo && (visLast <= hi || sf + sc >= total) && first + count <= sf + sc + margin;
  }

  function onRows(m) {
    total = m.total;
    winFirst = m.first;
    ids = m.ids;
    cells = new Map();
    for (const id of ids) {
      const c = m.cells[id];
      if (c) cells.set(id, c);
    }
    afterRows();
  }
  // D111: a preference can be saved before its table arrives. The first tick
  // (also on reconnect) and subsequent language switches identify the served
  // table, even when a stale local copy is replaced under the same code.
  let pendingLanguage = null;
  function followLanguage(revision) {
    if (revision) pendingLanguage = revision === window.PA_LANG?.revision ? null : revision;
    if (!pendingLanguage || pendingWrites || loadingAdd || batchState || addQueue.length || document.querySelector("dialog[open]")) return;
    if (document.activeElement === $("search") || $("app").hidden) return;
    // One navigation per revision, even if an intermediary serves stale lang.js.
    if (history.state?.paLanguage !== pendingLanguage) {
      history.replaceState({ ...history.state, paLanguage: pendingLanguage }, "");
      location.reload();
    }
    pendingLanguage = null;
  }

  /// A tick with nothing in the window changed costs a JSON parse and a few string compares;
  /// the rows are touched only when the order or a cell moved.
  function onTick(m) {
    followLanguage(m.lang_revision);
    const grew = m.total !== total;
    total = m.total;
    if (m.ids) {
      ids = m.ids;
      winFirst = m.first;
    }
    if (m.cells) for (const id in m.cells) cells.set(id, m.cells[id]);
    if (m.removed) dropRemoved(m.removed);
    if (m.counts) updateCounts(m.counts);
    if (m.labels) updateLabels(m.labels, m.no_label);
    if (m.tags) updateTags(m.tags, m.no_tag);
    if (m.rss !== undefined) rssChanged(m.rss);
    if (m.search !== undefined) searchChanged(m.search);
    if (m.adds !== undefined) addsChanged(m.adds);
    if (m.status) updateStatus(m.status);
    updateNotice(m.update);
    if (m.ids || m.cells) {
      // keep only the window's cells
      const keep = new Map();
      for (const id of ids) {
        const c = cells.get(id);
        if (c) keep.set(id, c);
      }
      cells = keep;
      afterRows();
    } else if (grew) {
      updateSpacer();
      queueScroll();
      gateRender();
    } else gateRender();
  }
  /// The tick's `removed`: torrents the server no longer has (removed in another window or by
  /// an *arr app) leave the selection, wherever they were in the view or outside it, so "N
  /// selected" and the Remove question count only what is there.
  function dropRemoved(hashes) {
    let changed = false;
    for (const id of hashes) if (sel.delete(id)) changed = true;
    if (changed) updateSelClasses();
  }
  function afterRows() {
    updateSpacer();
    if (pendingCur >= 0 && pendingCur >= winFirst && pendingCur < winFirst + ids.length) {
      const i = pendingCur;
      pendingCur = -1;
      focusRow(i, pendingMode);
    }
    render();
    updateSelStatus();
    if (GATE && !gate.tPaint && ids.length) {
      requestAnimationFrame(() => {
        gate.tPaint = performance.now();
        stage("paint");
        console.info("Rookparcel: first painted list after", (gate.tPaint - (gate.tLogin || gate.tStart)).toFixed(0), "ms");
        gateRender();
      });
    }
    // the window may have been partly off: the rows landed, the scroll moved on
    queueScroll();
  }
  function updateSpacer() {
    spacer.style.height = total * rowH + "px";
    const empty = body.querySelector(".empty");
    if (total === 0 && hello) {
      if (!empty) {
        const e = document.createElement("div");
        e.className = "empty";
        const filtered = search || filter.label != null || filter.tag != null || filter.category !== "all";
        e.textContent = filtered ? T("WebNoMatch") : T("WebNoTorrents");
        body.appendChild(e);
      }
    } else if (empty) empty.remove();
  }

  // ---- the virtual list ----------------------------------------------------------------
  function markRow(el, selected, focused) {
    el.classList.toggle("sel", selected);
    el.classList.toggle("cur", focused);
    if (el.getAttribute("aria-selected") !== String(selected)) el.setAttribute("aria-selected", selected);
  }
  function markCursor() {
    const row = pool[cur - winFirst];
    const id = row && !row.hidden && row._index === cur ? row.id : null;
    if (body.getAttribute("aria-activedescendant") === id) return;
    if (id) body.setAttribute("aria-activedescendant", id);
    else body.removeAttribute("aria-activedescendant");
  }
  function render() {
    if (body.getAttribute("aria-rowcount") !== String(total)) body.setAttribute("aria-rowcount", total);
    const cols = viewColumns();
    while (pool.length < ids.length) {
      const el = document.createElement("div");
      el.className = "row";
      el.id = "torrent-row-" + pool.length;
      el.setAttribute("role", "row");
      buildCells(el, cols);
      spacer.appendChild(el);
      pool.push(el);
    }
    for (let i = 0; i < pool.length; i++) {
      const el = pool[i];
      if (i >= ids.length) {
        if (!el.hidden) el.hidden = true;
        el._id = null;
        continue;
      }
      const id = ids[i];
      const index = winFirst + i;
      const c = cells.get(id);
      if (el.hidden) el.hidden = false;
      const top = index * rowH + "px";
      if (el._top !== top) {
        el.style.top = top;
        el._top = top;
      }
      if (el._gen !== colsGen) buildCells(el, cols);
      if (c && (el._id !== id || el._v !== c.v)) fillRow(el, id, c, cols);
      if (el._index !== index) el.setAttribute("aria-rowindex", index + 1);
      el._index = index;
      markRow(el, isSel(id), index === cur);
    }
    markCursor();
  }
  // The torrent Auto Shutdown waits for (D118): a power icon before its name, and its Status
  // cell takes turns between the state and what is chosen, or shows both with reduced motion.
  const STILL = matchMedia("(prefers-reduced-motion: reduce)");
  const waiting = { id: null, text: "", shown: true, timer: 0 };
  function setWaiting(id, text) {
    if (waiting.id === id && waiting.text === text) return;
    const old = waiting.id;
    clearInterval(waiting.timer);
    Object.assign(waiting, { id, text, shown: true });
    if (id) {
      waiting.timer = setInterval(() => {
        waiting.shown = !waiting.shown;
        if (!STILL.matches) redrawRow(waiting.id);
      }, 2000);
    }
    redrawRow(old);
    redrawRow(id);
  }
  function redrawRow(id) {
    const el = id && pool.find((r) => !r.hidden && r._id === id);
    const c = el && cells.get(id);
    if (c && el._gen === colsGen) fillRow(el, id, c, viewColumns());
  }
  function statusOf(id, state) {
    if (waiting.id !== id) return state;
    if (STILL.matches) return state + " · " + waiting.text;
    return waiting.shown ? waiting.text : state;
  }
  STILL.addEventListener("change", () => redrawRow(waiting.id));
  function fillRow(el, id, c, cols) {
    el.classList.toggle("waiting", waiting.id === id);
    el._id = id;
    el._v = c.v;
    el.dataset.id = id;
    if (el._state !== c.state) {
      if (el._state) el.classList.remove("st-" + el._state);
      el.classList.add("st-" + c.state);
      el._state = c.state;
    }
    // the Done bar's colour: seeding apart from finished (issue #21)
    if (el._bar !== c.bar) {
      if (el._bar) el.classList.remove("b-" + el._bar);
      if (c.bar) el.classList.add("b-" + c.bar);
      el._bar = c.bar;
    }
    if (phone) {
      const at = (id) => c.c[cols.indexOf(id)] || "";
      const [name, bar, info] = el.children;
      const set = (node, text) => {
        if (node.textContent !== text) node.textContent = text;
      };
      set(name, at("name"));
      name.title = at("name");
      bar.firstChild.style.width = c.done / 10 + "%";
      set(bar.lastChild, at("done"));
      const down = at("down_speed");
      const up = at("up_speed");
      const eta = at("eta");
      const parts = [statusOf(id, at("status"))];
      const size = phoneSize();
      if (size && at(size)) parts.push(colById.get(size).title + " " + at(size));
      // speeds are empty at zero, like the desktop columns
      if (down) parts.push("↓ " + down);
      if (up) parts.push("↑ " + up);
      if (eta && eta !== "∞") parts.push(eta);
      set(info, parts.filter(Boolean).join(" · "));
      return;
    }
    for (let j = 0; j < cols.length; j++) {
      const cell = el.children[j];
      const text = cols[j] === "status" ? statusOf(id, c.c[j] || "") : c.c[j] || "";
      if (cols[j] === "done") {
        cell.firstChild.firstChild.style.width = c.done / 10 + "%";
        const span = cell.lastChild;
        if (span.textContent !== text) span.textContent = text;
      } else if (cell.textContent !== text) cell.textContent = text;
    }
  }
  function isSel(id) {
    return selAll || sel.has(id);
  }
  function idAt(index) {
    const i = index - winFirst;
    return i >= 0 && i < ids.length ? ids[i] : null;
  }
  function queueScroll() {
    if (scrollRaf) return;
    scrollRaf = requestAnimationFrame(() => {
      scrollRaf = 0;
      $("hdr").scrollLeft = body.scrollLeft;
      const [first, count] = neededWindow();
      if (!windowCovers(first, count)) sendView();
    });
  }
  body.addEventListener("scroll", queueScroll, { passive: true });
  new ResizeObserver(() => queueScroll()).observe(body);

  // ---- selection and keyboard ----------------------------------------------------------
  let pendingMode = "set";
  function updateSelClasses() {
    for (const el of pool) {
      if (el.hidden) continue;
      markRow(el, isSel(el._id), el._index === cur);
    }
    markCursor();
    updateSelStatus();
  }
  function updateSelStatus() {
    const n = selAll ? total : sel.size;
    $("st-sel").textContent = n ? T("WebSelected", { count: n }) : "";
    const none = n === 0;
    for (const b of document.querySelectorAll("#toolbar [data-cmd]")) b.disabled = none;
    if (selecting && none) selecting = false;
    document.body.classList.toggle("selecting", selecting);
    $("tb-seldone").hidden = !selecting;
  }
  function selectRange(a, b) {
    const lo = Math.min(a, b);
    const hi = Math.max(a, b);
    for (let i = lo; i <= hi; i++) {
      const id = idAt(i);
      if (id) sel.add(id);
    }
  }
  /// Moves the focus to row `index` and applies the selection `mode`: "set" (that row
  /// alone), "add" (toggle it), "range" (anchor to it), "focus" (selection unchanged).
  function focusRow(index, mode) {
    if (total === 0) return;
    index = Math.max(0, Math.min(total - 1, index));
    const id = idAt(index);
    cur = index;
    if (!id) {
      pendingCur = index;
      pendingMode = mode;
      ensureVisible(index);
      updateSelClasses();
      return;
    }
    if (mode === "set") {
      sel = new Set([id]);
      selAll = false;
      anchor = index;
    } else if (mode === "add") {
      if (sel.has(id)) sel.delete(id);
      else sel.add(id);
      selAll = false;
      anchor = index;
    } else if (mode === "range") {
      if (anchor < 0) anchor = index;
      if (!selAll) {
        sel = new Set();
        selectRange(anchor, index);
      }
    }
    ensureVisible(index);
    updateSelClasses();
    // a phone subscribes to the detail only while its sheet is open
    if (!phone || sheetOpen) setDetail(id);
  }
  function ensureVisible(index) {
    const top = index * rowH;
    if (top < body.scrollTop) body.scrollTop = top;
    else if (top + rowH > body.scrollTop + body.clientHeight) body.scrollTop = top + rowH - body.clientHeight;
  }
  /// Subscribes the detail pane to the focused row (null for none: the pane stays empty).
  function setDetail(id) {
    if (id === detailId) return;
    detailId = id;
    clearDetail();
    sendDetail();
  }
  function rowOf(target) {
    const el = target.closest(".row");
    return el && !el.hidden && el._id ? el : null;
  }
  body.addEventListener("pointerdown", (ev) => {
    lastPointer = ev.pointerType;
    if (phone) {
      phoneDown(ev);
      return;
    }
    if (ev.button !== 0 && ev.button !== 2) return;
    const el = rowOf(ev.target);
    if (!el) {
      if (ev.button === 0 && (ev.target === spacer || ev.target === body)) {
        sel = new Set();
        selAll = false;
        cur = -1;
        updateSelClasses();
        setDetail(null);
      }
      return;
    }
    if (ev.button === 2) {
      if (!isSel(el._id)) focusRow(el._index, "set");
      else {
        cur = el._index;
        updateSelClasses();
      }
      return;
    }
    const mode = ev.shiftKey ? "range" : ev.ctrlKey || ev.metaKey ? "add" : "set";
    focusRow(el._index, mode);
  });
  body.addEventListener("contextmenu", (ev) => {
    ev.preventDefault();
    // a touch's long press is ours (selection mode), not the browser's context menu
    if (phone && lastPointer !== "mouse") return;
    const el = rowOf(ev.target);
    if (phone && el && !isSel(el._id)) focusRow(el._index, "set");
    if (!el && sel.size === 0 && !selAll) return;
    openTorrentMenu(ev.clientX, ev.clientY);
  });
  body.addEventListener("keydown", (ev) => {
    if (ev.target !== body) return;
    const page = Math.max(1, Math.floor(body.clientHeight / rowH) - 1);
    const mode = ev.shiftKey ? "range" : ev.ctrlKey || ev.metaKey ? "focus" : "set";
    const from = cur < 0 ? (ev.key === "ArrowUp" || ev.key === "End" || ev.key === "PageUp" ? total : -1) : cur;
    let handled = true;
    switch (ev.key) {
      case "ArrowDown":
        focusRow(from + 1, mode);
        break;
      case "ArrowUp":
        focusRow(from - 1, mode);
        break;
      case "PageDown":
        focusRow(from + page, mode);
        break;
      case "PageUp":
        focusRow(from - page, mode);
        break;
      case "Home":
        focusRow(0, mode);
        break;
      case "End":
        focusRow(total - 1, mode);
        break;
      case " ":
        if (ev.ctrlKey && cur >= 0) focusRow(cur, "add");
        else command("pause");
        break;
      case "Enter":
        if (phone) openSheet();
        else openProps(false);
        break;
      case "Delete":
        command(ev.shiftKey ? "remove_data" : "remove");
        break;
      case "a":
      case "A":
        if (!(ev.ctrlKey || ev.metaKey)) handled = false;
        else {
          selAll = true;
          for (const id of ids) sel.add(id);
          updateSelClasses();
        }
        break;
      case "ContextMenu":
        menuAtCur();
        break;
      case "F10":
        if (ev.shiftKey) menuAtCur();
        else handled = false;
        break;
      case "Escape":
        closeMenu();
        break;
      default:
        handled = false;
    }
    if (handled) ev.preventDefault();
  });
  function menuAtCur() {
    if (sel.size === 0 && !selAll) return;
    const el = pool.find((r) => !r.hidden && r._index === cur);
    const r = (el || body).getBoundingClientRect();
    openTorrentMenu(RTL ? r.right - 40 : r.left + 40, el ? r.bottom : r.top + 20);
  }

  // ---- the phone: tap, long press, the drawer and the sheets ---------------------------
  // A tap opens the torrent's detail sheet; a long press starts the selection mode, where a
  // tap toggles a row and the toolbar acts on the selection; the row's ⋯ button opens the
  // context menu as a sheet (a visible button rather than a long-press menu: a long press is
  // the selection, as in phone apps generally). The decision docs/WEBUI.md left to slice 7.
  let lastPointer = "mouse";
  let press = null; // the row press in progress: {el, x, y, mb, long, timer}
  let drawerOpen = false;
  function phoneDown(ev) {
    cancelPress();
    if (ev.button !== 0) return;
    const el = rowOf(ev.target);
    if (!el) return;
    const p = { el, x: ev.clientX, y: ev.clientY, mb: !!ev.target.closest(".mb"), long: false, timer: 0 };
    p.timer = setTimeout(() => {
      p.long = true;
      if (p.mb || !el._id) return;
      if (!isSel(el._id)) focusRow(el._index, selecting ? "add" : "set");
      selecting = true;
      updateSelClasses();
      if (navigator.vibrate) navigator.vibrate(15);
    }, LONG_PRESS_MS);
    press = p;
  }
  function cancelPress() {
    if (press) clearTimeout(press.timer);
    press = null;
  }
  body.addEventListener("pointermove", (ev) => {
    if (press && Math.hypot(ev.clientX - press.x, ev.clientY - press.y) > 10) cancelPress();
  });
  body.addEventListener("pointercancel", cancelPress); // the browser took the touch to scroll
  body.addEventListener("pointerup", () => {
    const p = press;
    cancelPress();
    if (!p || p.long || !phone || !p.el._id || p.el.hidden) return;
    const index = p.el._index;
    if (p.mb) {
      if (!isSel(p.el._id)) focusRow(index, selecting ? "add" : "set");
      openTorrentMenu(0, 0);
    } else if (selecting) focusRow(index, "add");
    else {
      focusRow(index, "set");
      openSheet();
    }
  });

  // ---- the phone's back button: one history entry per open layer ------------------------
  // The drawer, the detail sheet, the menu sheet and the dialogs each hold a history entry
  // while they are open on the phone, and Back (a popstate) closes the topmost. A layer the
  // page closes gives its entry back with history.go, a turn later, so a close followed by an
  // open (a menu replacing a menu, the next file's Add dialog) leaves the history as it was.
  let layers = []; // the open layers' close functions, the topmost last
  let backDepth = (history.state && history.state.paLayer) || 0; // our entries in the history
  let backGoing = false; // a history.go of ours whose popstate has not come yet
  let backTimer = 0;
  function layerOpened(close) {
    if (!phone || layers.includes(close)) return;
    layers.push(close);
    syncBack();
  }
  function layerClosed(close) {
    const at = layers.indexOf(close);
    if (at < 0) return;
    layers.splice(at, 1);
    if (!backTimer) backTimer = setTimeout(syncBack);
  }
  function syncBack() {
    clearTimeout(backTimer);
    backTimer = 0;
    if (backGoing) return; // its popstate syncs again
    while (backDepth < layers.length) history.pushState({ paLayer: ++backDepth }, "");
    if (backDepth > layers.length) {
      backGoing = true;
      history.go(layers.length - backDepth);
    }
  }
  window.addEventListener("popstate", (ev) => {
    backDepth = (ev.state && ev.state.paLayer) || 0;
    if (backGoing) backGoing = false;
    else while (layers.length > backDepth) layers.pop()();
    syncBack();
  });
  syncBack(); // entries left from before a reload

  function syncScrim() {
    $("scrim").hidden = !(phone && (drawerOpen || sheetOpen || (menus.length && $("menu").classList.contains("sheet"))));
  }
  function openSheet() {
    const id = idAt(cur);
    if (!id) return;
    sheetOpen = true;
    document.body.classList.add("sheet");
    layerOpened(closeSheet);
    $("sheet-close").focus({ preventScroll: true });
    const c = cells.get(id);
    const nameAt = viewColumns().indexOf("name");
    $("sheet-title").textContent = c && nameAt >= 0 ? c.c[nameAt] : "";
    setDetail(id);
    syncScrim();
  }
  function closeSheet() {
    if (!sheetOpen) return;
    sheetOpen = false;
    document.body.classList.remove("sheet");
    layerClosed(closeSheet);
    if ($("detail").contains(document.activeElement)) body.focus();
    if (phone) setDetail(null);
    syncScrim();
  }
  const closeDrawer = () => setDrawer(false);
  function setDrawer(open) {
    drawerOpen = open && phone;
    document.body.classList.toggle("drawer", drawerOpen);
    if (drawerOpen) {
      layerOpened(closeDrawer);
      $("tree").querySelector(".item.on button.t")?.focus();
    } else {
      layerClosed(closeDrawer);
      if (phone && $("tree").contains(document.activeElement)) $("tb-menu").focus();
    }
    $("tb-menu").setAttribute("aria-expanded", String(drawerOpen));
    syncScrim();
  }
  $("tb-menu").addEventListener("click", () => setDrawer(!drawerOpen));
  $("sheet-close").addEventListener("click", closeSheet);
  $("scrim").addEventListener("click", () => {
    setDrawer(false);
    closeSheet();
  });
  $("tb-seldone").addEventListener("click", () => {
    selecting = false;
    sel = new Set();
    selAll = false;
    cur = -1;
    updateSelClasses();
  });
  document.addEventListener("keydown", (ev) => {
    if (ev.key !== "Escape" || !phone || menus.length) return;
    if (drawerOpen) setDrawer(false);
    else if (sheetOpen) closeSheet();
  });
  /// The toolbar's ⋯: what the phone toolbar has no room for, and the sort the header gives
  /// the desktop.
  $("tb-more").addEventListener("click", (ev) => {
    if (!hello) return;
    const none = selectedCount() === 0;
    // the browser's theme (D63): the server's choice first, then hello's list
    const themeItems = () => {
      const own = store.get("pa.theme", "");
      const items = [{ label: T("ThemeFollowServer"), chk: !own, run: () => setBrowserTheme("") }];
      for (const [id, text] of hello.themes || []) {
        items.push({ label: text, chk: own === id, run: () => setBrowserTheme(id) });
      }
      return items;
    };
    const sortBy = hello.columns.map((c) => ({
      label: c.title,
      chk: sort[0] === c.id,
      run: () => setSort([c.id, sort[0] === c.id ? sort[1] : !!c.desc]),
    }));
    const r = ev.currentTarget.getBoundingClientRect();
    openMenu(
      [
        { label: T("MenuAddUrl"), run: () => $("tb-add-url").click() },
        "-",
        { label: T("MenuStop"), dis: none, run: () => command("stop") },
        { label: T("MenuQueueUp"), dis: none, run: () => command("queue_up") },
        { label: T("MenuQueueDown"), dis: none, run: () => command("queue_down") },
        "-",
        {
          label: T("MenuSelectAll"),
          dis: total === 0,
          run: () => {
            selAll = true;
            selecting = true;
            for (const id of ids) sel.add(id);
            updateSelClasses();
          },
        },
        { label: T("WebSortBy"), sub: sortBy },
        // the phone's list has no columns
        ...(phone ? [] : [{ label: T("MenuColumns"), sub: columnItems() }]),
        { label: T("WebSortDescending"), chk: !!sort[1], run: () => setSort([sort[0], !sort[1]]) },
        { label: T("WebTheme"), sub: themeItems() },
        "-",
        { label: T("MenuPreferences"), run: () => $("tb-prefs").click() },
        { label: T("MenuRss"), run: () => openRss(0) },
        { label: T("SearchTitle"), run: openFind },
        { label: T("MenuStatistics"), run: openStats },
        { label: T("WhatsNewTitle"), run: () => openWhatsNew(true) },
        ...(hello && hello.donate_url ? [{ label: T("MenuDonate"), run: openDonate }] : []),
        { label: T("WebLogOut"), run: () => $("logout").click() },
      ],
      RTL ? r.right : r.left,
      r.bottom
    );
  });
  /// Switching between the phone and desktop layouts (a rotation, a resized window): the row
  /// height, the subscribed columns and where the detail lives all change.
  PHONE.addEventListener("change", () => {
    phone = PHONE.matches;
    if (!phone) {
      layers = []; // the desktop keeps no history entries
      syncBack();
    }
    rowH = phone ? PHONE_ROW_H : ROW_H;
    closeMenu();
    setDrawer(false);
    sheetOpen = false;
    document.body.classList.remove("sheet");
    selecting = false;
    syncScrim();
    colsGen++;
    cells = new Map(); // indexed by the old column list; the new view refills them
    if (!hello) return;
    setDetail(phone ? null : idAt(cur));
    updateSpacer();
    render();
    updateSelStatus();
    if (cur >= 0) ensureVisible(cur);
    sentWindow = null;
    sendView();
  });

  // ---- header: sort, reorder, resize, chooser -------------------------------------------
  const hdr = $("hdr");
  hdr.addEventListener("pointerdown", (ev) => {
    if (ev.button !== 0) return;
    const hc = ev.target.closest(".hc");
    if (!hc) return;
    const id = hc.dataset.col;
    if (ev.target.classList.contains("rs")) {
      startResize(ev, id);
      return;
    }
    // click sorts, a drag past a threshold reorders
    const x0 = ev.clientX;
    let dragging = false;
    let ghost = null;
    let target = null;
    let after = false;
    const move = (e) => {
      if (!dragging) {
        if (Math.abs(e.clientX - x0) < 5) return;
        dragging = true;
        document.body.classList.add("drag-col");
        hc.classList.add("dragging");
        ghost = document.createElement("div");
        ghost.id = "ghost";
        ghost.textContent = colById.get(id).title;
        document.body.appendChild(ghost);
      }
      ghost.style.left = e.clientX + 8 + "px";
      ghost.style.top = e.clientY - 10 + "px";
      if (target) target.classList.remove("drop-before", "drop-after");
      target = null;
      for (const h of hdrRow.children) {
        const r = h.getBoundingClientRect();
        if (e.clientX >= r.left && e.clientX < r.right) {
          target = h;
          after = RTL ? e.clientX < (r.left + r.right) / 2 : e.clientX > (r.left + r.right) / 2;
          h.classList.add(after ? "drop-after" : "drop-before");
          break;
        }
      }
    };
    const up = () => {
      hdr.removeEventListener("pointermove", move);
      hdr.removeEventListener("pointerup", up);
      hdr.removeEventListener("pointercancel", up);
      if (!dragging) {
        clickSort(id);
        return;
      }
      document.body.classList.remove("drag-col");
      hc.classList.remove("dragging");
      if (ghost) ghost.remove();
      if (target) {
        target.classList.remove("drop-before", "drop-after");
        const to = target.dataset.col;
        if (to !== id) {
          const order = layout.order.filter((c) => c !== id);
          let at = order.indexOf(to);
          if (after) at++;
          order.splice(at, 0, id);
          layout.order = order;
          saveLayout();
          applyColumns(true);
        }
      }
    };
    hdr.setPointerCapture(ev.pointerId);
    hdr.addEventListener("pointermove", move);
    hdr.addEventListener("pointerup", up);
    hdr.addEventListener("pointercancel", up);
  });
  function clickSort(id) {
    const c = colById.get(id);
    setSort(sort && sort[0] === id ? [id, !sort[1]] : [id, !!c.desc]);
  }
  function setSort(s) {
    const oldSize = phoneSize();
    sort = s;
    if (phone && phoneSize() !== oldSize) {
      // The subscription changed even if the rows stay in the same order.
      cells.clear();
      colsGen++;
    }
    store.set("pa.sort", sort);
    applyColumns(false);
    sentWindow = null;
    sendView();
  }
  function startResize(ev, id) {
    const w0 = widthOf(id);
    const x0 = ev.clientX;
    document.body.classList.add("drag-size");
    const move = (e) => {
      layout.widths[id] = Math.max(20, w0 + (RTL ? x0 - e.clientX : e.clientX - x0));
      applyColumns(false);
    };
    const up = () => {
      hdr.removeEventListener("pointermove", move);
      hdr.removeEventListener("pointerup", up);
      hdr.removeEventListener("pointercancel", up);
      document.body.classList.remove("drag-size");
      saveLayout();
    };
    hdr.setPointerCapture(ev.pointerId);
    hdr.addEventListener("pointermove", move);
    hdr.addEventListener("pointerup", up);
    hdr.addEventListener("pointercancel", up);
  }
  /// The torrent list's columns, each checked while shown (Name stays), then Reset Columns:
  /// the header's menu, and Columns under the toolbar's ⋯.
  function columnItems() {
    const hiddenSet = new Set(layout.hidden);
    const items = hello.columns.map((c) => ({
      label: c.title,
      chk: !hiddenSet.has(c.id),
      dis: c.id === "name",
      run: () => {
        if (hiddenSet.has(c.id)) hiddenSet.delete(c.id);
        else hiddenSet.add(c.id);
        layout.hidden = [...hiddenSet];
        saveLayout();
        applyColumns(true);
      },
    }));
    items.push("-", {
      label: T("WebResetColumns"),
      run: () => {
        layout = { order: [], widths: {}, hidden: null };
        mergeColumns(hello.columns);
        saveLayout();
        applyColumns(true);
      },
    });
    return items;
  }
  hdr.addEventListener("contextmenu", (ev) => {
    ev.preventDefault();
    if (!hello) return;
    openMenu(columnItems(), ev.clientX, ev.clientY);
  });

  // ---- category tree -------------------------------------------------------------------
  function renderTree() {
    const tree = $("tree");
    tree.textContent = "";
    for (const c of hello.categories) {
      const it = document.createElement("div");
      it.className = "item";
      it.dataset.cat = c.id;
      // Suspicious (D93): shown while it counts any torrent, or is the one picked
      if (c.auto) {
        it.dataset.auto = "1";
        it.hidden = filter.category !== c.id;
      }
      const t = document.createElement("button");
      t.type = "button";
      t.className = "t";
      t.textContent = c.title;
      const n = document.createElement("span");
      n.className = "n";
      it.append(t, n);
      tree.appendChild(it);
    }
    const g = document.createElement("div");
    g.className = "group";
    g.textContent = T("CatLabels");
    tree.appendChild(g);
    // "No Label" first, as in the 2.2.1 tree; the counts come with the ticks
    for (const l of ["", ...labels]) {
      const it = document.createElement("div");
      it.className = "item";
      it.dataset.label = l;
      const t = document.createElement("button");
      t.type = "button";
      t.className = "t";
      t.textContent = l || T("CatNoLabel");
      t.title = t.textContent;
      const n = document.createElement("span");
      n.className = "n";
      n.textContent = labelCounts.has(l) ? String(labelCounts.get(l)) : "";
      it.append(t, n);
      tree.appendChild(it);
    }
    // the Tags group (D76) under the labels: "No Tag" first, then every known tag; its menu
    // (New Tag..., Delete Tag) on a right click or a long press
    const tg = document.createElement("div");
    tg.className = "group";
    tg.dataset.tags = "";
    const tgt = document.createElement("span");
    tgt.textContent = T("CatTags");
    tg.append(tgt, treeButton("+", T("MenuNewTag"), newTag));
    tree.appendChild(tg);
    for (const name of ["", ...tags]) {
      const it = document.createElement("div");
      it.className = "item";
      it.dataset.tag = name;
      const t = document.createElement("button");
      t.type = "button";
      t.className = "t";
      t.textContent = name || T("CatNoTag");
      t.title = t.textContent;
      const n = document.createElement("span");
      n.className = "n";
      n.textContent = tagCounts.has(name) ? String(tagCounts.get(name)) : "";
      it.append(t, n);
      // Delete Tag, shown on the selected tag's row
      if (name) it.append(treeButton("×", T("MenuDeleteTag"), () => deleteTag(name), "del"));
      tree.appendChild(it);
    }
    rssRenderTree();
    markTree();
  }
  /// A small button in the category list (the Tags group's New Tag, a tag's Delete Tag): its
  /// click is its own, not the row's.
  function treeButton(text, title, run, extra) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "tree-btn" + (extra ? " " + extra : "");
    b.textContent = text;
    b.title = title;
    b.setAttribute("aria-label", title);
    b.addEventListener("click", (ev) => {
      ev.stopPropagation();
      run();
    });
    return b;
  }
  function markTree() {
    for (const it of $("tree").querySelectorAll(".item")) {
      const on =
        filter.tag != null
          ? it.dataset.tag === filter.tag
          : filter.label != null
            ? it.dataset.label === filter.label
            : it.dataset.cat === filter.category;
      it.classList.toggle("on", on);
      it.querySelector(".t").setAttribute("aria-pressed", on);
    }
  }
  /// Shows every torrent again (the selected label or tag went away).
  function showAll() {
    filter = { category: "all", label: null, tag: null };
    store.set("pa.filter", filter);
    markTree();
    body.scrollTop = 0;
    sentWindow = null;
    sendView();
  }
  /// The tick's Tags group (D76): the names when they changed (another browser, the window
  /// hosting this page or the qBittorrent shim may add or delete one), then every count.
  function updateTags(list, noTag) {
    tagCounts = new Map([["", noTag], ...list]);
    const names = list.map((x) => x[0]);
    if (names.length !== tags.length || names.some((t, i) => t !== tags[i])) {
      tags = names;
      renderTree();
      if (filter.tag && !tags.includes(filter.tag)) showAll();
      return;
    }
    for (const it of $("tree").querySelectorAll(".item[data-tag]")) {
      const n = tagCounts.get(it.dataset.tag);
      const text = n === undefined ? "" : String(n);
      const el = it.querySelector(".n");
      if (el.textContent !== text) el.textContent = text;
    }
  }
  /// The tick's Labels branch: the names when they changed (another client or the qBittorrent
  /// shim may add or remove one), then every count.
  function updateLabels(list, noLabel) {
    labelCounts = new Map([["", noLabel], ...list]);
    const names = list.map((x) => x[0]);
    if (names.length !== labels.length || names.some((l, i) => l !== labels[i])) {
      labels = names;
      renderTree();
      // the selected label went away: show everything
      if (filter.label && !labels.includes(filter.label)) showAll();
      return;
    }
    for (const it of $("tree").querySelectorAll(".item[data-label]")) {
      const n = labelCounts.get(it.dataset.label);
      const text = n === undefined ? "" : String(n);
      if (it.lastChild.textContent !== text) it.lastChild.textContent = text;
    }
  }
  function updateCounts(counts) {
    for (const it of $("tree").querySelectorAll(".item[data-cat]")) {
      const n = counts[it.dataset.cat];
      const el = it.lastChild;
      const text = n === undefined ? "" : String(n);
      if (el.textContent !== text) el.textContent = text;
      if (it.dataset.auto) {
        const hide = !n && !it.classList.contains("on");
        if (it.hidden !== hide) it.hidden = hide;
      }
    }
  }
  $("tree").addEventListener("click", (ev) => {
    const it = ev.target.closest(".item");
    if (!it) return;
    if (it.dataset.tag !== undefined) filter = { category: "all", label: null, tag: it.dataset.tag };
    else if (it.dataset.label !== undefined) filter = { category: "all", label: it.dataset.label, tag: null };
    else filter = { category: it.dataset.cat, label: null, tag: null };
    store.set("pa.filter", filter);
    markTree();
    setDrawer(false);
    body.scrollTop = 0;
    sentWindow = null;
    sendView();
  });
  // the Tags group's menu (D76): New Tag... (a tag with no torrent yet) and Delete Tag (the
  // tag under the pointer; every torrent loses it). A long press on a phone opens it too.
  $("tree").addEventListener("contextmenu", (ev) => {
    const it = ev.target.closest(".item[data-tag], .group[data-tags]");
    if (!it) return;
    ev.preventDefault();
    const name = it.dataset.tag || "";
    openMenu(
      [
        { label: T("MenuNewTag"), run: newTag },
        { label: T("MenuDeleteTag"), dis: !name, run: () => deleteTag(name) },
      ],
      ev.clientX,
      ev.clientY,
    );
  });
  /// The message for a refused tag command: the server's (a name the tags refuse, too many)
  /// or the generic one.
  function tagFailed(e) {
    if (e && e.message === "forbidden") return;
    alert((e && e.msg) || T("WebTagsNotSet"));
  }
  /// Asks for a new tag's name; null when cancelled or blank.
  function askTagName() {
    const name = prompt(T("NewTagPrompt"));
    return name && name.trim() ? name.trim() : null;
  }
  async function newTag() {
    const name = askTagName();
    if (name === null) return;
    try {
      await pa("tags/create", { name });
    } catch (e) {
      tagFailed(e);
    }
  }
  async function deleteTag(name) {
    if (!confirm(T("AskDeleteTag", { name }))) return;
    try {
      await pa("tags/delete", { name });
    } catch (e) {
      tagFailed(e);
    }
  }

  // ---- status bar ----------------------------------------------------------------------
  function updateStatus(s) {
    // "Waiting for the network" while the chosen network is missing; the network parts'
    // tooltip says where trackers see us (D54)
    setText("st-net", s.net || "");
    // stopped by the transfer cap: a click opens its page (D108), as µTorrent's status bar did
    $("st-net").classList.toggle("link", !!s.cap_stopped);
    $("st-net").disabled = !s.cap_stopped;
    capNotice(s.cap_notice, s.cap_seq);
    const sd = s.shutdown || {};
    setText("st-shutdown", sd.text || "");
    $("st-shutdown").title = sd.text || "";
    setWaiting(sd.id || null, sd.row || "");
    if (sd.countdown) setText("shutdown-banner-text", sd.countdown);
    $("shutdown-banner").hidden = !sd.countdown;
    for (const id of ["st-net", "st-dht"]) {
      const el = $(id);
      if (s.net_tip !== undefined && el.title !== s.net_tip) el.title = s.net_tip;
    }
    setText("st-dht", T("BarDht", { count: s.dht }));
    // keep ping low's cap, while it is below the global limit; else the global limit in force
    const bar = (key, rate, l, cap, total) =>
      cap
        ? T(key + "Auto", { rate: rate, cap: cap, total: total })
        : l
          ? T(key + "Cap", { rate: rate, cap: l, total: total })
          : T(key, { rate: rate, total: total });
    setText("st-down", bar("BarDown", s.down, s.down_limit, s.down_auto, s.down_total));
    setText("st-up", bar("BarUp", s.up, s.up_limit, s.up_auto, s.up_total));
    lastStatus = s;
  }
  $("st-net").addEventListener("click", () => {
    if (!lastStatus || !lastStatus.cap_stopped || prefsDlg.open) return;
    prefsPageId = "transfer_cap";
    openPrefs();
  });
  $("shutdown-banner-cancel").addEventListener("click", () => pa("session/auto-shutdown/cancel", {}).catch(() => {}));
  // The transfer cap's Warning or Reached (D108), as the GUIs' notification: a banner until it
  // is closed or the cap lets go; each notice once (its number is kept for this browser).
  function capNotice(text, seq) {
    // the number restarts with the server: the text (with its amounts) tells notices apart too
    const id = seq + ":" + (text || "");
    const show = !!text && id !== store.get("pa.capSeen", "");
    $("cap-banner").hidden = !show;
    if (show) setText("cap-banner-text", text);
    $("cap-banner").dataset.id = id;
  }
  $("cap-banner-close").addEventListener("click", () => {
    store.set("pa.capSeen", $("cap-banner").dataset.id);
    $("cap-banner").hidden = true;
  });
  $("cap-banner-text").addEventListener("click", () => {
    if (prefsDlg.open) return;
    prefsPageId = "transfer_cap";
    openPrefs();
  });

  // ---- the status bar's limit menus: a click on the download or upload part offers the
  // global limits (the Bandwidth page's), the one set checked, and Custom... (that page)
  let lastStatus = null;
  function globalLimitItems(download) {
    const s = lastStatus || {};
    const now = (download ? s.down_conf : s.up_conf) || 0;
    const dis = !!s.sched_limited;
    const text = (kb) => (kb === 0 ? T("MenuUnlimited") : kb + " " + T("UnitKbPerSec"));
    // the limits' own endpoint: the mode in force (alternative or not), and no Preferences save
    // (which would confirm a held start, D70)
    const set = (bytes) => pa("session/limits", { [download ? "down" : "up"]: bytes }).catch(() => {});
    const items = [];
    if (dis) items.push({ label: T("SchedStatusLimited"), dis: true }, "-");
    // a limit that is no preset first, checked
    if (!LIMITS.some((kb) => kb * 1024 === now))
      items.push({ label: now % 1024 ? (now / 1024).toFixed(1) + " " + T("UnitKbPerSec") : text(now / 1024), chk: true, dis: dis, run: () => {} });
    for (const kb of LIMITS) items.push({ label: text(kb), chk: kb * 1024 === now, dis: dis, run: () => set(kb * 1024) });
    items.push("-", {
      label: T("MenuLimitCustom"),
      run: () => {
        prefsPageId = "bandwidth";
        openPrefs();
      },
    });
    return items;
  }
  for (const [id, download] of [["st-down", true], ["st-up", false]]) {
    const el = $(id);
    el.title = T(download ? "BarDownTip" : "BarUpTip");
    const open = (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      if (!lastStatus) return;
      const r = el.getBoundingClientRect();
      // above the bar; showMenuAt keeps it on screen
      openMenu(globalLimitItems(download), r.left, r.top - 4);
      const m = $("menu");
      showMenuAt(m, RTL ? r.right : r.left, Math.max(0, r.top - m.offsetHeight - 2));
    };
    el.addEventListener("click", open);
    el.addEventListener("contextmenu", open);
  }
  /// nox's update check found a newer Rookparcel ({version, url}; undefined: none, or hosted):
  /// a link to its release page in the status bar.
  function updateNotice(u) {
    const show = !!(u && /^https:\/\//.test(u.url));
    $("st-update").hidden = !show;
    if (!show) return;
    const a = $("st-update-link");
    if (a.getAttribute("href") !== u.url) a.href = u.url;
    setText("st-update-link", T("UpdateNotice", { version: u.version }));
  }
  function setText(id, text) {
    const el = $(id);
    if (el.textContent !== text) el.textContent = text;
  }

  // ---- search --------------------------------------------------------------------------
  let searchTimer = 0;
  $("search").addEventListener("input", (ev) => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      search = ev.target.value.trim();
      body.scrollTop = 0;
      sentWindow = null;
      sendView();
    }, 150);
  });
  $("search").addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      ev.target.value = "";
      ev.target.dispatchEvent(new Event("input"));
      body.focus();
    } else if (ev.key === "Enter") body.focus();
  });

  // ---- commands -------------------------------------------------------------------------
  /// The view's filter as the server sees it (the `view` subscription's).
  function viewFilter() {
    const tag = filter.tag ?? null;
    const label = tag === null ? filter.label ?? null : null;
    const category = tag !== null || label !== null ? "all" : filter.category || "all";
    return { category, label, tag, search };
  }
  /// The selection for a command body: with Ctrl+A, "all" with the view's filter, so the
  /// server acts on every matching torrent, not just the loaded window; else the ids.
  function selection() {
    if (selAll) return { all: true, filter: viewFilter() };
    return sel.size ? { ids: [...sel] } : null;
  }
  function selectedCount() {
    return selAll ? total : sel.size;
  }
  /// The fake download check's mark (D93) on the one selected torrent: "hold", "warn" or null.
  function oneFake() {
    if (selAll || sel.size !== 1) return null;
    const c = cells.get([...sel][0]);
    return (c && c.fake) || null;
  }
  /// The Remove question for the selection: by name for one torrent, else by count.
  function removeQuestion(data) {
    let name = null;
    if (selectedCount() === 1 && !selAll) {
      const id = [...sel][0];
      const c = cells.get(id);
      const nameAt = viewColumns().indexOf("name");
      if (c && nameAt >= 0) name = c.c[nameAt];
    }
    const q =
      name !== null
        ? T(data ? "AskRemoveData" : "AskRemove", { name })
        : T(data ? "AskRemoveDataMany" : "AskRemoveMany", { count: selectedCount() });
    return q + "\n" + T(data ? "RemoveDeletesDataTrash" : "RemoveKeepsData");
  }
  async function command(name, arg) {
    const body = selection();
    if (!body) return;
    let path;
    // Start on one torrent the fake download check holds (D93) opens Why Suspicious? instead
    if ((name === "start" || name === "force_start") && oneFake() === "hold") {
      openSuspicious([...sel][0]);
      return;
    }
    switch (name) {
      case "start":
      case "force_start":
      case "pause":
      case "stop":
      case "recheck":
      case "reannounce":
        path = "torrents/" + name.replace("_", "-");
        break;
      case "remove":
      case "remove_data": {
        const data = name === "remove_data";
        const msg = removeQuestion(data);
        if (confirmDelete && !confirm(msg)) return;
        path = "torrents/remove";
        body.data = data;
        sel = new Set();
        selAll = false;
        cur = -1;
        closeSheet();
        setDetail(null);
        updateSelClasses();
        break;
      }
      case "queue_up":
      case "queue_down":
      case "queue_top":
      case "queue_bottom":
        path = "torrents/queue";
        body.move = name.slice(6);
        break;
      case "superseed":
        path = "torrents/super-seed";
        body.on = !!arg;
        break;
      // Download in Sequential Order, Download First and Last Pieces First (D72): on for all,
      // or off for all when every torrent has it (the check mark)
      case "sequential":
      case "first_last":
        path = "torrents/" + name.replace("_", "-");
        body.on = !!arg;
        break;
      case "when_done":
        // the server's computer, not this browser's
        if (arg && arg !== "quit" && !confirm(T("WebWhenDoneConfirm"))) return;
        path = "torrents/when-done";
        body.action = arg;
        break;
      case "dl_limit":
        path = "torrents/limits";
        body.down = arg * 1024;
        break;
      case "ul_limit":
        path = "torrents/limits";
        body.up = arg * 1024;
        break;
      case "label":
        path = "torrents/label";
        body.label = arg || "";
        break;
      case "label_new": {
        const l = prompt(T("NewLabelPrompt"));
        if (!l || !l.trim()) return;
        const label = l.trim();
        path = "torrents/label";
        body.label = label;
        if (!labels.includes(label)) {
          labels.push(label);
          labels.sort();
          renderTree();
        }
        break;
      }
      // Tags ▸ (D76): a tag's item puts it on every selected torrent, or takes it off when all
      // of them have it (its check mark); New Tag... makes one and gives it to them
      case "tag":
        path = arg.on ? "torrents/add-tag" : "torrents/remove-tag";
        body.tag = arg.name;
        break;
      case "tag_new": {
        const name = askTagName();
        if (name === null) return;
        path = "torrents/add-tag";
        body.tag = name;
        break;
      }
      case "tags_clear":
        path = "torrents/clear-tags";
        break;
      case "location": {
        const dir = prompt(T("WebSetLocation"));
        if (!dir || !dir.trim()) return;
        path = "torrents/location";
        body.path = dir.trim();
        break;
      }
      default:
        return;
    }
    try {
      await pa(path, body);
    } catch (e) {
      // shown by pa(); a tag the server refused gets its message in a box
      if (name.startsWith("tag")) tagFailed(e);
    }
  }
  document.querySelectorAll("#toolbar [data-cmd]").forEach((b) => {
    b.addEventListener("click", () => command(b.dataset.cmd));
  });

  /// When This Download Completes (D117): Disabled, then what the server's computer allows; the
  /// chosen torrent's action checked.
  function whenDoneItems() {
    const sd = (lastStatus && lastStatus.shutdown) || {};
    const chosen = sel.size === 1 && sel.has(sd.id) ? sd.action : "";
    const can = sd.can || [];
    const item = (key, action) => ({
      label: T(key),
      chk: chosen === action,
      ...(action && !can.includes(action) ? { dis: true } : {}),
      run: () => command("when_done", action),
    });
    return [
      item("ShutdownDisabled", ""),
      "-",
      item("ShutdownQuit", "quit"),
      item("ShutdownStandby", "standby"),
      item("ShutdownHibernate", "hibernate"),
      item("ShutdownShutDown", "shutdown"),
    ];
  }

  // ---- the torrent context menu, in the Win32 window's order ----------------------------
  function openTorrentMenu(x, y) {
    const n = selectedCount();
    if (n === 0) return;
    const dis = (hint) => ({ dis: true, hint });
    const items = [
      { label: T("MenuOpenFolder"), ...dis(T("WebNotFromBrowser")) },
      "-",
      { label: T("MenuForceStart"), run: () => command("force_start") },
      { label: T("MenuStart"), run: () => command("start") },
      { label: T("MenuPause"), run: () => command("pause") },
      { label: T("MenuStop"), run: () => command("stop") },
      "-",
      { label: T("MenuQueueUp"), run: () => command("queue_up") },
      { label: T("MenuQueueDown"), run: () => command("queue_down") },
      { label: T("MenuQueueTop"), run: () => command("queue_top") },
      { label: T("MenuQueueBottom"), run: () => command("queue_bottom") },
      "-",
      { label: T("MenuRemove"), run: () => command("remove") },
      { label: T("MenuRemoveAnd"), sub: [{ label: T("MenuDeleteData"), run: () => command("remove_data") }] },
      "-",
      { label: T("MenuRecheck"), run: () => command("recheck") },
      { label: T("MenuUpdateTracker"), run: () => command("reannounce") },
      "-",
      { label: T("MenuCopyMagnet"), run: copyMagnets },
      { label: T("MenuExportTorrent"), key: "export", run: exportTorrents },
      {
        label: T("MenuAdvanced"),
        sub: [
          { label: T("MenuSetLocation"), run: () => command("location") },
          { label: T("MenuInitialSeeding"), key: "superseed", run: (it) => command("superseed", !it.chk) },
          { label: T("MenuSequential"), key: "sequential", run: (it) => command("sequential", !it.chk) },
          { label: T("MenuFirstLast"), key: "first_last", run: (it) => command("first_last", !it.chk) },
          "-",
          { label: T("MenuWhenDone"), key: "when_done", ...(n === 1 && !selAll ? {} : { dis: true }), sub: whenDoneItems() },
        ],
      },
      {
        label: T("MenuBandwidth"),
        sub: [
          { label: T("MenuSetDownLimit"), sub: limitItems("dl") },
          { label: T("MenuSetUpLimit"), sub: limitItems("ul") },
        ],
      },
      {
        label: T("MenuLabel"),
        sub: [
          { label: T("MenuNewLabel"), run: () => command("label_new") },
          { label: T("MenuRemoveLabel"), key: "label:", run: () => command("label", "") },
          ...(labels.length ? ["-"] : []),
          ...labels.map((l) => ({ label: l, key: "label:" + l, run: () => command("label", l) })),
        ],
      },
      {
        label: T("MenuTags"),
        sub: [
          { label: T("MenuNewTag"), run: () => command("tag_new") },
          { label: T("MenuRemoveAllTags"), key: "tags:", run: () => command("tags_clear") },
          ...(tags.length ? ["-"] : []),
          ...tags.map((t) => ({ label: t, key: "tag:" + t, run: (it) => command("tag", { name: t, on: !it.chk }) })),
        ],
      },
      "-",
      { label: T("MenuProperties"), run: () => openProps(false) },
    ];
    // Why Suspicious? (D93) on one torrent the fake download check held or marked, first
    if (oneFake()) items.unshift({ label: T("MenuWhySuspicious"), run: () => openSuspicious([...sel][0]) }, "-");
    // the phone's sheet: no folder to open on a phone; the detail sheet first (a tap opens it
    // too, but not in selection mode)
    if (phone) items.splice(0, 2);
    if (phone && n === 1 && !selAll) items.unshift({ label: T("WebDetails"), run: openSheet }, "-");
    openMenu(items, x, y);
    fillChecks(items);
  }
  function limitItems(kind) {
    return LIMITS.map((kb) => ({
      label: kb === 0 ? T("MenuUnlimited") : kb + " " + T("UnitKbPerSec"),
      key: kind + ":" + kb,
      run: () => command(kind + "_limit", kb),
    }));
  }
  /// Check marks need the torrents' current limits, label, super-seeding and download order
  /// flags, which the cells do not carry: one shim read (`torrents/info`), applied while the
  /// menu is still open.
  async function fillChecks(items) {
    if (selAll || sel.size === 0 || sel.size > 100) return;
    const hashes = [...sel].join("|");
    let info;
    try {
      info = JSON.parse(await api("torrents/info?hashes=" + encodeURIComponent(hashes)));
    } catch (e) {
      return;
    }
    if (!Array.isArray(info) || !info.length) return;
    const same = (f) => {
      const v = f(info[0]);
      return info.every((t) => f(t) === v) ? v : undefined;
    };
    const checks = new Map();
    checks.set("superseed", same((t) => !!t.super_seeding) === true);
    checks.set("sequential", same((t) => !!t.seq_dl) === true);
    checks.set("first_last", same((t) => !!t.f_l_piece_prio) === true);
    const dl = same((t) => t.dl_limit);
    const ul = same((t) => t.up_limit);
    for (const kb of LIMITS) {
      checks.set("dl:" + kb, dl === kb * 1024 || (kb === 0 && dl !== undefined && dl <= 0));
      checks.set("ul:" + kb, ul === kb * 1024 || (kb === 0 && ul !== undefined && ul <= 0));
    }
    const label = same((t) => t.category || "");
    checks.set("label:", false);
    for (const l of labels) checks.set("label:" + l, label === l);
    const grey = new Map([["label:", label === ""]]);
    // tags (D76): `tags` is the names joined by ", " (a name holds no comma); a tag is checked
    // when every selected torrent has it, Remove All Tags greyed when none has any
    const tagsOf = info.map((t) => new Set(t.tags ? t.tags.split(", ") : []));
    for (const name of tags) checks.set("tag:" + name, tagsOf.every((s) => s.has(name)));
    checks.set("tags:", false);
    grey.set("tags:", tagsOf.every((s) => s.size === 0));
    // the download order means nothing once every torrent is finished (a seed's state ends in
    // UP); Export needs a torrent with its metadata (a magnet without has no size yet)
    const finished = info.every((t) => /UP$/.test(t.state || "") || t.state === "uploading");
    grey.set("sequential", finished);
    grey.set("first_last", finished);
    // for one unfinished torrent, or the chosen one (to turn it off)
    const sd = (lastStatus && lastStatus.shutdown) || {};
    grey.set("when_done", sel.size !== 1 || (finished && !sel.has(sd.id)));
    grey.set("export", info.every((t) => !t.total_size));
    const walk = (list) => {
      for (const it of list) {
        if (typeof it !== "object") continue;
        if (it.key && checks.has(it.key)) {
          it.chk = checks.get(it.key);
          if (it.el) {
            it.el.classList.toggle("chk", it.chk);
            it.el.setAttribute("role", "menuitemcheckbox");
            it.el.setAttribute("aria-checked", it.chk);
          }
        }
        if (it.key && grey.has(it.key)) {
          it.dis = grey.get(it.key);
          if (it.el) {
            it.el.classList.toggle("dis", it.dis);
            it.el.setAttribute("aria-disabled", it.dis);
          }
        }
        if (it.sub) walk(it.sub);
      }
    };
    walk(items);
  }

  // ---- menus ---------------------------------------------------------------------------
  const menus = []; // open menu elements, root first
  /// Where menus live: inside the topmost open dialog (a modal dialog's top layer covers the
  /// page and makes the rest of it inert), else the main landmark.
  function menuHost() {
    const open = document.querySelectorAll("dialog[open]");
    return open.length ? open[open.length - 1] : $("app");
  }
  function openMenu(items, x, y) {
    closeMenu();
    const root = $("menu");
    const host = menuHost();
    if (root.parentNode !== host) host.appendChild(root);
    root._opener = document.activeElement;
    buildMenu(root, items);
    showMenuAt(root, x, y);
    menus.push(root);
    root.focus({ preventScroll: true });
    layerOpened(closeMenu);
    syncScrim();
    document.addEventListener("pointerdown", onDocPointer, true);
    document.addEventListener("keydown", onMenuKey, true);
    window.addEventListener("blur", closeMenu, { once: true });
  }
  function buildMenu(el, items) {
    el.textContent = "";
    el.hidden = false;
    // a phone's menu is a sheet from the bottom, and a submenu replaces it (with a way back)
    el.className = "menu" + (phone ? " sheet" : "");
    el.setAttribute("role", "menu");
    el.tabIndex = -1;
    el._items = items;
    for (const it of items) {
      if (it === "-") {
        const s = document.createElement("div");
        s.className = "ms";
        el.appendChild(s);
        continue;
      }
      const mi = document.createElement("div");
      mi.className = "mi" + (it.dis ? " dis" : "") + (it.chk ? " chk" : "") + (it.sub ? " sub" : "") + (it.back ? " back" : "");
      // a ticked or unticked item is a checkbox of the menu; the others plain items
      const check = typeof it.chk === "boolean";
      mi.setAttribute("role", check ? "menuitemcheckbox" : "menuitem");
      if (check) mi.setAttribute("aria-checked", String(it.chk));
      if (it.dis) mi.setAttribute("aria-disabled", "true");
      mi.tabIndex = -1;
      if (it.sub) mi.setAttribute("aria-haspopup", "menu");
      mi.textContent = it.label;
      if (it.hint) mi.title = it.hint;
      it.el = mi;
      mi._item = it;
      mi.addEventListener("pointerenter", () => {
        if (phone) return; // a touch has no hover: a tap opens the submenu
        highlight(el, mi);
        if (it.sub && !it.dis) openSub(el, mi, it.sub);
        else closeSubsOf(el);
      });
      mi.addEventListener("click", (ev) => {
        ev.stopPropagation();
        if (it.dis) return;
        if (it.back) {
          buildMenu(el, it.back);
          return;
        }
        if (it.sub && phone) {
          buildMenu(el, [{ label: "‹ " + it.label, back: el._items }, "-", ...it.sub]);
          return;
        }
        if (it.sub) {
          openSub(el, mi, it.sub);
          return;
        }
        closeMenu();
        it.run(it);
      });
      el.appendChild(mi);
    }
  }
  function showMenuAt(el, x, y) {
    el.hidden = false;
    el.style.left = "0px";
    el.style.top = "0px";
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    if (RTL) x = Math.max(0, x - w); // right to left, a menu opens leftwards from x
    if (x + w > innerWidth) x = Math.max(0, innerWidth - w - 2);
    if (y + h > innerHeight) y = Math.max(0, innerHeight - h - 2);
    el.style.left = x + "px";
    el.style.top = y + "px";
  }
  function highlight(menu, mi) {
    for (const c of menu.children) c.classList.toggle("open", c === mi);
  }
  function openSub(parent, mi, items) {
    closeSubsOf(parent);
    const sub = document.createElement("div");
    menuHost().appendChild(sub);
    buildMenu(sub, items);
    const r = mi.getBoundingClientRect();
    let x = r.right - 2;
    if (RTL) {
      x = r.left + 2;
      if (x - sub.offsetWidth < 0) x = r.right - 2 + sub.offsetWidth;
    } else if (x + sub.offsetWidth > innerWidth) x = Math.max(0, r.left - sub.offsetWidth + 2);
    showMenuAt(sub, x, r.top - 3);
    sub._parent = parent;
    menus.push(sub);
  }
  function closeSubsOf(menu) {
    const at = menus.indexOf(menu);
    if (at < 0) return;
    for (const m of menus.splice(at + 1)) m.remove();
  }
  function closeMenu() {
    for (const m of menus.splice(1)) m.remove();
    const root = menus.pop();
    if (root) {
      root.hidden = true;
      root.textContent = "";
      root._opener?.focus({ preventScroll: true });
      root._opener = null;
    }
    document.removeEventListener("pointerdown", onDocPointer, true);
    document.removeEventListener("keydown", onMenuKey, true);
    layerClosed(closeMenu);
    syncScrim();
  }
  function onDocPointer(ev) {
    if (!ev.target.closest(".menu")) closeMenu();
  }
  function onMenuKey(ev) {
    const menu = menus[menus.length - 1];
    if (!menu) return;
    const items = [...menu.children].filter((c) => c.classList.contains("mi"));
    const at = items.findIndex((c) => c.classList.contains("open"));
    const step = (d, start = at) => {
      let i = start;
      for (let n = 0; n < items.length; n++) {
        i = (i + d + items.length) % items.length;
        if (!items[i].classList.contains("dis")) break;
      }
      highlight(menu, items[i]);
      items[i]?.focus();
    };
    // right to left, a submenu opens towards the left
    if (ev.key === "Tab") {
      closeMenu();
      return;
    }
    const flip = { ArrowLeft: "ArrowRight", ArrowRight: "ArrowLeft" };
    switch (RTL ? flip[ev.key] || ev.key : ev.key) {
      case "Escape":
      case "ArrowLeft":
        if (menus.length > 1) {
          menus.pop().remove();
          menu._parent.querySelector(".mi.open")?.focus();
        } else if (ev.key === "Escape") closeMenu();
        break;
      case "Home":
        step(1, -1);
        break;
      case "End":
        step(-1, 0);
        break;
      case "ArrowDown":
        step(1);
        break;
      case "ArrowUp":
        step(-1);
        break;
      case "ArrowRight":
        if (at >= 0 && items[at]._item.sub && !items[at]._item.dis) {
          openSub(menu, items[at], items[at]._item.sub);
          const sub = menus[menus.length - 1];
          const first = sub.querySelector(".mi:not(.dis)");
          if (first) {
            highlight(sub, first);
            first.focus();
          }
        }
        break;
      case "Enter":
      case " ":
        if (at >= 0) items[at].click();
        break;
      default:
        return;
    }
    ev.preventDefault();
    ev.stopPropagation();
  }

  // ---- detail tabs ---------------------------------------------------------------------
  // One subscription at a time (the focused row and the active tab). The server sends the
  // tab's whole content once, then only when it changed (Speed and Logger append). Each tab
  // keeps its DOM between updates, so the scroll position, the sort and the selection stay.
  const tabBody = $("tab-body");
  let detailView = null; // {tab, id, ...} the DOM built for the current subscription
  const tabSort = { trackers: [0, false], peers: [0, false], pieces: [0, false], files: [0, false] };
  const tabSel = { trackers: new Set(), peers: new Set(), pieces: new Set(), files: new Set() };
  // the Files tab's filter box (D50): kept when the torrent changes, never stored
  let filesFilter = "";
  // the Files tab shows the folder tree (D62; off: 2.2.1's plain list of paths), and the
  // folders collapsed in it by path, for one torrent: kept across updates and priority changes
  let filesTree = store.get("pa.filesTree", true) !== false;
  const filesCollapsed = { id: null, paths: new Set() };

  function clearDetail() {
    detailView = null;
    tabBody.textContent = "";
    tabBody.scrollTop = 0;
  }
  function onDetail(m) {
    if (m.id !== detailId || m.tab !== detailTab) return; // a message for an old subscription
    if (m.gone) {
      clearDetail();
      return;
    }
    if (!detailView || detailView.tab !== m.tab || detailView.id !== m.id) {
      clearDetail();
      detailView = buildTab(m.tab, m.id);
      tabBody.appendChild(detailView.el);
    }
    detailView.update(m);
    detailView.last = m;
  }
  /// Show Piece Bars (D84): the Files tab is built again at once with or without the bars'
  /// column from its last rows, and subscribed again so the server starts or stops sending
  /// our pieces.
  function setFilesBars(on) {
    filesBars = on;
    store.set("pa.filesPieceBars", on);
    dropHiddenSort("files");
    if (detailTab !== "files") return;
    rebuildDetail("files");
    if (detailId) sendDetail();
  }
  /// The detail table's view built again at once from its last rows (a column shown or hidden).
  function rebuildDetail(tab) {
    if (detailTab !== tab) return;
    const last = detailView && detailView.tab === tab ? detailView.last : null;
    clearDetail();
    if (last) onDetail(last);
  }
  /// Show Port Column (issue #18) and Show Peer Download Speed (issue #17): the Peers tab is
  /// built again at once from its last rows, with or without the column; a sort by a column
  /// that goes goes back to the first column's, another sort stays.
  function setPeersColumns(port, dl) {
    peersPort = port;
    peersDl = dl;
    store.set("pa.peersPort", port);
    store.set("pa.peersDl", dl);
    dropHiddenSort("peers");
    rebuildDetail("peers");
  }

  // The detail tables' column menu and order (issue #24), as frontend::detail::columns keeps
  // them: a column keeps its index in the server's list (`hello.detail[tab]`) whatever is shown
  // or where it was dragged; the first column always shows. Per tab, per browser: the hidden
  // columns (`pa.colsHidden.<tab>`: indexes) and the order (`pa.colsOrder.<tab>`: indexes of all
  // the columns, the Files tab's formerly `pa.filesOrder`). The Peers tab's Port and Peer dl.
  // columns and the Files tab's piece bars keep their own switches (`peersPort`, `peersDl`,
  // `filesBars`), the same columns in the menu.
  const detailInfo = () => (hello && hello.detail) || {};
  const hiddenOf = (tab) => {
    const saved = store.get("pa.colsHidden." + tab, []);
    return new Set((Array.isArray(saved) ? saved : []).filter((c) => Number.isInteger(c) && c > 0));
  };
  /// Whether the tab shows its model column `col`.
  function colShown(tab, col) {
    const d = detailInfo();
    if (col === 0) return true;
    if (tab === "peers" && col === d.peers_port) return peersPort;
    if (tab === "peers" && col === d.peers_dl) return peersDl;
    if (tab === "files" && col === d.files_bar) return filesBars;
    return !hiddenOf(tab).has(col);
  }
  /// The columns of a tab left to right when nothing was dragged: the Peers tab has its Port
  /// column after the IP column (frontend::detail::default_column_order).
  function defaultOrder(tab, n) {
    const all = [...Array(n).keys()];
    const port = detailInfo().peers_port;
    if (tab === "peers" && Number.isInteger(port) && port > 0 && port < n) {
      return [0, port, ...all.filter((c) => c !== 0 && c !== port)];
    }
    return all;
  }
  const savedOrder = (tab) => {
    const own = store.get("pa.colsOrder." + tab, null);
    return Array.isArray(own) ? own : tab === "files" ? store.get("pa.filesOrder", null) : null;
  };
  /// frontend::detail::full_column_order: all `n` columns left to right as saved.
  function fullOrder(tab, n) {
    const saved = savedOrder(tab);
    if (!Array.isArray(saved) || !saved.some((c) => Number.isInteger(c))) return defaultOrder(tab, n);
    return columnOrder(saved, n);
  }
  /// frontend::detail::column_order_pref_of: keeps the order the shown columns were dragged
  /// into; the others stay after the column they followed.
  function saveOrder(tab, shown, n) {
    const base = fullOrder(tab, n);
    const out = shown.slice();
    base.forEach((c, pos) => {
      if (out.includes(c)) return;
      let at = 0;
      for (let p = pos - 1; p >= 0; p--) {
        const i = out.indexOf(base[p]);
        if (i >= 0) {
          at = i + 1;
          break;
        }
      }
      out.splice(at, 0, c);
    });
    const def = defaultOrder(tab, n);
    const key = "pa.colsOrder." + tab;
    if (out.length === def.length && out.every((c, i) => c === def[i])) store.remove(key);
    else store.set(key, out);
    if (tab === "files") store.remove("pa.filesOrder"); // read once, kept under the new key
  }
  /// A sort by a column that is not shown goes back to the first column's.
  function dropHiddenSort(tab) {
    if (!colShown(tab, tabSort[tab][0])) tabSort[tab] = [0, false];
  }
  /// Shows or hides a column of a detail table, built again at once.
  function setColumnShown(tab, col, on) {
    const d = detailInfo();
    if (col === 0) return;
    if (tab === "peers" && col === d.peers_port) return setPeersColumns(on, peersDl);
    if (tab === "peers" && col === d.peers_dl) return setPeersColumns(peersPort, on);
    if (tab === "files" && col === d.files_bar) return setFilesBars(on);
    const h = hiddenOf(tab);
    if (on) h.delete(col);
    else h.add(col);
    if (h.size) store.set("pa.colsHidden." + tab, [...h].sort((a, b) => a - b));
    else store.remove("pa.colsHidden." + tab);
    dropHiddenSort(tab);
    rebuildDetail(tab);
  }
  /// The column menu's items: every column in its place, ticked while shown, the first fixed.
  function columnMenu(tab) {
    const cols = detailInfo()[tab] || [];
    return fullOrder(tab, cols.length).map((i) => {
      const on = colShown(tab, i);
      return { label: cols[i].title, chk: on, dis: i === 0, run: () => setColumnShown(tab, i, !on) };
    });
  }
  function buildTab(tab, id) {
    switch (tab) {
      case "general":
        return generalView(tab, id);
      case "trackers":
      case "peers":
      case "files":
        return tableView(tab, id);
      case "pieces":
        return piecesView(tab, id);
      case "speed":
        return speedView(tab, id);
      case "logger":
        return loggerView(tab, id);
      default:
        return { tab, id, el: document.createElement("div"), update() {} };
    }
  }
  /// Puts `text` on the clipboard, from inside a click as browsers want: the copy command on a
  /// hidden box first, which works at once and also on plain HTTP (a LAN address is no secure
  /// context, without `navigator.clipboard`), then the Clipboard API where it is refused.
  function copyText(text) {
    const box = document.createElement("textarea");
    box.value = text;
    box.readOnly = true;
    box.style.cssText = "position:fixed;top:0;left:0;opacity:0";
    menuHost().appendChild(box);
    box.select();
    let done = false;
    try {
      done = document.execCommand("copy");
    } catch (e) {
      done = false;
    }
    box.remove();
    const clip = window.isSecureContext ? navigator.clipboard : null;
    if (!done && clip && clip.writeText) clip.writeText(text).catch(() => {});
  }
  function setTextIf(el, text) {
    if (el.textContent !== text) el.textContent = text;
  }

  // General: the Downloaded and Availability bars, then the Transfer and General groups as
  // two columns of label-value pairs.
  function generalView(tab, id) {
    const el = document.createElement("div");
    el.className = "gen";
    const bars = [];
    const groups = [];
    // issue #34: a right click offers Copy (the field under the pointer: the part of it
    // selected, else all of it) and Copy All (every field as "Label: value" lines), as the
    // desktop apps do. A touch's long press keeps the browser's own text selection.
    el.addEventListener("contextmenu", (ev) => {
      if (phone && lastPointer !== "mouse") return;
      ev.preventDefault();
      const fields = [...bars, ...groups.flatMap((g) => g.rows)];
      const at = ev.target.closest(".pair, .bar-row");
      const f = at && fields.find((x) => at.contains(x.v));
      let value = "";
      if (f) {
        const sel = getSelection();
        const part = sel && !sel.isCollapsed && f.v.contains(sel.anchorNode) ? sel.toString() : "";
        value = (part || f.v.textContent).trim();
      }
      const all = fields
        .map((x) => [x.l.textContent.trim(), x.v.textContent.trim()])
        .filter(([, v]) => v)
        .map(([l, v]) => l + " " + v)
        .join("\n");
      openMenu(
        [
          { label: T("GenCopy"), dis: !value, run: () => copyText(value) },
          { label: T("GenCopyAll"), dis: !all, run: () => copyText(all) },
        ],
        ev.clientX,
        ev.clientY,
      );
    });
    return {
      tab,
      id,
      el,
      update(m) {
        (m.bars || []).forEach(([label, value, fill], i) => {
          let b = bars[i];
          if (!b) {
            const row = document.createElement("div");
            row.className = "bar-row";
            const l = document.createElement("b");
            const bar = document.createElement("div");
            bar.className = "pbar" + (i === 1 ? " avail" : "");
            bar.appendChild(document.createElement("i"));
            const v = document.createElement("span");
            row.append(l, bar, v);
            el.appendChild(row);
            b = bars[i] = { l, bar, v };
          }
          setTextIf(b.l, label);
          setTextIf(b.v, value);
          b.bar.firstChild.style.width = fill / 10 + "%";
        });
        (m.groups || []).forEach((g, gi) => {
          let grp = groups[gi];
          if (!grp) {
            const h = document.createElement("h2");
            const pairs = document.createElement("div");
            pairs.className = "pairs";
            el.append(h, pairs);
            grp = groups[gi] = { h, pairs, rows: [] };
          }
          setTextIf(grp.h, g.title);
          g.rows.forEach(([label, value], ri) => {
            let r = grp.rows[ri];
            if (!r) {
              const p = document.createElement("div");
              p.className = "pair";
              const l = document.createElement("b");
              const v = document.createElement("span");
              p.append(l, v);
              grp.pairs.appendChild(p);
              r = grp.rows[ri] = { l, v };
            }
            setTextIf(r.l, label);
            setTextIf(r.v, value);
            if (r.v.title !== value) r.v.title = value;
          });
        });
      },
    };
  }

  // Trackers, Peers, Pieces, Files: a table with the frontend's columns, sortable by header
  // click (client-side; these lists are small), rows reconciled by key so nothing flickers.
  // `blocksCol` is a column drawn from the row's block letters (the Pieces list) instead of text.
  // Files is the folder tree by default (D62), built here from the rows' paths on each update.
  function tableView(tab, id, blocksCol = -1) {
    const allCols = (hello && hello.detail && hello.detail[tab]) || [];
    // Files: the piece bars' column (D84, `files_bar`) only while Show Piece Bars is on
    const barAt = tab === "files" && hello && hello.detail ? hello.detail.files_bar : undefined;
    const hasBarCol = typeof barAt === "number" && barAt < allCols.length;
    // Peers: off, the Port column (issue #18) is left out and the IP column shows the ports.
    const portJoined = tab === "peers" && !peersPort;
    // every column of the model is built; the ones not shown are only left out of the page
    // (`ord`), so cells and sorting go by the model's index (issue #24)
    const cols = allCols;
    const barCol = hasBarCol && filesBars ? barAt : -1;
    let have = null; // our pieces for the bars, from the last message that carried them
    // Files: the fake download check's reasons (D93), each text once; a flagged row's `fake`
    // is its index here
    let fakeWhy = [];
    const fakeTip = (row, path) =>
      (row.fake_name || path) + "\n" + (fakeWhy[row.fake] || "");
    // a peer by its address and port (`a`), as the IP column alone may repeat
    const keyOf = tab === "files" ? (r) => String(r.i) : tab === "peers" ? (r) => r.a || r.c[0] : (r) => r.c[0];
    // the shown columns left to right, as dragged (`pa.colsOrder.<tab>`); cells and sorting go
    // by the column's index, whatever its place
    let ord = fullOrder(tab, allCols.length).filter((j) => colShown(tab, j));
    const el = document.createElement("table");
    el.className = "dt";
    const colgroup = document.createElement("colgroup");
    const thead = document.createElement("thead");
    const hr = document.createElement("tr");
    const colEls = [];
    const thEls = [];
    cols.forEach((c, i) => {
      const col = document.createElement("col");
      col.style.width = c.width + "px";
      colEls.push(col);
      const th = document.createElement("th");
      th.textContent = c.title;
      th.title = c.title;
      if (c.right) th.className = "r";
      th.dataset.i = i;
      thEls.push(th);
    });
    thead.appendChild(hr);
    const tbody = document.createElement("tbody");
    el.append(colgroup, thead, tbody);
    const byKey = new Map();
    // the header and every row's cells in display order; a row keeps its cells by column
    // index in `_cells`
    const placeColumns = () => {
      for (const j of ord) {
        colgroup.appendChild(colEls[j]);
        hr.appendChild(thEls[j]);
      }
      for (const tr of byKey.values()) for (const j of ord) tr.appendChild(tr._cells[j]);
    };
    placeColumns();
    let rows = [];
    // Files: the table under a bar with the filter box and "12 of 3,400 files" (D50)
    const files = tab === "files";
    let root = el;
    let count = null;
    let scroller = null;
    let tree = null; // the Files tab's folder tree as last drawn; null in the plain list
    let treeShown = null; // its filter's flags, null while not filtering
    let anchorKey = null; // the selection's anchor row
    let curKey = null; // the keyboard's row
    const typed = { typed: "", typedAt: 0 }; // the type-ahead's letters
    // Peers: each address after its country's flag (D82, as µTorrent drew it), the list over
    // DB-IP's attribution while Resolve Countries is on (the server's `countries`)
    const peers = tab === "peers";
    let countries = false;
    let credit = null;
    // View ▾ at the left of the bar over the Files and Peers tabs: the tab's display options,
    // as in its right-click menu (`viewItems`, set below)
    let viewItems = () => [];
    const viewButton = (label = "DetailView", tip = "DetailViewTip") => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "view-btn";
      b.textContent = T(label) + " ▾";
      b.title = T(tip);
      b.setAttribute("aria-haspopup", "menu");
      b.addEventListener("click", () => {
        const r = b.getBoundingClientRect();
        openMenu(viewItems(), RTL ? r.right : r.left, r.bottom);
      });
      return b;
    };
    if (!peers && !files) {
      // Trackers and Pieces: a Columns button over the table on a phone, where a header has no
      // right-click (hidden elsewhere, the header's menu does it)
      root = document.createElement("div");
      const bar = document.createElement("div");
      bar.className = "tab-bar phone-only";
      bar.appendChild(viewButton("MenuColumns", "MenuColumns"));
      root.append(bar, el);
    }
    if (peers) {
      root = document.createElement("div");
      root.className = "peers-tab";
      const bar = document.createElement("div");
      bar.className = "tab-bar";
      bar.appendChild(viewButton());
      root.appendChild(bar);
      scroller = document.createElement("div");
      scroller.className = "peers-list";
      scroller.appendChild(el);
      credit = document.createElement("div");
      credit.className = "geoip-credit";
      credit.hidden = true;
      const a = document.createElement("a");
      a.textContent = T("GeoipAttribution");
      a.href = (hello && hello.geoip_url) || "";
      a.target = "_blank";
      a.rel = "noopener noreferrer";
      credit.appendChild(a);
      root.append(scroller, credit);
    }
    if (files && filesCollapsed.id !== id) {
      filesCollapsed.id = id; // another torrent: every folder open again
      filesCollapsed.paths.clear();
    }
    if (files) {
      root = document.createElement("div");
      root.className = "files-tab";
      root.tabIndex = -1; // a click in the list focuses it, for Ctrl+F and Ctrl+A
      const bar = document.createElement("div");
      bar.className = "tab-bar files-bar";
      count = document.createElement("span");
      const box = document.createElement("input");
      box.type = "search";
      box.autocomplete = "off";
      box.placeholder = T("FilesFilterCue");
      box.setAttribute("aria-label", T("FilesFilterCue"));
      box.value = filesFilter;
      scroller = document.createElement("div");
      scroller.className = "files-list";
      scroller.appendChild(el);
      // View ▾ (Tree View, Show Piece Bars) at the bar's left; the count and the box at its end
      bar.append(viewButton(), count, box);
      root.append(bar, scroller);
      box.addEventListener("input", () => {
        filesFilter = box.value;
        render();
      });
      root.addEventListener("keydown", (ev) => {
        const mod = (ev.ctrlKey || ev.metaKey) && !ev.shiftKey && !ev.altKey;
        const k = ev.key.toLowerCase();
        if (ev.target === box && ev.key === "Escape") {
          if (!box.value) return;
          box.value = "";
          box.dispatchEvent(new Event("input"));
        } else if (mod && k === "f") {
          box.focus();
          box.select();
        } else if (mod && k === "a" && ev.target !== box) {
          // only the files in sight
          const sel = tabSel[tab];
          sel.clear();
          for (const r of tbody.children) if (!r.hidden) sel.add(r.dataset.key);
          markSel();
        } else if (ev.target !== root || ev.ctrlKey || ev.metaKey || ev.altKey || !listKey(ev)) return;
        ev.preventDefault();
        ev.stopPropagation();
      });
    }
    const markSel = () => {
      const sel = tabSel[tab];
      for (const r of tbody.children) {
        r.classList.toggle("sel", sel.has(r.dataset.key));
        r.classList.toggle("cur", r.dataset.key === curKey);
      }
    };
    const shownKeys = () => [...tbody.children].filter((r) => !r.hidden).map((r) => r.dataset.key);
    /// The keyboard's row to `key`, selected (with `extend`, from the anchor).
    const moveCur = (key, extend) => {
      const sel = tabSel[tab];
      curKey = key;
      if (extend && anchorKey !== null) {
        const keys = shownKeys();
        const b = keys.indexOf(key);
        const a = keys.includes(anchorKey) ? keys.indexOf(anchorKey) : b;
        sel.clear();
        for (let i = Math.min(a, b); i <= Math.max(a, b); i++) sel.add(keys[i]);
      } else {
        sel.clear();
        sel.add(key);
        anchorKey = key;
      }
      markSel();
      const tr = byKey.get(key);
      if (tr) tr.scrollIntoView({ block: "nearest" });
    };
    const nodeOf = (key) => {
      const n = tree && key !== null ? tree.byKey.get(key) : undefined;
      return n === undefined ? null : tree.nodes[n];
    };
    /// A folder of the tree opened or closed; kept by its path while this torrent is shown.
    const setExpanded = (node, open) => {
      if (open) filesCollapsed.paths.delete(node.key);
      else filesCollapsed.paths.add(node.key);
      render();
    };
    /// The Files tab's keys in the list: arrows, Home, End, Left and Right in the tree (close,
    /// open, to the parent, to the first child), letters type ahead. False when not one.
    const listKey = (ev) => {
      const keys = shownKeys();
      if (!keys.length) return false;
      const at = keys.indexOf(curKey);
      const go = (i) => moveCur(keys[Math.max(0, Math.min(keys.length - 1, i))], ev.shiftKey);
      switch (ev.key) {
        case "ArrowDown":
          go(at + 1);
          break;
        case "ArrowUp":
          go(at < 0 ? 0 : at - 1);
          break;
        case "Home":
          go(0);
          break;
        case "End":
          go(keys.length - 1);
          break;
        case "ArrowLeft":
        case "ArrowRight": {
          const node = nodeOf(curKey);
          if (!node || at < 0) return false; // the plain list: the table scrolls
          const open = (ev.key === "ArrowRight") !== RTL;
          if (node.dir && !treeShown && node.expanded !== open) setExpanded(node, open);
          else if (!open && node.parent >= 0) moveCur(tree.nodes[node.parent].rk, false);
          else if (open && node.dir) {
            const first = node.children.find((c) => !treeShown || treeShown[c]);
            if (first !== undefined) moveCur(tree.nodes[first].rk, false);
          }
          break;
        }
        default: {
          if ([...ev.key].length !== 1 || ev.key === " ") return false;
          const names = keys.map((k) => byKey.get(k)._name || "");
          const i = typeAhead(typed, ev.key, names, at);
          if (i >= 0) moveCur(keys[i], false);
        }
      }
      return true;
    };
    /// The Files tab between the folder tree and the plain list; the rows are made again.
    const setTree = (on) => {
      filesTree = on;
      store.set("pa.filesTree", on);
      for (const tr of byKey.values()) tr.remove();
      byKey.clear();
      tabSel[tab].clear();
      anchorKey = curKey = null;
      render();
    };
    /// The rows as the Files tab's tree: names indented under their folders, folders with their
    /// files' sums (size, done, %), their one priority or Mixed and no piece columns; siblings
    /// sorted by the header's column, folders first.
    const filesTreeOf = (rows) => {
      const t = buildTree(
        rows.map((r) => ({ path: r.c[0] || "", i: r.i, size: (r.k && r.k[1]) || 0, prio: r.prio, done: r.k ? r.k[2] : null, row: r })),
        true
      );
      summarize(t);
      t.byKey = new Map();
      t.nodes.forEach((node, n) => {
        if (node.dir) {
          node.expanded = !filesCollapsed.paths.has(node.key);
          node.rk = "d:" + node.key;
          const known = node.done !== null;
          const rank = nodePrioRank(node);
          node.c = [node.name, fmtSize(node.size), known ? fmtSize(node.done) : "", known ? percentText(node.done, node.size) : "", "", "", nodePrioText(node)];
          node.k = [null, node.size, known ? node.done : null, known ? (node.size > 0 ? Math.floor((node.done * 1e6) / node.size) : 1e6) : null, null, null, rank];
        } else {
          node.rk = String(node.i);
          node.c = node.row.c.slice();
          node.c[0] = node.name;
          node.k = node.row.k || [];
        }
        t.byKey.set(node.rk, n);
      });
      const [si, desc] = tabSort[tab];
      sortTree(t, (x, y) => cmpCells(x, y, si), desc);
      return t;
    };
    /// The file indexes of the selected rows, once each: a folder stands for its shown files.
    const selectedFiles = () => {
      const out = new Set();
      for (const key of tabSel[tab]) {
        if (!key.startsWith("d:")) out.add(Number(key));
        else if (tree && tree.byKey.has(key)) for (const f of filesOf(tree, tree.byKey.get(key), [], treeShown)) out.add(f.i);
      }
      return [...out].sort((a, b) => a - b);
    };
    const markSort = () => {
      const [si, desc] = tabSort[tab];
      for (const th of hr.children) {
        const on = Number(th.dataset.i) === si;
        th.classList.toggle("sort", on);
        th.classList.toggle("desc", on && desc);
        th.classList.toggle("asc", on && !desc);
      }
    };
    // rows marked `p` (the Trackers tab's DHT, LSD and PeX, issue #16) stay first, in their
    // order, whatever the sort
    const sorted = () => {
      const [si, desc] = tabSort[tab];
      const out = rows.filter((r) => !r.p);
      out.sort((a, b) => {
        const r = cmpCells(a, b, si);
        return desc ? -r : r;
      });
      return rows.filter((r) => r.p).concat(out);
    };
    const render = () => {
      const treeMode = files && filesTree;
      let list;
      let total = rows.length;
      let shown = 0;
      if (treeMode) {
        tree = filesTreeOf(rows);
        const filter = treeFilter(tree, filesFilter);
        treeShown = filter && filter.shown;
        list = visibleRows(tree, treeShown).map((n) => tree.nodes[n]);
        total = tree.byFile.length;
        shown = filter ? filter.files : total;
      } else {
        tree = treeShown = null;
        list = sorted();
      }
      const keep = new Set();
      // the Files filter: every word of the box in the path, case-insensitive (FileFilter)
      const words = files ? filesFilter.toLowerCase().split(/\s+/).filter(Boolean) : [];
      list.forEach((r, i) => {
        const key = treeMode ? r.rk : keyOf(r);
        keep.add(key);
        let tr = byKey.get(key);
        if (!tr) {
          tr = document.createElement("tr");
          tr.dataset.key = key;
          tr._cells = [];
          cols.forEach((c, j) => {
            const td = document.createElement("td");
            if (c.right) td.className = "r";
            if (j === 0 && treeMode) {
              td.className = "n";
              const tg = document.createElement("span");
              tg.className = "tg";
              td.append(tg, document.createElement("span"));
            } else if (j === 0 && peers) {
              // the flag: one cell of the strip (flags-*.png), named for a screen reader
              const fl = document.createElement("span");
              fl.className = "flag";
              fl.setAttribute("role", "img");
              fl.hidden = true;
              td.append(fl, document.createElement("span"));
            }
            tr._cells.push(td);
          });
          for (const j of ord) tr.appendChild(tr._cells[j]);
          byKey.set(key, tr);
        }
        tr._name = treeMode ? r.name : r.c[0] || "";
        if (treeMode) tr.classList.toggle("dir", r.dir);
        r.c.forEach((text, j) => {
          const td = tr._cells[j];
          if (j === 0 && portJoined && r.a) text = r.a;
          if (j === 0 && treeMode && td) {
            // the name under its folder's toggle, indented by depth; the path as the tip
            setTextIf(td.firstChild, r.dir ? (treeShown || r.expanded ? "▾" : "▸") : "");
            // a file the fake download check's reasons name (D93): ⚠ and the reasons
            const fake = !r.dir && r.row.fake !== undefined;
            setTextIf(td.lastChild, fake ? "⚠ " + text : text);
            const pad = 6 + r.depth * 16 + "px";
            if (td.style.paddingInlineStart !== pad) td.style.paddingInlineStart = pad;
            const tip = r.dir ? r.key : fake ? fakeTip(r.row, r.row.c[0] || "") : r.row.c[0] || "";
            if (td.title !== tip) td.title = tip;
            return;
          }
          if (j === 0 && files && td) {
            const fake = r.fake !== undefined;
            const shown = fake ? "⚠ " + text : text;
            if (td.textContent !== shown) td.textContent = shown;
            const tip = fake ? fakeTip(r, text) : text;
            if (td.title !== tip) td.title = tip;
            return;
          }
          if (j === 0 && peers && td) {
            // `co`: [index in the strip, code, English name]; none while off or unknown
            const fl = td.firstChild;
            const co = r.co;
            const code = co ? co[1] : "";
            if ((fl.dataset.cc || "") !== code) {
              fl.dataset.cc = code;
              fl.hidden = !co;
              if (co) {
                fl.style.backgroundPosition = -co[0] * 16 + "px 0";
                fl.title = co[2];
                fl.setAttribute("aria-label", co[2]);
              } else {
                fl.removeAttribute("title");
                fl.removeAttribute("aria-label");
              }
            }
            setTextIf(td.lastChild, text);
            if (td.title !== text) td.title = text;
            return;
          }
          if (j === blocksCol) {
            if (td && td.dataset.b !== r.b) {
              td.dataset.b = r.b || "";
              drawBlocks(td, r.b || "");
            }
            return;
          }
          if (td && td.textContent !== text) {
            td.textContent = text;
            if (j === 0) td.title = text;
          }
        });
        // a file's pieces after its cells (they are not one of them); a folder draws none
        if (barCol >= 0 && tr._cells[barCol]) {
          drawFileBar(tr._cells[barCol], treeMode ? (r.dir ? null : r.row) : r, have, cols[barCol].width);
        }
        if (!treeMode) {
          const path = (r.c[0] || "").toLowerCase();
          tr.hidden = !words.every((w) => path.includes(w));
          if (tr.hidden) tabSel[tab].delete(key); // the menu never acts on a file out of sight
          else shown++;
        }
        tr.classList.toggle("sel", tabSel[tab].has(key));
        tr.classList.toggle("cur", key === curKey);
        if (tbody.children[i] !== tr) tbody.insertBefore(tr, tbody.children[i] || null);
      });
      if (count) {
        count.hidden = !words.length;
        const n = (v) => v.toLocaleString("en-US");
        setTextIf(count, words.length ? T("FilesFilterCount", { shown: n(shown), total: n(total) }) : "");
      }
      // gone, or in a closed folder: no longer selected, the menu never acts on it
      for (const [key, tr] of byKey) {
        if (!keep.has(key)) {
          tr.remove();
          byKey.delete(key);
          tabSel[tab].delete(key);
        }
      }
    };
    // A header dragged past a few pixels moves its column, as the torrent list's do (issue #24);
    // a right-click on it opens the column menu
    let dragged = false;
    {
      thead.addEventListener("pointerdown", (ev) => {
        dragged = false;
        if (ev.button !== 0) return;
        const th = ev.target.closest("th");
        if (!th) return;
        const from = Number(th.dataset.i);
        const x0 = ev.clientX;
        let ghost = null;
        let target = null;
        let after = false;
        const move = (e) => {
          if (!ghost) {
            if (Math.abs(e.clientX - x0) < 5) return;
            thead.setPointerCapture(ev.pointerId);
            document.body.classList.add("drag-col");
            th.classList.add("dragging");
            ghost = document.createElement("div");
            ghost.id = "ghost";
            ghost.textContent = th.textContent;
            document.body.appendChild(ghost);
          }
          ghost.style.left = e.clientX + 8 + "px";
          ghost.style.top = e.clientY - 10 + "px";
          if (target) target.classList.remove("drop-before", "drop-after");
          target = null;
          for (const h of hr.children) {
            const r = h.getBoundingClientRect();
            if (e.clientX >= r.left && e.clientX < r.right) {
              target = h;
              const right = e.clientX > (r.left + r.right) / 2;
              after = RTL ? !right : right;
              h.classList.add(after ? "drop-after" : "drop-before");
              break;
            }
          }
        };
        const up = (e) => {
          thead.removeEventListener("pointermove", move);
          thead.removeEventListener("pointerup", up);
          thead.removeEventListener("pointercancel", up);
          if (!ghost) return;
          dragged = true; // the click that follows sorts nothing
          document.body.classList.remove("drag-col");
          th.classList.remove("dragging");
          ghost.remove();
          if (!target) return;
          target.classList.remove("drop-before", "drop-after");
          // a cancelled gesture (the browser took it for scrolling) moves nothing
          if (e.type === "pointercancel") return;
          const to = Number(target.dataset.i);
          if (to === from) return;
          const next = ord.filter((j) => j !== from);
          next.splice(next.indexOf(to) + (after ? 1 : 0), 0, from);
          ord = next;
          placeColumns();
          saveOrder(tab, ord, allCols.length);
        };
        thead.addEventListener("pointermove", move);
        thead.addEventListener("pointerup", up);
        thead.addEventListener("pointercancel", up);
      });
    }
    thead.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      ev.stopPropagation(); // not the list's menu below
      openMenu(columnMenu(tab), ev.clientX, ev.clientY);
    });
    thead.addEventListener("click", (ev) => {
      if (dragged) {
        dragged = false;
        return;
      }
      const th = ev.target.closest("th");
      if (!th) return;
      const i = Number(th.dataset.i);
      if (i === barCol) return; // the piece bars do not sort
      const [si, desc] = tabSort[tab];
      tabSort[tab] = si === i ? [i, !desc] : [i, false];
      markSort();
      render();
    });
    if (files) {
      // a folder's toggle (or a double click on its row) opens or closes it
      const folderAt = (ev) => {
        const tr = ev.target.closest("tr");
        const node = tr && nodeOf(tr.dataset.key);
        return node && node.dir ? node : null;
      };
      tbody.addEventListener("click", (ev) => {
        const node = ev.target.classList.contains("tg") ? folderAt(ev) : null;
        if (node && !treeShown) setExpanded(node, !node.expanded);
      });
      tbody.addEventListener("dblclick", (ev) => {
        const node = folderAt(ev);
        if (node && !treeShown && !ev.target.classList.contains("tg")) setExpanded(node, !node.expanded);
      });
    }
    tbody.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0 && ev.button !== 2) return;
      const tr = ev.target.closest("tr");
      if (!tr) return;
      if (ev.button === 0 && ev.target.classList.contains("tg") && tr.classList.contains("dir")) return; // the toggle
      const key = tr.dataset.key;
      const sel = tabSel[tab];
      if (ev.button === 2 && sel.has(key)) curKey = key;
      else if (ev.button === 0 && (ev.ctrlKey || ev.metaKey)) {
        if (sel.has(key)) sel.delete(key);
        else sel.add(key);
        anchorKey = curKey = key;
      } else return moveCur(key, ev.button === 0 && ev.shiftKey);
      markSel();
    });
    if (!peers && !files) viewItems = () => columnMenu(tab);
    if (files) {
      viewItems = () => [
        { label: T("MenuFilesTree"), hint: T("FilesTreeTip"), chk: filesTree, run: () => setTree(!filesTree) },
        { label: T("MenuFilesPieceBars"), chk: filesBars, run: () => setFilesBars(!filesBars) },
        "-",
        { label: T("MenuColumns"), sub: columnMenu(tab) },
      ];
      // the priorities for the selected files (a folder: its shown files), then View's items
      scroller.addEventListener("contextmenu", (ev) => {
        ev.preventDefault();
        const idx = selectedFiles();
        const prio = (p) => () => {
          const priorities = {};
          for (const i of idx) priorities[i] = p;
          pa("torrents/files", { id, priorities }).catch(() => {});
        };
        openMenu(
          [
            ...PRIORITIES.map(([key, p]) => ({ label: T(key), dis: !idx.length, run: prio(p) })),
            "-",
            ...viewItems(),
          ],
          ev.clientX,
          ev.clientY
        );
      });
    }
    const showCountries = (on) => {
      countries = on;
      credit.hidden = !on;
    };
    if (peers) {
      // Resolve Countries (µTorrent's Resolve IPs spot): Preferences > UI Settings' option
      // and Show Port Column (issue #18), kept per browser
      viewItems = () => {
        const on = !countries;
        return [
          {
            label: T("PeersResolveCountries"),
            chk: countries,
            run: () =>
              pa("prefs", { "peers.resolve_country": on })
                .then(() => showCountries(on))
                .catch(() => {}),
          },
          { label: T("PeersPortColumn"), chk: peersPort, run: () => setPeersColumns(!peersPort, peersDl) },
          { label: T("PeersDlColumn"), chk: peersDl, run: () => setPeersColumns(peersPort, !peersDl) },
          "-",
          { label: T("MenuColumns"), sub: columnMenu(tab) },
        ];
      };
      scroller.addEventListener("contextmenu", (ev) => {
        ev.preventDefault();
        openMenu(viewItems(), ev.clientX, ev.clientY);
      });
    }
    markSort();
    if (files) render(); // the count before the first rows
    return {
      tab,
      id,
      el: root,
      update(m) {
        rows = m.rows || [];
        fakeWhy = m.fake_why || [];
        if (peers) showCountries(!!m.countries);
        if (barCol >= 0 && Array.isArray(m.rle)) have = haveRuns(m.n, m.rle);
        render();
      },
    };
  }

  /// The detail tables' order of two rows by column `si`: numbers by value (blanks first), text
  /// naturally, ties by the first column.
  /// frontend::detail::column_order: a saved display order of `n` columns (their indexes,
  /// each once, below `n`), then the columns it does not name in index order.
  function columnOrder(saved, n) {
    const out = [];
    for (const c of Array.isArray(saved) ? saved : []) {
      if (Number.isInteger(c) && c >= 0 && c < n && !out.includes(c)) out.push(c);
    }
    for (let c = 0; c < n; c++) if (!out.includes(c)) out.push(c);
    return out;
  }
  function cmpCells(a, b, si) {
    const ka = a.k && a.k[si];
    const kb = b.k && b.k[si];
    let r;
    if (typeof ka === "number" && typeof kb === "number") r = ka - kb;
    else if (typeof ka === "number") r = 1; // numbers after blanks? no: blanks last
    else if (typeof kb === "number") r = -1;
    else r = (a.c[si] || "").localeCompare(b.c[si] || "", undefined, { numeric: true, sensitivity: "base" });
    if (r === 0 && si !== 0) r = (a.c[0] || "").localeCompare(b.c[0] || "", undefined, { numeric: true });
    return r;
  }
  /// frontend::detail's "99.9 %": rounded down, so only a complete file reads 100.
  function percentText(done, size) {
    return (size > 0 ? Math.floor((done / size) * 1000) / 10 : 100).toFixed(1) + " %";
  }

  // A piece's blocks as one bar: blue on disk, green being written, orange requested, grey
  // free; a CSS gradient with a hard stop per run of one kind.
  const BLOCK_COLORS = { f: "var(--bar-dl)", w: "var(--bar-seed)", r: "var(--blk-req)", "-": "var(--bar-bg)" };
  function drawBlocks(td, letters) {
    let bar = td.firstChild;
    if (!bar) {
      bar = document.createElement("i");
      bar.className = "blk";
      td.appendChild(bar);
    }
    const n = letters.length;
    const stops = [];
    for (let i = 0; i < n; ) {
      let j = i;
      while (j < n && letters[j] === letters[i]) j++;
      const color = BLOCK_COLORS[letters[i]] || BLOCK_COLORS["-"];
      stops.push(`${color} ${((i * 100) / n).toFixed(2)}% ${((j * 100) / n).toFixed(2)}%`);
      i = j;
    }
    bar.style.backgroundImage = stops.length ? `linear-gradient(to right, ${stops.join(", ")})` : "";
    td.title = T("WebBlocksDone", { done: letters.split("f").length - 1, count: n });
  }

  // The Files tab's piece bars (D84): our pieces from the server's run lengths (missing
  // first) as the have-runs' starts, ends and the count before each, so any range's share is
  // a binary search; `seq` tells a row's bar its pieces changed.
  let haveSeq = 0;
  function haveRuns(n, rle) {
    const starts = [];
    const ends = [];
    const before = [];
    let at = 0;
    let count = 0;
    let v = false;
    for (const len of rle) {
      if (v && len > 0) {
        starts.push(at);
        ends.push(at + len);
        before.push(count);
        count += len;
      }
      at += len;
      v = !v;
    }
    return { n: n || 0, starts, ends, before, seq: ++haveSeq };
  }
  /// How many of the pieces before `p` we have.
  function haveBefore(h, p) {
    let lo = 0;
    let hi = h.starts.length; // the first run starting at or after p
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (h.starts[mid] < p) lo = mid + 1;
      else hi = mid;
    }
    if (lo === 0) return 0;
    const i = lo - 1;
    return h.before[i] + Math.min(p, h.ends[i]) - h.starts[i];
  }
  /// One file's pieces as a bar (`row` null: none, as for a folder), at most a stop per pixel
  /// of the column: blue had, grey missing, a column of several pieces shaded by the share we
  /// have (as the Pieces tab's bar). The row's keys hold its piece count [4] and first [5].
  function drawFileBar(td, row, h, width) {
    const k = row && row.k;
    const first = k ? k[5] : null;
    const end = k && h && typeof first === "number" ? Math.min(first + (k[4] || 0), h.n) : 0;
    const sig = end > first ? `${h.seq}:${first}:${end}` : "";
    if (td.dataset.sig === sig) return;
    td.dataset.sig = sig;
    let bar = td.firstChild;
    if (!sig) {
      if (bar) bar.remove();
      return;
    }
    if (!bar) {
      bar = document.createElement("i");
      bar.className = "blk";
      td.appendChild(bar);
    }
    const len = end - first;
    const cols = Math.max(1, Math.min(len, Math.floor(width) || 100));
    const stops = [];
    let runColor = null;
    let runFrom = 0;
    const close = (x) => {
      if (runColor !== null) stops.push(`${runColor} ${((runFrom * 100) / cols).toFixed(2)}% ${((x * 100) / cols).toFixed(2)}%`);
    };
    // cols <= len: every column spans at least one piece
    let p0 = first;
    let prev = haveBefore(h, p0);
    for (let x = 0; x < cols; x++) {
      const p1 = first + Math.floor(((x + 1) * len) / cols);
      const at = haveBefore(h, p1);
      const share = (at - prev) / (p1 - p0);
      prev = at;
      p0 = p1;
      let color;
      if (share <= 0) color = "var(--bar-bg)";
      else if (share >= 1) color = "var(--bar-dl)";
      else color = `color-mix(in srgb, var(--bar-dl) ${Math.round(5 + 15 * share) * 5}%, var(--bar-bg))`;
      if (color !== runColor) {
        close(x);
        runColor = color;
        runFrom = x;
      }
    }
    close(cols);
    bar.style.backgroundImage = stops.length ? `linear-gradient(to right, ${stops.join(", ")})` : "";
  }

  // Pieces: one bar for the bitfield (blue = have, grey = missing, orange = being
  // downloaded), each pixel column shaded by the share of its pieces we have; under it the
  // pieces being downloaded with their blocks (µTorrent 2.2.1's list).
  function piecesView(tab, id) {
    const el = document.createElement("div");
    el.className = "pieces-tab";
    const head = document.createElement("div");
    head.className = "pieces";
    const text = document.createElement("div");
    text.className = "ptext";
    const canvas = document.createElement("canvas");
    head.append(text, canvas);
    const list = tableView(tab, id, 3);
    el.append(head, list.el);
    let data = null;
    const draw = () => {
      if (!data) return;
      const w = Math.max(10, head.clientWidth - 16);
      const h = 24;
      const dpr = window.devicePixelRatio || 1;
      if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
      if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
      canvas.style.width = w + "px";
      canvas.style.height = h + "px";
      const ctx = canvas.getContext("2d");
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const css = getComputedStyle(document.documentElement);
      const bg = css.getPropertyValue("--bar-bg").trim() || "#e6e6e6";
      const have = css.getPropertyValue("--bar-dl").trim() || "#3984e0";
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
      const n = data.n;
      if (n > 0) {
        // prefix sums of the bitfield from the run lengths, so a column's share is O(1)
        const runs = data.rle;
        const bounds = []; // [start, end) of have-runs
        let at = 0;
        let v = false;
        for (const len of runs) {
          if (v) bounds.push([at, at + len]);
          at += len;
          v = !v;
        }
        const cols = Math.min(w, n);
        const pw = w / cols;
        let bi = 0;
        for (let x = 0; x < cols; x++) {
          const p0 = Math.floor((x * n) / cols);
          const p1 = Math.max(p0 + 1, Math.floor(((x + 1) * n) / cols));
          let had = 0;
          while (bi > 0 && bounds[bi - 1][1] > p0) bi--;
          for (let j = bi; j < bounds.length && bounds[j][0] < p1; j++) {
            had += Math.max(0, Math.min(bounds[j][1], p1) - Math.max(bounds[j][0], p0));
            if (bounds[j][1] <= p0) bi = j + 1;
          }
          const share = had / (p1 - p0);
          if (share > 0) {
            ctx.globalAlpha = 0.25 + 0.75 * share;
            ctx.fillStyle = have;
            ctx.fillRect(x * pw, 0, Math.ceil(pw), h);
            ctx.globalAlpha = 1;
          }
        }
        ctx.fillStyle = css.getPropertyValue("--blk-req").trim() || "#b07900";
        for (const p of data.downloading || []) {
          const x = Math.floor((p * cols) / n);
          ctx.fillRect(x * pw, h - 6, Math.max(2, Math.ceil(pw)), 6);
        }
      }
      ctx.strokeStyle = css.getPropertyValue("--line").trim() || "#d9d9d9";
      ctx.strokeRect(0.5, 0.5, w - 1, h - 1);
    };
    new ResizeObserver(draw).observe(head);
    redraws.push(draw);
    return {
      tab,
      id,
      el,
      update(m) {
        data = m;
        const dl = (m.downloading || []).length;
        setTextIf(
          text,
          dl
            ? T("WebPiecesSummaryDownloading", { count: m.n, done: m.have, downloading: dl })
            : T("WebPiecesSummary", { count: m.n, done: m.have })
        );
        draw();
        list.update(m);
      },
    };
  }

  // Speed: the last 10 minutes of download and upload rates, newest at the right, on the
  // axis the server scaled (1, 2 or 5 x 10^n kB/s) with its labels.
  let speedGraph = "rates"; // the drop-down's choice, kept while the program runs
  function speedView(tab, id) {
    const el = document.createElement("div");
    el.className = "speed";
    // the graph's drop-down (µTorrent 2.2.1's): the rates, or the transfer cap's daily charts
    const bar = document.createElement("div");
    bar.className = "speed-bar";
    const pick = document.createElement("select");
    pick.setAttribute("aria-label", T("TabSpeed"));
    [["rates", "CapTypeBoth"], ["cap", "PageTransferCap"], ["history", "SpeedGraphHistory"]].forEach(([v, key]) => {
      const o = document.createElement("option");
      o.value = v;
      o.textContent = T(key).replace(/&(&?)/g, "$1");
      pick.appendChild(o);
    });
    pick.value = speedGraph;
    bar.appendChild(pick);
    el.appendChild(bar);
    const plot = document.createElement("div");
    plot.className = "speed-plot";
    el.appendChild(plot);
    const canvas = document.createElement("canvas");
    plot.appendChild(canvas);
    const capBox = document.createElement("div");
    capBox.className = "cap-chart speed-cap";
    plot.appendChild(capBox);
    let capTimer = 0;
    let capSeq = 0;
    let capAsks = 0; // answers since the graph was chosen
    // Cap and History: asked when chosen and every 30 s while shown (the answer's chart, or
    // the text of a cap that is off), drawn with the Preferences page's drawing
    const showGraph = async () => {
      clearTimeout(capTimer);
      const rates = speedGraph === "rates";
      canvas.hidden = !rates;
      capBox.hidden = rates;
      const seq = ++capSeq; // also drops an answer still coming for another graph
      if (rates) return draw();
      if (!el.isConnected) return; // the tab was replaced: no more asking
      let r;
      try {
        r = await pa("session/usage?graph=" + speedGraph);
      } catch (e) {
        r = null;
      }
      if (seq !== capSeq || !el.isConnected) return;
      if (r) {
        if (r.chart) drawCapChart(capBox, r.chart);
        else {
          capBox.textContent = "";
          const t = document.createElement("div");
          t.className = "speed-off";
          t.textContent = r.text;
          capBox.appendChild(t);
        }
      }
      // the first answer may come before the engine's history: the next one soon after
      capTimer = setTimeout(showGraph, capAsks++ < 1 ? 700 : 30000);
    };
    pick.addEventListener("change", () => {
      speedGraph = pick.value;
      capAsks = 0;
      showGraph();
    });
    let samples = [];
    let keep = 600;
    let scale = { top: 10240, labels: [] };
    let legend = ["", ""];
    const draw = () => {
      if (speedGraph !== "rates") return;
      const w = Math.max(40, plot.clientWidth - 16);
      const h = Math.max(60, plot.clientHeight - 12);
      const dpr = window.devicePixelRatio || 1;
      if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
      if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
      canvas.style.width = w + "px";
      canvas.style.height = h + "px";
      const ctx = canvas.getContext("2d");
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const css = getComputedStyle(document.documentElement);
      const fg = css.getPropertyValue("--fg").trim() || "#000";
      const muted = css.getPropertyValue("--muted").trim() || "#6d6d6d";
      const line = css.getPropertyValue("--line").trim() || "#d9d9d9";
      const bg = css.getPropertyValue("--bg").trim() || "#fff";
      const downColor = css.getPropertyValue("--graph-dl").trim() || "#2aa52a";
      const upColor = css.getPropertyValue("--graph-ul").trim() || "#d23c3c";
      ctx.clearRect(0, 0, w, h);
      ctx.font = "11px Segoe UI, system-ui, sans-serif";
      ctx.textBaseline = "middle";
      const left = 78;
      const top = 22;
      const bottom = h - 16;
      const right = w - 4;
      ctx.fillStyle = bg;
      ctx.fillRect(left, top, right - left, bottom - top);
      // horizontal grid at the quarters, labelled from the server's axis
      ctx.strokeStyle = line;
      ctx.lineWidth = 1;
      for (let i = 0; i <= 4; i++) {
        const y = Math.round(top + ((bottom - top) * i) / 4) + 0.5;
        if (i > 0 && i < 4) {
          ctx.beginPath();
          ctx.moveTo(left, y);
          ctx.lineTo(right, y);
          ctx.stroke();
        }
        const label = i < 4 ? scale.labels[i] : "";
        if (label) {
          ctx.fillStyle = muted;
          ctx.textAlign = "right";
          ctx.fillText(label, left - 4, y);
        }
      }
      // the time axis: one minute per division, 10 minutes across
      const minutes = keep / 60;
      ctx.textAlign = "center";
      for (let m = 0; m <= minutes; m++) {
        const x = Math.round(right - ((right - left) * m) / minutes) + 0.5;
        if (m > 0 && m < minutes) {
          ctx.strokeStyle = line;
          ctx.beginPath();
          ctx.moveTo(x, top);
          ctx.lineTo(x, bottom);
          ctx.stroke();
        }
        if (m % 5 === 0 || m === minutes) {
          ctx.fillStyle = muted;
          ctx.fillText(m === 0 ? "now" : m + " min", x, bottom + 8);
        }
      }
      ctx.strokeStyle = muted;
      ctx.strokeRect(left + 0.5, top + 0.5, right - left - 1, bottom - top - 1);
      // the two lines, one sample per 1/keep of the width, newest at the right edge
      const n = samples.length;
      if (n >= 2) {
        const step = (right - left - 2) / (keep - 1);
        [0, 1].forEach((series) => {
          ctx.strokeStyle = series === 0 ? downColor : upColor;
          ctx.lineWidth = 2;
          ctx.beginPath();
          for (let i = 0; i < n; i++) {
            const x = right - 1 - (n - 1 - i) * step;
            const y = bottom - 1 - (Math.min(samples[i][series], scale.top) / scale.top) * (bottom - top - 2);
            if (x < left + 1) continue;
            if (i === 0 || x - step < left + 1) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
          }
          ctx.stroke();
        });
      }
      // legend
      let x = left;
      ctx.textAlign = "left";
      [downColor, upColor].forEach((color, i) => {
        ctx.fillStyle = color;
        ctx.fillRect(x, 6, 10, 10);
        ctx.fillStyle = fg;
        ctx.fillText(legend[i] || "", x + 14, 11);
        x += 200;
      });
    };
    new ResizeObserver(draw).observe(plot);
    redraws.push(draw);
    setTimeout(showGraph, 0); // once the view is in the page (showGraph asks only then)
    return {
      tab,
      id,
      el,
      update(m) {
        if (m.all) {
          samples = m.samples || [];
          if (m.keep) keep = m.keep;
        } else if (m.samples) {
          samples.push(...m.samples);
          if (samples.length > keep) samples.splice(0, samples.length - keep);
        }
        if (m.scale) scale = m.scale;
        if (m.legend) legend = m.legend;
        draw();
      },
    };
  }

  // Logger: the alert lines for the torrent and the session, newest at the bottom; the view
  // follows the tail unless the user scrolled up.
  function loggerView(tab, id) {
    const el = document.createElement("div");
    el.className = "log";
    const MAX = 500;
    const hms = (t) => {
      const d = new Date(t * 1000);
      const p = (n) => String(n).padStart(2, "0");
      return `[${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}]`;
    };
    return {
      tab,
      id,
      el,
      update(m) {
        const atBottom = tabBody.scrollTop + tabBody.clientHeight >= tabBody.scrollHeight - 4;
        if (m.all) el.textContent = "";
        for (const [t, text] of m.lines || []) {
          const d = document.createElement("div");
          d.textContent = hms(t) + " " + text;
          el.appendChild(d);
        }
        while (el.children.length > MAX) el.firstChild.remove();
        if (m.all || atBottom) tabBody.scrollTop = tabBody.scrollHeight;
      },
    };
  }

  // One stop per tab strip. The detail tabs reuse a panel, RSS keeps one per tab.
  function selectTab(strip, selected) {
    for (const b of strip.children) {
      const active = b.dataset.tab === selected;
      const panel = strip.id === "tabs" ? $("tab-body") : rssDlg.querySelector('.rss-page[data-tab="' + b.dataset.tab + '"]');
      b.id = strip.id + "-" + b.dataset.tab;
      if (!panel.id) panel.id = b.id + "-panel";
      panel.setAttribute("role", "tabpanel");
      if (active || strip.id !== "tabs") panel.setAttribute("aria-labelledby", b.id);
      b.setAttribute("aria-controls", panel.id);
      b.setAttribute("aria-selected", active);
      b.tabIndex = active ? 0 : -1;
      b.classList.toggle("on", active);
    }
  }
  for (const strip of [$("tabs"), $("rss-tabs")]) {
    strip.addEventListener("keydown", (ev) => {
      const tabs = [...strip.children];
      let i = tabs.indexOf(ev.target);
      if (ev.key === "Home") i = 0;
      else if (ev.key === "End") i = tabs.length - 1;
      else if (ev.key === "ArrowRight" || ev.key === "ArrowLeft") {
        i = (i + tabs.length + ((ev.key === "ArrowRight") !== RTL ? 1 : -1)) % tabs.length;
      } else return;
      ev.preventDefault();
      tabs[i].focus();
      tabs[i].click();
    });
  }
  $("tabs").addEventListener("click", (ev) => {
    const b = ev.target.closest("[data-tab]");
    if (!b || b.dataset.tab === detailTab) return;
    detailTab = b.dataset.tab;
    store.set("pa.tab", detailTab);
    selectTab($("tabs"), detailTab);
    clearDetail();
    if (detailId) sendDetail();
  });
  selectTab($("tabs"), detailTab);

  // ---- adding: the Add New Torrent dialog --------------------------------------------------
  // A .torrent (the Add Torrent button, a drop) is parsed by the server first (pa/torrent-info)
  // and shown in the 2.2.1 dialog: Save In, Name, the file tree with check boxes and
  // priorities, Skip hash check, Start torrent, Add to top of queue, Label; OK uploads it with
  // the choices (pa/add). A magnet (Add URL, a drop, a paste) joins the session in upload mode
  // to fetch its metadata (pa/add with dialog); once its file list is known the tick's `adds`
  // changes, GET pa/add lists it as ready and the same dialog opens for it (pa/torrent-info?
  // hash=); OK sends the choices with its hash, Cancel removes it. Other URLs add directly.
  const addDlg = $("add");
  const addQueue = []; // a File, a {files} group or a waiting magnet's {hash}
  const batchDlg = $("batch");
  let batchState = null;
  let loadingAdd = false;
  let addState = null; // {file, info, tree, sort, sel, anchor, done}; file is {hash} for a magnet
  const shownAdds = new Set(); // waiting magnets queued or shown here
  let addsVersion = 0;

  /// frontend::fmt::size: binary units, three significant digits, "kB".
  function fmtSize(bytes) {
    const units = ["UnitB", "UnitKb", "UnitMb", "UnitGb", "UnitTb", "UnitPb"].map((k) => T(k));
    if (bytes < 1024) return bytes + " " + units[0];
    let v = bytes;
    let u = 0;
    while (v >= 999.5 && u + 1 < units.length) {
      v /= 1024;
      u++;
    }
    const d = v >= 99.95 ? 0 : v >= 9.995 ? 1 : 2;
    return v.toFixed(d) + " " + units[u];
  }
  function priorityText(p) {
    return T(p === 0 ? "PrioDontDownload" : p <= 3 ? "PrioLow" : p === 4 ? "PrioNormal" : "PrioHigh");
  }

  $("tb-add").addEventListener("click", () => $("file").click());
  $("file").addEventListener("change", (ev) => {
    const files = [...ev.target.files];
    ev.target.value = "";
    queueTorrents(files);
  });
  $("tb-add-url").addEventListener("click", () => {
    const url = prompt(T("AddUrlTitle") + "\n\n" + T("AddUrlPrompt"));
    if (!url || !url.trim()) return;
    addUrl(url.trim());
  });
  async function addUrl(url) {
    const magnet = /^magnet:/i.test(url) || /^[0-9a-f]{40}$/i.test(url) || /^[a-z2-7]{32}$/i.test(url);
    if (magnet) {
      let setup = null;
      try {
        setup = await pa("add");
      } catch (e) {
        /* the dialog then */
      }
      if (!setup || setup.show_dialog !== false) {
        pa("add", { url, dialog: true }).catch(() => {});
        return;
      }
    }
    pa("add", { url }).catch(() => {});
  }
  /// The tick's `adds`: the waiting magnets changed; queue the ready ones not seen here yet,
  /// and drop (or close) the ones finished elsewhere.
  function addsChanged(v) {
    if (v === addsVersion) return;
    addsVersion = v;
    loadReadyAdds();
  }
  async function loadReadyAdds() {
    let setup;
    try {
      setup = await pa("add");
    } catch (e) {
      return;
    }
    const ready = setup.ready || [];
    const hashes = new Set(ready.map((r) => r.hash));
    for (const h of [...shownAdds]) if (!hashes.has(h)) shownAdds.delete(h);
    for (let i = addQueue.length - 1; i >= 0; i--) if (addQueue[i].hash && !hashes.has(addQueue[i].hash)) addQueue.splice(i, 1);
    if (addState && addState.file.hash && !hashes.has(addState.file.hash)) {
      addState.done = true; // OK or Cancel in another window
      closeAddDialog();
    }
    for (const r of ready) {
      if (shownAdds.has(r.hash)) continue;
      shownAdds.add(r.hash);
      addQueue.push({ hash: r.hash, name: r.name });
    }
    if (!addDlg.open) nextAdd();
  }
  function queueTorrents(files) {
    if (!files.length) return;
    addQueue.push(files.length === 1 ? files[0] : { files });
    nextAdd();
  }
  async function nextAdd() {
    // One queue owner even when a magnet becomes ready during a preview.
    if (loadingAdd || addState || batchState || $("app").hidden) return;
    loadingAdd = true;
    try {
      while (addQueue.length && !addState && !batchState && !$("app").hidden) {
        const file = addQueue.shift();
        if (file.files) await openBatch(file);
        else await openSingle(file);
      }
    } finally {
      loadingAdd = false;
    }
  }
  async function openSingle(file) {
    if (file.hash) {
      let info;
      let setup = { save_in: [""], labels, start: true };
      try {
        info = await pa("torrent-info?hash=" + encodeURIComponent(file.hash));
        setup = await pa("add");
      } catch (e) {
        if (!info) return;
      }
      setup.in_session = true;
      // the session ended meanwhile: the next socket's tick offers the magnet again
      if ($("app").hidden) return;
      openAddDialog(file, info, setup);
      return;
    }
    const fd = new FormData();
    fd.append("torrent", file, file.name);
    let info;
    try {
      info = await pa("torrent-info", fd);
    } catch (e) {
      // the session ended meanwhile: the file waits for the login
      if ($("app").hidden) addQueue.unshift(file);
      return;
    }
    let setup = { save_in: [""], labels, start: true, show_dialog: true };
    try {
      setup = await pa("add");
    } catch (e) {
      /* the defaults */
    }
    if ($("app").hidden) {
      addQueue.unshift(file);
      return;
    }
    if (setup.show_dialog === false) {
      // the server's preference: no dialog, the defaults
      const out = new FormData();
      out.append("torrent", file, file.name);
      out.append("options", JSON.stringify({}));
      pa("add", out).catch(() => {});
      return;
    }
    openAddDialog(file, info, setup);
  }

  // drag-and-drop of .torrent files and magnet text, and a pasted magnet
  document.addEventListener("dragover", (ev) => {
    ev.preventDefault();
    ev.dataTransfer.dropEffect = "copy";
  });
  document.addEventListener("drop", (ev) => {
    ev.preventDefault();
    const files = [...(ev.dataTransfer.files || [])].filter((f) => /\.torrent$/i.test(f.name) || f.type === "application/x-bittorrent");
    if (files.length) {
      queueTorrents(files);
      return;
    }
    const text = (ev.dataTransfer.getData("text/uri-list") || ev.dataTransfer.getData("text/plain") || "").trim();
    if (/^magnet:/i.test(text) || /^https?:\/\//i.test(text)) addUrl(text);
  });
  document.addEventListener("paste", (ev) => {
    const t = ev.target;
    if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable)) return;
    const text = (ev.clipboardData.getData("text/plain") || "").trim();
    if (/^magnet:/i.test(text)) {
      ev.preventDefault();
      addUrl(text);
    }
  });

  // ---- a group of .torrent files ---------------------------------------------------------
  function setAddDefaults(prefix, setup, saved) {
    const field = (name) => $(prefix + "-" + name);
    for (const [id, values] of [["dirs", setup.save_in || []], ["labels", setup.labels || labels]]) {
      const list = field(id);
      list.textContent = "";
      for (const value of values) list.appendChild(new Option(value, value));
    }
    field("save").value = saved?.save ?? setup.save_in?.[0] ?? "";
    field("label").value = saved?.label ?? "";
    field("start").checked = saved?.start ?? (setup.start !== false);
    field("top").checked = !!saved?.top;
    field("seq").checked = !!saved?.sequential;
    field("fl").checked = !!saved?.first_last;
    field("skip").checked = !!saved?.skip_check;
  }
  function batchDefaults() {
    return {
      save: $("batch-save").value.trim(),
      label: $("batch-label").value.trim(),
      start: $("batch-start").checked,
      top: $("batch-top").checked,
      skip_check: $("batch-skip").checked,
      sequential: $("batch-seq").checked,
      first_last: $("batch-fl").checked,
    };
  }
  function batchRequest(path, file, options) {
    const fd = new FormData();
    fd.append("torrent", file, file.name);
    fd.append("options", JSON.stringify(options));
    return pa(path, fd, true); // errors go in the list or one summary
  }
  function batchIssue(e) {
    if (e.status === 409) return "BatchExisting";
    if (e.status === 400 || e.status === 415) return "BatchInvalid";
    return e.status === 413 ? "BatchUnreadable" : "BatchUnavailable";
  }
  function connectionLost(error) {
    return !error.status || [502, 503, 504].includes(error.status);
  }
  function interruptedPreview() {
    // Don't wait through one timeout per four files or submit a partial preview.
    $("batch-form").classList.add("preview-failed");
    $("batch-interrupted").hidden = false;
    showBatchFrame();
    layerOpened(closeBatch);
    $("batch-reload").focus();
  }
  $("batch-reload").addEventListener("click", () => {
    addQueue.unshift({ ...batchState.group, review: true, issues: [] });
    closeBatch();
  });
  async function openBatch(group) {
    const st = { group, rows: [], filter: "all", issues: group.issues || [] };
    batchState = st;
    $("batch-form").classList.remove("preview-failed");
    try {
      st.setup = await pa("add");
    } catch (e) {
      if (batchState !== st) return;
      if (connectionLost(e)) return interruptedPreview();
      st.setup = { save_in: [""], labels, start: false };
    }
    if (batchState !== st) return;
    setAddDefaults("batch", st.setup, group.defaults);
    $("batch-interrupted").hidden = true;
    $("batch-more").open = false;
    const seen = new Set();
    // Bound concurrent file reads, and resolve duplicates in the original order.
    for (let i = 0; i < group.files.length; i += 4) {
      const rows = await Promise.all(group.files.slice(i, i + 4).map(async (file) => {
        try {
          const saved = group.drafts?.get(file);
          const overrides = saved?.overrides || {};
          const info = await batchRequest("batch-preview", file, { priorities: overrides.priorities });
          if (saved && saved.hash !== info.hash) return { file, skipped: "BatchInvalid" };
          const priorities = {};
          for (const f of info.files) priorities[f.i] = f.excluded ? 0 : 4;
          return { file, info, priorities, overrides, held: info.held, checked: saved?.checked ?? true };
        } catch (e) {
          return { file, skipped: batchIssue(e), offline: connectionLost(e) };
        }
      }));
      if (batchState !== st) return;
      if (rows.some((row) => row.offline)) return interruptedPreview();
      for (const row of rows) {
        if (row.info) {
          if (row.info.duplicate) row.skipped = "BatchExisting";
          else if (seen.has(row.info.hash)) row.skipped = "BatchDuplicate";
          seen.add(row.info.hash);
        }
        row.checked = !row.skipped && row.checked;
        row.size = batchSize(row);
        st.rows.push(row);
      }
    }
    st.previewed = true;
    if (!group.review && st.setup.show_batch === false) {
      await submitBatch(st, true);
      return;
    }
    renderBatch(st);
    showBatchFrame();
    layerOpened(closeBatch);
    $("batch-save").focus();
  }
  const batchFilters = { all: "RssQualityAll", ready: "BatchReady", held: "BatchHeld", skipped: "BatchSkipped" };
  for (const key of Object.keys(batchFilters)) {
    const button = document.createElement("button");
    button.type = "button";
    button.dataset.filter = key;
    button.addEventListener("click", () => {
      batchState.filter = key;
      renderBatch(batchState);
    });
    $("batch-filters").appendChild(button);
  }
  function batchSize(row) {
    if (row.skipped) return row.info?.size || 0;
    const priorities = row.overrides.priorities || row.priorities;
    return row.info.files.reduce((sum, f) => sum + (priorities[f.i] ? f.size : 0), 0);
  }
  function updateBatchSummary(st) {
    const sharedSkip = $("batch-skip").checked;
    let count = 0, size = 0, held = 0, skip = false;
    for (const row of st.rows) {
      if (!row.checked) continue;
      count++;
      size += row.size;
      if (row.held) held++;
      if (row.overrides.skip_check ?? sharedSkip) skip = true;
    }
    let summary = T("WebSelected", { count }) + " · " + fmtSize(size);
    if (held) summary += " · " + T("BatchHeld") + ": " + held;
    setText("batch-summary", summary);
    $("batch-warning").hidden = !skip;
    setText("batch-ok", T("BatchAdd", { count }));
    $("batch-ok").disabled = $("batch-review").disabled = !count;
  }
  function renderBatch(st) {
    const body = $("batch-rows");
    const counts = { all: st.rows.length, ready: 0, held: 0, skipped: 0 };
    body.textContent = "";
    for (const row of st.rows) {
      const status = row.skipped ? "skipped" : row.held ? "held" : "ready";
      counts[status]++;
      if (st.filter !== "all" && st.filter !== status) continue;
      const tr = body.insertRow();
      tr.className = status;
      const name = row.skipped ? row.file.name : row.overrides.name || row.info.name || row.file.name;
      const cell = tr.insertCell();
      const check = document.createElement("input");
      check.type = "checkbox";
      check.checked = row.checked;
      check.disabled = !!row.skipped;
      check.setAttribute("aria-label", name);
      check.addEventListener("change", () => {
        row.checked = check.checked;
        updateBatchSummary(st);
      });
      cell.append(check, " ", name);
      cell.title = row.file.name;
      tr.insertCell().textContent = fmtSize(row.size);
      tr.insertCell().textContent = T(row.skipped || batchFilters[status]);
      const actions = tr.insertCell();
      if (row.skipped) continue;
      const button = (key, run) => {
        const b = document.createElement("button");
        b.type = "button";
        b.textContent = T(key);
        b.setAttribute("aria-label", T(key) + " " + name);
        b.addEventListener("click", run);
        actions.appendChild(b);
        return b;
      };
      const edit = () => editBatchRows(st, [row]);
      row.edit = button("BatchEdit", edit);
      tr.addEventListener("dblclick", (ev) => {
        if (!ev.target.closest("button, input")) edit();
      });
      if (Object.keys(row.overrides).length) {
        const mark = document.createElement("strong");
        mark.className = "custom";
        mark.textContent = T("BatchCustom");
        cell.appendChild(mark);
        button("BatchReset", () => refreshDraft(st, row, {}, []));
      }
    }
    for (const button of $("batch-filters").children) {
      const key = button.dataset.filter;
      button.setAttribute("aria-pressed", String(key === st.filter));
      button.textContent = T(batchFilters[key]) + " (" + counts[key] + ")";
    }
    updateBatchSummary(st);
  }
  function batchChoice(row, defaults) {
    return { ...defaults, priorities: row.priorities, ...row.overrides };
  }
  function editBatchRows(st, rows) {
    const row = rows.shift();
    if (!row || st !== batchState || st.busy) return;
    const defaults = batchDefaults();
    const choice = batchChoice(row, defaults);
    openAddDialog(row.file, row.info, st.setup, { st, row, rows, defaults, choice });
  }
  async function saveDraft({ st, row, rows, defaults, choice }, options) {
    const overrides = { ...row.overrides };
    // Only changed fields stop inheriting. A later change of the batch label,
    // for example, still reaches a torrent with a custom file selection.
    for (const key of Object.keys(defaults)) {
      if (options[key] === choice[key]) continue;
      if (options[key] === defaults[key]) delete overrides[key];
      else overrides[key] = options[key];
    }
    if (options.name) overrides.name = options.name;
    else delete overrides.name;
    if (row.info.files.some((f) => options.priorities[f.i] !== row.priorities[f.i])) {
      overrides.priorities = options.priorities;
    } else delete overrides.priorities;
    await refreshDraft(st, row, overrides, rows);
  }
  async function refreshDraft(st, row, overrides, rows) {
    st.busy = $("batch-form").inert = true;
    try {
      const info = await batchRequest("batch-preview", row.file, { priorities: overrides.priorities || row.priorities });
      if (info.duplicate) row.skipped = "BatchExisting";
      else if (info.hash !== row.info.hash) row.skipped = "BatchInvalid";
      row.held = info.held;
    } catch (e) {
      row.skipped = batchIssue(e);
    }
    if (st !== batchState) return;
    if (row.skipped) row.checked = false;
    row.overrides = overrides;
    row.size = batchSize(row);
    st.busy = $("batch-form").inert = false;
    renderBatch(st);
    if (rows.length) editBatchRows(st, rows);
    else if (row.edit.isConnected) row.edit.focus();
    else $("batch-filters").querySelector('[aria-pressed=true]').focus();
  }
  async function submitBatch(st, automatic) {
    if (st.busy) return;
    const defaults = batchDefaults();
    if (!automatic && !defaults.save) {
      $("batch-save").focus();
      return;
    }
    st.busy = $("batch-form").inert = true;
    const selected = st.rows.filter((row) => row.checked);
    st.submitting = selected;
    st.sent = 0;
    const issues = st.issues;
    if (automatic) {
      for (const row of st.rows) if (row.skipped) issues.push(row.file.name + ": " + T(row.skipped));
    }
    $("batch-interrupted").hidden = true;
    for (const row of selected) {
      if (!automatic) setText("batch-ok", T("BatchAdd", { count: (st.sent + 1) + " / " + selected.length }));
      const options = batchChoice(row, defaults);
      try {
        await batchRequest("batch-add", row.file, { ...options, hash: row.info.hash });
        if (st !== batchState) return;
        if (options.label && !labels.includes(options.label)) labels.push(options.label);
      } catch (e) {
        if (st !== batchState) return;
        if (connectionLost(e)) {
          // A lost response might already have committed this hash. Only an
          // explicit Add may retry it, using the server's duplicate check.
          st.rows = selected.slice(st.sent);
          st.submitting = st.rows;
          st.sent = 0;
          st.filter = "all";
          st.busy = $("batch-form").inert = false;
          labels.sort();
          renderTree();
          renderBatch(st);
          $("batch-list").scrollTop = 0;
          $("batch-interrupted").hidden = false;
          if (!batchDlg.open) {
            showBatchFrame();
            layerOpened(closeBatch);
          }
          $("batch-interrupted").focus();
          return;
        }
        issues.push(row.file.name + ": " + (e.status === 409 ? T("BatchExisting") : e.msg || T(batchIssue(e))));
      }
      st.sent++;
    }
    labels.sort();
    renderTree();
    st.busy = false;
    closeBatch();
  }
  function reportBatchIssues(issues) {
    // Keep every failure readable, even across queued drops and on narrow screens.
    if (issues.length) {
      $("batch-issues").hidden = false;
      for (const issue of issues) {
        const li = document.createElement("li");
        li.textContent = issue;
        $("batch-errors").appendChild(li);
      }
    }
  }
  function dismissBatchIssues() {
    $("batch-issues").hidden = true;
    $("batch-errors").textContent = "";
  }
  $("batch-dismiss").addEventListener("click", dismissBatchIssues);
  function clearBatch() {
    batchState = null;
    $("batch-form").inert = false;
    $("batch-rows").textContent = "";
  }
  function closeBatch() {
    if (!batchState || batchState.busy) return;
    if (batchDlg.open) batchDlg.close();
    reportBatchIssues(batchState.issues);
    clearBatch();
    nextAdd();
  }
  $("batch-skip").addEventListener("change", () => updateBatchSummary(batchState));
  $("batch-review").addEventListener("click", () => editBatchRows(batchState, batchState.rows.filter((r) => r.checked)));
  $("batch-cancel").addEventListener("click", closeBatch);
  $("batch-form").addEventListener("submit", (ev) => {
    ev.preventDefault();
    if (batchState?.previewed) submitBatch(batchState, false);
  });
  batchDlg.addEventListener("cancel", (ev) => {
    ev.preventDefault();
    closeBatch();
  });
  batchDlg.addEventListener("close", () => {
    if (!batchDlg.open) layerClosed(closeBatch);
  });

  // ---- the file tree (frontend::add::FileTree): the Add dialog's and the Files tab's -------
  /// Folders before the files of their parent, in the order given. `files` are {path, i, size};
  /// with `engine` (the Files tab) also {prio, done, row}: the engine's paths, split at either
  /// separator, whose torrent folder is left out when every file sits below it (the filter
  /// still matches it, as the plain list's does), with the files' priorities and progress.
  function buildTree(files, engine = false) {
    const nodes = [];
    const roots = [];
    const byFile = [];
    const dirs = new Map(); // a folder's path below the torrent's folder -> node index
    const split = (p) => p.split(engine ? /[\\/]/ : "/").filter((x) => x);
    let root = null; // the torrent's own folder, left out
    if (engine) {
      for (const f of files) {
        const parts = split(f.path);
        if (parts.length < 2 || (root !== null && parts[0] !== root)) {
          root = null;
          break;
        }
        root = parts[0];
      }
    }
    for (const f of files) {
      const parts = split(f.path);
      if (root !== null && parts.length > 1 && parts[0] === root) parts.shift();
      let parent = -1;
      for (let d = 0; d < parts.length - 1; d++) {
        const key = parts.slice(0, d + 1).join("/");
        let n = dirs.get(key);
        if (n === undefined) {
          n = nodes.length;
          nodes.push({ name: parts[d], key, depth: d, parent, dir: true, children: [], expanded: true });
          (parent < 0 ? roots : nodes[parent].children).push(n);
          dirs.set(key, n);
        }
        parent = n;
      }
      const n = nodes.length;
      const lp = (engine ? f.path : parts.join("/") || f.path).toLowerCase();
      const node = { name: parts[parts.length - 1] || f.path, depth: parts.length - 1, parent, dir: false, i: f.i, size: f.size, wanted: true, prio: 4, lp };
      if (engine) {
        node.wanted = f.prio !== 0;
        node.prio = f.prio;
        node.done = f.done;
        node.row = f.row;
      } else if (f.excluded) {
        // "Do not download files named" (D74): unchecked as a click would leave it; the
        // caller's summarize() gives the folders their states, and the user can tick it back
        node.wanted = false;
      }
      nodes.push(node);
      (parent < 0 ? roots : nodes[parent].children).push(n);
      byFile.push(n);
    }
    return { nodes, roots, byFile, dirs };
  }
  /// µTorrent's levels of an engine priority (native.rs priority_rank): Don't Download 0, Low
  /// 1, Normal 2, High 3.
  function prioLevel(p) {
    return p === 0 ? 0 : p <= 3 ? 1 : p === 4 ? 2 : 3;
  }
  function nodePrioRank(node) {
    if (!node.wanted) return 0;
    return node.dir && (node.mixed || node.wanted < node.files) ? 4 : prioLevel(node.prio);
  }
  // Node IDs follow torrent order. Only reorder sibling lists, including collapsed folders.
  function sortTree(tree, compare, desc) {
    const cmp = (a, b) => {
      if (!compare) return a - b;
      const x = tree.nodes[a];
      const y = tree.nodes[b];
      if (x.dir !== y.dir) return x.dir ? -1 : 1;
      const r = compare(x, y);
      return (desc ? -r : r) || a - b;
    };
    tree.roots.sort(cmp);
    for (const node of tree.nodes) if (node.dir) node.children.sort(cmp);
  }
  /// Folder summaries: files, wanted, size, done (null while any file's is unknown), the one
  /// priority of the wanted files (or null); levels that read alike are not mixed.
  function summarize(tree) {
    const { nodes } = tree;
    for (let n = nodes.length - 1; n >= 0; n--) {
      const node = nodes[n];
      if (node.dir) {
        let files = 0;
        let wanted = 0;
        let size = 0;
        let done = 0;
        let known = true;
        let prio = null;
        let mixed = false;
        for (const c of node.children) {
          const ch = nodes[c];
          files += ch.dir ? ch.files : 1;
          const w = ch.dir ? ch.wanted : ch.wanted ? 1 : 0;
          wanted += w;
          size += ch.size;
          if (ch.done === undefined || ch.done === null) known = false;
          else done += ch.done;
          if (w > 0) {
            if (ch.dir && ch.mixed) mixed = true;
            else if (prio === null) prio = ch.prio;
            else if (prioLevel(prio) !== prioLevel(ch.prio)) mixed = true;
          }
        }
        node.files = files;
        node.wanted = wanted;
        node.size = size;
        node.done = known ? done : null;
        node.prio = prio;
        node.mixed = mixed;
      }
    }
  }
  /// A row's priority: a file's, or a folder's one priority, Don't Download or Mixed.
  function nodePrioText(node) {
    if (!node.dir) return priorityText(node.wanted ? node.prio : 0);
    if (node.wanted === 0) return T("PrioDontDownload");
    return node.mixed || node.wanted < node.files ? T("AddMixed") : priorityText(node.prio);
  }
  /// With `shown` (the filter's flags), shown nodes only.
  function filesOf(tree, n, out, shown) {
    if (shown && !shown[n]) return out;
    const node = tree.nodes[n];
    if (node.dir) for (const c of node.children) filesOf(tree, c, out, shown);
    else out.push(node);
    return out;
  }
  function visibleRows(tree, shown) {
    const rows = [];
    const walk = (n) => {
      if (shown && !shown[n]) return;
      rows.push(n);
      const node = tree.nodes[n];
      if (node.dir && (shown || node.expanded)) for (const c of node.children) walk(c);
    };
    for (const r of tree.roots) walk(r);
    return rows;
  }
  /// The tree's filter (FileFilter's rule, the Add dialog's and the Files tab's): null, or
  /// {shown: flags of the matching files and their folders, files: how many match}.
  function treeFilter(tree, text) {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return null;
    const { nodes } = tree;
    const shown = new Uint8Array(nodes.length);
    let files = 0;
    for (let n = 0; n < nodes.length; n++) {
      const node = nodes[n];
      if (!node.dir && words.every((w) => node.lp.includes(w))) {
        shown[n] = 1;
        files++;
      }
    }
    for (let n = nodes.length - 1; n >= 0; n--) if (shown[n] && nodes[n].parent >= 0) shown[nodes[n].parent] = 1;
    return { shown, files };
  }

  function openAddDialog(file, info, setup, draft = null) {
    const tree = buildTree(info.files || []);
    if (draft) {
      for (const n of tree.byFile) {
        const node = tree.nodes[n];
        const p = draft.choice.priorities[node.i];
        node.wanted = p !== 0;
        node.prio = p || 4;
      }
    }
    summarize(tree);
    // Preferences' "Show the folders collapsed in the Add New Torrent window" (issue #22)
    if (info.collapsed) for (const node of tree.nodes) if (node.dir) node.expanded = false;
    // cur: the keyboard's row; typed: the type-ahead's letters
    addState = { file, info, tree, draft, sort: null, sel: new Set(), anchor: -1, filter: null, cur: -1, typed: "", typedAt: 0 };
    $("add-filter").value = "";
    setAddDefaults("add", setup);
    const choice = draft ? draft.choice : {};
    $("add-name").value = choice.name || info.name || "";
    $("add-skip").disabled = !!setup.in_session;
    if (draft) {
      $("add-save").value = choice.save;
      $("add-label").value = choice.label;
      $("add-start").checked = choice.start;
      $("add-top").checked = choice.top;
      $("add-skip").checked = choice.skip_check;
      $("add-seq").checked = choice.sequential;
      $("add-fl").checked = choice.first_last;
    }
    // the fake download check's warning (D93): it only informs; OK says Download Anyway while
    // a file a hold names is ticked
    const fake = info.fake;
    $("add-fake").hidden = !fake;
    setText("add-fake-intro", fake ? (draft ? T("AddSuspiciousAll") : fake.intro) : "");
    const reasons = $("add-fake-reasons");
    reasons.textContent = "";
    for (const r of (fake && fake.reasons) || []) {
      const li = document.createElement("li");
      li.textContent = r;
      reasons.appendChild(li);
    }
    setText("add-t-name", info.name || "");
    setText("add-t-comment", info.comment || "");
    setText("add-t-date", info.date_text || "");
    renderAddFiles();
    showAddFrame();
    layerOpened(closeAddDialog);
    $("add-ok").focus();
  }
  function closeAddDialog() {
    // Cancel (the button, Esc, Back) on a waiting magnet removes it
    if (addState && addState.file.hash && !addState.done) pa("add", { hash: addState.file.hash, cancel: true }).catch(() => {});
    if (addDlg.open) addDlg.close();
    addState = null;
    $("add-files").textContent = "";
    $("add-files").style.removeProperty("--add-files-min");
    nextAdd();
  }
  function sortAddPriority(st) {
    if (st.sort && st.sort[0] === "priority") {
      sortTree(st.tree, (a, b) => nodePrioRank(a) - nodePrioRank(b), st.sort[1]);
    }
  }
  function sortAddFiles(column) {
    const st = addState;
    const firstDesc = column === "priority";
    if (st.sort && st.sort[0] === column) {
      st.sort = st.sort[1] === firstDesc ? [column, !firstDesc] : null;
    } else st.sort = [column, firstDesc];
    if (!st.sort) sortTree(st.tree, null);
    else if (column === "name") {
      const names = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
      sortTree(st.tree, (a, b) => names.compare(a.name, b.name), st.sort[1]);
    } else if (column === "size") sortTree(st.tree, (a, b) => a.size - b.size, st.sort[1]);
    else sortAddPriority(st);
    renderAddFiles();
    $("add-files").querySelector('button[data-col="' + column + '"]').focus({ preventScroll: true });
  }

  /// The rows: a check box, the name indented by depth with a toggle for folders, the size,
  /// the priority; folders show Mixed when their files differ. Rebuilt whole: the dialog is
  /// modal and the tree small compared with the list.
  function renderAddFiles() {
    const st = addState;
    if (!st) return;
    const { tree } = st;
    const flagged = new Set((st.info.files || []).filter((f) => f.flagged).map((f) => f.i));
    const anyway = tree.nodes.some((node) => !node.dir && node.wanted && flagged.has(node.i));
    setText("add-ok", T(st.draft ? "BatchSave" : anyway ? "FcDownloadAnyway" : "BtnOk"));
    const shown = st.filter && st.filter.shown;
    const count = $("add-filter-count");
    count.hidden = !st.filter;
    const fmtN = (v) => v.toLocaleString("en-US");
    setTextIf(count, st.filter ? T("FilesFilterCount", { shown: fmtN(st.filter.files), total: fmtN(tree.byFile.length) }) : "");
    const el = $("add-files");
    // the list does not shrink while the dialog is open: a centred dialog would move its buttons
    // (Collapse All, a folder's toggle) from under the pointer; style.css caps it at 50vh
    if (addDlg.open && el.offsetHeight > 0) {
      const kept = parseFloat(el.style.getPropertyValue("--add-files-min")) || 0;
      el.style.setProperty("--add-files-min", Math.max(kept, el.offsetHeight) + "px");
    }
    const top = el.scrollTop;
    el.textContent = "";
    const table = document.createElement("table");
    table.className = "dt af";
    const thead = document.createElement("thead");
    const hr = document.createElement("tr");
    for (const [column, title] of [["", ""], ["name", T("ColName")], ["size", T("ColSize")], ["priority", T("ColPriority")]]) {
      const th = document.createElement("th");
      if (!column) {
        th.className = "c";
        const label = document.createElement("span");
        label.className = "sr-only";
        label.textContent = T("MenuDownload");
        th.appendChild(label);
      } else {
        if (column === "size") th.className = "r";
        if (st.sort && st.sort[0] === column) {
          th.classList.add("sort", st.sort[1] ? "desc" : "asc");
          th.setAttribute("aria-sort", st.sort[1] ? "descending" : "ascending");
        }
        const button = document.createElement("button");
        button.type = "button";
        button.dataset.col = column;
        button.textContent = title;
        button.addEventListener("click", () => sortAddFiles(column));
        th.appendChild(button);
      }
      hr.appendChild(th);
    }
    thead.appendChild(hr);
    const tbody = document.createElement("tbody");
    for (const n of visibleRows(tree, shown)) {
      const node = tree.nodes[n];
      const tr = document.createElement("tr");
      tr.dataset.n = n;
      tr.classList.toggle("sel", st.sel.has(n));
      tr.classList.toggle("cur", st.cur === n);
      const tdc = document.createElement("td");
      tdc.className = "c";
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.tabIndex = -1;
      cb.setAttribute("aria-label", node.name);
      if (node.dir) {
        cb.checked = node.wanted > 0 && node.wanted === node.files;
        cb.indeterminate = node.wanted > 0 && node.wanted < node.files;
      } else cb.checked = node.wanted;
      tdc.appendChild(cb);
      const tdn = document.createElement("td");
      tdn.className = "n";
      tdn.style.paddingLeft = 6 + node.depth * 16 + "px";
      if (node.dir) {
        const tg = document.createElement("span");
        tg.className = "tg";
        tg.textContent = shown || node.expanded ? "▾" : "▸";
        tdn.appendChild(tg);
      } else {
        const sp = document.createElement("span");
        sp.className = "tg";
        tdn.appendChild(sp);
      }
      tdn.appendChild(document.createTextNode(node.name));
      tdn.title = node.name;
      const tds = document.createElement("td");
      tds.className = "r";
      tds.textContent = fmtSize(node.size);
      const tdp = document.createElement("td");
      tdp.textContent = nodePrioText(node);
      tr.append(tdc, tdn, tds, tdp);
      tbody.appendChild(tr);
    }
    table.append(thead, tbody);
    el.appendChild(table);
    el.scrollTop = top;
    updateAddSize();
  }
  function markAddRows() {
    const st = addState;
    for (const r of $("add-files").querySelectorAll("tr[data-n]")) {
      const n = Number(r.dataset.n);
      r.classList.toggle("sel", st.sel.has(n));
      r.classList.toggle("cur", st.cur === n);
    }
  }
  function setAddFilter(text) {
    const st = addState;
    if (!st) return;
    st.filter = treeFilter(st.tree, text);
    st.sel = new Set();
    st.anchor = -1;
    st.cur = -1;
    st.typed = "";
    renderAddFiles();
    $("add-files").scrollTop = 0;
  }
  /// The keyboard's row to node n, selected (with `extend`, from the anchor).
  function moveAddCursor(n, extend) {
    const st = addState;
    st.cur = n;
    if (extend && st.anchor >= 0) {
      const rows = visibleRows(st.tree, st.filter && st.filter.shown);
      const a = rows.indexOf(st.anchor);
      const b = rows.indexOf(n);
      st.sel = new Set(rows.slice(Math.min(a, b), Math.max(a, b) + 1));
    } else {
      st.sel = new Set([n]);
      st.anchor = n;
    }
    markAddRows();
    const tr = $("add-files").querySelector('tr[data-n="' + n + '"]');
    if (tr) tr.scrollIntoView({ block: "nearest" });
  }
  /// Type-ahead, as frontend::typeahead: a second between letters; one letter again cycles.
  /// `st` keeps {typed, typedAt}; `names` are the rows' names, `at` the current row (or -1).
  /// The row to go to, or -1.
  function typeAhead(st, ch, names, at) {
    const now = Date.now();
    if (now - st.typedAt > 1000) st.typed = "";
    st.typedAt = now;
    st.typed += ch.toLowerCase();
    const typed = [...st.typed];
    const same = typed.every((c) => c === typed[0]);
    const prefix = same ? typed[0] : st.typed;
    if (!names.length) return -1;
    let from = same ? at + 1 : Math.max(at, 0);
    if (from >= names.length) from = 0;
    for (let k = 0; k < names.length; k++) {
      const i = (from + k) % names.length;
      if (names[i].toLowerCase().startsWith(prefix)) return i;
    }
    return -1;
  }
  function addTypeAhead(ch) {
    const st = addState;
    const rows = visibleRows(st.tree, st.filter && st.filter.shown);
    const i = typeAhead(st, ch, rows.map((n) => st.tree.nodes[n].name), rows.indexOf(st.cur));
    if (i >= 0) moveAddCursor(rows[i], false);
  }
  function updateAddSize() {
    const { tree, info } = addState;
    let sel = 0;
    for (const node of tree.nodes) if (!node.dir && node.wanted) sel += node.size;
    const all = info.size || 0;
    setText("add-t-size", sel === all ? fmtSize(all) : T("AddSizeSelected", { selected: fmtSize(sel), total: fmtSize(all) }));
  }
  /// While filtering: the shown files only.
  function setChecks(nodesIdx, on) {
    const { tree, filter } = addState;
    for (const n of nodesIdx) for (const f of filesOf(tree, n, [], filter && filter.shown)) f.wanted = on;
    addPrioritiesChanged();
  }
  /// A row fully checked turns off, anything else on.
  function checkTurnsOn(n) {
    const { tree, filter } = addState;
    return !filesOf(tree, n, [], filter && filter.shown).every((f) => f.wanted);
  }
  function setPriority(nodesIdx, p) {
    const { tree, filter } = addState;
    for (const n of nodesIdx) {
      for (const f of filesOf(tree, n, [], filter && filter.shown)) {
        if (p === 0) f.wanted = false;
        else {
          f.wanted = true;
          f.prio = p;
        }
      }
    }
    addPrioritiesChanged();
  }
  function addPrioritiesChanged() {
    summarize(addState.tree);
    sortAddPriority(addState);
    renderAddFiles();
  }
  $("add-files").addEventListener("click", (ev) => {
    const tr = ev.target.closest("tr[data-n]");
    if (!tr || !addState) return;
    const n = Number(tr.dataset.n);
    const node = addState.tree.nodes[n];
    addState.cur = n;
    if (ev.target.tagName === "INPUT") {
      // the check box: a row fully on turns off, anything else turns on; with the row
      // selected among others, all of them follow
      const rows = addState.sel.has(n) ? [...addState.sel] : [n];
      setChecks(rows, checkTurnsOn(n));
      return;
    }
    if (ev.target.classList.contains("tg") && node.dir) {
      if (!addState.filter) node.expanded = !node.expanded;
      renderAddFiles();
      return;
    }
    const st = addState;
    if (ev.ctrlKey || ev.metaKey) {
      if (st.sel.has(n)) st.sel.delete(n);
      else st.sel.add(n);
      st.anchor = n;
      markAddRows();
    } else moveAddCursor(n, ev.shiftKey);
  });
  // the list's keys: arrows, Home, End, Space checks, letters type ahead, Ctrl+F the filter
  $("add-files").addEventListener("keydown", (ev) => {
    const st = addState;
    if (!st) return;
    const mod = ev.ctrlKey || ev.metaKey;
    if (mod && !ev.altKey && !ev.shiftKey && ev.key.toLowerCase() === "f") {
      ev.preventDefault();
      $("add-filter").focus();
      $("add-filter").select();
      return;
    }
    if (mod || ev.altKey || ev.target.tagName === "BUTTON") return;
    const shown = st.filter && st.filter.shown;
    const rows = visibleRows(st.tree, shown);
    if (!rows.length) return;
    const at = rows.indexOf(st.cur);
    const go = (i) => moveAddCursor(rows[Math.max(0, Math.min(rows.length - 1, i))], ev.shiftKey);
    const node = at >= 0 ? st.tree.nodes[st.cur] : null;
    switch (ev.key) {
      case "ArrowDown":
        go(at + 1);
        break;
      case "ArrowUp":
        go(at < 0 ? 0 : at - 1);
        break;
      case "Home":
        go(0);
        break;
      case "End":
        go(rows.length - 1);
        break;
      case " ": {
        if (!node) {
          go(0);
          break;
        }
        const sel = st.sel.has(st.cur) ? [...st.sel] : [st.cur];
        setChecks(sel, checkTurnsOn(st.cur));
        break;
      }
      case "ArrowLeft":
      case "ArrowRight": {
        if (!node) break;
        const open = (ev.key === "ArrowRight") !== RTL;
        if (node.dir && !shown && node.expanded !== open) {
          node.expanded = open;
          renderAddFiles();
        } else if (!open && node.parent >= 0) moveAddCursor(node.parent, false);
        else if (open && node.dir && node.children.length) {
          const first = node.children.find((c) => !shown || shown[c]);
          if (first !== undefined) moveAddCursor(first, false);
        }
        break;
      }
      default:
        if ([...ev.key].length !== 1) return;
        addTypeAhead(ev.key);
    }
    ev.preventDefault();
  });
  // Escape empties the box (closes only when empty); Enter goes to the list, not OK
  $("add-filter").addEventListener("input", () => setAddFilter($("add-filter").value));
  $("add-filter").addEventListener("keydown", (ev) => {
    const box = $("add-filter");
    if (ev.key === "Escape") {
      if (!box.value) return;
      box.value = "";
      setAddFilter("");
    } else if (ev.key === "Enter") {
      const st = addState;
      if (st && st.cur < 0) {
        const rows = visibleRows(st.tree, st.filter && st.filter.shown);
        if (rows.length) moveAddCursor(rows[0], false);
      }
      $("add-files").focus();
    } else return;
    ev.preventDefault();
    ev.stopPropagation();
  });
  $("add-files").addEventListener("dblclick", (ev) => {
    const tr = ev.target.closest("tr[data-n]");
    if (!tr || !addState || ev.target.tagName === "INPUT") return;
    const node = addState.tree.nodes[Number(tr.dataset.n)];
    // filtering: folders stay open
    if (node.dir && !addState.filter) {
      node.expanded = !node.expanded;
      renderAddFiles();
    }
  });
  $("add-files").addEventListener("contextmenu", (ev) => {
    ev.preventDefault();
    const tr = ev.target.closest("tr[data-n]");
    if (!tr || !addState) return;
    const n = Number(tr.dataset.n);
    const st = addState;
    if (!st.sel.has(n)) moveAddCursor(n, false);
    const rows = [...st.sel];
    openMenu(
      [
        ...PRIORITIES.map(([key, p]) => ({ label: T(key), run: () => setPriority(rows, p) })),
        "-",
        { label: T("MenuCheck"), run: () => setChecks(rows, true) },
        { label: T("MenuUncheck"), run: () => setChecks(rows, false) },
        "-",
        { label: T("AddExpandAll"), run: () => addExpandAll(true) },
        { label: T("AddCollapseAll"), run: () => addExpandAll(false) },
      ],
      ev.clientX,
      ev.clientY
    );
  });
  $("add-all").addEventListener("click", () => addState && setChecks(addState.tree.roots, true));
  $("add-none").addEventListener("click", () => addState && setChecks(addState.tree.roots, false));
  // Expand All / Collapse All (issue #22); while the filter is on every shown folder stays open,
  // so only the remembered state changes
  const addExpandAll = (open) => {
    if (!addState) return;
    for (const node of addState.tree.nodes) if (node.dir) node.expanded = open;
    renderAddFiles();
  };
  $("add-expand").addEventListener("click", () => addExpandAll(true));
  $("add-collapse").addEventListener("click", () => addExpandAll(false));
  $("add-cancel").addEventListener("click", closeAddDialog);
  addDlg.addEventListener("close", () => {
    if (!addDlg.open) layerClosed(closeAddDialog);
  });
  addDlg.addEventListener("cancel", (ev) => {
    ev.preventDefault();
    closeAddDialog();
  });
  $("add-form").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const st = addState;
    if (!st) return;
    const save = $("add-save").value.trim();
    if (!save) {
      $("add-save").focus();
      flash(T("AddNoFolder"));
      return;
    }
    const options = {
      save,
      label: $("add-label").value.trim(),
      start: $("add-start").checked,
      skip_check: $("add-skip").checked,
      top: $("add-top").checked,
      sequential: $("add-seq").checked,
      first_last: $("add-fl").checked,
      priorities: {},
    };
    const name = $("add-name").value.trim();
    if (name && name !== st.info.name) options.name = name;
    // with files the preferences left out (D74), every file's priority is sent, so the
    // server takes this choice even when the user ticked them all back
    const every = st.draft || (st.info.files || []).some((f) => f.excluded || f.flagged);
    for (const node of st.tree.nodes) {
      if (node.dir) continue;
      const p = node.wanted ? node.prio : 0;
      if (p !== 4 || every) options.priorities[node.i] = p;
    }
    if (st.draft) {
      closeAddDialog();
      await saveDraft(st.draft, options);
      return;
    }
    try {
      if (st.file.hash) {
        await pa("add", Object.assign({ hash: st.file.hash }, options));
      } else {
        const fd = new FormData();
        fd.append("torrent", st.file, st.file.name);
        // from the dialog: the fake download check's findings were shown here, so they only
        // mark the torrent (D93)
        fd.append("options", JSON.stringify(Object.assign({ dialog: true }, options)));
        await pa("add", fd);
      }
    } catch (e) {
      return; // shown; the dialog stays so the choice is not lost
    }
    st.done = true;
    if (options.label && !labels.includes(options.label)) {
      // a new label: the tree learns it now rather than at the next hello
      labels.push(options.label);
      labels.sort();
      renderTree();
    }
    closeAddDialog();
  });

  // ---- the RSS Downloader (µTorrent 2.2.1's dialog; pa/rss, nox's webui/rss.rs) -----------
  // Feeds on the left (All Feeds, then each feed: Add, Edit, Remove, Update), three tabs on the
  // right: the selected feed's Items (the Win32 window lists them in the torrent list; a
  // double-click or Download adds one), Filters (the list with check boxes, the selected
  // filter's fields, the items it matches) and History. Edits go to the server as they are
  // made, as in the Win32 dialog; Close runs the filters over the feeds' items. The tick's
  // `rss` version says when to reload; the category tree lists the feeds too.
  const rssDlg = $("rss");
  const feedDlg = $("rss-feed");
  let rssModel = null;
  let rssFeed = 0; // the feed picked on the left, 0 = All Feeds
  let rssFilter = 0; // the filter whose fields show
  let rssTab = store.get("pa.rssTab", "filters");
  let rssItems = []; // the Items tab's rows
  let rssItemSel = -1;
  let rssEditTimer = 0;
  let rssPending = {}; // filter fields typed but not sent yet
  let rssFeedEdit = 0; // the feed the Add RSS Feed dialog edits, 0 = a new one
  let rssVersion = 0;

  const rssEl = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const feedName = (id) => (rssModel.feeds.find((f) => f.id === id) || {}).name || "";

  /// The tick's version: the tree's Feeds branch and an open dialog follow it.
  function rssChanged(v) {
    if (v === rssVersion) return;
    rssVersion = v;
    rssLoad();
  }
  async function rssLoad() {
    try {
      rssModel = await pa("rss");
    } catch (e) {
      return;
    }
    rssRenderTree();
    if (!rssDlg.open) return;
    if (rssFeed && !rssModel.feeds.some((f) => f.id === rssFeed)) rssFeed = 0;
    rssRenderFeeds();
    rssRenderFilters();
    rssRenderHistory();
    if (rssTab === "items") rssLoadItems();
  }

  // the category tree's Feeds branch: a click opens the dialog on the feed's items
  function rssRenderTree() {
    const tree = $("tree");
    for (const e of tree.querySelectorAll(".rss-t")) e.remove();
    if (!rssModel || !rssModel.feeds.length) return;
    tree.appendChild(rssEl("div", "group rss-t", T("CatFeeds")));
    for (const f of rssModel.feeds) {
      const it = rssEl("div", "fitem rss-t");
      it.dataset.feed = f.id;
      const t = rssEl("button", "t", f.name);
      t.type = "button";
      t.title = f.status;
      it.append(t, rssEl("span", "n", String(f.items)));
      tree.appendChild(it);
    }
  }
  $("tree").addEventListener("click", (ev) => {
    const it = ev.target.closest(".fitem");
    if (!it) return;
    setDrawer(false);
    openRss(+it.dataset.feed, "items");
  });

  async function openRss(feed, tab) {
    if (rssDlg.open || $("app").hidden) return;
    rssFeed = feed || 0;
    if (tab) rssTab = tab;
    showRssFrame();
    layerOpened(closeRss);
    rssShowTab(rssTab);
    await rssLoad();
  }
  function closeRss() {
    if (!rssDlg.open) return;
    rssFlush();
    rssDlg.close();
    // the filters may have changed: they run over the feeds' current items
    pa("rss/process", {}).catch(() => {});
    if (document.activeElement === document.body) body.focus();
  }
  rssDlg.addEventListener("close", () => layerClosed(closeRss));
  rssDlg.addEventListener("cancel", (ev) => {
    ev.preventDefault();
    if (!feedDlg.open) closeRss();
  });
  $("rss-close").addEventListener("click", closeRss);
  $("tb-rss").addEventListener("click", () => openRss(0));

  function rssShowTab(tab) {
    rssTab = tab;
    store.set("pa.rssTab", tab);
    selectTab($("rss-tabs"), tab);
    for (const p of rssDlg.querySelectorAll(".rss-page")) p.hidden = p.dataset.tab !== tab;
    if (tab === "items" && rssModel) rssLoadItems();
  }
  $("rss-tabs").addEventListener("click", (ev) => {
    const b = ev.target.closest("button");
    if (b) rssShowTab(b.dataset.tab);
  });

  // a list of rows, one picked; `check` adds the check boxes of the filter list
  function rssList(el, rows, picked, check) {
    const active = document.activeElement;
    const restore = el.contains(active) && active.closest(".rss-row");
    el.textContent = "";
    rows.forEach(([key, text, on, tip]) => {
      const r = rssEl("div", "rss-row" + (key === picked ? " on" : ""));
      r.dataset.key = key;
      if (tip) r.title = tip;
      if (check) {
        const c = rssEl("input");
        c.type = "checkbox";
        c.checked = on;
        c.setAttribute("aria-label", text);
        r.appendChild(c);
      }
      const preview = el.id === "rss-preview";
      const title = rssEl(preview ? "span" : "button", "", text);
      if (!preview) {
        title.type = "button";
        title.setAttribute("aria-pressed", key === picked);
      }
      r.appendChild(title);
      el.appendChild(r);
      if (restore && restore.dataset.key === r.dataset.key) r.querySelector(active.tagName).focus();
    });
  }

  // ---- Feeds
  function rssRenderFeeds() {
    const rows = [[0, T("RssAllFeeds")], ...rssModel.feeds.map((f) => [f.id, f.enabled ? f.name : T("WebFeedDisabled", { name: f.name }), false, f.status])];
    rssList($("rss-feed-list"), rows, rssFeed);
    const f = rssModel.feeds.find((x) => x.id === rssFeed);
    const n = rssModel.feeds.length;
    $("rss-feed-status").textContent = f ? f.status : T("RssFeedCount", { count: n });
    $("rss-feed-edit").disabled = $("rss-feed-remove").disabled = !f;
  }
  $("rss-feed-list").addEventListener("click", (ev) => {
    const r = ev.target.closest(".rss-row");
    if (!r) return;
    rssFeed = +r.dataset.key;
    rssRenderFeeds();
    if (rssTab === "items") rssLoadItems();
  });
  $("rss-feed-list").addEventListener("dblclick", () => rssFeed && rssFeedDialog(rssFeed));
  $("rss-feed-add").addEventListener("click", () => rssFeedDialog(0));
  $("rss-feed-edit").addEventListener("click", () => rssFeedDialog(rssFeed));
  $("rss-feed-update").addEventListener("click", () => pa("rss/feed-update", rssFeed ? { id: rssFeed } : {}).catch(() => {}));
  $("rss-feed-remove").addEventListener("click", async () => {
    if (!rssFeed || !confirm(T("AskDeleteFeed", { name: feedName(rssFeed) }))) return;
    await pa("rss/feed-remove", { id: rssFeed }).catch(() => {});
    rssFeed = 0;
    rssLoad();
  });

  // the Add RSS Feed dialog (also Edit)
  function rssFeedDialog(id) {
    const f = rssModel.feeds.find((x) => x.id === id);
    rssFeedEdit = f ? id : 0;
    $("rss-feed-title").textContent = f ? T("RssEditFeed") : T("RssAddFeed");
    $("rss-f-url").value = f ? f.url : "";
    $("rss-f-alias").value = f ? f.alias : "";
    $(f && f.subscribe ? "rss-f-auto" : "rss-f-noauto").checked = true;
    $("rss-f-smart").checked = !!(f && f.smart);
    $("rss-f-smart").disabled = !(f && f.subscribe);
    $("rss-f-msg").textContent = "";
    feedDlg.showModal();
    $("rss-f-url").focus();
  }
  $("rss-feed-form").addEventListener("change", () => ($("rss-f-smart").disabled = !$("rss-f-auto").checked));
  $("rss-f-cancel").addEventListener("click", () => feedDlg.close());
  $("rss-feed-form").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const url = $("rss-f-url").value.trim();
    if (!url) {
      $("rss-f-msg").textContent = T("RssNoUrl");
      return;
    }
    const subscribe = $("rss-f-auto").checked;
    const b = { url, alias: $("rss-f-alias").value.trim(), subscribe, smart: subscribe && $("rss-f-smart").checked };
    try {
      if (rssFeedEdit) await pa("rss/feed-edit", { id: rssFeedEdit, ...b });
      else rssFeed = (await pa("rss/feed-add", b)).id;
    } catch (e) {
      $("rss-f-msg").textContent = e.msg || T("WebFeedNotSaved");
      return;
    }
    feedDlg.close();
    rssLoad();
  });

  // ---- Items
  async function rssLoadItems() {
    let m;
    try {
      m = await pa("rss/items" + (rssFeed ? "?feed=" + rssFeed : ""));
    } catch (e) {
      return;
    }
    rssItems = m.rows;
    rssItemSel = -1;
    const t = $("rss-items");
    t.textContent = "";
    const head = rssEl("tr");
    for (const c of m.columns) {
      const th = rssEl("th", "", c.title);
      th.style.width = c.width + "px";
      head.appendChild(th);
    }
    t.appendChild(rssEl("thead")).appendChild(head);
    const tb = t.appendChild(rssEl("tbody"));
    rssItems.slice(0, 2000).forEach((r, i) => {
      const tr = rssEl("tr", r.downloaded ? "done" : "");
      tr.dataset.i = i;
      for (const c of r.cells) tr.appendChild(rssEl("td", "", c));
      tb.appendChild(tr);
    });
    $("rss-item-dl").disabled = true;
  }
  function rssItemPick(tr) {
    for (const x of $("rss-items").querySelectorAll("tr.on")) x.classList.remove("on");
    tr.classList.add("on");
    rssItemSel = +tr.dataset.i;
    $("rss-item-dl").disabled = !rssItems[rssItemSel].can;
  }
  async function rssDownload() {
    const r = rssItems[rssItemSel];
    if (!r || !r.can) return;
    await pa("rss/download", { feed: r.feed, item: r.id }).catch(() => {});
    rssLoadItems();
  }
  $("rss-items").addEventListener("click", (ev) => {
    const tr = ev.target.closest("tbody tr");
    if (tr) rssItemPick(tr);
  });
  $("rss-items").addEventListener("dblclick", (ev) => {
    const tr = ev.target.closest("tbody tr");
    if (!tr) return;
    rssItemPick(tr);
    rssDownload();
  });
  $("rss-item-dl").addEventListener("click", rssDownload);

  // ---- Filters
  const RSS_TEXT = ["name", "pattern", "not", "save_in", "episodes", "label"];
  const RSS_CHECK = ["smart", "top_priority", "paused"];
  function rssRenderFilters() {
    const fs = rssModel.filters;
    if (!fs.some((f) => f.id === rssFilter)) rssFilter = fs.length ? fs[0].id : 0;
    rssList($("rss-filter-list"), fs.map((f) => [f.id, f.name, f.enabled]), rssFilter, true);
    // the feed and interval choices, the labels
    const feedSel = $("rss-x-feed");
    feedSel.textContent = "";
    for (const [id, name] of [[0, T("RssAllFeeds")], ...rssModel.feeds.map((f) => [f.id, f.name])]) feedSel.appendChild(new Option(name, id));
    const iv = $("rss-x-min_interval");
    if (!iv.options.length) for (const [s, name] of rssModel.intervals) iv.appendChild(new Option(name, s));
    const dl = $("rss-labels");
    dl.textContent = "";
    for (const l of rssModel.labels) dl.appendChild(new Option(l));
    rssShowFilter();
  }
  function rssShowFilter() {
    const f = rssModel.filters.find((x) => x.id === rssFilter);
    const fields = $("rss-fields");
    for (const e of fields.querySelectorAll("input, select, button")) e.disabled = !f;
    for (const id of ["rss-filter-remove", "rss-filter-up", "rss-filter-down"]) $(id).disabled = !f;
    const active = document.activeElement;
    for (const k of RSS_TEXT) {
      const e = $("rss-x-" + k);
      // a field being typed in keeps what is typed
      if (e !== active || !f) e.value = f ? f[k] : "";
    }
    for (const k of RSS_CHECK) $("rss-x-" + k).checked = !!(f && f[k]);
    $("rss-x-feed").value = f ? f.feed : 0;
    $("rss-x-min_interval").value = f ? f.min_interval : 0;
    $("rss-x-quality").textContent = f ? f.quality_text : T("RssQualityAll");
    rssPreview();
  }
  async function rssPreview() {
    const el = $("rss-preview");
    if (!rssFilter) {
      el.textContent = "";
      return;
    }
    let rows;
    try {
      rows = await pa("rss/preview?filter=" + rssFilter);
    } catch (e) {
      return;
    }
    rssList(el, rows.map(([title, feed], i) => [i, title, false, feed]), -1);
  }
  /// Sends the typed fields (after a pause, or at once before something else).
  async function rssFlush() {
    clearTimeout(rssEditTimer);
    rssEditTimer = 0;
    if (!rssFilter || !Object.keys(rssPending).length) return;
    const b = { id: rssFilter, ...rssPending };
    rssPending = {};
    await pa("rss/filter-edit", b).catch(() => {});
  }
  function rssEdit(k, v, now) {
    rssPending[k] = v;
    clearTimeout(rssEditTimer);
    rssEditTimer = setTimeout(async () => {
      await rssFlush();
      rssPreview();
    }, now ? 0 : 400);
    if (k === "name") {
      const row = $("rss-filter-list").querySelector(".rss-row.on button");
      if (row) row.textContent = v;
    }
  }
  $("rss-fields").addEventListener("input", (ev) => {
    const k = ev.target.id.replace("rss-x-", "");
    if (RSS_TEXT.includes(k)) rssEdit(k, ev.target.value);
  });
  $("rss-fields").addEventListener("change", (ev) => {
    const k = ev.target.id.replace("rss-x-", "");
    if (RSS_CHECK.includes(k)) rssEdit(k, ev.target.checked, true);
    else if (k === "feed" || k === "min_interval") rssEdit(k, +ev.target.value, true);
  });
  $("rss-x-quality").addEventListener("click", (ev) => {
    const f = rssModel.filters.find((x) => x.id === rssFilter);
    if (!f) return;
    const set = async (q) => {
      f.quality = q;
      await rssFlush();
      await pa("rss/filter-edit", { id: f.id, quality: q }).catch(() => {});
      rssLoad();
    };
    const r = ev.currentTarget.getBoundingClientRect();
    openMenu(
      [
        { label: T("RssQualityAll"), chk: f.quality === 0, run: () => set(0) },
        "-",
        ...rssModel.qualities.map(([bit, name]) => ({ label: name, chk: (f.quality & bit) !== 0, run: () => set(f.quality ^ bit) })),
      ],
      RTL ? r.right : r.left,
      r.bottom
    );
  });
  $("rss-filter-list").addEventListener("click", async (ev) => {
    const r = ev.target.closest(".rss-row");
    if (!r) return;
    const id = +r.dataset.key;
    await rssFlush();
    if (ev.target.type === "checkbox") {
      await pa("rss/filter-edit", { id, enabled: ev.target.checked }).catch(() => {});
      return;
    }
    rssFilter = id;
    for (const x of $("rss-filter-list").children) {
      x.classList.toggle("on", x === r);
      x.querySelector("button").setAttribute("aria-pressed", x === r);
    }
    rssShowFilter();
  });
  $("rss-filter-add").addEventListener("click", async () => {
    await rssFlush();
    let m;
    try {
      // bound to the feed picked on the left, as the Win32 dialog does
      m = await pa("rss/filter-add", { name: T("RssNewFilter"), feed: rssFeed });
    } catch (e) {
      return;
    }
    rssFilter = m.id;
    await rssLoad();
    $("rss-x-name").select();
  });
  for (const [id, cmd] of [["rss-filter-remove", "filter-remove"], ["rss-filter-up", "filter-up"], ["rss-filter-down", "filter-down"]]) {
    $(id).addEventListener("click", async () => {
      if (!rssFilter) return;
      await rssFlush();
      const fs = rssModel.filters;
      const at = fs.findIndex((f) => f.id === rssFilter);
      await pa("rss/" + cmd, { id: rssFilter }).catch(() => {});
      if (cmd === "filter-remove") rssFilter = (fs[at + 1] || fs[at - 1] || {}).id || 0;
      rssLoad();
    });
  }
  $("rss-browse").addEventListener("click", () => {
    const v = prompt(T("WebRssSaveIn"), $("rss-x-save_in").value);
    if (v === null) return;
    $("rss-x-save_in").value = v.trim();
    rssEdit("save_in", v.trim(), true);
  });

  // ---- History
  function rssRenderHistory() {
    const t = $("rss-history");
    t.textContent = "";
    const head = rssEl("tr");
    for (const h of ["ColName", "ColDate", "ColFeed"]) head.appendChild(rssEl("th", "", T(h)));
    t.appendChild(rssEl("thead")).appendChild(head);
    const tb = t.appendChild(rssEl("tbody"));
    for (const row of rssModel.history) {
      const tr = rssEl("tr");
      for (const c of row) tr.appendChild(rssEl("td", "", c));
      tb.appendChild(tr);
    }
  }
  $("rss-history-clear").addEventListener("click", async () => {
    await pa("rss/history-clear", {}).catch(() => {});
    rssLoad();
  });

  // ---- the torrent search (D41; pa/search, nox's webui/search.rs) ---------------------------
  // The user's Prowlarr or Jackett over Torznab: a query, a category and a source (all by
  // default), the per-source status lines and the merged results, sortable, added with a
  // double-click or Add. One search runs for the whole server; the tick's `search` version
  // says when to ask GET /pa/search again. Titles are the indexers' text: textContent only.
  // Manage Sources lists the sources (never their keys) with Add, Edit, Remove and Test.
  const findDlg = $("find");
  const srcDlg = $("find-sources");
  const srcEditDlg = $("find-edit");
  const FIND_COLS = [
    // [id, title key, cell, sort key, numeric, phone]
    ["name", "ColName", (r) => r.name, (r) => r.name.toLowerCase(), false, true],
    ["size", "ColSize", (r) => r.size_text, (r) => r.size ?? -1, true, true],
    ["seeders", "ColSeeds", (r) => (r.seeders == null ? "" : String(r.seeders)), (r) => r.seeders ?? -1, true, true],
    ["peers", "ColPeers", (r) => (r.peers == null ? "" : String(r.peers)), (r) => r.peers ?? -1, true, false],
    ["category", "SearchColCategory", (r) => r.category_text, (r) => r.category_text, false, false],
    ["age", "SearchColAge", (r) => r.age_text, (r) => -(r.published ?? -1e12), true, false],
    ["source", "SearchColSource", (r) => r.source_names.join(", "), (r) => r.source_names.join(", "), false, false],
  ];
  let findModel = null;
  let findVersion = 0;
  let findPick = ""; // the picked result's id
  let findSort = store.get("pa.findSort", ["seeders", true]); // [column, descending]
  let srcPick = -1; // the source picked in Manage Sources
  let srcEditing = -1; // the source the edit dialog edits, -1 = a new one

  /// The tick's version: an open search window follows it.
  function searchChanged(v) {
    if (v === findVersion) return;
    findVersion = v;
    if (findDlg.open) findLoad();
  }
  async function findLoad() {
    try {
      findModel = await pa("search");
    } catch (e) {
      return;
    }
    findRender();
    if (srcDlg.open) srcRender();
  }
  async function openFind() {
    if (findDlg.open || $("app").hidden) return;
    const typed = $("search").value.trim();
    if (typed && !$("find-q").value) $("find-q").value = typed;
    $("find-msg").textContent = "";
    showFindFrame();
    layerOpened(closeFind);
    await findLoad();
    $("find-q").focus();
  }
  function closeFind() {
    if (!findDlg.open) return;
    findDlg.close();
    if (document.activeElement === document.body) body.focus();
  }
  findDlg.addEventListener("close", () => layerClosed(closeFind));
  findDlg.addEventListener("cancel", (ev) => {
    ev.preventDefault();
    if (!srcDlg.open && !srcEditDlg.open && !fhDlg.open && !fsDlg.open) closeFind();
  });
  $("find-close").addEventListener("click", closeFind);
  $("tb-find").addEventListener("click", openFind);

  function findRender() {
    const m = findModel;
    // the category and source lists, keeping the choices
    const cat = $("find-cat");
    if (!cat.options.length) {
      cat.appendChild(new Option(T("SearchAllCategories"), ""));
      for (const [id, name] of m.main_categories) cat.appendChild(new Option(name, id));
    }
    const src = $("find-src");
    const was = src.value;
    src.textContent = "";
    src.appendChild(new Option(T("SearchAllSources"), ""));
    for (const s of m.sources) src.appendChild(new Option(s.enabled ? s.name : T("WebFeedDisabled", { name: s.name }), s.index));
    src.value = m.sources.some((s) => String(s.index) === was) ? was : "";
    $("find-stop").disabled = !m.running;
    const status = $("find-status");
    status.textContent = "";
    const lines = m.sources.length ? m.statuses.map((s) => s.text) : [T("SearchNoSources")];
    for (const l of lines) status.appendChild(rssEl("div", "", l));
    $("find-count").textContent = m.id ? T("SearchResultCount", { count: m.total }) : "";
    findRenderResults();
  }
  function findRenderResults() {
    const t = $("find-results");
    t.textContent = "";
    const head = rssEl("tr");
    for (const [id, key, , , , onPhone] of FIND_COLS) {
      const th = rssEl("th", "c-" + id + (onPhone ? "" : " opt"), T(key));
      th.dataset.col = id;
      if (findSort[0] === id) th.classList.add(findSort[1] ? "desc" : "asc");
      head.appendChild(th);
    }
    t.appendChild(rssEl("thead")).appendChild(head);
    const col = FIND_COLS.find((c) => c[0] === findSort[0]) || FIND_COLS[2];
    const key = col[3];
    const rows = findModel.results.slice();
    rows.sort((a, b) => {
      const x = key(a);
      const y = key(b);
      const c = col[4] ? x - y : String(x).localeCompare(String(y));
      return findSort[1] ? -c : c;
    });
    const tb = t.appendChild(rssEl("tbody"));
    for (const r of rows) {
      const tr = rssEl("tr", r.id === findPick ? "on" : "");
      tr.dataset.id = r.id;
      tr.title = r.name;
      for (const [id, , cell, , , onPhone] of FIND_COLS) tr.appendChild(rssEl("td", "c-" + id + (onPhone ? "" : " opt"), cell(r)));
      tb.appendChild(tr);
    }
    if (!rows.some((r) => r.id === findPick)) findPick = "";
    $("find-add").disabled = !findPick;
  }
  $("find-results").addEventListener("click", (ev) => {
    const th = ev.target.closest("th");
    if (th) {
      const col = FIND_COLS.find((c) => c[0] === th.dataset.col);
      findSort = [col[0], findSort[0] === col[0] ? !findSort[1] : col[4]];
      store.set("pa.findSort", findSort);
      findRenderResults();
      return;
    }
    const tr = ev.target.closest("tbody tr");
    if (!tr) return;
    findPick = tr.dataset.id;
    for (const x of $("find-results").querySelectorAll("tr.on")) x.classList.remove("on");
    tr.classList.add("on");
    $("find-add").disabled = false;
  });
  $("find-results").addEventListener("dblclick", (ev) => {
    const tr = ev.target.closest("tbody tr");
    if (!tr) return;
    findPick = tr.dataset.id;
    findAdd();
  });
  async function findAdd() {
    if (!findPick) return;
    const msg = $("find-msg");
    msg.textContent = "";
    try {
      const r = await pa("search/add", { id: findPick });
      msg.textContent = r.text;
    } catch (e) {
      msg.textContent = e.msg || "";
    }
  }
  $("find-add").addEventListener("click", findAdd);
  $("find-form").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const q = $("find-q").value.trim();
    if (!q) return;
    const b = { q };
    if ($("find-cat").value) b.categories = [+$("find-cat").value];
    if ($("find-src").value) b.sources = [+$("find-src").value];
    $("find-msg").textContent = "";
    findPick = "";
    try {
      await pa("search/start", b);
    } catch (e) {
      $("find-msg").textContent = e.msg || "";
    }
    findLoad();
  });
  $("find-stop").addEventListener("click", () => pa("search/stop", {}).then(findLoad, () => {}));

  // ---- Manage Sources
  function openSources() {
    srcPick = findModel && findModel.sources.length ? Math.max(0, Math.min(srcPick, findModel.sources.length - 1)) : -1;
    $("find-src-status").textContent = "";
    srcDlg.showModal();
    layerOpened(closeSources);
    srcRender();
    helperLoad();
  }
  function closeSources() {
    if (srcDlg.open) srcDlg.close();
  }
  srcDlg.addEventListener("close", () => layerClosed(closeSources));
  srcDlg.addEventListener("cancel", (ev) => {
    ev.preventDefault();
    if (!srcEditDlg.open && !fhDlg.open && !fsDlg.open) closeSources();
  });
  $("find-manage").addEventListener("click", () => findModel && openSources());
  $("find-src-close").addEventListener("click", closeSources);
  function srcRender() {
    const list = findModel.sources;
    if (srcPick >= list.length) srcPick = list.length - 1;
    rssList($("find-src-list"), list.map((s) => [s.index, s.name, s.enabled, s.url_redacted]), srcPick, true);
    const s = list[srcPick];
    for (const id of ["find-src-edit", "find-src-remove", "find-src-test"]) $(id).disabled = !s;
  }
  $("find-src-list").addEventListener("click", (ev) => {
    const r = ev.target.closest(".rss-row");
    if (!r) return;
    srcPick = +r.dataset.key;
    if (ev.target.type === "checkbox") {
      pa("search/source-edit", { index: srcPick, enabled: ev.target.checked }).then(findLoad, findLoad);
      return;
    }
    const s = findModel.sources[srcPick];
    $("find-src-status").textContent = s ? s.url_redacted : "";
    srcRender();
  });
  $("find-src-list").addEventListener("dblclick", (ev) => {
    if (ev.target.type !== "checkbox" && srcPick >= 0) srcEditOpen(srcPick);
  });
  $("find-src-add").addEventListener("click", () => srcEditOpen(-1));
  $("find-src-edit").addEventListener("click", () => srcPick >= 0 && srcEditOpen(srcPick));
  $("find-src-remove").addEventListener("click", async () => {
    const s = findModel.sources[srcPick];
    if (!s || !confirm(T("AskRemoveSource", { name: s.name }))) return;
    await pa("search/source-remove", { index: s.index }).catch(() => {});
    findLoad();
  });
  $("find-src-test").addEventListener("click", async () => {
    const s = findModel.sources[srcPick];
    if (!s) return;
    const st = $("find-src-status");
    st.textContent = T("SearchTesting", { source: s.name });
    try {
      st.textContent = (await pa("search/source-test", { index: s.index })).text;
    } catch (e) {
      st.textContent = e.msg || "";
    }
  });

  // the Add / Edit Search Source dialog: the key is never shown, empty keeps it; a new
  // source, a new URL or a new key take the current password (docs/WEBUI.md "Security")
  function srcEditOpen(index) {
    const s = index >= 0 ? findModel.sources[index] : null;
    srcEditing = s ? s.index : -1;
    $("find-edit-title").textContent = T(s ? "SearchEditSource" : "SearchAddSource");
    // set here, not in page.html: the page names no address (a test keeps it so)
    $("find-e-hint").textContent = T("SearchSourceUrlHint");
    $("find-e-name").value = s ? s.name : "";
    $("find-e-url").value = s ? s.url_redacted : "";
    $("find-e-key").value = "";
    $("find-e-key").placeholder = s && s.has_key ? T("SearchSourceKeyKept") : "";
    $("find-e-enabled").checked = s ? s.enabled : true;
    $("find-e-pass").value = "";
    $("find-e-msg").textContent = "";
    srcEditDlg.showModal();
    layerOpened(closeSrcEdit);
    $(s ? "find-e-name" : "find-e-url").focus();
  }
  function closeSrcEdit() {
    if (srcEditDlg.open) srcEditDlg.close();
    $("find-e-pass").value = "";
  }
  srcEditDlg.addEventListener("close", () => layerClosed(closeSrcEdit));
  $("find-e-cancel").addEventListener("click", closeSrcEdit);
  $("find-edit-form").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const url = $("find-e-url").value.trim();
    if (!url) {
      $("find-e-msg").textContent = T("SearchNoUrl");
      return;
    }
    const b = { name: $("find-e-name").value.trim(), enabled: $("find-e-enabled").checked };
    const old = srcEditing >= 0 ? findModel.sources.find((s) => s.index === srcEditing) : null;
    // the URL as shown has the key masked: unchanged, it is not sent
    if (!old || url !== old.url_redacted) b.url = url;
    const key = $("find-e-key").value.trim();
    if (key) b.key = key;
    const pass = $("find-e-pass").value;
    if (pass) b.password = pass;
    try {
      if (old) await pa("search/source-edit", { index: old.index, ...b });
      else srcPick = (await pa("search/source-add", b)).index;
    } catch (e) {
      $("find-e-msg").textContent = e.msg || "";
      return;
    }
    closeSrcEdit();
    findLoad();
  });

  // ---- the search helper (D51; pa/search/helper, nox's webui/helper.rs) -------------------
  // Jackett, downloaded from its own GitHub releases at the user's click and run on the
  // server's loopback while searching (hosted: the window's own helper). Each step is a task on
  // the server; the page follows it through GET pa/search/helper. The download takes the
  // current password. The helper's own page listens on the server alone: offered only to a
  // browser there (`local`), elsewhere a line says where it opens.
  const fhDlg = $("find-helper");
  const fsDlg = $("find-sites");
  let helperModel = null;
  let fhResolve = null; // the helper dialog's answer: true for OK, false for Cancel
  let fhSubmit = null; // its OK's check: an error text keeps it open
  let fhTask = 0; // the task its progress follows
  let fsResolve = null;

  async function helperLoad() {
    try {
      helperModel = await pa("search/helper");
    } catch (e) {
      helperModel = null;
    }
    helperRender();
  }
  function helperRender() {
    const m = helperModel;
    const on = !!(m && m.available);
    const installed = on && m.installed;
    $("fh-btns").hidden = !on;
    $("fh-get").hidden = installed;
    for (const id of ["fh-sites", "fh-update", "fh-remove"]) $(id).hidden = !installed;
    $("fh-page").hidden = !installed || !m.local;
    $("fh-note").hidden = !installed || m.local;
  }
  function helperStatus(text) {
    $("find-src-status").textContent = text || "";
  }

  /// The helper dialog as a question (`password`: with the password field and `submit`), a
  /// task's progress, a message, or the helper's page (`page`: its address and password).
  function fhOpen(o) {
    $("fh-title").textContent = o.title || "";
    $("fh-text").textContent = o.text || "";
    $("fh-text").hidden = !o.text;
    $("fh-bar").hidden = !o.progress;
    $("fh-bar").removeAttribute("value"); // moving until a size is known
    $("fh-prog").hidden = !o.progress;
    $("fh-prog").textContent = "";
    $("fh-page-box").hidden = !o.page;
    if (o.page) {
      $("fh-pass").textContent = o.page.password;
      $("fh-link").href = o.page.url;
    }
    $("fh-pass-line").hidden = !o.password;
    $("fh-pass-in").value = "";
    $("fh-msg").textContent = "";
    $("fh-ok").hidden = !!o.progress;
    $("fh-cancel").hidden = !o.progress && !o.password;
    fhSubmit = o.submit || null;
    if (!fhDlg.open) {
      fhDlg.showModal();
      layerOpened(fhCancel);
    }
    if (o.password) $("fh-pass-in").focus();
    return new Promise((res) => {
      fhResolve = res;
    });
  }
  function fhClose(answer) {
    if (fhDlg.open) fhDlg.close();
    $("fh-pass-in").value = "";
    const r = fhResolve;
    fhResolve = null;
    if (r) r(answer);
  }
  function fhCancel() {
    if (fhTask) pa("search/helper/cancel", { id: fhTask }).catch(() => {});
    fhTask = 0;
    fhClose(false);
  }
  fhDlg.addEventListener("close", () => {
    // the event comes a task late: a dialog shown again since (the question after the check's
    // progress, the download's progress after the question) is not the one that closed
    if (fhDlg.open) return;
    layerClosed(fhCancel);
    if (fhResolve) fhCancel(); // Escape
  });
  $("fh-cancel").addEventListener("click", fhCancel);
  $("fh-form").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    if (fhSubmit) {
      const msg = await fhSubmit($("fh-pass-in").value);
      if (msg) {
        $("fh-msg").textContent = msg;
        return;
      }
    }
    fhClose(true);
  });

  /// Starts the step `path` (or follows the task `started`) behind the progress dialog; the
  /// finished task, or null when it failed (its error shown) or was cancelled.
  async function helperRun(path, body, title, started) {
    let id = started || 0;
    if (!id) {
      try {
        id = (await pa("search/helper/" + path, body)).id;
      } catch (e) {
        helperStatus(e.msg || "");
        return null;
      }
    }
    fhTask = id;
    fhOpen({ title, progress: true });
    let done = null;
    while (fhDlg.open && fhTask === id) {
      await new Promise((r) => setTimeout(r, 400));
      let m;
      try {
        m = await pa("search/helper");
      } catch (e) {
        break;
      }
      helperModel = m;
      const t = m.task;
      if (!t || t.id !== id) break;
      if (t.total) {
        $("fh-bar").max = t.total;
        $("fh-bar").value = t.got;
      }
      $("fh-prog").textContent = t.progress_text;
      if (!t.running) {
        done = t;
        break;
      }
    }
    if (fhTask === id) {
      fhTask = 0;
      fhClose(!!done);
    }
    helperRender();
    if (!done || done.cancelled) return null;
    if (done.error) {
      await fhOpen({ title, text: done.error });
      return null;
    }
    return done;
  }

  /// Get (or Update): the newest release, the question with the password, the download; a
  /// first install goes on to the site picker.
  async function helperGet(update) {
    helperStatus("");
    const c = await helperRun("check", { update }, T("SearchHelperChecking"));
    if (!c) return;
    const title = T(update ? "SearchHelperUpdate" : "SearchHelperGet").replace(/(\.\.\.|…)$/, "");
    if (c.up_to_date) {
      await fhOpen({ title, text: c.text });
      return;
    }
    let id = 0;
    const ok = await fhOpen({
      title,
      text: c.question,
      password: true,
      submit: async (password) => {
        if (!password) return T("WebHelperNeedPassword");
        try {
          id = (await pa("search/helper/install", { version: c.version, password })).id;
          return null;
        } catch (e) {
          return e.msg || String(e.message || e);
        }
      },
    });
    if (!ok || !id) return;
    const t = await helperRun("", null, T("SearchHelperDownloading", { version: c.version }), id);
    findLoad();
    await helperLoad();
    if (!t) return;
    helperStatus(t.text);
    if (t.first) await helperSites();
  }

  /// Pick Sites: the helper's public sites (it is started first), the picker, the ticks applied.
  async function helperSites() {
    const t = await helperRun("sites", {}, T("SearchHelperStarting"));
    if (!t) return;
    const ticked = await sitesPick(t.sites || []);
    if (!ticked) return;
    const a = await helperRun("apply", { ticked }, T("SearchHelperSaving"));
    if (a) helperStatus(a.text);
    findLoad();
  }

  /// The site picker: nothing ticked but what was before; a site that needs FlareSolverr is
  /// greyed and cannot be ticked. The ticked ids on OK, null on Cancel.
  function sitesPick(list) {
    const t = $("fs-list");
    t.textContent = "";
    const head = rssEl("tr");
    for (const key of ["ColName", "SearchHelperColLanguage", "SearchHelperColType", "SearchHelperColNote"]) head.appendChild(rssEl("th", "", T(key)));
    t.appendChild(rssEl("thead")).appendChild(head);
    const tb = t.appendChild(rssEl("tbody"));
    for (const s of list) {
      const tr = rssEl("tr", s.needs_flaresolverr ? "fs-off" : "");
      const label = rssEl("label");
      const c = rssEl("input");
      c.type = "checkbox";
      c.value = s.id;
      c.checked = s.configured && !s.needs_flaresolverr;
      c.disabled = s.needs_flaresolverr;
      label.appendChild(c);
      label.appendChild(document.createTextNode(" " + s.name));
      tr.appendChild(rssEl("td")).appendChild(label);
      tr.appendChild(rssEl("td", "", s.language));
      tr.appendChild(rssEl("td", "", s.type));
      tr.appendChild(rssEl("td", "", s.needs_flaresolverr ? T("SearchHelperNeedsFlaresolverr") : ""));
      tb.appendChild(tr);
    }
    fsDlg.showModal();
    layerOpened(fsCancel);
    return new Promise((res) => {
      fsResolve = res;
    });
  }
  function fsClose(answer) {
    if (fsDlg.open) fsDlg.close();
    const r = fsResolve;
    fsResolve = null;
    if (r) r(answer);
  }
  function fsCancel() {
    fsClose(null);
  }
  fsDlg.addEventListener("close", () => {
    if (fsDlg.open) return; // a late event from an earlier opening (see fhDlg's)
    layerClosed(fsCancel);
    if (fsResolve) fsCancel();
  });
  $("fs-cancel").addEventListener("click", fsCancel);
  $("fs-form").addEventListener("submit", (ev) => {
    ev.preventDefault();
    fsClose([...$("fs-list").querySelectorAll("input:checked:not(:disabled)")].map((c) => c.value));
  });

  /// Open the Helper's Page: started first; its password, then a link (a tab opened only by
  /// the user's click, which no pop-up blocker stops).
  async function helperPage() {
    const t = await helperRun("page", {}, T("SearchHelperStarting"));
    if (!t || !t.url) return;
    if (navigator.clipboard) navigator.clipboard.writeText(t.password).catch(() => {});
    await fhOpen({ title: T("SearchHelperOpenPage"), text: T("WebHelperPagePassword"), page: { url: t.url, password: t.password } });
  }

  async function helperRemove() {
    if (!helperModel || !confirm(T("SearchHelperRemoveConfirm", { folder: helperModel.folder }))) return;
    try {
      helperStatus((await pa("search/helper/remove", {})).text);
    } catch (e) {
      helperStatus(e.msg || "");
    }
    await helperLoad();
    findLoad();
  }

  $("fh-get").addEventListener("click", () => helperGet(false));
  $("fh-update").addEventListener("click", () => helperGet(true));
  $("fh-sites").addEventListener("click", helperSites);
  $("fh-page").addEventListener("click", helperPage);
  $("fh-remove").addEventListener("click", helperRemove);

  // ---- Preferences (docs/WEBUI.md slice 6) -------------------------------------------------
  // The dialog is generated from GET pa/prefs: `pages` (the 2.2.1 tree, each page its groups of
  // items), `fields` (id -> label, type, value, default, range, options) and `advanced` (every
  // engine setting's id). A field needs no code here, only a place on a page. Edits are kept per
  // field; Apply and OK send only the changed ones (POST pa/prefs), Cancel discards them.
  const prefsDlg = $("prefs");
  let prefsModel = null;
  let prefsEdits = new Map(); // id -> the value to send
  let prefsRanges = new Map(); // id -> [min, max, scale] of the control that made the edit
  let prefsPageId = store.get("pa.prefsPage", "general");
  let advFilter = "";
  let advSel = null; // the selected Advanced row's id
  let adv = null; // the Advanced page's elements while it is shown
  let helpFocusId = null; // the field whose help the pane shows: the focused one (D55)
  let helpHoverId = null; // ... or the one under the mouse, while it is over a field
  let confirmDelete = true;

  function prefField(id) {
    return prefsModel.fields[id];
  }
  function prefValue(id) {
    return prefsEdits.has(id) ? prefsEdits.get(id) : prefField(id).value;
  }
  function prefSet(id, v) {
    const f = prefField(id);
    if (f.type === "password" ? v === "" : v === f.value) prefsEdits.delete(id);
    else prefsEdits.set(id, v);
  }
  function prefIsDefault(id) {
    return prefValue(id) === prefField(id).default;
  }
  function setPrefsMsg(text, bad) {
    const el = $("prefs-msg");
    el.textContent = text;
    el.classList.toggle("bad", !!bad);
  }

  async function openPrefs() {
    // (What's New draws its fields from the same model and edits)
    if (prefsDlg.open || $("whatsnew").open || $("app").hidden) return;
    let m;
    try {
      m = await pa("prefs");
    } catch (e) {
      return;
    }
    prefsModel = m;
    prefsEdits = new Map();
    prefsRanges = new Map();
    advSel = null;
    advFilter = "";
    setPrefsMsg("");
    buildPrefsTree();
    showPrefsPage(prefsPageId);
    showPrefsFrame();
    layerOpened(closePrefs);
    $("prefs-tree").querySelector(".on").focus();
  }
  function closePrefs() {
    if (prefsDlg.open) prefsDlg.close();
    prefsEdits = new Map();
    adv = null;
    if (document.activeElement === document.body) body.focus();
  }

  // the tree
  function buildPrefsTree() {
    const tree = $("prefs-tree");
    tree.textContent = "";
    for (const p of prefsModel.pages) {
      const it = document.createElement("div");
      it.className = "pt" + (p.under ? " sub" : "");
      it.setAttribute("role", "treeitem");
      it.tabIndex = -1;
      it.dataset.page = p.id;
      it.textContent = p.title;
      tree.appendChild(it);
    }
  }
  function markPrefsTree() {
    for (const it of $("prefs-tree").children) {
      const on = it.dataset.page === prefsPageId;
      it.classList.toggle("on", on);
      it.tabIndex = on ? 0 : -1;
      it.setAttribute("aria-selected", on);
    }
  }
  $("prefs-tree").addEventListener("click", (ev) => {
    const it = ev.target.closest(".pt");
    if (it) showPrefsPage(it.dataset.page);
  });
  $("prefs-tree").addEventListener("keydown", (ev) => {
    const pages = prefsModel.pages;
    const i = pages.findIndex((p) => p.id === prefsPageId);
    let j = i;
    if (ev.key === "ArrowDown") j = Math.min(pages.length - 1, i + 1);
    else if (ev.key === "ArrowUp") j = Math.max(0, i - 1);
    else if (ev.key === "Home") j = 0;
    else if (ev.key === "End") j = pages.length - 1;
    else return;
    ev.preventDefault();
    showPrefsPage(pages[j].id);
    $("prefs-tree").children[j].focus();
  });

  // a page, from its groups of items
  function showPrefsPage(id) {
    const page = prefsModel.pages.find((p) => p.id === id) || prefsModel.pages[0];
    prefsPageId = page.id;
    store.set("pa.prefsPage", page.id);
    markPrefsTree();
    const el = $("prefs-page");
    el.textContent = "";
    el.classList.toggle("adv", !!page.advanced);
    adv = null;
    helpFocusId = helpHoverId = null;
    showPrefsHelp();
    if (page.advanced) renderAdvanced(el);
    for (const g of page.groups) {
      const box = document.createElement(g.title ? "fieldset" : "div");
      box.className = "pg";
      if (g.title) {
        const lg = document.createElement("legend");
        lg.textContent = g.title;
        box.appendChild(lg);
      }
      for (const it of g.items) box.appendChild(renderItem(it));
      el.appendChild(box);
    }
    updateEnabled(el);
    // Transfer Cap (D108): its usage follows while the page is shown (after openPrefs shows the
    // dialog, hence the microtask)
    capPolls = 0;
    if (page.id === "transfer_cap") Promise.resolve().then(pollCapUsage);
  }
  function renderItem(it) {
    if (it.row) {
      const r = document.createElement("div");
      r.className = "pf-row";
      for (const sub of it.row) r.appendChild(renderItem(sub));
      return r;
    }
    if (it.note !== undefined) {
      const p = document.createElement("p");
      p.className = "pf-note";
      p.textContent = it.note;
      return p;
    }
    if (it.button) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = it.button;
      b.dataset.action = it.action;
      if (it.help) b.title = it.help;
      if (it.enabled_by) b.dataset.enabledBy = it.enabled_by;
      if (it.disabled_by) b.dataset.disabledBy = it.disabled_by;
      // Resume Anyway only while the transfer cap holds (D108)
      if (it.action === "cap_resume") b.disabled = !(capUsage && capUsage.stopped);
      return b;
    }
    if (it.usage) {
      // the transfer cap's usage lines and daily chart (D108), filled by pollCapUsage
      const box = document.createElement("div");
      box.className = "cap-usage";
      box.dataset.capUsage = "1";
      if (it.help) box.title = it.help;
      const lines = document.createElement("div");
      lines.className = "cap-lines";
      lines.setAttribute("aria-live", "polite");
      const chart = document.createElement("div");
      chart.className = "cap-chart";
      box.appendChild(lines);
      box.appendChild(chart);
      if (capUsage) drawCapUsage(box, capUsage);
      return box;
    }
    if (it.status) {
      // the fetched tracker list's (D66), block list's (D75) or country database's (D82) status
      // line, refreshed after Update Now and as its box and address change
      const p = document.createElement("p");
      p.className = "pf-note";
      p.dataset.status = it.status;
      p.setAttribute("aria-live", "polite");
      p.textContent = statusLine(it.status);
      return p;
    }
    if (it.local === "theme") {
      // the browser's own theme (D63): kept here, applied at once, never sent
      const l = document.createElement("label");
      l.className = "pf sel";
      const sp = document.createElement("span");
      sp.textContent = it.label;
      l.appendChild(sp);
      const inp = document.createElement("select");
      inp.appendChild(new Option(T("ThemeFollowServer"), ""));
      for (const [value, text] of prefField("webui.theme").options) inp.appendChild(new Option(text, value));
      inp.value = store.get("pa.theme", "");
      if (inp.value !== store.get("pa.theme", "")) inp.value = "";
      inp.addEventListener("change", () => setBrowserTheme(inp.value));
      if (it.help) inp.title = it.help;
      l.appendChild(inp);
      return l;
    }
    if (it.f && prefField(it.f).type === "schedule") return renderSchedule(it);
    const l = document.createElement("label");
    if (it.stub !== undefined) {
      // a placeholder until its feature exists, disabled as in the Win32 dialog
      const inp = document.createElement("input");
      inp.disabled = true;
      if (it.text !== undefined) {
        l.className = "pf txt";
        const sp = document.createElement("span");
        sp.textContent = it.stub;
        l.appendChild(sp);
        inp.type = "text";
        inp.value = it.text;
        l.appendChild(inp);
      } else {
        l.className = "pf chk";
        inp.type = "checkbox";
        inp.checked = !!it.on;
        l.appendChild(inp);
        l.appendChild(document.createTextNode(" " + it.stub));
      }
      return l;
    }
    const f = prefField(it.f);
    const v = prefValue(it.f);
    let inp;
    if (f.type === "bool") {
      l.className = "pf chk";
      inp = document.createElement("input");
      inp.type = "checkbox";
      inp.checked = !!v;
      // a box this session may not change (Run Program from another computer, D67)
      if (f.readonly) inp.dataset.fixed = "1";
      l.appendChild(inp);
      l.appendChild(document.createTextNode(" " + f.label));
    } else {
      l.className =
        "pf " + (it.choices ? "sel" : f.type === "int" ? "num" : f.type === "enum" || f.type === "choice" ? "sel" : "txt");
      if (f.label) {
        const sp = document.createElement("span");
        sp.textContent = f.label;
        l.appendChild(sp);
      }
      if (it.choices) {
        // a drop-down over a number: the transfer cap's limit type and period (D108)
        inp = document.createElement("select");
        for (const [value, text] of it.choices) inp.appendChild(new Option(text, value));
        inp.value = String(v);
      } else if (f.type === "enum") {
        inp = document.createElement("select");
        f.options.forEach((o, i) => {
          const op = document.createElement("option");
          op.value = i;
          op.textContent = o;
          inp.appendChild(op);
        });
        inp.value = v;
      } else if (f.type === "choice") {
        // options are [value, text]; the value is sent as it is (the language's code)
        inp = document.createElement("select");
        for (const [value, text] of f.options) inp.appendChild(new Option(text, value));
        inp.value = v;
      } else {
        inp = document.createElement("input");
        if (f.type === "int") {
          // kB/s on the page, bytes on the wire; a value that is not a whole kB shows rounded and
          // is kept unless the field is edited
          // the transfer cap's MiB (D108) in GB when it is a whole number of them, as
          // frontend::transfer_cap::amount_of shows it
          const scale = it.kb || (it.unit && v > 0 && v % 1024 === 0) ? 1024 : 1;
          const min = it.min !== undefined ? it.min : f.min;
          const max = it.max !== undefined ? it.max : f.max;
          inp.type = "number";
          inp.step = 1;
          inp.dataset.min = min;
          inp.dataset.max = max;
          setScale(inp, scale);
          inp.value = Math.trunc(v / scale);
        } else {
          inp.type = f.type === "password" || it.secret ? "password" : "text";
          inp.value = v;
          inp.autocomplete = f.type === "password" ? "new-password" : "off";
          if (f.type === "password") inp.placeholder = T("WebUnchanged");
        }
        if (f.readonly) inp.readOnly = true;
        // a line without a label of its own is named by the check box that switches it on
        const by = !f.label && it.enabled_by ? prefField(it.enabled_by.split(" ")[0]) : null;
        if (by && by.label) inp.setAttribute("aria-label", by.label);
      }
      if (f.type === "lines") {
        // several lines (the typed tracker list): one address per line, never wrapped
        inp = document.createElement("textarea");
        inp.rows = 6;
        inp.wrap = "off";
        inp.spellcheck = false;
        inp.autocomplete = "off";
        inp.value = v;
        l.classList.add("lines");
        // named by the check box that switches it on
        const by = it.enabled_by ? prefField(it.enabled_by.split(" ")[0]) : null;
        if (!f.label) inp.setAttribute("aria-label", (by && by.label) || it.f);
      }
      l.appendChild(inp);
      if (it.unit) {
        // the amount's MB / GB beside it (D108): the number shown stays, its unit changes
        const num = inp;
        const u = document.createElement("select");
        for (const [value, text] of it.unit) u.appendChild(new Option(text, value));
        u.value = num.dataset.scale === "1024" ? "1" : "0";
        if (f.label) u.setAttribute("aria-label", f.label);
        u.addEventListener("change", () => {
          setScale(num, u.value === "1" ? 1024 : 1);
          num.dispatchEvent(new Event("input", { bubbles: true }));
        });
        l.appendChild(u);
      }
    }
    if (it.indent) l.classList.add("indent");
    inp.dataset.id = it.f;
    if (inp.dataset.fixed) {
      inp.disabled = true;
      l.classList.add("disabled");
    }
    if (it.enabled_by) l.dataset.enabledBy = it.enabled_by;
    if (it.disabled_by) l.dataset.disabledBy = it.disabled_by;
    markHelp(l, it.f);
    if (f.help) inp.title = f.help;
    return l;
  }
  /// A number's unit on the page (kB, or the transfer cap's MB / GB): its bounds follow.
  function setScale(inp, scale) {
    inp.dataset.scale = scale;
    inp.min = Math.ceil(Number(inp.dataset.min) / scale);
    inp.max = Math.floor(Number(inp.dataset.max) / scale);
  }
  /// A control's value as the server takes it; an int that is not a whole number comes back as
  /// the text, for the range check to refuse.
  function readControl(inp) {
    const f = prefField(inp.dataset.id);
    if (f.type === "bool") return inp.checked;
    if (f.type === "enum") return Number(inp.value);
    if (f.type === "int") {
      const t = inp.value.trim();
      if (!/^-?\d+$/.test(t)) return t;
      return Number(t) * Number(inp.dataset.scale || 1);
    }
    return inp.value;
  }
  $("prefs-page").addEventListener("input", (ev) => {
    const inp = ev.target;
    if (!inp.dataset.id) return;
    inp.classList.remove("bad");
    prefSet(inp.dataset.id, readControl(inp));
    if (inp.dataset.min !== undefined) {
      prefsRanges.set(inp.dataset.id, [Number(inp.dataset.min), Number(inp.dataset.max), Number(inp.dataset.scale)]);
    }
    updateEnabled($("prefs-page"));
    showStatusLines();
  });
  /// A status line follows the page's box and address, applied or not, as `status_for` does:
  /// empty while the box is off, asking for the IP filter's address while that is empty, "not
  /// downloaded yet" for an address not applied; else the server's line, which is that of what
  /// is applied (empty while the box ticked here is not, until Apply). The country database's
  /// shows while its box is on and applied.
  function statusLine(which) {
    const text = prefsModel[which + "_status"] || "";
    if (which === "geoip") return prefsEdits.has("peers.resolve_country") ? "" : text;
    if (!prefValue(which + ".from_url")) return "";
    if (!String(prefValue(which + ".url")).trim()) return which === "ipfilter" ? T("IpFilterStatusNoUrl") : "";
    return prefsEdits.has(which + ".url") ? T("TrackersStatusNone") : text;
  }
  function showStatusLines() {
    for (const el of $("prefs-page").querySelectorAll("[data-status]")) el.textContent = statusLine(el.dataset.status);
  }
  /// "Move completed downloads to" and the like gate the controls under them, as in µTorrent
  /// (several space-separated ids: all must be on); a `disabled_by` box greys them while it is
  /// on (the IP filter's file while the list comes from an address, D75).
  function updateEnabled(root) {
    const ids = (s) => (s ? s.split(" ") : []);
    for (const l of root.querySelectorAll("[data-enabled-by],[data-disabled-by]")) {
      const on =
        ids(l.dataset.enabledBy).every((id) => !!prefValue(id)) && !ids(l.dataset.disabledBy).some((id) => !!prefValue(id));
      for (const c of l.querySelectorAll("input,select,button,textarea")) c.disabled = !on;
      if (l.tagName === "BUTTON") l.disabled = !on;
      l.classList.toggle("disabled", !on);
    }
  }

  // Help for the settings (D55): every field's help text comes with the model (`help`, in the
  // server's language). It is the title of the control and its label, and the pane under the
  // page shows the help of the field under the mouse, else of the focused one (on the Advanced
  // page, the selected row's); a tap focuses, so a phone needs nothing more. F1 shows the focused
  // field's help and opens its wiki page when the model gives one (`wiki`).
  function markHelp(el, id) {
    el.dataset.help = id;
    const help = prefField(id).help;
    if (help) el.title = help;
  }
  /// The field an element of the page belongs to, or null.
  function helpIdAt(el) {
    if (!el || !el.closest || !prefsModel) return null;
    const tr = el.closest("tr[data-id]");
    if (tr) return tr.dataset.id;
    if (adv && el.closest(".adv-edit")) return advSel;
    const h = el.closest("[data-help]");
    return h && prefField(h.dataset.help) ? h.dataset.help : null;
  }
  function showPrefsHelp() {
    const id = helpHoverId || helpFocusId || (adv && advSel);
    const f = id && prefsModel ? prefField(id) : null;
    const pane = $("prefs-help");
    const text = (f && f.help) || "";
    if (pane.textContent !== text) {
      pane.textContent = text;
      pane.tabIndex = text ? 0 : -1;
      pane.scrollTop = 0;
    }
  }
  // Keep the text in place while the user reads or scrolls the help pane.
  let helpSource = null;
  prefsDlg.addEventListener("focusin", (ev) => {
    if (ev.target === $("prefs-help")) return;
    helpSource = ev.target;
    helpFocusId = helpIdAt(ev.target);
    showPrefsHelp();
  });
  $("prefs-page").addEventListener("pointerover", (ev) => {
    if (ev.pointerType === "touch" || document.activeElement === $("prefs-help")) return;
    helpHoverId = helpIdAt(ev.target);
    showPrefsHelp();
  });
  $("prefs-page").addEventListener("pointerleave", () => {
    helpHoverId = null;
    if (document.activeElement !== $("prefs-help")) showPrefsHelp();
  });
  prefsDlg.addEventListener("keydown", (ev) => {
    if (ev.key !== "F1" || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    ev.preventDefault();
    if (document.activeElement === $("prefs-help")) {
      if (helpSource && helpSource.isConnected) helpSource.focus();
      return;
    }
    const id = helpIdAt(document.activeElement) || (adv && advSel) || null;
    helpFocusId = id;
    helpHoverId = null;
    showPrefsHelp();
    const f = id ? prefField(id) : null;
    if (f && f.wiki) window.open(f.wiki, "_blank", "noopener");
    else if (f && f.help) $("prefs-help").focus();
  });

  // The Scheduler table (frontend::scheduler): 7 days x 24 hours, one mode code per hour,
  // Monday 00:00 first. A click (or tap) moves a cell to the next mode, a drag paints that mode.
  const SCHED_DAYS = ["DayMon", "DayTue", "DayWed", "DayThu", "DayFri", "DaySat", "DaySun"].map((k) => T(k));
  const SCHED_MODES = { 0: T("SchedFullSpeed"), 2: T("SchedLimited"), 1: T("SchedTurnOff"), 3: T("SchedSeedingOnly") };
  const SCHED_NEXT = { 0: "2", 2: "1", 1: "3", 3: "0" };
  function renderSchedule(it) {
    const id = it.f;
    const box = document.createElement("div");
    box.className = "sched";
    if (it.enabled_by) box.dataset.enabledBy = it.enabled_by;
    markHelp(box, id);
    const grid = document.createElement("div");
    grid.className = "sched-grid";
    grid.appendChild(document.createElement("span"));
    for (let h = 0; h < 24; h++) {
      const s = document.createElement("span");
      s.className = "sched-h";
      s.textContent = h % 3 === 0 ? h : "";
      grid.appendChild(s);
    }
    const cells = [];
    const table = () => String(prefValue(id));
    for (let d = 0; d < 7; d++) {
      const s = document.createElement("span");
      s.className = "sched-d";
      s.textContent = SCHED_DAYS[d];
      grid.appendChild(s);
      for (let h = 0; h < 24; h++) {
        const c = document.createElement("button");
        c.type = "button";
        c.tabIndex = cells.length === 0 ? 0 : -1;
        c.className = "sched-c";
        c.dataset.i = d * 24 + h;
        grid.appendChild(c);
        cells.push(c);
      }
    }
    const info = document.createElement("div");
    info.className = "sched-info";
    const legend = document.createElement("div");
    legend.className = "sched-legend";
    for (const code of ["0", "2", "1", "3"]) {
      const s = document.createElement("span");
      const sw = document.createElement("i");
      sw.className = "m" + code;
      s.appendChild(sw);
      s.appendChild(document.createTextNode(SCHED_MODES[code]));
      legend.appendChild(s);
    }
    const paint = () => {
      const t = table();
      const two = (n) => String(n).padStart(2, "0");
      cells.forEach((c, i) => {
        if (c.className === "sched-c m" + t[i]) return;
        c.className = "sched-c m" + t[i];
        const h = i % 24;
        c.setAttribute("aria-label", T("SchedHover", {
          day: SCHED_DAYS[Math.floor(i / 24)], from: two(h), to: two((h + 1) % 24), mode: SCHED_MODES[t[i]],
        }));
      });
    };
    const describe = (i) => { info.textContent = cells[i].getAttribute("aria-label"); };
    const setCell = (i, code) => {
      const t = table();
      if (t[i] === code) return;
      prefSet(id, t.slice(0, i) + code + t.slice(i + 1));
      paint();
    };
    grid.addEventListener("focusin", (ev) => {
      const i = Number(ev.target.dataset.i);
      for (const cell of cells) cell.tabIndex = cell === ev.target ? 0 : -1;
      describe(i);
    });
    grid.addEventListener("keydown", (ev) => {
      const i = Number(ev.target.dataset.i);
      const step = RTL ? -1 : 1;
      const delta = { ArrowLeft: -step, ArrowRight: step, ArrowUp: -24, ArrowDown: 24,
        Home: -(i % 24), End: 23 - (i % 24) }[ev.key];
      if (delta === undefined) return;
      ev.preventDefault();
      // Horizontal movement stays within the current day, like the desktop grids.
      if (Math.abs(delta) === 1 && Math.floor(i / 24) !== Math.floor((i + delta) / 24)) return;
      cells[i + delta]?.focus();
    });
    // Pointer presses paint on down. Keyboard and assistive activation send a click alone.
    grid.addEventListener("click", (ev) => {
      if (ev.detail || !ev.target.matches(".sched-c:enabled")) return;
      const i = Number(ev.target.dataset.i);
      setCell(i, SCHED_NEXT[table()[i]]);
      describe(i);
    });
    let painting = null;
    let last = null; // the cell the drag last painted
    // every cell on the line from `last` to `i`, so a fast drag leaves no gaps
    const paintTo = (i) => {
      const d0 = Math.floor(last / 24), h0 = last % 24, d1 = Math.floor(i / 24), h1 = i % 24;
      const n = Math.max(Math.abs(d1 - d0), Math.abs(h1 - h0));
      for (let k = 1; k <= n; k++) {
        setCell(Math.round(d0 + ((d1 - d0) * k) / n) * 24 + Math.round(h0 + ((h1 - h0) * k) / n), painting);
      }
      last = i;
    };
    const cellAt = (ev) => {
      const el = document.elementFromPoint(ev.clientX, ev.clientY);
      return el && el.classList.contains("sched-c") && grid.contains(el) ? Number(el.dataset.i) : null;
    };
    grid.addEventListener("pointerdown", (ev) => {
      if (box.classList.contains("disabled") || ev.button !== 0) return;
      const i = cellAt(ev);
      if (i === null) return;
      ev.preventDefault();
      painting = SCHED_NEXT[table()[i]];
      last = i;
      setCell(i, painting);
      describe(i);
      grid.setPointerCapture(ev.pointerId);
    });
    grid.addEventListener("pointermove", (ev) => {
      const i = cellAt(ev);
      if (i === null) return;
      if (painting !== null) paintTo(i);
      describe(i);
    });
    const stop = () => (painting = null);
    grid.addEventListener("pointerup", stop);
    grid.addEventListener("pointercancel", stop);
    grid.addEventListener("pointerleave", () => painting === null && (info.textContent = ""));
    paint();
    box.appendChild(grid);
    box.appendChild(legend);
    box.appendChild(info);
    return box;
  }
  $("prefs-page").addEventListener("click", (ev) => {
    const b = ev.target.closest("button[data-action]");
    if (!b) return;
    if (b.dataset.action === "random_port") {
      // frontend::options::random_port's range
      const inp = $("prefs-page").querySelector('[data-id="listen_port"]');
      if (!inp) return;
      inp.value = 10000 + Math.floor(Math.random() * 50001);
      inp.dispatchEvent(new Event("input", { bubbles: true }));
    } else if (b.dataset.action === "update_trackers") {
      updateTrackers();
    } else if (b.dataset.action === "update_ipfilter") {
      updateIpFilter();
    } else if (b.dataset.action === "cap_reset") {
      // Reset History (D108): at once, after µTorrent's question
      if (!confirm(T("CapResetConfirm"))) return;
      capAction("session/usage/reset");
    } else if (b.dataset.action === "cap_resume") {
      capAction("session/cap/resume");
    }
  });

  // Preferences > Transfer Cap (D108): the usage lines and the chart of the last month, asked
  // every few seconds while the page is shown (GET pa/session/usage, which also asks the engine
  // for the history again); the buttons act at once, not on Apply.
  let capUsage = null;
  let capTimer = 0;
  let capPolls = 0;
  let capAsk = 0; // the latest request's number: an older answer is not drawn over a newer one
  async function pollCapUsage() {
    clearTimeout(capTimer);
    const shown = () => prefsDlg.open && prefsModel && prefsPageId === "transfer_cap";
    if (!shown()) return;
    const ask = ++capAsk;
    let u;
    try {
      u = await pa("session/usage");
    } catch (e) {
      // a failed read is tried again, not left until the page is opened again
      if (ask === capAsk && shown()) capTimer = setTimeout(pollCapUsage, 3000);
      return;
    }
    if (ask !== capAsk || !shown()) return;
    capUsage = u;
    const box = $("prefs-page").querySelector("[data-cap-usage]");
    if (box) drawCapUsage(box, u);
    const resume = $("prefs-page").querySelector('button[data-action="cap_resume"]');
    if (resume) resume.disabled = !u.stopped;
    // the first answer may come before the engine's history: the next one soon after
    clearTimeout(capTimer);
    capTimer = setTimeout(pollCapUsage, capPolls++ < 1 ? 700 : 3000);
  }
  async function capAction(path) {
    try {
      await pa(path, {});
    } catch (e) {
      setPrefsMsg(e.msg || T("WebPrefsNotApplied"), true);
      return;
    }
    capPolls = 0;
    clearTimeout(capTimer);
    capTimer = setTimeout(pollCapUsage, 300);
  }
  const SVG_NS = "http://www.w3.org/2000/svg";
  function svg(tag, attrs, parent) {
    const el = document.createElementNS(SVG_NS, tag);
    for (const k in attrs) el.setAttribute(k, attrs[k]);
    if (parent) parent.appendChild(el);
    return el;
  }
  /// The lines, then the chart (frontend::transfer_cap::chart): a bar a day, downloads under
  /// uploads; the cap's period shaded, its running total as a line against the dashed cap line.
  function drawCapUsage(box, u) {
    const lines = box.querySelector(".cap-lines");
    lines.textContent = "";
    for (const t of u.lines) {
      const p = document.createElement("div");
      p.textContent = t;
      lines.appendChild(p);
    }
    const holder = box.querySelector(".cap-chart");
    drawCapChart(holder, u.chart);
  }
  /// The chart alone, into `holder` (the Preferences page's and the Speed tab's).
  function drawCapChart(holder, chart) {
    holder.textContent = "";
    const u = { chart };
    const days = u.chart.days;
    if (!days.length) return;
    const BW = 12, H = 120, TOP = 6, FOOT = 16;
    const W = days.length * BW;
    const top = Math.max(1, u.chart.top);
    const y = (bytes) => TOP + (H - TOP) * (1 - bytes / top);
    const g = svg("svg", { viewBox: `0 0 ${W} ${H + FOOT}`, class: "cap-svg", role: "img", "aria-label": T("PrefCapHistory") }, holder);
    days.forEach((d, i) => {
      const x = i * BW;
      const day = svg("g", {}, g);
      svg("title", {}, day).textContent = d.tip;
      // the whole column, so the tip shows over an empty day too
      svg("rect", { x, y: 0, width: BW, height: H, class: d.in ? "cap-in" : "cap-out" }, day);
      const yDown = y(d.down);
      if (d.down > 0) svg("rect", { x: x + 2, y: yDown, width: BW - 4, height: H - yDown, class: "cap-down" }, day);
      const yUp = y(d.down + d.up);
      if (d.up > 0) svg("rect", { x: x + 2, y: yUp, width: BW - 4, height: yDown - yUp, class: "cap-up" }, day);
      // a date under the first day, every week and today (not today when a week's date is too
      // near); the ends kept inside the chart
      const last = i === days.length - 1;
      if ((i % 7 === 0 && days.length - 1 - i >= 4) || last) {
        const anchor = i === 0 ? "start" : last ? "end" : "middle";
        const tx = i === 0 ? x : last ? x + BW : x + BW / 2;
        const t = svg("text", { x: tx, y: H + FOOT - 4, class: "cap-date", "text-anchor": anchor }, g);
        t.textContent = d.date.slice(5);
      }
    });
    if (u.chart.limit > 0) {
      const ly = y(u.chart.limit);
      svg("line", { x1: 0, x2: W, y1: ly, y2: ly, class: "cap-limit" }, g);
      const pts = [];
      days.forEach((d, i) => d.in && pts.push(`${i * BW + BW / 2},${y(d.run)}`));
      if (pts.length) svg("polyline", { points: pts.join(" "), class: "cap-run" }, g);
    }
    svg("line", { x1: 0, x2: W, y1: H, y2: H, class: "cap-axis" }, g);
    // the legend
    const legend = document.createElement("div");
    legend.className = "cap-legend";
    const key = (cls, text) => {
      const s = document.createElement("span");
      const sw = document.createElement("i");
      sw.className = cls;
      s.appendChild(sw);
      s.appendChild(document.createTextNode(text));
      legend.appendChild(s);
    };
    key("cap-up", T("CapTypeUp"));
    key("cap-down", T("CapTypeDown"));
    if (u.chart.limit > 0) key("cap-limit", u.chart.limit_text);
    holder.appendChild(legend);
  }

  // Advanced > Trackers (D66): Update Now applies the dialog first (the address is only ever the
  // saved one: the command itself carries nothing), then the status line follows the fetch.
  let trackersPoll = 0;
  function showTrackersStatus(text) {
    prefsModel.trackers_status = text;
    showStatusLines();
  }
  async function updateTrackers() {
    if (!(await applyPrefs(false))) return; // the error shows at its field
    let r;
    try {
      r = await pa("prefs/trackers/update", {});
    } catch (e) {
      setPrefsMsg(e.msg || T("WebPrefsNotApplied"), true);
      return;
    }
    showTrackersStatus(r.status);
    // the fetch runs on the server; its answer shows here within a few seconds
    const poll = ++trackersPoll;
    for (let i = 0; i < 10; i++) {
      await new Promise((ok) => setTimeout(ok, i < 4 ? 1500 : 4000));
      if (poll !== trackersPoll || !prefsDlg.open || !prefsModel) return;
      try {
        r = await pa("prefs/trackers");
      } catch (e) {
        return;
      }
      if (poll !== trackersPoll || !prefsDlg.open) return;
      showTrackersStatus(r.status);
    }
  }

  // BitTorrent > IP Filter (D75): Update Now as the trackers' one, for the block list from an
  // address: the dialog applied first, then the status line follows the fetch.
  let ipFilterPoll = 0;
  function showIpFilterStatus(text) {
    prefsModel.ipfilter_status = text;
    showStatusLines();
  }
  async function updateIpFilter() {
    if (!(await applyPrefs(false))) return; // the error shows at its field
    let r;
    try {
      r = await pa("prefs/ipfilter/update", {});
    } catch (e) {
      setPrefsMsg(e.msg || T("WebPrefsNotApplied"), true);
      return;
    }
    showIpFilterStatus(r.status);
    // a block list is several megabytes: its answer shows here within a minute or so
    const poll = ++ipFilterPoll;
    for (let i = 0; i < 20; i++) {
      await new Promise((ok) => setTimeout(ok, i < 4 ? 1500 : 4000));
      if (poll !== ipFilterPoll || !prefsDlg.open || !prefsModel) return;
      try {
        r = await pa("prefs/ipfilter");
      } catch (e) {
        return;
      }
      if (poll !== ipFilterPoll || !prefsDlg.open) return;
      showIpFilterStatus(r.status);
    }
  }

  // the Advanced page: the full settings table, a filter, a value editor, Set / Reset
  function renderAdvanced(el) {
    const bar = document.createElement("div");
    bar.className = "adv-bar";
    const lab = document.createElement("label");
    lab.className = "pf txt";
    const sp = document.createElement("span");
    sp.textContent = T("PrefFilter");
    const filt = document.createElement("input");
    filt.type = "search";
    filt.id = "adv-filter";
    filt.autocomplete = "off";
    filt.value = advFilter;
    lab.appendChild(sp);
    lab.appendChild(filt);
    bar.appendChild(lab);
    el.appendChild(bar);

    const list = document.createElement("div");
    list.className = "adv-list";
    const table = document.createElement("table");
    table.className = "adv";
    const thead = document.createElement("thead");
    const hr = document.createElement("tr");
    for (const key of ["ColName", "ColValue"]) {
      const th = document.createElement("th");
      th.textContent = T(key);
      hr.appendChild(th);
    }
    thead.appendChild(hr);
    table.appendChild(thead);
    const tbody = document.createElement("tbody");
    table.appendChild(tbody);
    list.appendChild(table);
    el.appendChild(list);

    const ed = document.createElement("div");
    ed.className = "adv-edit";
    const vl = document.createElement("label");
    vl.htmlFor = "adv-value";
    vl.textContent = T("PrefValue");
    const value = document.createElement("input");
    value.type = "text";
    value.id = "adv-value";
    value.autocomplete = "off";
    const radios = document.createElement("span");
    radios.className = "radios";
    const mk = (text, val) => {
      const l = document.createElement("label");
      const r = document.createElement("input");
      r.type = "radio";
      r.name = "adv-bool";
      r.value = val;
      l.appendChild(r);
      l.appendChild(document.createTextNode(" " + text));
      radios.appendChild(l);
      return r;
    };
    const rTrue = mk(T("PrefTrue"), "true");
    const rFalse = mk(T("PrefFalse"), "false");
    const set = document.createElement("button");
    set.type = "button";
    set.textContent = T("PrefSet");
    const reset = document.createElement("button");
    reset.type = "button";
    reset.textContent = T("PrefReset");
    ed.append(vl, value, radios, set, reset);
    el.appendChild(ed);

    adv = { tbody, value, radios, rTrue, rFalse, set, reset };
    filt.addEventListener("input", () => {
      advFilter = filt.value.trim().toLowerCase();
      fillAdvanced();
    });
    tbody.addEventListener("keydown", (ev) => {
      const tr = ev.target;
      const next = { ArrowDown: tr.nextElementSibling, ArrowUp: tr.previousElementSibling,
        Home: tbody.firstElementChild, End: tbody.lastElementChild, Enter: tr, " ": tr }[ev.key];
      if (!next) return;
      ev.preventDefault();
      next.click();
      next.focus();
    });
    tbody.addEventListener("click", (ev) => {
      const tr = ev.target.closest("tr[data-id]");
      if (!tr) return;
      advSel = tr.dataset.id;
      for (const r of tbody.children) {
        r.classList.toggle("sel", r === tr);
        r.tabIndex = r === tr ? 0 : -1;
      }
      showAdvEditor();
    });
    tbody.addEventListener("dblclick", (ev) => {
      if (ev.target.closest("tr[data-id]")) adv.value.hidden ? adv.rTrue.focus() : adv.value.focus();
    });
    set.addEventListener("click", () => advSet(false));
    reset.addEventListener("click", () => advSet(true));
    fillAdvanced();
  }
  /// The rows matching the filter, sorted by name, changed values in bold (2.2.1's `*`).
  function fillAdvanced() {
    if (!adv) return;
    const { tbody } = adv;
    tbody.textContent = "";
    const ids = prefsModel.advanced.filter((id) => id.includes(advFilter)).sort();
    for (const id of ids) {
      const tr = document.createElement("tr");
      tr.dataset.id = id;
      if (!prefIsDefault(id)) tr.classList.add("changed");
      if (id === advSel) tr.classList.add("sel");
      const n = document.createElement("td");
      n.className = "n";
      n.textContent = id;
      const v = document.createElement("td");
      v.textContent = String(prefValue(id));
      tr.append(n, v);
      if (prefField(id).help) tr.title = prefField(id).help;
      tbody.appendChild(tr);
    }
    if (advSel && !ids.includes(advSel)) advSel = null;
    const entry = tbody.querySelector(".sel") || tbody.firstElementChild;
    if (entry) entry.tabIndex = 0;
    showAdvEditor();
  }
  /// The value field for the selected row: True / False for switches, a text field otherwise.
  function showAdvEditor() {
    if (!adv) return;
    const f = advSel ? prefField(advSel) : null;
    const isBool = !!f && f.type === "bool";
    adv.value.hidden = isBool;
    adv.radios.hidden = !isBool;
    adv.value.classList.remove("bad");
    if (f) {
      const v = prefValue(advSel);
      if (isBool) {
        adv.rTrue.checked = v === true;
        adv.rFalse.checked = v !== true;
      } else adv.value.value = String(v);
    } else adv.value.value = "";
    for (const c of [adv.value, adv.rTrue, adv.rFalse, adv.set, adv.reset]) c.disabled = !f;
    showPrefsHelp();
  }
  /// "Set" (or "Reset" to the default) for the selected row.
  function advSet(reset) {
    if (!adv || !advSel) return;
    const f = prefField(advSel);
    let v;
    if (reset) v = f.default;
    else if (f.type === "bool") v = adv.rTrue.checked;
    else {
      const t = adv.value.value;
      if (f.type === "int") {
        if (!/^-?\d+$/.test(t.trim()) || Number(t) < f.min || Number(t) > f.max) {
          adv.value.classList.add("bad");
          adv.value.focus();
          setPrefsMsg(advSel + ": please enter a number from " + f.min + " to " + f.max + ".", true);
          return;
        }
        v = Number(t);
      } else v = t;
    }
    prefSet(advSel, v);
    prefsRanges.set(advSel, [f.min, f.max, 1]);
    setPrefsMsg("");
    fillAdvanced();
  }

  // Apply / OK / Cancel and the errors
  /// The page of a field, for an error: the one that shows it, else Advanced.
  function pageOfPref(id) {
    const has = (items) => items.some((it) => it.f === id || (it.row && has(it.row)));
    const p = prefsModel.pages.find((p) => p.groups.some((g) => has(g.items)));
    if (p) return p.id;
    return prefsModel.advanced.includes(id) ? prefsModel.pages.find((p) => p.advanced).id : null;
  }
  function showPrefError(id, msg) {
    const pg = pageOfPref(id);
    if (pg) showPrefsPage(pg);
    const inp = $("prefs-page").querySelector('[data-id="' + id + '"]');
    if (inp) {
      inp.classList.add("bad");
      inp.focus();
    } else if (adv && prefsModel.advanced.includes(id)) {
      advSel = id;
      fillAdvanced();
      adv.value.classList.add("bad");
      const tr = adv.tbody.querySelector(".sel");
      if (tr) tr.scrollIntoView({ block: "nearest" });
    }
    setPrefsMsg(msg, true);
  }
  /// The Win32 dialog's range check on the fields edited here, before anything is sent.
  function validatePrefs() {
    for (const [id, v] of prefsEdits) {
      const f = prefField(id);
      if (f.type !== "int") continue;
      const [min, max, scale] = prefsRanges.get(id) || [f.min, f.max, 1];
      if (typeof v !== "number" || !Number.isInteger(v) || v < min || v > max) {
        return [id, T("PrefBadNumber", { min: Math.ceil(min / scale), max: Math.floor(max / scale) })];
      }
    }
    return null;
  }
  /// Sends the edits; resolves to whether everything is saved now (false: an error shows).
  async function applyPrefs(close) {
    const bad = validatePrefs();
    if (bad) {
      showPrefError(bad[0], bad[1]);
      return false;
    }
    // After a failure, an explicit OK also retries the saved choice. An empty
    // patch lets the server use its current choice if another client changed it.
    if (prefsEdits.size || (close && prefField("ui.language")?.retry)) {
      const edits = new Map(prefsEdits);
      const model = prefsModel;
      try {
        await pa("prefs", Object.fromEntries(edits));
      } catch (e) {
        // {"error": "<field>: <why>"} names the first bad field
        const m = /^([^\s:]+): ([\s\S]*)$/.exec(e.msg || "");
        if (m && prefField(m[1])) showPrefError(m[1], e.msg);
        else setPrefsMsg(e.msg || T("WebPrefsNotApplied"), true);
        return false;
      }
      // Don't close or redraw over edits made while the save was in flight.
      if (!prefsDlg.open || prefsModel !== model || prefsEdits.size !== edits.size ||
          [...edits].some(([key, value]) => prefsEdits.get(key) !== value)) return false;
      if (prefsEdits.has("ui.confirm_delete")) confirmDelete = !!prefsEdits.get("ui.confirm_delete");
      if (prefsEdits.has("webui.theme")) setServerTheme(prefsEdits.get("webui.theme"));
      // Leave the page usable while the server downloads the table.
      if (prefsEdits.has("ui.language")) close = true;
      prefsEdits = new Map();
      if (close) {
        closePrefs();
        return true;
      }
      // the composites (the port in listen_interfaces, the proxy type) read back exactly
      try {
        prefsModel = await pa("prefs");
      } catch (e) {
        /* the dialog keeps what it has */
      }
      showPrefsPage(prefsPageId);
      setPrefsMsg(T("WebApplied"));
      return true;
    }
    if (close) closePrefs();
    return true;
  }
  $("prefs-form").addEventListener("submit", (ev) => {
    ev.preventDefault();
    applyPrefs(true);
  });
  $("prefs-form").addEventListener("keydown", (ev) => {
    if (ev.key !== "Enter") return;
    if (ev.ctrlKey || ev.metaKey) {
      ev.preventDefault();
      applyPrefs(true);
      return;
    }
    const t = ev.target;
    if (t.id === "adv-value") {
      // Enter in the Advanced value field sets the value instead of closing
      ev.preventDefault();
      advSet(false);
    } else if (t.tagName === "INPUT" || t.tagName === "SELECT") {
      ev.preventDefault(); // Enter in a field applies nothing, as 2.2.1
    }
  });
  $("prefs-apply").addEventListener("click", () => applyPrefs(false));
  $("prefs-cancel").addEventListener("click", closePrefs);
  prefsDlg.addEventListener("close", () => layerClosed(closePrefs));
  prefsDlg.addEventListener("cancel", (ev) => {
    ev.preventDefault(); // Escape
    closePrefs();
  });
  $("tb-prefs").addEventListener("click", openPrefs);
  document.addEventListener("keydown", (ev) => {
    if (!(ev.ctrlKey || ev.metaKey) || ev.shiftKey || ev.altKey || ev.key.toLowerCase() !== "p") return;
    if ($("app").hidden || addDlg.open || batchDlg.open || $("props").open || $("whatsnew").open) return;
    ev.preventDefault();
    if (!prefsDlg.open) openPrefs();
  });

  // ---- Torrent Properties (frontend::properties) -------------------------------------------
  // The Win32 dialog's General tab on GET / POST pa/torrents/properties, opened from the
  // context menu and by double-clicking a torrent that is not finished. The fields come as text
  // (blank where the selected torrents differ), the check boxes as "on", "off" or "mixed". OK
  // sends only the fields that changed: what the others hold stays as it is on every torrent.
  const propsDlg = $("props");
  let props = null; // {sel, loaded, multi, canSeed, canSequential} while the dialog is open
  let propsBusy = false; // a GET or the OK's POST in flight

  const propsInputs = () => propsDlg.querySelectorAll("[data-f]");
  const propsField = (f) => propsDlg.querySelector('[data-f="' + f + '"]');
  function triOf(inp) {
    return inp.indeterminate ? "mixed" : inp.checked ? "on" : "off";
  }
  function setTri(inp, v) {
    inp.checked = v === "on";
    inp.indeterminate = v === "mixed";
    inp._tri = v;
  }
  /// The selection as the GET's query: the hashes, or with Ctrl+A the view's filter.
  function propsQuery(s) {
    if (!s.all) return "ids=" + s.ids.join(",");
    const q = new URLSearchParams({ all: "1", category: s.filter.category, search: s.filter.search });
    if (s.filter.label != null) q.set("label", s.filter.label);
    if (s.filter.tag != null) q.set("tag", s.filter.tag);
    return q.toString();
  }
  async function openProps(dblclick) {
    const s = selection();
    if (!s || propsBusy || propsDlg.open || $("app").hidden) return;
    propsBusy = true;
    let m;
    try {
      m = await pa("torrents/properties?" + propsQuery(s));
    } catch (e) {
      return; // shown by pa()
    } finally {
      propsBusy = false;
    }
    // the Win32 window opens a finished torrent's folder instead, which a browser cannot
    if (dblclick && m.finished) return;
    props = { sel: s, loaded: m.fields, multi: m.count > 1, canSeed: m.can_initial_seed, canSequential: m.can_sequential };
    $("props-title").textContent =
      m.count === 1 && m.name != null ? T("PropsTitle", { name: m.name }) : T("PropsTitleMany", { count: m.count });
    for (const inp of propsInputs()) {
      const v = m.fields[inp.dataset.f];
      if (inp.type === "checkbox") setTri(inp, v);
      else inp.value = v;
    }
    showPropsError(null, "");
    propsGrey();
    showPropsFrame();
    layerOpened(closeProps);
    const tr = $("props-trackers");
    tr.scrollTop = 0;
    if (phone) $("props-ok").focus(); // no keyboard popping up over the dialog
    else {
      tr.focus();
      tr.setSelectionRange(0, 0);
    }
  }
  function closeProps() {
    if (propsDlg.open) propsDlg.close();
    props = null;
    if (document.activeElement === document.body) body.focus();
  }
  /// The slot count and the goal's values are edited only while their override is not off,
  /// Initial Seeding only when every torrent is a seed, the download order only while some
  /// torrent is not finished (the Win32 dialog's greying).
  function propsGrey() {
    const on = (f) => triOf(propsField(f)) !== "off";
    const grey = (f, off) => {
      propsField(f).disabled = off;
      propsField(f).closest(".pf").classList.toggle("disabled", off);
    };
    grey("upload_slots", !on("override_slots"));
    grey("goal_ratio", !on("override_goal"));
    grey("goal_minutes", !on("override_goal"));
    grey("initial_seeding", !props.canSeed);
    grey("sequential", !props.canSequential);
    grey("first_last", !props.canSequential);
  }
  /// A validation error under its field, which takes the focus with the text selected (the
  /// tracker box selects the line named); without a field, above the buttons.
  function showPropsError(inp, text) {
    const el = $("props-err");
    for (const i of propsInputs()) i.classList.remove("bad");
    el.textContent = text;
    el.hidden = !text;
    if (!text) return;
    if (!inp) {
      propsDlg.querySelector(".props-btns").before(el);
      return;
    }
    (inp.closest(".pf") || inp).after(el);
    inp.classList.add("bad");
    inp.focus();
    const line = /^"(.*)" is not/.exec(text);
    const at = line ? inp.value.indexOf(line[1]) : -1;
    if (at >= 0) inp.setSelectionRange(at, at + line[1].length);
    else inp.select();
  }
  async function okProps() {
    if (!props || propsBusy) return;
    const fields = {};
    for (const inp of propsInputs()) {
      const v = inp.type === "checkbox" ? triOf(inp) : inp.value;
      if (v !== props.loaded[inp.dataset.f]) fields[inp.dataset.f] = v;
    }
    if (Object.keys(fields).length) {
      propsBusy = true;
      try {
        await pa("torrents/properties", { ...props.sel, fields });
      } catch (e) {
        // {"error": "<field>: <why>"} names the first bad field
        const m = /^([a-z_]+): ([\s\S]*)$/.exec(e.msg || "");
        if (m && propsField(m[1])) showPropsError(propsField(m[1]), m[2]);
        else showPropsError(null, e.msg || T("WebPropsNotSet"));
        return;
      } finally {
        propsBusy = false;
      }
    }
    closeProps();
  }
  propsDlg.addEventListener("click", (ev) => {
    const inp = ev.target;
    if (inp.type !== "checkbox" || !inp.dataset.f) return;
    // several torrents give the boxes a third state, cycled as BS_AUTO3STATE: off, on, mixed
    const next = { off: "on", on: props && props.multi ? "mixed" : "off", mixed: "off" };
    setTri(inp, next[inp._tri] || "on");
    propsGrey();
  });
  propsDlg.addEventListener("input", (ev) => {
    if (ev.target.classList.contains("bad")) showPropsError(null, "");
  });
  $("props-form").addEventListener("submit", (ev) => {
    ev.preventDefault(); // Enter in a number field: OK, the Win32 dialog's default button
    okProps();
  });
  $("props-form").addEventListener("keydown", (ev) => {
    // Enter is a new line in the tracker box; Ctrl+Enter is OK anywhere, Enter on a check box too
    if (ev.key !== "Enter" || !(ev.ctrlKey || ev.metaKey || ev.target.type === "checkbox")) return;
    ev.preventDefault();
    okProps();
  });
  $("props-cancel").addEventListener("click", closeProps);
  propsDlg.addEventListener("close", () => layerClosed(closeProps));
  propsDlg.addEventListener("cancel", (ev) => {
    ev.preventDefault(); // Escape
    closeProps();
  });
  body.addEventListener("dblclick", (ev) => {
    if (!phone && rowOf(ev.target)) openProps(true);
  });

  // ---- desktop dialog frames ------------------------------------------------------------
  function dialogFrame(dialog, minWidth, minHeight) {
    const title = $(dialog.getAttribute("aria-labelledby"));
    title.classList.add("dialog-title");
    dialog.classList.add("dialog-frame");
    let bounds;
    let gesture;

    function stop() {
      if (!gesture) return;
      const { handle, pointerId } = gesture;
      gesture = null;
      if (handle.hasPointerCapture(pointerId)) handle.releasePointerCapture(pointerId);
    }

    function reset() {
      stop();
      bounds = null;
      dialog.classList.remove("dialog-positioned");
      for (const prop of ["left", "top", "width", "height"]) {
        dialog.style.removeProperty("--dialog-" + prop);
      }
    }

    const gutter = 8;
    const clamp = (value, min, max) => Math.max(min, Math.min(value, max));
    function paint(left, top, width, height) {
      width = Math.min(width, innerWidth - 2 * gutter);
      height = Math.min(height, innerHeight - 2 * gutter);
      left = clamp(left, gutter, innerWidth - gutter - width);
      top = clamp(top, gutter, innerHeight - gutter - height);
      bounds = { left, top, width, height };
      for (const [prop, value] of Object.entries(bounds)) {
        dialog.style.setProperty("--dialog-" + prop, value + "px");
      }
      dialog.classList.add("dialog-positioned");
    }

    function bind(handle, edge) {
      handle.addEventListener("pointerdown", (ev) => {
        if (PHONE.matches || gesture || !ev.isPrimary || ev.button !== 0) return;
        ev.preventDefault();
        closeMenu();
        handle.setPointerCapture(ev.pointerId);
        gesture = {
          handle, pointerId: ev.pointerId, x: ev.clientX, y: ev.clientY,
          rect: dialog.getBoundingClientRect(),
        };
      });
      handle.addEventListener("pointermove", (ev) => {
        if (!gesture || ev.pointerId !== gesture.pointerId || gesture.handle !== handle) return;
        const { rect } = gesture;
        const dx = ev.clientX - gesture.x;
        const dy = ev.clientY - gesture.y;
        if (!edge) {
          paint(rect.left + dx, rect.top + dy, rect.width, rect.height);
          return;
        }
        let { left, top, right, bottom } = rect;
        const w = Math.min(minWidth, rect.width);
        const h = Math.min(minHeight, rect.height);
        if (edge.includes("w")) left = clamp(left + dx, gutter, right - w);
        if (edge.includes("e")) right = clamp(right + dx, left + w, innerWidth - gutter);
        if (edge.includes("n")) top = clamp(top + dy, gutter, bottom - h);
        if (edge.includes("s")) bottom = clamp(bottom + dy, top + h, innerHeight - gutter);
        paint(left, top, right - left, bottom - top);
      });
      for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
        handle.addEventListener(type, (ev) => {
          if (gesture && gesture.handle === handle && ev.pointerId === gesture.pointerId) stop();
        });
      }
    }

    bind(title, "");
    for (const edge of ["n", "s", "e", "w", "ne", "nw", "se", "sw"]) {
      const handle = document.createElement("span");
      handle.className = "dialog-edge";
      handle.dataset.edge = edge;
      handle.setAttribute("aria-hidden", "true");
      dialog.appendChild(handle);
      bind(handle, edge);
    }
    dialog.addEventListener("close", () => { if (!dialog.open) reset(); });
    PHONE.addEventListener("change", reset);
    window.addEventListener("resize", () => {
      stop();
      if (bounds && dialog.open && !PHONE.matches) {
        paint(bounds.left, bounds.top, bounds.width, bounds.height);
      }
    });
    return () => {
      if (!dialog.open) reset();
      dialog.showModal();
    };
  }
  const showAddFrame = dialogFrame(addDlg, 640, 340);
  const showBatchFrame = dialogFrame(batchDlg, 540, 340);
  const showPrefsFrame = dialogFrame(prefsDlg, 540, 320);
  const showPropsFrame = dialogFrame(propsDlg, 420, 300);
  const showRssFrame = dialogFrame(rssDlg, 740, 410);
  const showFindFrame = dialogFrame(findDlg, 620, 320);

  // ---- splitters -----------------------------------------------------------------------
  const saved = store.get("pa.layout", {});
  if (saved.tree) document.documentElement.style.setProperty("--tree-w", saved.tree + "px");
  if (saved.detail) document.documentElement.style.setProperty("--detail-h", saved.detail + "px");
  document.documentElement.style.setProperty("--row-h", ROW_H + "px");
  document.documentElement.style.setProperty("--phone-row-h", PHONE_ROW_H + "px");
  function splitter(el, vertical) {
    el.addEventListener("pointerdown", (ev) => {
      ev.preventDefault();
      el.setPointerCapture(ev.pointerId);
      el.classList.add("drag");
      document.body.classList.add(vertical ? "drag-v" : "drag-h");
      const main = $("main").getBoundingClientRect();
      const right = $("right").getBoundingClientRect();
      const move = (e) => {
        if (vertical) {
          const w = Math.max(0, Math.min(main.width - 120, RTL ? main.right - e.clientX : e.clientX - main.left));
          saved.tree = Math.round(w);
          document.documentElement.style.setProperty("--tree-w", saved.tree + "px");
        } else {
          const h = Math.max(0, Math.min(right.height - 60, right.bottom - e.clientY));
          saved.detail = Math.round(h);
          document.documentElement.style.setProperty("--detail-h", saved.detail + "px");
        }
      };
      const up = () => {
        el.removeEventListener("pointermove", move);
        el.removeEventListener("pointerup", up);
        el.removeEventListener("pointercancel", up);
        el.classList.remove("drag");
        document.body.classList.remove("drag-v", "drag-h");
        store.set("pa.layout", saved);
      };
      el.addEventListener("pointermove", move);
      el.addEventListener("pointerup", up);
      el.addEventListener("pointercancel", up);
    });
  }
  splitter($("split-v"), true);
  splitter($("split-h"), false);

  // ---- visibility: an idle client costs the server nothing -------------------------------
  document.addEventListener("visibilitychange", () => {
    hidden = document.hidden;
    if (hidden) {
      gate.hiddenSince = performance.now();
      send({ t: "idle" });
    } else {
      if (gate.hiddenSince) gate.hiddenSecs += (performance.now() - gate.hiddenSince) / 1000;
      gate.hiddenSince = 0;
      sentWindow = null;
      sendView();
      gateRender();
    }
  });

  // ---- login ---------------------------------------------------------------------------
  /// The session ended (it timed out, or a logout): the dialogs are siblings of #app and
  /// modal, so one left open would keep the login form inert. Each is closed, topmost first,
  /// with the page state its own Cancel resets, but without its requests to the server (the
  /// session is gone, and each 403 would come back here): a waiting magnet is not cancelled,
  /// the RSS edits not yet sent are dropped, the helper's task is left to the server. A
  /// .torrent file whose Add dialog was open goes back to the front of the queue, and the
  /// magnets are offered again after the login (the next socket's tick names them).
  function closeDialogsForLogin() {
    closeMenu();
    dismissBatchIssues();
    if (addState) {
      if (!addState.file.hash && !addState.draft) addQueue.unshift(addState.file);
      addState = null;
      $("add-files").textContent = "";
    }
    if (batchState) {
      // A login during submission may leave a partially accepted batch. Never
      // automatically retry it or queue files the user unchecked.
      const st = batchState;
      if (!st.previewed) {
        addQueue.unshift({ ...st.group, review: true });
      } else {
        const rows = st.submitting ? st.submitting.slice(st.sent).filter((r) => r.checked) : st.rows;
        // Recheck every hash on login before applying any saved choices.
        const drafts = new Map();
        for (const row of rows) {
          if (row.info) drafts.set(row.file, { hash: row.info.hash, checked: row.checked, overrides: row.overrides });
        }
        if (rows.length) {
          addQueue.unshift({ files: rows.map((r) => r.file), review: true, defaults: batchDefaults(), drafts, issues: st.issues });
        }
      }
      clearBatch();
    }
    for (let i = addQueue.length - 1; i >= 0; i--) if (addQueue[i].hash) addQueue.splice(i, 1);
    shownAdds.clear();
    addsVersion = 0; // so the next socket's first tick loads the waiting magnets again
    clearTimeout(rssEditTimer);
    rssEditTimer = 0;
    rssPending = {};
    fhTask = 0;
    fhClose(false);
    fsClose(null);
    $("find-e-pass").value = "";
    prefsEdits = new Map();
    adv = null;
    props = null;
    for (const d of [...document.querySelectorAll("dialog[open]")].reverse()) d.close();
  }
  function showLogin() {
    closing = true;
    clearTimeout(reconnectTimer);
    clearInterval(countdownTimer);
    if (ws) ws.close();
    ws = null;
    $("app").hidden = true;
    closeDialogsForLogin();
    // late answers of requests already out land here again: the focus stays where it is
    const shown = !$("login").hidden;
    $("login").hidden = false;
    if (!shown) $("login").elements.username.focus();
  }
  function showApp() {
    $("login").hidden = true;
    $("app").hidden = false;
    body.focus();
    connect();
    // .torrent files dropped or queued while the login was shown
    if (!addDlg.open) nextAdd();
  }
  $("login").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    gate.tLogin = performance.now();
    const f = new FormData(ev.target);
    const r = await fetch("api/v2/auth/login", { method: "POST", body: new URLSearchParams(f), credentials: "same-origin" });
    const text = await r.text();
    if (r.ok && text === "Ok.") {
      stage("login");
      $("login-error").textContent = "";
      ev.target.elements.password.value = "";
      showApp();
    } else $("login-error").textContent = r.status === 403 ? text : T("WebWrongLogin");
  });
  // ---- Why Suspicious? (D93): why the fake download check held or marked a torrent ----------
  // GET pa/suspicious gives the heading, the reasons, the note and the choices; a choice goes
  // back to POST pa/suspicious (Download Anyway asks first). The last choice is the cancel one.
  const susDlg = $("suspicious");
  let susHash = null;
  async function openSuspicious(hash, tries = 0) {
    if (susDlg.open || $("app").hidden) return;
    let r;
    try {
      r = await pa("suspicious?hash=" + encodeURIComponent(hash));
    } catch (e) {
      // hosted, the reasons come from the file list, which is on its way: asked again
      if (e && e.status === 503 && tries < 5) setTimeout(() => openSuspicious(hash, tries + 1), 400);
      return; // shown by pa()
    }
    susHash = hash;
    setText("suspicious-title", r.title);
    setText("suspicious-heading", r.heading);
    setText("suspicious-note", r.note);
    const list = $("suspicious-reasons");
    list.textContent = "";
    for (const reason of r.reasons || []) {
      const li = document.createElement("li");
      li.textContent = reason;
      list.appendChild(li);
    }
    // the files, those the reasons name first (marked ⚠), closed until asked for
    const files = $("suspicious-files");
    const fileList = $("suspicious-file-list");
    fileList.textContent = "";
    for (const line of (r.files || []).concat(r.files_more ? [r.files_more] : [])) {
      const li = document.createElement("li");
      li.textContent = line;
      fileList.appendChild(li);
    }
    setText("suspicious-files-label", r.files_label || "");
    files.open = false;
    files.hidden = !(r.files && r.files.length);
    const btns = $("suspicious-btns");
    btns.textContent = "";
    for (const [id, label] of r.choices) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      b.addEventListener("click", () => chooseSuspicious(id, r.confirm));
      btns.appendChild(b);
    }
    susDlg.showModal();
    layerOpened(closeSuspicious);
    if (btns.lastChild) btns.lastChild.focus();
  }
  async function chooseSuspicious(id, question) {
    const hash = susHash;
    if (id === "anyway" && !confirm(question)) return;
    closeSuspicious();
    if (id === "close" || !hash) return;
    try {
      await pa("suspicious", { hash, choice: id });
    } catch (e) {
      /* shown by pa() */
    }
  }
  function closeSuspicious() {
    if (susDlg.open) susDlg.close();
  }
  susDlg.addEventListener("close", () => layerClosed(closeSuspicious));
  // ---- Donate: the same choices as Help > Donate on the desktop ------
  const donateDlg = $("donate");
  function setDonationMethods(links) {
    const methods = $("donate-methods");
    methods.textContent = "";
    for (const [name, url] of links) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = name;
      button.addEventListener("click", () => openDonationLink(url));
      methods.append(button);
    }
  }
  function openDonate() {
    if (!hello || !hello.donate_url || donateDlg.open || $("app").hidden) return;
    setText("donate-text", T("DonateText"));
    donateDlg.showModal();
    layerOpened(closeDonate);
  }
  function closeDonate() {
    if (donateDlg.open) donateDlg.close();
  }
  donateDlg.addEventListener("close", () => layerClosed(closeDonate));
  function openDonationLink(url) {
    if (/^https:\/\//.test(url)) window.open(url, "_blank", "noopener,noreferrer");
    closeDonate();
  }
  $("donate-open").addEventListener("click", () => openDonationLink(hello && hello.donate_url));
  $("donate-close").addEventListener("click", closeDonate);
  $("tb-donate").addEventListener("click", openDonate);
  // ---- Copy Magnet Link and Export .torrent (D73), the torrent menu's items ----------------
  // GET pa/torrents/magnet gives the selection's links with their trackers (and with
  // trackers=0 only the hashes and names, which Export uses to resolve a Ctrl+A selection).
  const magnetsDlg = $("magnets");
  /// The links go to the clipboard. The write starts inside the menu's click, as browsers want
  /// (Safari refuses one after the fetch): a ClipboardItem whose text comes when the links do.
  /// Without a clipboard (plain HTTP on a LAN is no secure context) or when the browser
  /// refuses, a small dialog shows them selected, to copy by hand.
  function copyMagnets() {
    const s = selection();
    if (!s) return;
    const links = pa("torrents/magnet?" + propsQuery(s)).then((list) => list.map((m) => m.magnet).join("\n"));
    links.catch(() => {}); // shown by pa()
    const clip = window.isSecureContext ? navigator.clipboard : null;
    let copied;
    if (clip && clip.write && window.ClipboardItem) {
      const blob = links.then((text) => new Blob([text], { type: "text/plain" }));
      try {
        copied = clip.write([new ClipboardItem({ "text/plain": blob })]);
      } catch (e) {
        copied = Promise.reject(e);
      }
    } else if (clip && clip.writeText) copied = links.then((text) => clip.writeText(text));
    else copied = Promise.reject(new Error("no clipboard"));
    copied.catch(() =>
      links.then(
        (text) => {
          if (text) showMagnets(text);
        },
        () => {},
      ),
    );
  }
  function showMagnets(text) {
    if ($("app").hidden) return;
    const box = $("magnets-text");
    box.value = text;
    box.rows = Math.min(8, Math.max(3, text.split("\n").length * 2));
    if (!magnetsDlg.open) {
      magnetsDlg.showModal();
      layerOpened(closeMagnets);
    }
    box.focus();
    box.select();
    box.scrollTop = 0;
  }
  function closeMagnets() {
    if (magnetsDlg.open) magnetsDlg.close();
    body.focus();
  }
  magnetsDlg.addEventListener("close", () => layerClosed(closeMagnets));
  $("magnets-close").addEventListener("click", closeMagnets);
  // a click in the box selects all of it again, so a tap and Copy takes every link
  $("magnets-text").addEventListener("focus", (ev) => ev.target.select());

  /// Export .torrent: one download per torrent, the server's `.torrent` under the torrent's
  /// name, fetched and saved through a hidden link (so a magnet without its metadata gives a
  /// message, not a broken download), EXPORT_GAP ms apart so browsers take them all (Chrome
  /// asks once whether the page may save several files). At most EXPORT_MAX per click, the
  /// first ones by name; the status bar says when there were more.
  const EXPORT_MAX = 50;
  const EXPORT_GAP = 400;
  let exporting = false;
  async function exportTorrents() {
    const s = selection();
    if (!s || exporting) return;
    let list;
    try {
      list = await pa("torrents/magnet?" + propsQuery(s) + "&trackers=0");
    } catch (e) {
      return; // shown by pa()
    }
    exporting = true;
    try {
      for (let i = 0; i < list.length && i < EXPORT_MAX; i++) {
        if (i) await new Promise((r) => setTimeout(r, EXPORT_GAP));
        if (!(await exportOne(list[i]))) return; // the session ended
      }
      if (list.length > EXPORT_MAX) flash(T("ExportTooMany", { count: EXPORT_MAX, total: list.length }));
    } finally {
      exporting = false;
    }
  }
  /// One torrent's `.torrent`, saved; false when the session ended (the login shows).
  async function exportOne(t) {
    let r;
    try {
      r = await fetch("pa/torrents/export?id=" + encodeURIComponent(t.hash), { credentials: "same-origin" });
    } catch (e) {
      flash(T("CannotExport", { name: t.name }));
      return true;
    }
    if (r.status === 403) {
      showLogin();
      return false;
    }
    if (!r.ok) {
      let msg = "";
      try {
        msg = (await r.json()).error || "";
      } catch (e) {
        /* no body */
      }
      flash(T("CannotExport", { name: t.name }) + ": " + (msg || "HTTP " + r.status));
      return true;
    }
    const url = URL.createObjectURL(await r.blob());
    const a = document.createElement("a");
    a.href = url;
    a.download = downloadName(r.headers.get("content-disposition")) || "torrent.torrent";
    a.hidden = true;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
    return true;
  }
  /// The file name of a `Content-Disposition: attachment`: `filename*` (UTF-8), else
  /// `filename`.
  function downloadName(cd) {
    const ext = /filename\*=UTF-8''([^;\s]+)/i.exec(cd || "");
    if (ext) {
      try {
        return decodeURIComponent(ext[1]);
      } catch (e) {
        /* the plain one then */
      }
    }
    const plain = /filename=\x22([^\x22]*)\x22/i.exec(cd || ""); // (\x22: a quote)
    return plain ? plain[1] : "";
  }
  // ---- Statistics: the all-time and session totals, as the GUIs' Help > Statistics ----------
  // GET /pa/session/stats gives the rows as text in the server's language: {"h": heading} or
  // {"l": label, "v": value}. Their number and order never change, so the list is built once
  // and only the values change after that. Asked once a second while the dialog is open.
  const statsDlg = $("stats");
  let statsTimer = 0;
  let statsBusy = false;
  async function statsLoad() {
    if (statsBusy || hidden) return;
    statsBusy = true;
    try {
      const rows = (await pa("session/stats")).rows || [];
      if (!statsDlg.open) return;
      const box = $("stats-rows");
      if (box.children.length !== rows.length) {
        box.textContent = "";
        for (const row of rows) {
          const el = document.createElement(row.h === undefined ? "div" : "h3");
          if (row.h === undefined) el.append(document.createElement("span"), document.createElement("b"));
          box.append(el);
        }
      }
      rows.forEach((row, i) => {
        const el = box.children[i];
        if (row.h !== undefined) setTextIf(el, row.h);
        else {
          setTextIf(el.firstChild, row.l);
          setTextIf(el.lastChild, row.v);
        }
      });
    } catch (e) {
      // pa() said why in the status bar; a lost session shows the login
      if ($("app").hidden) closeStats();
    } finally {
      statsBusy = false;
    }
  }
  function openStats() {
    if (statsDlg.open || $("app").hidden) return;
    statsDlg.showModal();
    layerOpened(closeStats);
    statsLoad();
    statsTimer = setInterval(statsLoad, 1000);
  }
  function closeStats() {
    if (statsDlg.open) statsDlg.close();
  }
  statsDlg.addEventListener("close", () => {
    clearInterval(statsTimer);
    statsTimer = 0;
    layerClosed(closeStats);
  });
  $("stats-close").addEventListener("click", closeStats);
  $("tb-stats").addEventListener("click", openStats);
  // ---- What's New (D105): after an update the new features and their settings, a page at a
  // time, as the GUIs show them in the Setup Guide's window. The hello says when there is
  // something new (`whats_new`); GET pa/whats-new gives the pages (?all=1 every one, for the
  // toolbar's and the phone menu's What's New), GET pa/prefs their fields, drawn as Preferences
  // draws them. Finish sends the changed ones (POST pa/prefs); Finish or Skip tells the server
  // they were seen (POST pa/whats-new), so neither this page nor the windows on its settings
  // ask again.
  const wnDlg = $("whatsnew");
  let wnPages = [];
  let wnAt = 0;
  let wnBusy = false;
  async function openWhatsNew(all) {
    if (wnBusy || wnDlg.open || prefsDlg.open || $("app").hidden) return;
    wnBusy = true;
    let news, model;
    try {
      [news, model] = await Promise.all([pa("whats-new" + (all ? "?all=1" : "")), pa("prefs")]);
    } catch (e) {
      return;
    } finally {
      wnBusy = false;
    }
    // Preferences opened meanwhile: asked again at the next hello
    if (wnDlg.open || prefsDlg.open || $("app").hidden) return;
    if (!news.entries.length) return;
    prefsModel = model;
    prefsEdits = new Map();
    prefsRanges = new Map();
    wnPages = news.entries;
    setText("wn-head", news.title);
    // (set here: the page's own text cannot carry a bare "<")
    setText("wn-back", T("GuideBack"));
    setText("wn-next", T("GuideNext"));
    setWnMsg("");
    wnShow(0);
    wnDlg.showModal();
    layerOpened(wnLayerClose);
    $(wnPages.length > 1 ? "wn-next" : "wn-finish").focus();
  }
  function setWnMsg(text, bad) {
    const el = $("wn-msg");
    el.textContent = text;
    el.classList.toggle("bad", !!bad);
  }
  function wnShow(i) {
    wnAt = i;
    const e = wnPages[i];
    const n = wnPages.length;
    let step = T("WhatsNewVersion", { version: e.since });
    if (n > 1) step += " \u00b7 " + T("GuideStep", { step: i + 1, count: n });
    setText("wn-step", step);
    setText("wn-title", e.title);
    setText("wn-text", e.text);
    const box = $("wn-fields");
    box.textContent = "";
    for (const id of e.fields) {
      if (!prefField(id)) continue;
      box.appendChild(renderItem({ f: id }));
      const help = prefField(id).help;
      if (help) {
        const p = document.createElement("p");
        p.className = "pf-note";
        p.textContent = help;
        box.appendChild(p);
      }
    }
    $("wn-back").disabled = i === 0;
    $("wn-next").disabled = i + 1 === n;
  }
  $("wn-fields").addEventListener("input", (ev) => {
    const inp = ev.target;
    if (!inp.dataset.id) return;
    prefSet(inp.dataset.id, readControl(inp));
    updateEnabled($("wn-fields"));
  });
  function closeWhatsNew() {
    if (wnDlg.open) wnDlg.close();
  }
  /// The phone's Back: Skip, as Esc is (seen, so it does not come again).
  function wnLayerClose() {
    if (wnDlg.open) wnDone(false);
  }
  wnDlg.addEventListener("close", () => {
    prefsEdits = new Map();
    wnClosing = false;
    layerClosed(wnLayerClose);
    body.focus();
  });
  let wnClosing = false;
  /// Finish (`apply`) or Skip: the changed settings first; seen either way.
  async function wnDone(apply) {
    if (wnClosing) return;
    wnClosing = true;
    if (apply && prefsEdits.size) {
      try {
        await pa("prefs?confirm=0", Object.fromEntries(prefsEdits));
      } catch (e) {
        setWnMsg(e.msg || T("WebPrefsNotApplied"), true);
        wnClosing = false;
        return;
      }
    }
    try {
      await pa("whats-new", {});
    } catch (e) {
      /* asked again at the next start: nothing lost */
    }
    closeWhatsNew();
  }
  $("wn-back").addEventListener("click", () => wnShow(Math.max(0, wnAt - 1)));
  $("wn-next").addEventListener("click", () => wnShow(Math.min(wnPages.length - 1, wnAt + 1)));
  $("wn-finish").addEventListener("click", () => wnDone(true));
  $("wn-skip").addEventListener("click", () => wnDone(false));
  // Esc skips, as in the GUIs
  wnDlg.addEventListener("cancel", (ev) => {
    ev.preventDefault();
    wnDone(false);
  });
  $("tb-whatsnew").addEventListener("click", () => openWhatsNew(true));

  $("logout").addEventListener("click", () => {
    api("auth/logout", {}).then(showLogin, showLogin);
  });

  fetch("api/v2/app/version", { credentials: "same-origin" }).then(
    (r) => (r.ok ? showApp() : showLogin()),
    () => showLogin()
  );
})();
