(function (root) {
  "use strict";

  var LABELS = {
    en: { btn: "Translate", loading: "Translating…", close: "Hide translation", err: "Translation failed" },
    tr: { btn: "Çevir", loading: "Çevriliyor…", close: "Çeviriyi gizle", err: "Çeviri başarısız" },
    "pt-BR": { btn: "Traduzir", loading: "Traduzindo…", close: "Ocultar tradução", err: "Falha ao traduzir" },
    es: { btn: "Traducir", loading: "Traduciendo…", close: "Ocultar traducción", err: "Error al traducir" },
    de: { btn: "Übersetzen", loading: "Übersetze…", close: "Übersetzung ausblenden", err: "Übersetzung fehlgeschlagen" },
    fr: { btn: "Traduire", loading: "Traduction…", close: "Masquer la traduction", err: "Échec de la traduction" },
    ar: { btn: "ترجمة", loading: "جارٍ الترجمة…", close: "إخفاء الترجمة", err: "فشلت الترجمة" },
    id: { btn: "Terjemahkan", loading: "Menerjemahkan…", close: "Sembunyikan terjemahan", err: "Terjemahan gagal" }
  };

  function L(key) {
    var lang = root.__WR_LANG || "en";
    var pack = LABELS[lang] || LABELS.en;
    return pack[key] || LABELS.en[key] || key;
  }

  function extractMessageText(bubble) {
    if (!bubble || !bubble.querySelector) return "";
    var span = bubble.querySelector(".copyable-text span.selectable-text, span.selectable-text");
    var raw = span ? span.textContent : "";
    return String(raw || "").trim();
  }

  var api = {
    LABELS: LABELS,
    L: L,
    extractMessageText: extractMessageText
  };

  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
    return;
  }

  if (root.location && root.location.origin !== "https://web.whatsapp.com") return;
  if (root.__rustappTranslateLoaded) return;
  root.__rustappTranslateLoaded = true;

  var cfg = root.__RUSTAPP_TRANSLATE || { enabled: true, targetLang: "auto" };

  function invokeTranslate(text) {
    var t = root.__TAURI__;
    if (!t || !t.core) return Promise.reject(new Error("IPC unavailable"));
    return t.core.invoke("translate_text", {
      text: text,
      targetLang: cfg.targetLang && cfg.targetLang !== "auto" ? cfg.targetLang : null
    });
  }

  var STYLE_ID = "__rustapp_translate_style";
  function ensureStyle() {
    if (document.getElementById(STYLE_ID)) return;
    var s = document.createElement("style");
    s.id = STYLE_ID;
    s.textContent =
      ".__ra-tr-btn{position:absolute;top:4px;inset-inline-end:6px;z-index:20;opacity:0;pointer-events:auto;" +
      "border:1px solid rgba(134,150,160,.35);border-radius:12px;background:rgba(24,28,32,.88);color:#e9edef;" +
      "font:500 11px/1 system-ui,sans-serif;padding:4px 8px;cursor:pointer;transition:opacity .12s ease;}" +
      "[data-id]:hover .__ra-tr-btn,.__ra-tr-btn:focus-visible{opacity:1;}" +
      ".__ra-tr-btn:hover{background:#21c063;color:#0a0a0a;border-color:#21c063;}" +
      ".__ra-tr-box{margin-top:6px;padding:6px 8px;border-radius:8px;background:rgba(33,192,99,.12);" +
      "border-inline-start:3px solid #21c063;font-size:13px;line-height:1.4;color:inherit;position:relative;}" +
      ".__ra-tr-meta{display:flex;align-items:center;justify-content:space-between;gap:8px;font-size:10px;opacity:.75;margin-bottom:3px;}" +
      ".__ra-tr-x{border:0;background:transparent;color:inherit;cursor:pointer;font-size:13px;line-height:1;padding:0 2px;}" +
      "#__ra_sel_tr{position:fixed;z-index:2147483645;display:none;background:#1f2428;color:#f1f5f9;" +
      "border:1px solid #21c06388;border-radius:16px;padding:5px 11px;font:500 12px/1.2 system-ui,sans-serif;" +
      "box-shadow:0 6px 20px rgba(0,0,0,.45);cursor:pointer;}" +
      "#__ra_sel_tr:hover{background:#21c063;color:#0a0a0a;}" +
      "#__ra_sel_pop{position:fixed;z-index:2147483646;display:none;max-width:340px;background:#1f2428;color:#f1f5f9;" +
      "border:1px solid #ffffff22;border-radius:10px;padding:10px 12px;font:13px/1.45 system-ui,sans-serif;" +
      "box-shadow:0 10px 30px rgba(0,0,0,.5);}";
    (document.head || document.documentElement).appendChild(s);
  }

  function showInlineResult(container, text, meta, isErr) {
    var existing = container.querySelector(".__ra-tr-box");
    if (existing) existing.remove();
    var box = document.createElement("div");
    box.className = "__ra-tr-box";
    if (isErr) box.style.borderInlineStartColor = "#ef4444";
    var top = document.createElement("div");
    top.className = "__ra-tr-meta";
    var tag = document.createElement("span");
    tag.textContent = meta;
    var x = document.createElement("button");
    x.type = "button";
    x.className = "__ra-tr-x";
    x.textContent = "×";
    x.title = L("close");
    x.setAttribute("aria-label", L("close"));
    x.onclick = function (e) { e.stopPropagation(); box.remove(); };
    top.append(tag, x);
    var body = document.createElement("div");
    body.textContent = text;
    box.append(top, body);
    container.appendChild(box);
  }

  function decorateBubble(msg) {
    if (!cfg.enabled || !msg || msg.dataset.raTrBound) return;
    var text = extractMessageText(msg);
    if (!text || text.length < 2) return;
    var host = msg.querySelector(".copyable-text") || msg;
    if (!host) return;
    msg.dataset.raTrBound = "1";
    if (getComputedStyle(host).position === "static") host.style.position = "relative";
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "__ra-tr-btn";
    btn.textContent = "🌐 " + L("btn");
    btn.title = L("btn");
    btn.addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      var currentText = extractMessageText(msg);
      if (!currentText) return;
      btn.disabled = true;
      btn.textContent = L("loading");
      invokeTranslate(currentText).then(function (res) {
        var meta = String(res.detected_lang || "auto").toUpperCase() + " → " + String(res.target_lang || "").toUpperCase();
        showInlineResult(host, res.translated, meta, false);
      }).catch(function (err) {
        showInlineResult(host, String(err || L("err")), L("err"), true);
      }).finally(function () {
        btn.disabled = false;
        btn.textContent = "🌐 " + L("btn");
      });
    });
    host.appendChild(btn);
  }

  function scanMessages() {
    if (!cfg.enabled) return;
    ensureStyle();
    var nodes = document.querySelectorAll("#main [data-id]");
    for (var i = 0; i < nodes.length; i++) decorateBubble(nodes[i]);
  }

  // Selection quick-translate pill
  var selBtn = null, selPop = null;
  function ensureSelectionUi() {
    ensureStyle();
    if (!selBtn) {
      selBtn = document.createElement("button");
      selBtn.id = "__ra_sel_tr";
      selBtn.type = "button";
      selBtn.textContent = "🌐 " + L("btn");
      (document.body || document.documentElement).appendChild(selBtn);
    }
    if (!selPop) {
      selPop = document.createElement("div");
      selPop.id = "__ra_sel_pop";
      (document.body || document.documentElement).appendChild(selPop);
    }
  }

  function hideSelectionUi() {
    if (selBtn) selBtn.style.display = "none";
    if (selPop) selPop.style.display = "none";
  }

  document.addEventListener("mouseup", function () {
    if (!cfg.enabled) return;
    setTimeout(function () {
      var sel = window.getSelection();
      var text = sel ? sel.toString().trim() : "";
      if (!text || text.length < 2 || !sel.rangeCount) {
        if (selBtn) selBtn.style.display = "none";
        return;
      }
      var main = document.getElementById("main");
      if (!main || !main.contains(sel.anchorNode)) return;
      ensureSelectionUi();
      var rect = sel.getRangeAt(0).getBoundingClientRect();
      selBtn.textContent = "🌐 " + L("btn");
      selBtn.style.left = Math.max(12, Math.min(rect.left, window.innerWidth - 130)) + "px";
      selBtn.style.top = Math.max(12, rect.top - 34) + "px";
      selBtn.style.display = "block";
      selBtn.onclick = function (e) {
        e.stopPropagation();
        selBtn.style.display = "none";
        selPop.textContent = L("loading");
        selPop.style.left = Math.max(12, Math.min(rect.left, window.innerWidth - 356)) + "px";
        selPop.style.top = Math.max(12, rect.bottom + 8) + "px";
        selPop.style.display = "block";
        invokeTranslate(text).then(function (res) {
          selPop.replaceChildren();
          var meta = document.createElement("div");
          meta.className = "__ra-tr-meta";
          var tag = document.createElement("span");
          tag.textContent = String(res.detected_lang || "auto").toUpperCase() + " → " + String(res.target_lang || "").toUpperCase();
          var x = document.createElement("button");
          x.type = "button";
          x.className = "__ra-tr-x";
          x.textContent = "×";
          x.onclick = hideSelectionUi;
          meta.append(tag, x);
          var out = document.createElement("div");
          out.textContent = res.translated;
          selPop.append(meta, out);
        }).catch(function (err) {
          selPop.textContent = String(err || L("err"));
        });
      };
    }, 30);
  });

  document.addEventListener("mousedown", function (e) {
    if (selBtn && e.target !== selBtn && selPop && !selPop.contains(e.target)) {
      hideSelectionUi();
    }
  });

  root.__rustappSetTranslate = function (next) {
    cfg = next || { enabled: true, targetLang: "auto" };
    if (!cfg.enabled) {
      hideSelectionUi();
      document.querySelectorAll(".__ra-tr-btn, .__ra-tr-box").forEach(function (el) { el.remove(); });
      document.querySelectorAll("[data-ra-tr-bound]").forEach(function (el) { delete el.dataset.raTrBound; });
    } else {
      scanMessages();
    }
  };

  var scanTimer = 0;
  function scheduleScan() {
    if (scanTimer) return;
    scanTimer = setTimeout(function () {
      scanTimer = 0;
      scanMessages();
    }, 350);
  }

  function start() {
    scanMessages();
    var obs = new MutationObserver(scheduleScan);
    obs.observe(document.documentElement, { childList: true, subtree: true });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start, { once: true });
  } else {
    start();
  }
})(typeof window !== "undefined" ? window : globalThis);
