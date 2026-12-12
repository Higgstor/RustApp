//! Pure-Rust WebM/Opus -> Ogg/Opus remuxer for WhatsApp voice notes (PTT).
//!
//! WebView2's `MediaRecorder` records Opus audio inside a WebM/EBML container,
//! whereas WhatsApp mobile clients (iOS & Android) strictly require Ogg/Opus
//! (`audio/ogg; codecs=opus`) for voice messages (`ptt: true`).
//!
//! This module extracts raw Opus frames from EBML `SimpleBlock` (0xA3) and
//! `Block` (0xA1) elements and wraps them in a spec-compliant RFC 7845 Ogg Opus
//! stream with zero external binaries or C dependencies.

const OGG_PAGE_HEADER_TYPE_BOS: u8 = 0x02;
const OGG_PAGE_HEADER_TYPE_EOS: u8 = 0x04;

/// Convert WebM/Opus bytes into a valid Ogg/Opus byte stream.
/// If `input` is already an Ogg stream (`OggS`), it is returned unchanged.
pub fn webm_opus_to_ogg(input: &[u8]) -> Result<Vec<u8>, String> {
    if input.starts_with(b"OggS") {
        return Ok(input.to_vec());
    }
    let frames = extract_webm_opus_frames(input);
    if frames.is_empty() {
        return Err("No Opus audio frames found in WebM recording".into());
    }

    let serial: u32 = 0x5255_5354; // "RUST"
    let mut seq: u32 = 0;
    let mut out = Vec::with_capacity(input.len() + 256);

    // Page 0: OpusHead (RFC 7845 Section 5.1) — 48kHz mono/stereo Opus
    let mut opus_head = Vec::with_capacity(19);
    opus_head.extend_from_slice(b"OpusHead");
    opus_head.push(1); // Version 1
    opus_head.push(1); // Channel count (1 = mono, standard for WhatsApp PTT)
    opus_head.extend_from_slice(&312u16.to_le_bytes()); // Pre-skip (312 samples @ 48kHz)
    opus_head.extend_from_slice(&48_000u32.to_le_bytes()); // Input sample rate
    opus_head.extend_from_slice(&0i16.to_le_bytes()); // Output gain
    opus_head.push(0); // Channel mapping family 0
    write_ogg_page(
        &mut out,
        OGG_PAGE_HEADER_TYPE_BOS,
        0,
        serial,
        seq,
        &[opus_head.as_slice()],
    );
    seq += 1;

    // Page 1: OpusTags (RFC 7845 Section 5.2)
    let vendor = b"RustApp";
    let mut opus_tags = Vec::with_capacity(16 + vendor.len());
    opus_tags.extend_from_slice(b"OpusTags");
    opus_tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    opus_tags.extend_from_slice(vendor);
    opus_tags.extend_from_slice(&0u32.to_le_bytes()); // 0 user comments
    write_ogg_page(&mut out, 0, 0, serial, seq, &[opus_tags.as_slice()]);
    seq += 1;

    // Audio pages: batch up to 25 frames (~500ms) per Ogg page.
    let mut granule: u64 = 312;
    let chunk_size = 25;
    let total_chunks = frames.len().div_ceil(chunk_size);
    for (ci, chunk) in frames.chunks(chunk_size).enumerate() {
        for f in chunk {
            granule += opus_packet_samples_48k(f);
        }
        let flags = if ci + 1 == total_chunks {
            OGG_PAGE_HEADER_TYPE_EOS
        } else {
            0
        };
        write_ogg_page(&mut out, flags, granule, serial, seq, chunk);
        seq += 1;
    }
    Ok(out)
}

/// Generate a 64-byte WhatsApp voice-note waveform (values 0..=100) from audio bytes.
pub fn simple_waveform(data: &[u8]) -> Vec<u8> {
    if data.is_empty() {
        return vec![20; 64];
    }
    let step = (data.len() / 64).max(1);
    (0..64)
        .map(|i| {
            let start = (i * step).min(data.len() - 1);
            let end = (start + step).min(data.len());
            let sum: u32 = data[start..end].iter().map(|&b| u32::from(b)).sum();
            let avg = sum / (end - start).max(1) as u32;
            (15 + (avg * 75 / 255)) as u8
        })
        .collect()
}

/// RFC 6716 Section 3.1: compute exact 48kHz sample count of an Opus packet.
fn opus_packet_samples_48k(pkt: &[u8]) -> u64 {
    if pkt.is_empty() {
        return 960;
    }
    let toc = pkt[0];
    let config = toc >> 3;
    let frame_samples: u64 = match config {
        0 | 4 | 8 | 12 | 16 => 480,   // 10 ms
        1 | 5 | 9 | 13 | 17 => 960,   // 20 ms
        2 | 6 | 10 | 14 | 18 => 1920, // 40 ms
        3 | 7 | 11 | 15 | 19 => 2880, // 60 ms
        20 | 24 | 28 => 120,          // 2.5 ms
        21 | 25 | 29 => 240,          // 5 ms
        22 | 26 | 30 => 480,          // 10 ms
        23 | 27 | 31 => 960,          // 20 ms
        _ => 960,
    };
    let frame_count: u64 = match toc & 0x03 {
        0 => 1,
        1 | 2 => 2,
        3 if pkt.len() >= 2 => u64::from(pkt[1] & 0x3F).max(1),
        _ => 1,
    };
    frame_samples * frame_count
}

