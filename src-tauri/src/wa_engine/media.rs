//! Media helpers for RustApp v2.0:
//! - Sticker Studio: convert any PNG/JPEG/GIF/WebP into a 512x512 WebP WhatsApp sticker.
//! - Local media cache & data-URL reader for instant inline rendering.
//! - Chat Export to `.txt`, standalone `.html`, and `.zip` (pure-Rust ZIP store).

use super::archive::MessageRecord;
use base64::Engine;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// Convert arbitrary image bytes (PNG/JPEG/GIF/WebP) into a square 512x512 WebP
/// sticker under WhatsApp's 100 KB static sticker limit.
/// If `input` is already a valid 512x512 WebP <= 95 KB (e.g. from WebView2's
/// native lossy libwebp encoder), preserve it directly without lossless bloat.
pub fn encode_webp_sticker(input: &[u8]) -> Result<Vec<u8>, String> {
    if input.len() <= 95_000
        && input.starts_with(b"RIFF")
        && input.len() > 12
        && &input[8..12] == b"WEBP"
    {
        if let Ok(img) = image::load_from_memory(input) {
            if img.dimensions() == (512, 512) {
                return Ok(input.to_vec());
            }
        }
    }
    let img = image::load_from_memory(input)
        .map_err(|e| format!("Failed to decode sticker image: {e}"))?;
    let resized = img.resize(512, 512, FilterType::Lanczos3);
    let mut canvas = RgbaImage::from_pixel(512, 512, Rgba([0, 0, 0, 0]));
    let (w, h) = resized.dimensions();
    let ox = (512 - w) / 2;
    let oy = (512 - h) / 2;
    image::imageops::overlay(
        &mut canvas,
        &resized.to_rgba8(),
        i64::from(ox),
        i64::from(oy),
    );
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(canvas)
        .write_to(&mut out, ImageFormat::WebP)
        .map_err(|e| format!("Failed to encode WebP sticker: {e}"))?;
    Ok(out.into_inner())
}

