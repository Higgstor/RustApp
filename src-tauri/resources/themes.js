(function (root) {
  "use strict";

  var THEMES = {
    default: null,
    oled: {
      dark: true,
      bg: "#000000",
      panel: "#050505",
      header: "#0a0a0a",
      chatBg: "#000000",
      incoming: "#121212",
      outgoing: "#003d2e",
      input: "#141414",
      hover: "#161616",
      border: "#1c1c1c",
      fg: "#f5f5f5",
      dim: "#8e969a",
      accent: "#00c896"
    },
    midnight: {
      dark: true,
      bg: "#0b1120",
      panel: "#0f172a",
      header: "#131c31",
      chatBg: "#090f1d",
      incoming: "#1e293b",
      outgoing: "#1e3a5f",
      input: "#1a2438",
      hover: "#1e293b",
      border: "#233047",
      fg: "#f1f5f9",
      dim: "#94a3b8",
      accent: "#38bdf8"
    },
    nord: {
      dark: true,
      bg: "#2e3440",
      panel: "#353c4a",
      header: "#3b4252",
      chatBg: "#282e39",
      incoming: "#3b4252",
      outgoing: "#434c5e",
      input: "#434c5e",
      hover: "#434c5e",
      border: "#4c566a",
      fg: "#eceff4",
      dim: "#aeb7c6",
      accent: "#88c0d0"
    },
    dracula: {
      dark: true,
      bg: "#21222c",
      panel: "#282a36",
      header: "#2f3140",
      chatBg: "#1e1f29",
      incoming: "#343746",
      outgoing: "#44475a",
      input: "#343746",
      hover: "#3a3d4d",
      border: "#44475a",
      fg: "#f8f8f2",
      dim: "#9ea4c4",
      accent: "#bd93f9"
    },
    forest: {
      dark: true,
      bg: "#0b1914",
      panel: "#10241d",
      header: "#142d24",
      chatBg: "#091511",
      incoming: "#17352a",
      outgoing: "#1b4d3e",
      input: "#163228",
      hover: "#1a3b2f",
      border: "#21483a",
      fg: "#ecfdf5",
      dim: "#86b5a2",
      accent: "#34d399"
    },
    sunset: {
      dark: true,
      bg: "#1a1116",
      panel: "#23161d",
      header: "#2c1b24",
      chatBg: "#160e13",
      incoming: "#35202b",
      outgoing: "#5b2736",
      input: "#331e29",
      hover: "#3c2430",
      border: "#4a2a39",
      fg: "#fff1f2",
      dim: "#c49aa6",
      accent: "#fb923c"
    },
    espresso: {
      dark: true,
      bg: "#191310",
      panel: "#231b17",
      header: "#2c221d",
      chatBg: "#15100d",
      incoming: "#332822",
      outgoing: "#4f392c",
      input: "#30251f",
      hover: "#3b2e27",
      border: "#47372e",
      fg: "#faf5f0",
      dim: "#b8a395",
      accent: "#d4a373"
    },
    "soft-light": {
      dark: false,
      bg: "#f7f5ef",
      panel: "#efece4",
      header: "#e8e4da",
      chatBg: "#f3f0e8",
      incoming: "#ffffff",
      outgoing: "#dcf2e3",
      input: "#ffffff",
      hover: "#e5e0d5",
      border: "#ddd7ca",
      fg: "#1f2937",
      dim: "#6b7280",
      accent: "#1daa61"
    },
    oceanic: {
      dark: true,
      bg: "#081920",
      panel: "#0c232c",
      header: "#102e3a",
      chatBg: "#07151b",
      incoming: "#133644",
      outgoing: "#154f5e",
      input: "#123340",
      hover: "#163d4d",
      border: "#1b495b",
      fg: "#ecfeff",
      dim: "#89b7c2",
      accent: "#2dd4bf"
    }
  };

  function buildThemeCss(themeId, compact) {
    var parts = [];
    var p = THEMES[themeId];
    if (p) {
      parts.push(
        ":root, body, .dark, .web {" +
        "color-scheme: " + (p.dark ? "dark" : "light") + " !important;" +
        "--app-background: " + p.bg + " !important;" +
        "--app-background-deeper: " + p.bg + " !important;" +
        "--background-default: " + p.panel + " !important;" +
        "--background-default-hover: " + p.hover + " !important;" +
        "--background-default-active: " + p.hover + " !important;" +
        "--panel-background: " + p.panel + " !important;" +
        "--panel-background-deeper: " + p.bg + " !important;" +
        "--panel-background-lighter: " + p.header + " !important;" +
        "--panel-header-background: " + p.header + " !important;" +
        "--conversation-panel-background: " + p.chatBg + " !important;" +
        "--intro-background: " + p.chatBg + " !important;" +
        "--startup-background: " + p.bg + " !important;" +
        "--incoming-background: " + p.incoming + " !important;" +
        "--incoming-background-deeper: " + p.panel + " !important;" +
        "--outgoing-background: " + p.outgoing + " !important;" +
        "--outgoing-background-deeper: " + p.header + " !important;" +
        "--compose-panel-background: " + p.header + " !important;" +
        "--compose-input-background: " + p.input + " !important;" +
        "--rich-text-panel-background: " + p.header + " !important;" +
        "--search-container-background: " + p.panel + " !important;" +
        "--search-input-background: " + p.input + " !important;" +
        "--drawer-background: " + p.panel + " !important;" +
        "--drawer-section-background: " + p.panel + " !important;" +
        "--dropdown-background: " + p.header + " !important;" +
        "--dropdown-background-hover: " + p.hover + " !important;" +
        "--modal-background: " + p.panel + " !important;" +
        "--border-list: " + p.border + " !important;" +
        "--border-panel: " + p.border + " !important;" +
        "--border-strong: " + p.border + " !important;" +
        "--primary: " + p.fg + " !important;" +
        "--primary-strong: " + p.fg + " !important;" +
        "--primary-title: " + p.fg + " !important;" +
        "--secondary: " + p.dim + " !important;" +
        "--secondary-lighter: " + p.dim + " !important;" +
        "--message-primary: " + p.fg + " !important;" +
        "--icon: " + p.dim + " !important;" +
        "--teal: " + p.accent + " !important;" +
        "--button-primary-background: " + p.accent + " !important;" +
        "--unread-marker-background: " + p.accent + " !important;" +
        "--WDS-surface-default: " + p.panel + " !important;" +
        "--WDS-surface-elevated-default: " + p.header + " !important;" +
        "--WDS-surface-emphasized: " + p.hover + " !important;" +
        "--WDS-surface-subtle: " + p.bg + " !important;" +
        "--WDS-content-default: " + p.fg + " !important;" +
        "--WDS-content-deemphasized: " + p.dim + " !important;" +
        "--WDS-accent: " + p.accent + " !important;" +
        "--WDS-outgoing-bubble-surface: " + p.outgoing + " !important;" +
        "--WDS-incoming-bubble-surface: " + p.incoming + " !important;" +
        "}" +
        "html, body, #app { background-color: " + p.bg + " !important; color: " + p.fg + " !important; }" +
        "#side, #pane-side { background-color: " + p.panel + " !important; }" +
        "#side header, #main header, #main footer { background-color: " + p.header + " !important; border-color: " + p.border + " !important; }" +
        "#main { background-color: " + p.chatBg + " !important; }" +
        "#main [data-asset-chat-background-dark], #main [data-asset-chat-background-light] { opacity: " + (themeId === "oled" ? "0.03" : "0.07") + " !important; }"
      );
    }
    if (compact) {
      parts.push(
        "/* RustApp Compact Chat List */" +
        "#side { max-width: 290px !important; min-width: 230px !important; }" +
        "div:has(> #side) { flex-basis: 280px !important; max-width: 290px !important; }" +
        "#pane-side [role='listitem'] { padding-block: 0 !important; }" +
        "#pane-side [role='listitem'] img { width: 38px !important; height: 38px !important; }" +
        "#pane-side [role='gridcell'] { font-size: 13px !important; line-height: 1.25 !important; }"
      );
    }
    return parts.join("\n");
  }

  var THEME_STYLE_ID = "__rustapp_theme_style";
  var CUSTOM_STYLE_ID = "__rustapp_custom_css";

  function ensureStyle(id) {
    if (typeof document === "undefined") return null;
    var el = document.getElementById(id);
    if (!el) {
      el = document.createElement("style");
      el.id = id;
      (document.head || document.documentElement).appendChild(el);
    }
    return el;
  }

  function applyAppearance(cfg) {
    cfg = cfg || {};
    var themeId = typeof cfg.theme === "string" && THEMES.hasOwnProperty(cfg.theme) ? cfg.theme : "default";
    var compact = !!cfg.compact;
    var customCss = typeof cfg.customCss === "string" ? cfg.customCss : "";
    if (typeof document === "undefined" || !document.documentElement) return;
    document.documentElement.dataset.rustappTheme = themeId;
    document.documentElement.dataset.rustappCompact = compact ? "on" : "off";
    var themeEl = ensureStyle(THEME_STYLE_ID);
    if (themeEl) themeEl.textContent = buildThemeCss(themeId, compact);
    var customEl = ensureStyle(CUSTOM_STYLE_ID);
    if (customEl) customEl.textContent = customCss;
  }

  var api = {
    THEMES: THEMES,
    buildThemeCss: buildThemeCss,
    applyAppearance: applyAppearance
  };

  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
    return;
  }

  if (root.location && root.location.origin !== "https://web.whatsapp.com") return;
  root.__rustappApplyAppearance = applyAppearance;

  function boot() {
    applyAppearance(root.__RUSTAPP_APPEARANCE || { theme: "default", compact: false, customCss: "" });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }
})(typeof window !== "undefined" ? window : globalThis);
