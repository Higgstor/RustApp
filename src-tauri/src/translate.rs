//! In-chat message translation executed from Rust so WhatsApp Web is not
//! blocked by CORS and respects RustApp's configured network proxy.

use crate::i18n::{tr, trf};
use serde::Serialize;
use std::time::Duration;

const MAX_TEXT_CHARS: usize = 4_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranslateResult {
    pub translated: String,
    pub detected_lang: String,
    pub target_lang: String,
}

/// RFC 3986 percent-encoding for URL query parameters.
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Choose the target language: explicit request > Settings > current UI language.
pub fn resolve_target(requested: Option<&str>, setting: &str, ui_lang: &str) -> String {
    let pick = |raw: &str| -> Option<String> {
        let code = crate::appearance::sanitize_translate_lang(raw);
        if code == crate::appearance::TRANSLATE_AUTO {
            None
        } else {
            Some(code)
        }
    };
    requested
        .and_then(pick)
        .or_else(|| pick(setting))
        .unwrap_or_else(|| ui_lang.to_string())
}

/// Parse the `translate_a/single` JSON response into a [`TranslateResult`].
pub fn parse_response(body: &str, target_lang: &str) -> Option<TranslateResult> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let sentences = v.get(0)?.as_array()?;
    let mut translated = String::new();
    for part in sentences {
        if let Some(seg) = part.get(0).and_then(|s| s.as_str()) {
            translated.push_str(seg);
        }
    }
    if translated.is_empty() {
        return None;
    }
    let detected_lang = v
        .get(2)
        .and_then(|s| s.as_str())
        .unwrap_or("auto")
        .to_string();
    Some(TranslateResult {
        translated,
        detected_lang,
        target_lang: target_lang.to_string(),
    })
}

fn fetch_translation(
    text: &str,
    target_lang: &str,
    proxy: Option<&str>,
) -> Result<TranslateResult, String> {
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
        percent_encode(target_lang),
        percent_encode(text)
    );
    let mut b = ureq::Agent::config_builder()
        .user_agent(format!("RustApp/{}", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(15)));
    if let Some(p) = proxy {
        let px = ureq::Proxy::new(p).map_err(|e| trf("Proxy inválido: {0}", &[&e]))?;
        b = b.proxy(Some(px));
    }
    let agent: ureq::Agent = b.build().into();
    let mut resp = agent
        .get(&url)
        .call()
        .map_err(|e| trf("Não foi possível traduzir a mensagem: {0}", &[&e]))?;
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| trf("Não foi possível traduzir a mensagem: {0}", &[&e]))?;
    parse_response(&body, target_lang).ok_or_else(|| {
        trf(
            "Não foi possível traduzir a mensagem: {0}",
            &[&"invalid response"],
        )
    })
}

#[tauri::command]
pub async fn translate_text(
    window: tauri::Webview,
    app: tauri::AppHandle,
    text: String,
    target_lang: Option<String>,
) -> Result<TranslateResult, String> {
    if window.label() != "main" {
        crate::integration::remote(&window)?;
    }
    crate::lock::require_unlocked(&app)?;
    let trimmed: String = text.trim().chars().take(MAX_TEXT_CHARS).collect();
    if trimmed.is_empty() {
        return Err(tr("Texto vazio para traduzir.").into());
    }
    let settings = crate::settings::load(&app);
    let target = resolve_target(
        target_lang.as_deref(),
        &settings.translate_target_lang,
        crate::i18n::current().code(),
    );
    let proxy = crate::proxy::url_for(&settings)
        .map_err(|e| trf("Proxy inválido: {0}", &[&e]))?
        .map(|u| u.as_str().trim_end_matches('/').to_string());
    tauri::async_runtime::spawn_blocking(move || {
        fetch_translation(&trimmed, &target, proxy.as_deref())
    })
    .await
    .map_err(|e| trf("Não foi possível traduzir a mensagem: {0}", &[&e]))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encodes_spaces_and_unicode() {
        assert_eq!(percent_encode("hello world!"), "hello%20world%21");
        assert_eq!(
            percent_encode("merhaba çğş"),
            "merhaba%20%C3%A7%C4%9F%C5%9F"
        );
    }

    #[test]
    fn parses_multi_sentence_translation_response() {
        let json = r#"[[["Merhaba dünya. ","Hello world. ",null,null,10],["Nasılsın?","How are you?",null,null,10]],null,"en"]"#;
        let res = parse_response(json, "tr").unwrap();
        assert_eq!(res.translated, "Merhaba dünya. Nasılsın?");
        assert_eq!(res.detected_lang, "en");
        assert_eq!(res.target_lang, "tr");
    }

    #[test]
    fn resolves_target_language_with_priority() {
        assert_eq!(resolve_target(Some("de"), "fr", "tr"), "de");
        assert_eq!(resolve_target(None, "fr", "tr"), "fr");
        assert_eq!(resolve_target(None, "auto", "tr"), "tr");
        assert_eq!(resolve_target(Some("auto"), "auto", "en"), "en");
    }
}
