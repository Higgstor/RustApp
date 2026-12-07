(function (root) {
  "use strict";

  var snippets = Array.isArray(root.__RUSTAPP_SNIPPETS) ? root.__RUSTAPP_SNIPPETS.slice() : [];

  function findTriggerToken(text) {
    if (!text) return null;
    var m = /(?:^|\s)(\/[^\s/]{1,40})$/.exec(text);
    return m ? m[1].toLowerCase() : null;
  }

  function matchSnippets(list, token) {
    if (!token || !Array.isArray(list)) return [];
    var low = token.toLowerCase();
    return list.filter(function (s) {
      return s && typeof s.trigger === "string" && s.trigger.toLowerCase().indexOf(low) === 0;
    });
  }

  function findExactSnippet(list, token) {
    if (!token || !Array.isArray(list)) return null;
    var low = token.toLowerCase();
    for (var i = 0; i < list.length; i++) {
      if (list[i] && typeof list[i].trigger === "string" && list[i].trigger.toLowerCase() === low) {
        return list[i];
      }
    }
    return null;
  }

  var api = {
    findTriggerToken: findTriggerToken,
    matchSnippets: matchSnippets,
    findExactSnippet: findExactSnippet
  };

  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
    return;
  }

  if (root.location && root.location.origin !== "https://web.whatsapp.com") return;
  if (root.__rustappSnippetsLoaded) return;
  root.__rustappSnippetsLoaded = true;

  root.__rustappSetSnippets = function (next) {
    snippets = Array.isArray(next) ? next.slice() : [];
    hidePopup();
  };

  var popupHost = null, popupBox = null, activeMatches = [], selectedIdx = 0, activeEl = null, activeToken = "";

  function ensurePopup() {
    if (popupHost) return;
    popupHost = document.createElement("div");
    popupHost.id = "__rustapp_snippets_host";
    var sr = popupHost.attachShadow({ mode: "open" });
    var style = document.createElement("style");
    style.textContent =
      ":host{all:initial;font:13px/1.35 -apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif;}" +
      ".box{position:fixed;z-index:2147483645;min-width:240px;max-width:420px;max-height:220px;overflow-y:auto;" +
      "background:#1f2428;color:#f1f5f9;border:1px solid #ffffff1f;border-radius:10px;" +
      "box-shadow:0 8px 28px rgba(0,0,0,.45);padding:4px;display:none;}" +
      ".box.open{display:block;}" +
      ".item{display:flex;align-items:baseline;gap:10px;width:100%;border:0;background:transparent;color:inherit;" +
      "padding:8px 10px;border-radius:7px;cursor:pointer;text-align:start;font:inherit;}" +
      ".item:hover,.item.sel{background:#21c0632e;}" +
      ".trig{font-weight:600;color:#25d366;flex:none;}" +
      ".prev{opacity:.8;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:1;min-width:0;}";
    popupBox = document.createElement("div");
    popupBox.className = "box";
    popupBox.setAttribute("role", "listbox");
    sr.append(style, popupBox);
    (document.body || document.documentElement).appendChild(popupHost);
  }

  function hidePopup() {
    activeMatches = [];
    activeToken = "";
    if (popupBox) popupBox.classList.remove("open");
  }

  function isComposer(el) {
    return !!(el && el.isContentEditable && el.closest && el.closest("#main footer"));
  }

  function getTextBeforeCaret(el) {
    var sel = window.getSelection();
    if (!sel || !sel.rangeCount) return "";
    var range = sel.getRangeAt(0);
    if (!el.contains(range.endContainer)) return "";
    var pre = range.cloneRange();
    pre.selectNodeContents(el);
    pre.setEnd(range.endContainer, range.endOffset);
    return pre.toString();
  }

  function replaceTokenBeforeCaret(el, token, replacement) {
    var sel = window.getSelection();
    if (!sel || !sel.rangeCount) return false;
    var range = sel.getRangeAt(0);
    if (range.endContainer.nodeType === 3) {
      var node = range.endContainer;
      var end = range.endOffset;
      var before = node.nodeValue.slice(0, end);
      if (before.toLowerCase().endsWith(token.toLowerCase())) {
        var r = document.createRange();
        r.setStart(node, end - token.length);
        r.setEnd(node, end);
        sel.removeAllRanges();
        sel.addRange(r);
        try {
          if (document.execCommand("insertText", false, replacement)) {
            return true;
          }
        } catch (e) {}
        r.deleteContents();
        r.insertNode(document.createTextNode(replacement));
        sel.collapseToEnd();
        el.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: replacement }));
        return true;
      }
    }
    return false;
  }

  function renderPopup(el, matches) {
    ensurePopup();
    activeMatches = matches.slice(0, 8);
    selectedIdx = 0;
    popupBox.replaceChildren();
    activeMatches.forEach(function (s, idx) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "item" + (idx === selectedIdx ? " sel" : "");
      btn.setAttribute("role", "option");
      var trig = document.createElement("span");
      trig.className = "trig";
      trig.textContent = s.trigger;
      var prev = document.createElement("span");
      prev.className = "prev";
      prev.textContent = s.text;
      btn.append(trig, prev);
      btn.addEventListener("mousedown", function (e) {
        e.preventDefault();
        replaceTokenBeforeCaret(el, activeToken, s.text);
        hidePopup();
      });
      popupBox.appendChild(btn);
    });
    var rect = el.getBoundingClientRect();
    popupBox.style.left = Math.max(12, Math.min(rect.left, window.innerWidth - 340)) + "px";
    popupBox.style.bottom = Math.max(16, window.innerHeight - rect.top + 8) + "px";
    popupBox.classList.add("open");
  }

  function syncSelection() {
    if (!popupBox) return;
    var items = popupBox.querySelectorAll(".item");
    items.forEach(function (item, idx) {
      item.classList.toggle("sel", idx === selectedIdx);
    });
  }

  document.addEventListener("input", function (e) {
    var el = e.target;
    if (!isComposer(el) || !snippets.length) {
      hidePopup();
      return;
    }
    activeEl = el;
    var before = getTextBeforeCaret(el);
    var token = findTriggerToken(before);
    if (!token) {
      hidePopup();
      return;
    }
    var matches = matchSnippets(snippets, token);
    if (!matches.length) {
      hidePopup();
      return;
    }
    activeToken = token;
    renderPopup(el, matches);
  }, true);

  document.addEventListener("keydown", function (e) {
    var el = e.target;
    if (!isComposer(el) || !snippets.length) return;
    var before = getTextBeforeCaret(el);
    var token = findTriggerToken(before);

    if (activeMatches.length && popupBox && popupBox.classList.contains("open")) {
      if (e.key === "Escape") {
        hidePopup();
        return;
      }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        e.stopPropagation();
        selectedIdx = (selectedIdx + (e.key === "ArrowDown" ? 1 : -1) + activeMatches.length) % activeMatches.length;
        syncSelection();
        return;
      }
      if (e.key === "Tab") {
        e.preventDefault();
        e.stopPropagation();
        var chosen = activeMatches[selectedIdx];
        if (chosen) replaceTokenBeforeCaret(el, activeToken, chosen.text);
        hidePopup();
        return;
      }
    }

    if (token && (e.key === " " || e.key === "Tab")) {
      var exact = findExactSnippet(snippets, token);
      if (exact) {
        e.preventDefault();
        e.stopPropagation();
        replaceTokenBeforeCaret(el, token, exact.text + (e.key === " " ? " " : ""));
        hidePopup();
      }
    }
  }, true);

  document.addEventListener("click", function (e) {
    if (popupHost && !popupHost.contains(e.target) && e.target !== activeEl) {
      hidePopup();
    }
  }, true);
})(typeof window !== "undefined" ? window : globalThis);
