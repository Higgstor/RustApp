//! Tauri IPC commands for RustApp v2.0 (`wa_*`).

use super::archive::{
    ChatRecord, ContactRecord, MediaMeta, MessageRecord, SearchHit, StickerItem, VoiceClipItem,
};
use super::{
    download_media_data_url, media, parse_jid, send_media_bytes, send_text_msg,
    sync_contacts_and_groups, AccountStatusPayload, WaManager,
};
use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use base64::Engine;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};
use whatsapp_rust::waproto::whatsapp as wa;

const CHAT_LOCK_META_KEY: &str = "chat_lock_pin_hash";

#[tauri::command]
pub async fn wa_connect_account(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    pair_phone: Option<String>,
) -> Result<AccountStatusPayload, String> {
    crate::lock::require_unlocked(&app)?;
    mgr.connect_account(app, account_id, pair_phone).await
}

#[tauri::command]
pub async fn wa_disconnect_account(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    mgr.disconnect_account(&app, &account_id).await;
    Ok(())
}

#[tauri::command]
pub async fn wa_logout_account(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    mgr.logout_account(&app, &account_id).await
}

#[tauri::command]
pub fn wa_get_status(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
) -> Result<AccountStatusPayload, String> {
    crate::lock::require_unlocked(&app)?;
    Ok(mgr.status_for(&account_id))
}

#[tauri::command]
pub fn wa_all_statuses(
    app: AppHandle,
    mgr: State<'_, WaManager>,
) -> Result<Vec<AccountStatusPayload>, String> {
    crate::lock::require_unlocked(&app)?;
    Ok(mgr.all_statuses())
}

#[tauri::command]
pub fn wa_list_chats(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    include_hidden: Option<bool>,
) -> Result<Vec<ChatRecord>, String> {
    crate::lock::require_unlocked(&app)?;
    mgr.archive
        .list_chats(&account_id, include_hidden.unwrap_or(false))
}

#[tauri::command]
pub fn wa_list_contacts(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
) -> Result<Vec<ContactRecord>, String> {
    crate::lock::require_unlocked(&app)?;
    mgr.archive.list_contacts(&account_id)
}

#[tauri::command]
pub async fn wa_sync_contacts(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
) -> Result<u32, String> {
    crate::lock::require_unlocked(&app)?;
    let client = mgr.client_for(&account_id)?;
    sync_contacts_and_groups(&app, &account_id, &mgr.archive, &client, true).await;
    Ok(mgr.archive.contacts_count(&account_id))
}

#[tauri::command]
pub fn wa_get_messages(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    limit: Option<u32>,
    before_ts: Option<i64>,
) -> Result<Vec<MessageRecord>, String> {
    crate::lock::require_unlocked(&app)?;
    mgr.archive
        .get_messages(&account_id, &chat_jid, limit.unwrap_or(80), before_ts)
}

#[tauri::command]
pub fn wa_search_messages(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    query: String,
    chat_jid: Option<String>,
    include_locked: Option<bool>,
) -> Result<Vec<SearchHit>, String> {
    crate::lock::require_unlocked(&app)?;
    mgr.archive.search_messages(
        &account_id,
        &query,
        chat_jid.as_deref(),
        include_locked.unwrap_or(false),
        60,
    )
}