/// Extract raw Opus packets from EBML WebM `SimpleBlock` (0xA3) and `Block` (0xA1).
fn extract_webm_opus_frames(data: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let Some((id, id_len)) = read_ebml_id(&data[i..]) else {
            break;
        };
        i += id_len;
        let Some((size, size_len, unknown)) = read_ebml_size(&data[i..]) else {
            break;
        };
        i += size_len;

        // Container elements we descend into:
        // Segment (0x18538067), Cluster (0x1F43B675), BlockGroup (0xA0)
        if matches!(id, 0x1853_8067 | 0x1F43_B675 | 0xA0) {
            continue;
        }

        if unknown {
            break;
        }
        let end = i.saturating_add(size as usize).min(data.len());
        let payload = &data[i..end];

        // SimpleBlock (0xA3) or Block (0xA1):
        // [track_vint] [timecode i16] [flags u8] [raw Opus frame...]
        if matches!(id, 0xA3 | 0xA1) {
            if let Some((_, track_len, _)) = read_ebml_size(payload) {
                let hdr = track_len + 3;
                if payload.len() > hdr {
                    frames.push(&payload[hdr..]);
                }
            }
        }
        i = end;
    }
    frames
}

fn read_ebml_id(buf: &[u8]) -> Option<(u32, usize)> {
    let first = *buf.first()?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    if len > 4 || buf.len() < len {
        return None;
    }
    let mut val = 0u32;
    for &b in &buf[..len] {
        val = (val << 8) | u32::from(b);
    }
    Some((val, len))
}

fn read_ebml_size(buf: &[u8]) -> Option<(u64, usize, bool)> {
    let first = *buf.first()?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || buf.len() < len {
        return None;
    }
    let mask = (1u8 << (8 - len)).wrapping_sub(1);
    let mut val = u64::from(first & mask);
    let mut all_ones = (first & mask) == mask;
    for &b in &buf[1..len] {
        val = (val << 8) | u64::from(b);
        if b != 0xFF {
            all_ones = false;
        }
    }
    Some((val, len, all_ones))
}

fn write_ogg_page(
    out: &mut Vec<u8>,
    header_type: u8,
    granule_pos: u64,
    serial: u32,
    seq: u32,
    packets: &[&[u8]],
) {
    let mut lacing = Vec::new();
    let mut body_len = 0usize;
    for pkt in packets {
        body_len += pkt.len();
        let mut rem = pkt.len();
        while rem >= 255 {
            lacing.push(255u8);
            rem -= 255;
        }
        lacing.push(rem as u8);
    }

    let page_start = out.len();
    out.extend_from_slice(b"OggS");
    out.push(0); // stream_structure_version
    out.push(header_type);
    out.extend_from_slice(&granule_pos.to_le_bytes());
    out.extend_from_slice(&serial.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    let crc_offset = out.len();
    out.extend_from_slice(&0u32.to_le_bytes()); // CRC placeholder
    out.push(lacing.len() as u8);
    out.extend_from_slice(&lacing);
    out.reserve(body_len);
    for pkt in packets {
        out.extend_from_slice(pkt);
    }

    let crc = ogg_crc32(&out[page_start..]);
    out[crc_offset..crc_offset + 4].copy_from_slice(&crc.to_le_bytes());
}

/// Standard Ogg CRC-32 (polynomial 0x04C11DB7, non-reflected, init 0, no final XOR).
fn ogg_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0;
    for &b in data {
        crc ^= u32::from(b) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remuxes_minimal_webm_cluster_to_valid_ogg_opus() {
        // Minimal synthetic WebM Segment -> Cluster -> SimpleBlock with a 20ms Opus frame
        let mut webm = Vec::new();
        // Segment ID 0x18538067 + unknown size 0x01FFFFFFFFFFFFFF
        webm.extend_from_slice(&[
            0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        ]);
        // Cluster ID 0x1F43B675 + size 12 (0x8C)
        webm.extend_from_slice(&[0x1F, 0x43, 0xB6, 0x75, 0x8C]);
        // SimpleBlock ID 0xA3 + size 10 (0x8A): track 1 (0x81), tc 0 (0x00, 0x00), flags 0x80, 6-byte Opus frame
        webm.extend_from_slice(&[
            0xA3, 0x8A, 0x81, 0x00, 0x00, 0x80, 0xFC, 0x01, 0x02, 0x03, 0x04, 0x05,
        ]);

        let ogg = webm_opus_to_ogg(&webm).unwrap();
        assert!(ogg.starts_with(b"OggS"));
        assert!(ogg.windows(8).any(|w| w == b"OpusHead"));
        assert!(ogg.windows(8).any(|w| w == b"OpusTags"));
    }

    #[test]
    fn passthrough_existing_ogg() {
        let fake_ogg = b"OggS\x00\x02hello";
        assert_eq!(webm_opus_to_ogg(fake_ogg).unwrap(), fake_ogg);
    }
}
