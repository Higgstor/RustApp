(function (root) {
  "use strict";

  var SPEEDS = [1, 1.25, 1.5, 1.75, 2, 2.5];
  var STORAGE_KEY = "rustapp.voice.speed";

  var LABELS = {
    en: { speed: "Voice speed", download: "Download voice note", close: "Hide player bar" },
    tr: { speed: "Ses hızı", download: "Sesli mesajı indir", close: "Oynatıcıyı gizle" },
    "pt-BR": { speed: "Velocidade do áudio", download: "Baixar áudio", close: "Ocultar barra" },
    es: { speed: "Velocidad de voz", download: "Descargar nota de voz", close: "Ocultar barra" },
    de: { speed: "Sprachgeschwindigkeit", download: "Sprachnachricht herunterladen", close: "Leiste ausblenden" },
    fr: { speed: "Vitesse audio", download: "Télécharger le message vocal", close: "Masquer la barre" },
    ar: { speed: "سرعة الصوت", download: "تنزيل الرسالة الصوتية", close: "إخفاء الشريط" },
    id: { speed: "Kecepatan suara", download: "Unduh pesan suara", close: "Sembunyikan bilah" }
  };

  function L(key) {
    var lang = root.__WR_LANG || "en";
    var pack = LABELS[lang] || LABELS.en;
    return pack[key] || LABELS.en[key] || key;
  }

  function sanitizeSpeed(v) {
    var n = Number(v);
    return SPEEDS.indexOf(n) !== -1 ? n : 1;
  }

  function extensionForMime(mime) {
    var m = String(mime || "").toLowerCase();
    if (m.indexOf("mpeg") !== -1 || m.indexOf("mp3") !== -1) return "mp3";
    if (m.indexOf("mp4") !== -1 || m.indexOf("aac") !== -1 || m.indexOf("m4a") !== -1) return "m4a";
    if (m.indexOf("wav") !== -1) return "wav";
    if (m.indexOf("webm") !== -1) return "webm";
    return "ogg";
  }

  function voiceFilename(date, mime) {
    var d = date || new Date();
    function pad(n) { return n < 10 ? "0" + n : String(n); }
    var stamp = d.getFullYear() + pad(d.getMonth() + 1) + pad(d.getDate()) + "-" +
      pad(d.getHours()) + pad(d.getMinutes()) + pad(d.getSeconds());
    return "voice-" + stamp + "." + extensionForMime(mime);
  }

  var api = {
    SPEEDS: SPEEDS,
    LABELS: LABELS,
    sanitizeSpeed: sanitizeSpeed,
    extensionForMime: extensionForMime,
    voiceFilename: voiceFilename
  };

  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
    return;
  }

  if (root.location && root.location.origin !== "https://web.whatsapp.com") return;
  if (root.__rustappVoiceLoaded) return;
  root.__rustappVoiceLoaded = true;

  var preferredSpeed = 1;
  try {
    preferredSpeed = sanitizeSpeed(root.localStorage && root.localStorage.getItem(STORAGE_KEY));
  } catch (e) {}

  var blobMimes = new Map();
  var activeAudio = null;
  var barHost = null, barEl = null, speedBtns = [], dlBtn = null;

  // Track audio blob MIME types when WhatsApp creates object URLs.
  if (root.URL && typeof root.URL.createObjectURL === "function") {
    var origCreate = root.URL.createObjectURL.bind(root.URL);
    root.URL.createObjectURL = function (obj) {
      var url = origCreate(obj);
      try {
        if (obj && typeof obj.type === "string" && (obj.type.indexOf("audio/") === 0 || obj.type.indexOf("ogg") !== -1)) {
          blobMimes.set(url, obj.type);
          if (blobMimes.size > 120) {
            var first = blobMimes.keys().next().value;
            blobMimes.delete(first);
          }
        }
      } catch (e) {}
      return url;
    };
  }

  function isVoiceAudio(el) {
    if (!el || el.tagName !== "AUDIO") return false;
    var src = el.currentSrc || el.src || "";
    if (!src) return false;
    if (src.indexOf("blob:") === 0) return true;
    return !!blobMimes.has(src);
  }

  function downloadUrl(url) {
    if (!url) return;
    var a = document.createElement("a");
    a.href = url;
    a.download = voiceFilename(new Date(), blobMimes.get(url));
    a.style.display = "none";
    (document.body || document.documentElement).appendChild(a);
    a.click();
    setTimeout(function () { if (a.parentNode) a.parentNode.removeChild(a); }, 500);
  }

  function ensureBar() {
    if (barHost) return;
    barHost = document.createElement("div");
    barHost.id = "__rustapp_voice_host";
    var sr = barHost.attachShadow({ mode: "open" });
    var style = document.createElement("style");
    style.textContent =
      ":host{all:initial;font:12px/1.2 -apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif;}" +
      ".bar{position:fixed;inset-inline-end:16px;bottom:76px;z-index:2147483644;display:none;align-items:center;gap:4px;" +
      "padding:6px 10px;border-radius:20px;background:#1b1f23ee;color:#f1f5f9;border:1px solid #ffffff1e;" +
      "box-shadow:0 8px 24px rgba(0,0,0,.45);}" +
      ".bar.open{display:flex;}" +
      ".lbl{opacity:.75;margin-inline-end:4px;font-weight:500;}" +
      ".sp{border:0;border-radius:12px;padding:4px 7px;background:transparent;color:#cbd5e1;cursor:pointer;font:600 11px inherit;}" +
      ".sp:hover{background:#ffffff14;color:#fff;}" +
      ".sp.on{background:#21c063;color:#0a0a0a;}" +
      ".sep{width:1px;height:16px;background:#ffffff22;margin:0 4px;}" +
      ".dl{border:0;border-radius:12px;padding:4px 9px;background:#21c06326;color:#25d366;cursor:pointer;font:600 11px inherit;}" +
      ".dl:hover{background:#21c063;color:#0a0a0a;}" +
      ".x{border:0;background:transparent;color:#94a3b8;cursor:pointer;font-size:15px;line-height:1;padding:0 3px;}";

    barEl = document.createElement("div");
    barEl.className = "bar";
    var lbl = document.createElement("span");
    lbl.className = "lbl";
    lbl.textContent = "🎙";
    barEl.appendChild(lbl);

    speedBtns = SPEEDS.map(function (spd) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "sp" + (spd === preferredSpeed ? " on" : "");
      b.textContent = spd + "x";
      b.title = L("speed") + ": " + spd + "x";
      b.onclick = function () { setSpeed(spd); };
      barEl.appendChild(b);
      return { spd: spd, el: b };
    });

    var sep = document.createElement("span");
    sep.className = "sep";
    dlBtn = document.createElement("button");
    dlBtn.type = "button";
    dlBtn.className = "dl";
    dlBtn.textContent = "⬇ " + L("download");
    dlBtn.onclick = function () {
      if (activeAudio) downloadUrl(activeAudio.currentSrc || activeAudio.src);
    };

    var closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "x";
    closeBtn.textContent = "×";
    closeBtn.title = L("close");
    closeBtn.onclick = function () { barEl.classList.remove("open"); };

    barEl.append(sep, dlBtn, closeBtn);
    sr.append(style, barEl);
    (document.body || document.documentElement).appendChild(barHost);
  }

  function applySpeedTo(el) {
    if (!el) return;
    try {
      if (Math.abs(el.playbackRate - preferredSpeed) > 0.01) {
        el.playbackRate = preferredSpeed;
      }
    } catch (e) {}
  }

  function setSpeed(spd) {
    preferredSpeed = sanitizeSpeed(spd);
    try { if (root.localStorage) root.localStorage.setItem(STORAGE_KEY, String(preferredSpeed)); } catch (e) {}
    speedBtns.forEach(function (item) {
      item.el.classList.toggle("on", item.spd === preferredSpeed);
    });
    applySpeedTo(activeAudio);
  }

  function trackVoiceAudio(el) {
    if (!isVoiceAudio(el)) return;
    activeAudio = el;
    ensureBar();
    dlBtn.textContent = "⬇ " + L("download");
    barEl.classList.add("open");
    applySpeedTo(el);
    if (!el.__raVoiceWired) {
      el.__raVoiceWired = true;
      el.addEventListener("ratechange", function () {
        if (el === activeAudio && Math.abs(el.playbackRate - preferredSpeed) > 0.01) {
          // Allow WhatsApp's own 1/1.5/2 clicks to sync unless a custom speed (1.25/1.75/2.5) is active.
          if (preferredSpeed === 1.25 || preferredSpeed === 1.75 || preferredSpeed === 2.5) {
            el.playbackRate = preferredSpeed;
          }
        }
      });
    }
  }

  if (root.HTMLMediaElement && root.HTMLMediaElement.prototype) {
    var origPlay = root.HTMLMediaElement.prototype.play;
    root.HTMLMediaElement.prototype.play = function () {
      try { trackVoiceAudio(this); } catch (e) {}
      return origPlay.apply(this, arguments);
    };
  }

  document.addEventListener("play", function (e) {
    try { trackVoiceAudio(e.target); } catch (err) {}
  }, true);
})(typeof window !== "undefined" ? window : globalThis);