#[tauri::command]
pub async fn wa_send_text(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    text: String,
    quoted_id: Option<String>,
    quoted_body: Option<String>,
) -> Result<MessageRecord, String> {
    crate::lock::require_unlocked(&app)?;
    if text.trim().is_empty() {
        return Err("Empty message".into());
    }
    send_text_msg(
        &mgr,
        &app,
        &account_id,
        &chat_jid,
        &text,
        quoted_id,
        quoted_body,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn wa_send_media(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    kind: String,
    mime: String,
    file_name: Option<String>,
    caption: Option<String>,
    duration_secs: Option<u32>,
    view_once: Option<bool>,
    thumbnail_b64: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    data_b64: String,
) -> Result<MessageRecord, String> {
    crate::lock::require_unlocked(&app)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_b64.trim())
        .map_err(|e| format!("Invalid base64 media payload: {e}"))?;
    let thumb = thumbnail_b64.as_deref().and_then(|b| {
        base64::engine::general_purpose::STANDARD
            .decode(b.trim())
            .ok()
    });
    send_media_bytes(
        &mgr,
        &app,
        &account_id,
        &chat_jid,
        &kind,
        &mime,
        file_name,
        caption.unwrap_or_default(),
        duration_secs,
        view_once.unwrap_or(false),
        false,
        thumb,
        width,
        height,
        None,
        bytes,
    )
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn wa_send_animated_sticker(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    frames_b64: Vec<String>,
    delay_ms: Option<u32>,
    audio_b64: Option<String>,
    audio_duration_secs: Option<u32>,
) -> Result<MessageRecord, String> {
    crate::lock::require_unlocked(&app)?;
    let mut decoded = Vec::with_capacity(frames_b64.len());
    for f in frames_b64 {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(f.trim())
            .map_err(|e| format!("Invalid WebP frame base64: {e}"))?;
        decoded.push(bytes);
    }
    let animated_webp = media::mux_animated_webp(&decoded, delay_ms.unwrap_or(83))?;
    let sticker_audio = audio_b64.as_deref().and_then(|b| {
        base64::engine::general_purpose::STANDARD
            .decode(b.trim())
            .ok()
            .filter(|v| !v.is_empty())
            .map(|v| (v, audio_duration_secs.unwrap_or(2)))
    });
    send_media_bytes(
        &mgr,
        &app,
        &account_id,
        &chat_jid,
        "sticker",
        "image/webp",
        Some("animated_sticker.webp".into()),
        String::new(),
        None,
        false,
        true,
        None,
        Some(512),
        Some(512),
        sticker_audio,
        animated_webp,
    )
    .await
}

#[tauri::command]
pub async fn wa_send_reaction(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    message_id: String,
    from_me: bool,
    emoji: String,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    let client = mgr.client_for(&account_id)?;
    let jid = parse_jid(&chat_jid)?;
    let mut key = wa::MessageKey::default();
    key.remote_jid = Some(chat_jid.clone());
    key.from_me = Some(from_me);
    key.id = Some(message_id.clone());
    let mut rx = wa::message::ReactionMessage::default();
    rx.key = Some(key).into();
    rx.text = Some(emoji.clone());
    rx.sender_timestamp_ms = Some(chrono::Utc::now().timestamp_millis());
    let mut msg = wa::Message::default();
    msg.reaction_message = Some(rx).into();
    client
        .send_message(jid, msg)
        .await
        .map_err(|e| format!("Failed to send reaction: {e}"))?;
    let list = mgr
        .archive
        .set_reaction(&account_id, &chat_jid, &message_id, "me", &emoji)?;
    let _ = app.emit(
        "wa:reaction",
        serde_json::json!({
            "account_id": account_id,
            "chat_jid": chat_jid,
            "message_id": message_id,
            "reactions": list
        }),
    );
    Ok(())
}

#[tauri::command]
pub async fn wa_delete_message(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    message_id: String,
    from_me: Option<bool>,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    if from_me.unwrap_or(true) {
        if let (Ok(client), Ok(jid)) = (mgr.client_for(&account_id), parse_jid(&chat_jid)) {
            client
                .revoke_message_raw(
                    jid,
                    message_id.clone(),
                    whatsapp_rust::send::RevokeType::Sender,
                )
                .await
                .map_err(|e| format!("Herkesten silme başarısız: {e}"))?;
        }
    }
    mgr.archive
        .mark_message_deleted(&account_id, &chat_jid, &message_id)?;
    let _ = app.emit(
        "wa:message_deleted",
        serde_json::json!({
            "account_id": account_id,
            "chat_jid": chat_jid,
            "message_id": message_id
        }),
    );
    Ok(())
}

#[tauri::command]
pub async fn wa_mark_read(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    mgr.archive.mark_chat_read(&account_id, &chat_jid)?;
    let total = mgr.archive.total_unread(&account_id);
    let _ = app.emit(
        "wa:unread",
        serde_json::json!({ "account_id": account_id, "unread": total }),
    );

    // Send real WhatsApp read receipts (blue ticks) when enabled in Settings.
    if crate::settings::load(&app).send_read_receipts {
        if let (Ok(client), Ok(jid), Ok(recent)) = (
            mgr.client_for(&account_id),
            parse_jid(&chat_jid),
            mgr.archive.get_messages(&account_id, &chat_jid, 25, None),
        ) {
            let is_group = chat_jid.ends_with("@g.us");
            let mut by_sender: std::collections::HashMap<Option<String>, Vec<String>> =
                std::collections::HashMap::new();
            for m in recent.into_iter().filter(|m| !m.from_me && !m.deleted) {
                let key = if is_group { Some(m.sender_jid) } else { None };
                by_sender.entry(key).or_default().push(m.id);
            }
            for (sender_opt, ids) in by_sender {
                let sender_jid = sender_opt.as_deref().and_then(|s| parse_jid(s).ok());
                let refs: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
                let _ = client.mark_as_read(&jid, sender_jid.as_ref(), &refs).await;
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub fn wa_set_chat_flag(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    flag: String,
    value: bool,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    mgr.archive
        .set_chat_flag(&account_id, &chat_jid, &flag, value)?;
    let _ = app.emit(
        "wa:chats_updated",
        serde_json::json!({ "account_id": account_id }),
    );
    Ok(())
}

#[tauri::command]
pub async fn wa_send_typing(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    composing: bool,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    let client = mgr.client_for(&account_id)?;
    let jid = parse_jid(&chat_jid)?;
    if composing {
        let _ = client.chatstate().send_composing(&jid).await;
    } else {
        let _ = client.chatstate().send_paused(&jid).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn wa_download_media(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    message_id: String,
    meta: MediaMeta,
) -> Result<String, String> {
    crate::lock::require_unlocked(&app)?;
    download_media_data_url(&mgr, &account_id, &chat_jid, &message_id, &meta).await
}

#[tauri::command]
pub fn wa_save_media_to_downloads(
    app: AppHandle,
    file_name: String,
    data_b64: String,
) -> Result<String, String> {
    crate::lock::require_unlocked(&app)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_b64.trim())
        .map_err(|e| format!("Invalid base64: {e}"))?;
    let dir = crate::downloads::resolve_dir(&app);
    let path = media::save_bytes_to_dir(&dir, &file_name, &bytes)?;
    Ok(path.to_string_lossy().to_string())
}

// ---------------------------------------------------------------------------
// Sticker Studio & Quick Voice Clips
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn wa_list_stickers(
    app: AppHandle,
    mgr: State<'_, WaManager>,
) -> Result<Vec<serde_json::Value>, String> {
    crate::lock::require_unlocked(&app)?;
    let items = mgr.archive.list_stickers()?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let data_url =
            media::file_to_data_url(PathBuf::from(&item.file_path).as_path(), "image/webp")
                .unwrap_or_default();
        out.push(serde_json::json!({
            "id": item.id,
            "name": item.name,
            "data_url": data_url,
            "created_at": item.created_at
        }));
    }
    Ok(out)
}

#[tauri::command]
pub fn wa_save_sticker(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    name: String,
    data_b64: String,
) -> Result<serde_json::Value, String> {
    crate::lock::require_unlocked(&app)?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(data_b64.trim())
        .map_err(|e| format!("Invalid sticker base64: {e}"))?;
    let webp = media::encode_webp_sticker(&raw)?;
    let now = chrono::Utc::now().timestamp();
    let id = format!("stk-{now}-{}", rand::random::<u32>());
    let path = media::save_bytes_to_dir(&mgr.stickers_dir(), &format!("{id}.webp"), &webp)?;
    let item = StickerItem {
        id: id.clone(),
        name: if name.trim().is_empty() {
            "Sticker".into()
        } else {
            name.trim().chars().take(60).collect()
        },
        file_path: path.to_string_lossy().to_string(),
        created_at: now,
    };
    mgr.archive.save_sticker(&item)?;
    let data_url = format!(
        "data:image/webp;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(webp)
    );
    Ok(serde_json::json!({
        "id": item.id,
        "name": item.name,
        "data_url": data_url,
        "created_at": item.created_at
    }))
}

#[tauri::command]
pub fn wa_delete_sticker(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    id: String,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    if let Some(path) = mgr.archive.delete_sticker(&id)? {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

#[tauri::command]
pub fn wa_list_voice_clips(
    app: AppHandle,
    mgr: State<'_, WaManager>,
) -> Result<Vec<serde_json::Value>, String> {
    crate::lock::require_unlocked(&app)?;
    let items = mgr.archive.list_voice_clips()?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let data_url =
            media::file_to_data_url(PathBuf::from(&item.file_path).as_path(), &item.mime)
                .unwrap_or_default();
        out.push(serde_json::json!({
            "id": item.id,
            "name": item.name,
            "mime": item.mime,
            "duration_secs": item.duration_secs,
            "data_url": data_url,
            "created_at": item.created_at
        }));
    }
    Ok(out)
}

#[tauri::command]
pub fn wa_save_voice_clip(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    name: String,
    mime: String,
    duration_secs: u32,
    data_b64: String,
) -> Result<serde_json::Value, String> {
    crate::lock::require_unlocked(&app)?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(data_b64.trim())
        .map_err(|e| format!("Invalid audio base64: {e}"))?;
    let now = chrono::Utc::now().timestamp();
    let id = format!("vc-{now}-{}", rand::random::<u32>());
    let ext = if mime.contains("ogg") {
        "ogg"
    } else if mime.contains("mp3") || mime.contains("mpeg") {
        "mp3"
    } else {
        "webm"
    };
    let path = media::save_bytes_to_dir(&mgr.voice_clips_dir(), &format!("{id}.{ext}"), &raw)?;
    let item = VoiceClipItem {
        id: id.clone(),
        name: if name.trim().is_empty() {
            "Voice Clip".into()
        } else {
            name.trim().chars().take(60).collect()
        },
        file_path: path.to_string_lossy().to_string(),
        mime: mime.clone(),
        duration_secs,
        created_at: now,
    };
    mgr.archive.save_voice_clip(&item)?;
    let data_url = format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(raw)
    );
    Ok(serde_json::json!({
        "id": item.id,
        "name": item.name,
        "mime": item.mime,
        "duration_secs": item.duration_secs,
        "data_url": data_url,
        "created_at": item.created_at
    }))
}

#[tauri::command]
pub fn wa_delete_voice_clip(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    id: String,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    if let Some(path) = mgr.archive.delete_voice_clip(&id)? {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Per-Chat Lock (PIN + Windows Hello) & Chat Export (.txt / .html / .zip)
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn wa_has_chat_lock_pin(app: AppHandle, mgr: State<'_, WaManager>) -> Result<bool, String> {
    crate::lock::require_unlocked(&app)?;
    Ok(mgr.archive.get_meta(CHAT_LOCK_META_KEY).is_some())
}

#[tauri::command]
pub fn wa_set_chat_lock_pin(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    pin: String,
) -> Result<(), String> {
    crate::lock::require_unlocked(&app)?;
    if pin.trim().len() < 4 {
        return Err("PIN must be at least 4 characters".into());
    }
    let mut salt_bytes = [0u8; 16];
    rand::Rng::fill_bytes(&mut rand::rng(), &mut salt_bytes);
    let salt = SaltString::encode_b64(&salt_bytes).map_err(|e| e.to_string())?;
    let hash = Argon2::default()
        .hash_password(pin.trim().as_bytes(), &salt)
        .map_err(|e| e.to_string())?
        .to_string();
    mgr.archive.set_meta(CHAT_LOCK_META_KEY, &hash)
}

#[tauri::command]
pub fn wa_verify_chat_lock_pin(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    pin: String,
) -> Result<bool, String> {
    crate::lock::require_unlocked(&app)?;
    let Some(stored) = mgr.archive.get_meta(CHAT_LOCK_META_KEY) else {
        return Ok(true);
    };
    let parsed = PasswordHash::new(&stored).map_err(|e| e.to_string())?;
    Ok(Argon2::default()
        .verify_password(pin.trim().as_bytes(), &parsed)
        .is_ok())
}

#[tauri::command]
pub fn wa_export_chat(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
    chat_name: String,
    format: String,
) -> Result<String, String> {
    crate::lock::require_unlocked(&app)?;
    let messages = mgr
        .archive
        .get_messages(&account_id, &chat_jid, 500, None)?;
    let dir = crate::downloads::resolve_dir(&app);
    let safe_title: String = chat_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let ts = chrono::Utc::now().timestamp();

    let (filename, bytes) = match format.as_str() {
        "html" => (
            format!("RustApp_{safe_title}_{ts}.html"),
            media::render_export_html(&chat_name, &messages).into_bytes(),
        ),
        "zip" => {
            let txt = media::render_export_txt(&chat_name, &messages).into_bytes();
            let html = media::render_export_html(&chat_name, &messages).into_bytes();
            let zip = media::build_simple_zip(&[
                ("chat.txt", txt.as_slice()),
                ("chat.html", html.as_slice()),
            ]);
            (format!("RustApp_{safe_title}_{ts}.zip"), zip)
        }
        _ => (
            format!("RustApp_{safe_title}_{ts}.txt"),
            media::render_export_txt(&chat_name, &messages).into_bytes(),
        ),
    };
    let path = media::save_bytes_to_dir(&dir, &filename, &bytes)?;
    Ok(path.to_string_lossy().to_string())
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ContactProfileInfo {
    pub jid: String,
    pub phone: String,
    pub about: Option<String>,
    pub is_business: bool,
    pub is_group: bool,
    pub group_subject: Option<String>,
    pub participant_count: Option<usize>,
    pub avatar_data_url: Option<String>,
}

#[allow(clippy::too_many_arguments)]
async fn fetch_and_cache_avatar(
    app: &AppHandle,
    mgr: &WaManager,
    account_id: &str,
    client: &whatsapp_rust::Client,
    jid: &whatsapp_rust::wacore_binary::Jid,
    is_group: bool,
    prefer_full: bool,
    jpg_path: Option<&std::path::Path>,
) -> Option<String> {
    let mut candidates: Vec<whatsapp_rust::wacore_binary::Jid> = vec![jid.clone()];
    if !is_group {
        if let Ok(map) = client
            .contacts()
            .get_user_info(std::slice::from_ref(jid))
            .await
        {
            if let Some(info) = map.get(jid).or_else(|| map.values().next()) {
                let jid_str = jid.to_string();
                if let Some(pn) = &info.pn_jid {
                    if jid_str.ends_with("@lid")
                        && mgr.archive.record_lid_mapping_and_merge(
                            account_id,
                            &jid_str,
                            &pn.to_string(),
                        )
                    {
                        let _ = app.emit(
                            "wa:chats_updated",
                            serde_json::json!({ "account_id": account_id }),
                        );
                    }
                    if pn != jid {
                        candidates.push(pn.clone());
                    }
                }
                if let Some(lid) = &info.lid {
                    if jid_str.ends_with("@s.whatsapp.net")
                        && mgr.archive.record_lid_mapping_and_merge(
                            account_id,
                            &lid.to_string(),
                            &jid_str,
                        )
                    {
                        let _ = app.emit(
                            "wa:chats_updated",
                            serde_json::json!({ "account_id": account_id }),
                        );
                    }
                    if lid != jid && !candidates.contains(lid) {
                        candidates.push(lid.clone());
                    }
                }
            }
        }
    }

    let pic_types = if prefer_full {
        [
            whatsapp_rust::ProfilePictureType::Full,
            whatsapp_rust::ProfilePictureType::Preview,
        ]
    } else {
        [
            whatsapp_rust::ProfilePictureType::Preview,
            whatsapp_rust::ProfilePictureType::Full,
        ]
    };

    for cand in &candidates {
        let target = if is_group {
            whatsapp_rust::ProfilePictureTarget::Group(cand)
        } else {
            whatsapp_rust::ProfilePictureTarget::Contact(cand)
        };
        for ptype in pic_types {
            if let Ok(outcome) = client
                .pictures()
                .lookup(whatsapp_rust::ProfilePictureRequest::new(target, ptype))
                .await
            {
                if let Some(pic) = outcome.into_found() {
                    let url = pic.url;
                    let save_path = jpg_path.map(|p| p.to_path_buf());
                    let data_url = tokio::task::spawn_blocking(move || {
                        let mut resp = ureq::get(&url).call().ok()?;
                        let bytes = resp.body_mut().read_to_vec().ok()?;
                        if bytes.is_empty() || bytes.len() > 4 * 1024 * 1024 {
                            return None;
                        }
                        if let Some(p) = save_path {
                            let _ = std::fs::write(&p, &bytes);
                        }
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                        Some(format!("data:image/jpeg;base64,{b64}"))
                    })
                    .await
                    .ok()
                    .flatten();
                    if data_url.is_some() {
                        return data_url;
                    }
                }
            }
        }
    }
    None
}

#[tauri::command]
pub async fn wa_get_contact_info(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
) -> Result<ContactProfileInfo, String> {
    crate::lock::require_unlocked(&app)?;
    let is_group = chat_jid.ends_with("@g.us");
    let phone = chat_jid.split('@').next().unwrap_or(&chat_jid).to_string();
    let mut about: Option<String> = None;
    let mut is_business = false;
    let mut group_subject: Option<String> = None;
    let mut participant_count: Option<usize> = None;
    let mut avatar_data_url: Option<String> = None;

    if let (Ok(client), Ok(jid)) = (mgr.client_for(&account_id), parse_jid(&chat_jid)) {
        if is_group {
            if let Ok(meta) = client.groups().fetch_metadata(&jid).await {
                group_subject = meta.subject;
                participant_count = Some(meta.participants.len());
            }
        } else if let Ok(map) = client
            .contacts()
            .get_user_info(std::slice::from_ref(&jid))
            .await
        {
            if let Some(info) = map.get(&jid).or_else(|| map.values().next()) {
                about = info.status.clone().filter(|s| !s.trim().is_empty());
                is_business = info.is_business;
            }
        }

        let avatars_dir = mgr.media_dir(&account_id).join("avatars");
        let _ = std::fs::create_dir_all(&avatars_dir);
        let safe: String = chat_jid
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let jpg_path = avatars_dir.join(format!("{safe}.jpg"));
        avatar_data_url = fetch_and_cache_avatar(
            &app,
            &mgr,
            &account_id,
            &client,
            &jid,
            is_group,
            true,
            Some(&jpg_path),
        )
        .await;
    }

    Ok(ContactProfileInfo {
        jid: chat_jid,
        phone,
        about,
        is_business,
        is_group,
        group_subject,
        participant_count,
        avatar_data_url,
    })
}

#[tauri::command]
pub async fn wa_get_avatar(
    app: AppHandle,
    mgr: State<'_, WaManager>,
    account_id: String,
    chat_jid: String,
) -> Result<Option<String>, String> {
    crate::lock::require_unlocked(&app)?;
    let avatars_dir = mgr.media_dir(&account_id).join("avatars");
    let _ = std::fs::create_dir_all(&avatars_dir);
    let safe: String = chat_jid
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let jpg_path = avatars_dir.join(format!("{safe}.jpg"));
    let none_path = avatars_dir.join(format!("{safe}.none"));

    // Fast path: disk cache (24h for jpg)
    if let Ok(meta) = std::fs::metadata(&jpg_path) {
        let fresh = meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_secs() < 86_400);
        if fresh {
            if let Ok(bytes) = std::fs::read(&jpg_path) {
                if !bytes.is_empty() {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    return Ok(Some(format!("data:image/jpeg;base64,{b64}")));
                }
            }
        }
    }

    // Must be connected before querying or writing negative cache!
    let client = mgr.client_for(&account_id)?;
    if let Ok(meta) = std::fs::metadata(&none_path) {
        let fresh = meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_secs() < 3_600);
        if fresh {
            return Ok(None);
        }
    }

    let Ok(jid) = parse_jid(&chat_jid) else {
        return Ok(None);
    };
    let is_group = chat_jid.ends_with("@g.us");
    if let Some(data_url) = fetch_and_cache_avatar(
        &app,
        &mgr,
        &account_id,
        &client,
        &jid,
        is_group,
        false,
        Some(&jpg_path),
    )
    .await
    {
        let _ = std::fs::remove_file(&none_path);
        return Ok(Some(data_url));
    }
    let _ = std::fs::write(&none_path, b"");
    Ok(None)
}
