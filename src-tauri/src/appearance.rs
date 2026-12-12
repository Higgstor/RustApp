//! Appearance customization (10 themes, compact chat list, custom CSS),
//! quick-reply snippets, and in-chat translation configuration pushed to every
//! WhatsApp Web view at creation time and live whenever Settings change.

use crate::settings::{Settings, Snippet};
use tauri::{AppHandle, Manager};

pub const THEME_DEFAULT: &str = "default";
pub const THEMES: &[&str] = &[
    "default",
    "oled",
    "midnight",
    "nord",
    "dracula",
    "forest",
    "sunset",
    "espresso",
    "soft-light",
    "oceanic",
    "cyberpunk",
    "sakura",
    "catppuccin",
    "matrix",
    "royal-gold",
    "crimson",
    "manifest",
    "crush",
    "aura",
];

pub const TRANSLATE_AUTO: &str = "auto";
const MAX_CUSTOM_CSS_BYTES: usize = 64 * 1024;
const MAX_SNIPPETS: usize = 200;
const MAX_SNIPPET_TRIGGER_CHARS: usize = 40;
const MAX_SNIPPET_TEXT_CHARS: usize = 4_000;

pub fn sanitize_theme(value: &str) -> String {
    let trimmed = value.trim();
    if THEMES.contains(&trimmed) {
        trimmed.to_string()
    } else {
        THEME_DEFAULT.to_string()
    }
}

pub fn sanitize_custom_css(value: &str) -> String {
    if value.len() <= MAX_CUSTOM_CSS_BYTES {
        return value.to_string();
    }
    let mut end = MAX_CUSTOM_CSS_BYTES;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

pub fn sanitize_translate_lang(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(TRANSLATE_AUTO) {
        return TRANSLATE_AUTO.to_string();
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "tr" => "tr".into(),
        "en" => "en".into(),
        "es" => "es".into(),
        "pt" | "pt-br" => "pt-BR".into(),
        "de" => "de".into(),
        "fr" => "fr".into(),
        "ar" => "ar".into(),
        "id" => "id".into(),
        _ => TRANSLATE_AUTO.into(),
    }
}

pub fn sanitize_snippets(list: Vec<Snippet>) -> Vec<Snippet> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in list {
        if out.len() >= MAX_SNIPPETS {
            break;
        }
        let raw_trigger = item.trigger.trim();
        let clean_body: String = raw_trigger
            .trim_start_matches('/')
            .chars()
            .filter(|c| !c.is_whitespace())
            .take(MAX_SNIPPET_TRIGGER_CHARS)
            .collect();
        if clean_body.is_empty() {
            continue;
        }
        let trigger = format!("/{}", clean_body.to_lowercase());
        let text: String = item
            .text
            .trim()
            .chars()
            .take(MAX_SNIPPET_TEXT_CHARS)
            .collect();
        if text.is_empty() || !seen.insert(trigger.clone()) {
            continue;
        }
        out.push(Snippet { trigger, text });
    }
    out
}

fn appearance_payload(s: &Settings) -> serde_json::Value {
    serde_json::json!({
        "theme": sanitize_theme(&s.visual_theme),
        "compact": s.compact_mode,
        "customCss": sanitize_custom_css(&s.custom_css),
    })
}

fn translate_payload(s: &Settings) -> serde_json::Value {
    serde_json::json!({
        "enabled": s.translate_enabled,
        "targetLang": sanitize_translate_lang(&s.translate_target_lang),
    })
}

/// Initialization script run in every WhatsApp account webview before the
/// feature scripts execute.
pub fn init_script(s: &Settings) -> String {
    let app_json = serde_json::to_string(&appearance_payload(s)).unwrap_or_else(|_| "{}".into());
    let snip_json = serde_json::to_string(&s.snippets).unwrap_or_else(|_| "[]".into());
    let tr_json = serde_json::to_string(&translate_payload(s)).unwrap_or_else(|_| "{}".into());
    format!(
        "window.__RUSTAPP_APPEARANCE={app_json};\
         window.__RUSTAPP_SNIPPETS={snip_json};\
         window.__RUSTAPP_TRANSLATE={tr_json};"
    )
}

/// Push updated appearance, snippets, and translate settings live to every open
/// WhatsApp account webview without reloading.
pub fn apply_all(app: &AppHandle, s: &Settings) {
    let app_json = serde_json::to_string(&appearance_payload(s)).unwrap_or_else(|_| "{}".into());
    let snip_json = serde_json::to_string(&s.snippets).unwrap_or_else(|_| "[]".into());
    let tr_json = serde_json::to_string(&translate_payload(s)).unwrap_or_else(|_| "{}".into());
    let script = format!(
        "window.__RUSTAPP_APPEARANCE={app_json};\
         window.__rustappApplyAppearance&&window.__rustappApplyAppearance({app_json});\
         window.__RUSTAPP_SNIPPETS={snip_json};\
         window.__rustappSetSnippets&&window.__rustappSetSnippets({snip_json});\
         window.__RUSTAPP_TRANSLATE={tr_json};\
         window.__rustappSetTranslate&&window.__rustappSetTranslate({tr_json});"
    );
    use tauri::Emitter;
    let _ = app.emit("rustapp:settings-updated", s);
    for (label, view) in app.webviews() {
        if label.starts_with("wa-") {
            let _ = view.eval(&script);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_sanitization_keeps_known_and_defaults_unknown() {
        for t in THEMES {
            assert_eq!(sanitize_theme(t), *t);
        }
        assert_eq!(sanitize_theme("oled"), "oled");
        assert_eq!(sanitize_theme("unknown-theme"), THEME_DEFAULT);
        assert_eq!(sanitize_theme(""), THEME_DEFAULT);
    }

    #[test]
    fn snippets_normalize_triggers_and_deduplicate() {
        let cleaned = sanitize_snippets(vec![
            Snippet {
                trigger: " IBAN ".into(),
                text: "TR00 0000 0000".into(),
            },
            Snippet {
                trigger: "/iban".into(),
                text: "Duplicate".into(),
            },
            Snippet {
                trigger: "/adres".into(),
                text: "   ".into(),
            },
            Snippet {
                trigger: "///selam".into(),
                text: "Merhaba!".into(),
            },
        ]);
        assert_eq!(cleaned.len(), 2);
        assert_eq!(cleaned[0].trigger, "/iban");
        assert_eq!(cleaned[0].text, "TR00 0000 0000");
        assert_eq!(cleaned[1].trigger, "/selam");
        assert_eq!(cleaned[1].text, "Merhaba!");
    }

    #[test]
    fn custom_css_respects_size_limit_on_utf8_boundary() {
        let big = "ç".repeat(MAX_CUSTOM_CSS_BYTES);
        let out = sanitize_custom_css(&big);
        assert!(out.len() <= MAX_CUSTOM_CSS_BYTES);
        assert!(out.is_char_boundary(out.len()));
    }

    #[test]
    fn translate_lang_sanitization_maps_known_codes() {
        assert_eq!(sanitize_translate_lang("auto"), "auto");
        assert_eq!(sanitize_translate_lang("TR"), "tr");
        assert_eq!(sanitize_translate_lang("pt-br"), "pt-BR");
        assert_eq!(sanitize_translate_lang("zz"), "auto");
    }
}