/// Mux a sequence of individual 512x512 WebP frames (each produced by WebView2's
/// native `canvas.toBlob('image/webp')`) into a single spec-compliant Animated
/// WebP (`VP8X` + `ANIM` + `ANMF`) file for WhatsApp animated stickers (`is_animated: true`).
pub fn mux_animated_webp(frames: &[Vec<u8>], delay_ms: u32) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("No frames provided for animated sticker".into());
    }
    if frames.len() == 1 {
        return Ok(frames[0].clone());
    }

    let delay = delay_ms.clamp(40, 1000);
    let mut has_alpha = false;
    let mut frame_payloads: Vec<Vec<u8>> = Vec::with_capacity(frames.len());

    for raw in frames {
        let chunks = extract_webp_image_chunks(raw)?;
        if chunks.windows(4).any(|w| w == b"ALPH") {
            has_alpha = true;
        }
        frame_payloads.push(chunks);
    }

    let mut body = Vec::new();

    // 1. VP8X chunk (10 bytes payload): flags (animation + optional alpha), canvas 512x512 (stored as N-1 = 511)
    let mut vp8x = [0u8; 10];
    vp8x[0] = 0x02 | if has_alpha { 0x10 } else { 0x00 }; // Animation bit (0x02) + Alpha bit (0x10)
    let dim_minus_1: u32 = 511;
    vp8x[4] = (dim_minus_1 & 0xFF) as u8;
    vp8x[5] = ((dim_minus_1 >> 8) & 0xFF) as u8;
    vp8x[6] = ((dim_minus_1 >> 16) & 0xFF) as u8;
    vp8x[7] = (dim_minus_1 & 0xFF) as u8;
    vp8x[8] = ((dim_minus_1 >> 8) & 0xFF) as u8;
    vp8x[9] = ((dim_minus_1 >> 16) & 0xFF) as u8;
    write_riff_chunk(&mut body, b"VP8X", &vp8x);

    // 2. ANIM chunk (6 bytes): background color (0 = transparent), loop count (0 = infinite)
    write_riff_chunk(&mut body, b"ANIM", &[0, 0, 0, 0, 0, 0]);

    // 3. ANMF chunks: 16-byte header + frame bitstream chunks (ALPH + VP8/VP8L)
    for payload in frame_payloads {
        let mut anmf = Vec::with_capacity(16 + payload.len());
        // X=0, Y=0 (3 bytes each)
        anmf.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        // Width-1 = 511 (3 bytes LE), Height-1 = 511 (3 bytes LE)
        anmf.push((dim_minus_1 & 0xFF) as u8);
        anmf.push(((dim_minus_1 >> 8) & 0xFF) as u8);
        anmf.push(((dim_minus_1 >> 16) & 0xFF) as u8);
        anmf.push((dim_minus_1 & 0xFF) as u8);
        anmf.push(((dim_minus_1 >> 8) & 0xFF) as u8);
        anmf.push(((dim_minus_1 >> 16) & 0xFF) as u8);
        // Duration in ms (3 bytes LE)
        anmf.push((delay & 0xFF) as u8);
        anmf.push(((delay >> 8) & 0xFF) as u8);
        anmf.push(((delay >> 16) & 0xFF) as u8);
        // Flags: blending=do not blend (bit 1 = 1), disposal=dispose to background (bit 0 = 1) => 0x03
        anmf.push(0x03);
        anmf.extend_from_slice(&payload);
        write_riff_chunk(&mut body, b"ANMF", &anmf);
    }

    let mut out = Vec::with_capacity(12 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((4 + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(&body);
    Ok(out)
}

fn write_riff_chunk(out: &mut Vec<u8>, fourcc: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(fourcc);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

fn extract_webp_image_chunks(raw: &[u8]) -> Result<Vec<u8>, String> {
    if raw.len() < 12 || &raw[0..4] != b"RIFF" || &raw[8..12] != b"WEBP" {
        return Err("Invalid WebP frame".into());
    }
    let mut out = Vec::new();
    let mut pos = 12;
    while pos + 8 <= raw.len() {
        let fourcc: [u8; 4] = raw[pos..pos + 4].try_into().unwrap();
        let len = u32::from_le_bytes(raw[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(len).min(raw.len());
        if matches!(&fourcc, b"ALPH" | b"VP8 " | b"VP8L") {
            write_riff_chunk(&mut out, &fourcc, &raw[data_start..data_end]);
        }
        pos = data_end + (len % 2);
    }
    if out.is_empty() {
        return Err("WebP frame has no VP8/VP8L payload".into());
    }
    Ok(out)
}

pub fn save_bytes_to_dir(dir: &Path, filename: &str, data: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Failed to create media dir: {e}"))?;
    let safe_name: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(safe_name);
    std::fs::write(&path, data).map_err(|e| format!("Failed to write media file: {e}"))?;
    Ok(path)
}

pub fn file_to_data_url(path: &Path, mime: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read media file: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

fn fmt_ts(ts: i64) -> String {
    use chrono::{DateTime, Local};
    DateTime::from_timestamp(ts, 0)
        .map(|dt| {
            let local: DateTime<Local> = dt.into();
            local.format("%Y-%m-%d %H:%M:%S").to_string()
        })
        .unwrap_or_else(|| ts.to_string())
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn render_export_txt(chat_name: &str, messages: &[MessageRecord]) -> String {
    let mut out = format!("=== RustApp Chat Export: {chat_name} ===\n\n");
    for m in messages {
        let who = if m.from_me {
            "Me"
        } else {
            m.sender_name.as_str()
        };
        let body = if m.deleted {
            "[Deleted message]".to_string()
        } else if m.body.is_empty() && m.msg_type != "text" {
            format!("[{}]", m.msg_type.to_uppercase())
        } else {
            m.body.clone()
        };
        out.push_str(&format!("[{}] {}: {}\n", fmt_ts(m.timestamp), who, body));
    }
    out
}

pub fn render_export_html(chat_name: &str, messages: &[MessageRecord]) -> String {
    let title = html_escape(chat_name);
    let mut out = format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title} — RustApp Export</title>\
         <style>body{{font-family:system-ui,sans-serif;background:#0b141a;color:#e9edef;max-width:820px;margin:0 auto;padding:24px}}\
         h1{{font-size:20px;margin-bottom:20px;color:#25d366}}\
         .m{{margin:8px 0;padding:10px 14px;border-radius:12px;max-width:75%;line-height:1.45;word-wrap:break-word}}\
         .in{{background:#202c33;margin-right:auto}}\
         .out{{background:#005c4b;margin-left:auto}}\
         .meta{{font-size:11px;color:#8696a0;margin-bottom:4px}}\
         .body{{white-space:pre-wrap}}</style></head><body><h1>{title}</h1>"
    );
    for m in messages {
        let cls = if m.from_me { "m out" } else { "m in" };
        let who = html_escape(if m.from_me {
            "Me"
        } else {
            m.sender_name.as_str()
        });
        let ts = fmt_ts(m.timestamp);
        let body = if m.deleted {
            "<i>Deleted message</i>".to_string()
        } else if m.body.is_empty() && m.msg_type != "text" {
            format!("<i>[{}]</i>", html_escape(&m.msg_type.to_uppercase()))
        } else {
            html_escape(&m.body)
        };
        out.push_str(&format!(
            "<div class=\"{cls}\"><div class=\"meta\">{who} &middot; {ts}</div><div class=\"body\">{body}</div></div>"
        ));
    }
    out.push_str("</body></html>");
    out
}

/// Minimal pure-Rust ZIP (STORE method) builder for exporting chat transcripts
/// + attachments without pulling in extra C/compression crates.
pub fn build_simple_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut central = Vec::new();

    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let offset = buf.len() as u32;
        let len = data.len() as u32;

        // Local file header
        buf.extend_from_slice(&0x04034b50u32.to_le_bytes());
        buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
        buf.extend_from_slice(&0u16.to_le_bytes()); // flags
        buf.extend_from_slice(&0u16.to_le_bytes()); // method = STORE
        buf.extend_from_slice(&0u16.to_le_bytes()); // mod time
        buf.extend_from_slice(&0u16.to_le_bytes()); // mod date
        buf.extend_from_slice(&crc.to_le_bytes());
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
        buf.extend_from_slice(name_bytes);
        buf.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&0u16.to_le_bytes()); // method = STORE
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = buf.len() as u32;
    let cd_size = central.len() as u32;
    buf.extend_from_slice(&central);

    // End of central directory record
    buf.extend_from_slice(&0x06054b50u32.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    buf.extend_from_slice(&cd_size.to_le_bytes());
    buf.extend_from_slice(&cd_offset.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticker_encodes_to_512_webp() {
        let mut img = RgbaImage::from_pixel(64, 32, Rgba([255, 0, 128, 255]));
        img.put_pixel(0, 0, Rgba([0, 255, 0, 255]));
        let mut png = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let webp = encode_webp_sticker(&png.into_inner()).unwrap();
        assert!(webp.starts_with(b"RIFF"));
        let decoded = image::load_from_memory(&webp).unwrap();
        assert_eq!(decoded.dimensions(), (512, 512));
    }

    #[test]
    fn simple_zip_has_valid_headers() {
        let zip = build_simple_zip(&[("chat.txt", b"hello rustapp")]);
        assert!(zip.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
        assert!(zip.windows(4).any(|w| w == [0x50, 0x4b, 0x05, 0x06]));
    }
}
