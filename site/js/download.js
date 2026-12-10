// The Download page's chooser (download.html): a button per system, a card with that system's
// main file, and only that system's sections below. Without JavaScript the chooser stays hidden
// and the page lists every system in full; nothing is stored or sent. #windows, #linux or
// #macos in the address picks a system, as does a link to anything inside its section.
(function () {
  "use strict";
  var pick = document.getElementById("dl-pick");
  if (!pick || !pick.closest) return;

  var SYSTEMS = ["windows", "linux", "macos"];
  var state = null; // the chosen system, or null for all of them

  function detect() {
    var ua = navigator.userAgent || "";
    if (/Windows NT/.test(ua)) return "windows";
    // an iPad asking for the desktop site also says Macintosh
    if (/Macintosh|Mac OS X/.test(ua) && !(navigator.maxTouchPoints > 1)) return "macos";
    if (/Linux|X11/.test(ua) && !/Android|CrOS/.test(ua)) return "linux";
    return null;
  }

  // The system a #fragment points into, or undefined when it names nothing of one system's
  // (#headless, #checksums ...), which leaves the choice as it is.
  function fromHash() {
    var id = decodeURIComponent((location.hash || "").slice(1));
    var el = id ? document.getElementById(id) : null;
    if (!el) return undefined;
    if (SYSTEMS.indexOf(id) >= 0) return id;
    var section = el.closest("section.platform");
    return section && SYSTEMS.indexOf(section.id) >= 0 ? section.id : undefined;
  }

  function each(selector, fn) {
    var els = document.querySelectorAll(selector);
    for (var i = 0; i < els.length; i++) fn(els[i]);
  }

  function render() {
    each("#dl-pick [data-pick-sys]", function (b) {
      b.setAttribute("aria-pressed", String((b.getAttribute("data-pick-sys") || null) === state));
    });
    each("#dl-pick [data-for]", function (card) {
      card.hidden = card.getAttribute("data-for") !== state;
    });
    each("section.platform", function (s) {
      if (SYSTEMS.indexOf(s.id) >= 0) s.hidden = !!state && s.id !== state;
    });
    each(".which [data-sys]", function (li) {
      li.hidden = !!state && li.getAttribute("data-sys") !== state;
    });
  }

  // Linux: the AppImage for the visitor's processor, when the visitor is on Linux (a Mac's
  // browser also says "arm", for a download meant for another machine). Browsers that hide it
  // say x86_64, so ARM is believed only when the user agent or Chromium's client hints say so.
  function arch(name) {
    each("#dl-pick [data-arch]", function (el) {
      el.hidden = el.getAttribute("data-arch") !== name;
    });
  }
  function detectArch() {
    if (!pick.querySelector('[data-arch="aarch64"]') || !pick.querySelector('[data-arch="x86_64"]')) return;
    if (/aarch64|arm64|armv8/i.test(navigator.userAgent || "")) { arch("aarch64"); return; }
    var hints = navigator.userAgentData;
    if (hints && hints.getHighEntropyValues) {
      hints.getHighEntropyValues(["architecture"]).then(function (v) {
        if (v && v.architecture === "arm") arch("aarch64");
      }, function () {});
    }
  }

  pick.addEventListener("click", function (e) {
    var b = e.target.closest("[data-pick-sys]");
    if (!b) return;
    state = b.getAttribute("data-pick-sys") || null;
    // keeps the address in step with the choice, so it can be copied; adds no history entry
    if (window.history && history.replaceState) {
      history.replaceState(null, "", state ? "#" + state : location.pathname + location.search);
    }
    render();
  });

  // the browser scrolled to the #fragment before the sections above it were hidden
  function toTarget() {
    var id = decodeURIComponent((location.hash || "").slice(1));
    var el = id ? document.getElementById(id) : null;
    if (el && el.scrollIntoView) el.scrollIntoView();
  }

  window.addEventListener("hashchange", function () {
    var sys = fromHash();
    if (sys !== undefined && sys !== state) {
      state = sys;
      render();
      toTarget();
    }
  });

  var visitor = detect();
  var fromAddress = fromHash();
  state = fromAddress !== undefined ? fromAddress : visitor;
  if (visitor === "linux") detectArch();
  pick.hidden = false;
  render();
  if (location.hash) toTarget();
})();
