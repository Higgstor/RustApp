//! RustApp v2.0 WhatsApp Engine powered by `whatsapp-rust 0.8.0`.
//!
//! Runs every configured WhatsApp account concurrently in pure Rust without
//! loading `web.whatsapp.com`, persisting chats and messages into our
//! AES-256-GCM encrypted local SQLite archive.

pub mod archive;
pub mod commands;
pub mod crypto;
pub mod media;
pub mod ogg_remux;

use archive::{ArchiveDb, ChatRecord, MediaMeta, MessageRecord};
use base64::Engine;
use qrcode::render::svg;
use qrcode::QrCode;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use whatsapp_rust::bot::BotHandle;
use whatsapp_rust::download::{DownloadLimits, DownloadParams, MediaType};
use whatsapp_rust::features::{AppStateResyncMode, PresenceStatus};
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::wacore::appstate::patch_decode::WAPatchName;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::Jid;

#[derive(Debug, Clone, Serialize)]
pub struct AccountStatusPayload {
    pub account_id: String,
    /// `disconnected`, `connecting`, `qr`, `connected`, `logged_out`, `error`
    pub state: String,
    pub qr_svg: Option<String>,
    pub pair_code: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TypingPayload {
    pub account_id: String,
    pub chat_jid: String,
    pub sender_jid: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PresencePayload {
    pub account_id: String,
    pub jid: String,
    pub online: bool,
    pub last_seen: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReceiptPayload {
    pub account_id: String,
    pub chat_jid: String,
    pub message_ids: Vec<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryProgressPayload {
    pub account_id: String,
    pub progress: u32,
}

struct AccountRuntime {
    handle: BotHandle,
    client: Arc<Client>,
    status: AccountStatusPayload,
}

pub struct WaManager {
    pub archive: Arc<ArchiveDb>,
    pub data_dir: PathBuf,
    sessions: Mutex<HashMap<String, AccountRuntime>>,
}

impl WaManager {
    pub fn init(app: &AppHandle) -> Result<Self, String> {
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?
            .join("rustapp_v2");
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        let archive = Arc::new(ArchiveDb::open(&data_dir)?);
        Ok(Self {
            archive,
            data_dir,
            sessions: Mutex::new(HashMap::new()),
        })
    }

    pub fn media_dir(&self, account_id: &str) -> PathBuf {
        self.data_dir.join("media").join(account_id)
    }

    pub fn stickers_dir(&self) -> PathBuf {
        self.data_dir.join("stickers")
    }

    pub fn voice_clips_dir(&self) -> PathBuf {
        self.data_dir.join("voice_clips")
    }

    pub fn session_db_path(&self, account_id: &str) -> PathBuf {
        let dir = self.data_dir.join("wa_sessions");
        let _ = std::fs::create_dir_all(&dir);
        dir.join(format!("{account_id}.db"))
    }

    pub fn status_for(&self, account_id: &str) -> AccountStatusPayload {
        let map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rt) = map.get(account_id) {
            return rt.status.clone();
        }
        AccountStatusPayload {
            account_id: account_id.to_string(),
            state: "disconnected".into(),
            qr_svg: None,
            pair_code: None,
            detail: None,
        }
    }

    pub fn all_statuses(&self) -> Vec<AccountStatusPayload> {
        let map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        map.values().map(|r| r.status.clone()).collect()
    }

    pub fn client_for(&self, account_id: &str) -> Result<Arc<Client>, String> {
        let map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        map.get(account_id)
            .map(|r| r.client.clone())
            .ok_or_else(|| format!("Account '{account_id}' is not connected"))
    }

    fn update_status(&self, app: &AppHandle, payload: AccountStatusPayload) {
        {
            let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(rt) = map.get_mut(&payload.account_id) {
                rt.status = payload.clone();
            }
        }
        let _ = app.emit("wa:status", &payload);
    }

    /// Start (or restart) a `whatsapp-rust` session for `account_id`.
    pub async fn connect_account(
        &self,
        app: AppHandle,
        account_id: String,
        pair_phone: Option<String>,
    ) -> Result<AccountStatusPayload, String> {
        // Stop any existing runtime for this account cleanly before reconnecting.
        self.disconnect_account(&app, &account_id).await;

        let db_path = self.session_db_path(&account_id);
        let db_str = db_path.to_string_lossy().to_string();
        let store = SqliteStore::open(&db_str)
            .await
            .map_err(|e| format!("Failed to open WhatsApp session store: {e}"))?;

        let app_qr = app.clone();
        let acct_qr = account_id.clone();

        let app_pair = app.clone();
        let acct_pair = account_id.clone();

        let app_conn = app.clone();
        let acct_conn = account_id.clone();

        let app_logout = app.clone();
        let acct_logout = account_id.clone();

        let app_ev = app.clone();
        let acct_ev = account_id.clone();
        let archive_ev = self.archive.clone();

        let mut builder = Bot::builder()
            .with_backend(store)
            .on_qr_code(move |code, _timeout| {
                let app = app_qr.clone();
                let acct = acct_qr.clone();
                async move {
                    let svg_str = render_qr_svg(&code);
                    let payload = AccountStatusPayload {
                        account_id: acct,
                        state: "qr".into(),
                        qr_svg: svg_str,
                        pair_code: None,
                        detail: None,
                    };
                    if let Some(mgr) = app.try_state::<WaManager>() {
                        mgr.update_status(&app, payload);
                    }
                }
            })
            .on_pair_code(move |code, _timeout| {
                let app = app_pair.clone();
                let acct = acct_pair.clone();
                async move {
                    let payload = AccountStatusPayload {
                        account_id: acct,
                        state: "qr".into(),
                        qr_svg: None,
                        pair_code: Some(code),
                        detail: None,
                    };
                    if let Some(mgr) = app.try_state::<WaManager>() {
                        mgr.update_status(&app, payload);
                    }
                }
            })
            .on_connected(move |client| {
                let app = app_conn.clone();
                let acct = acct_conn.clone();
                async move {
                    let payload = AccountStatusPayload {
                        account_id: acct.clone(),
                        state: "connected".into(),
                        qr_svg: None,
                        pair_code: None,
                        detail: None,
                    };
                    if let Some(mgr) = app.try_state::<WaManager>() {
                        mgr.update_status(&app, payload);
                        let archive = mgr.archive.clone();
                        let app_sync = app.clone();
                        let acct_sync = acct.clone();
                        tokio::spawn(async move {
                            sync_contacts_and_groups(
                                &app_sync, &acct_sync, &archive, &client, false,
                            )
                            .await;
                        });
                    }
                }
            })
            .on_logged_out(move |_info| {
                let app = app_logout.clone();
                let acct = acct_logout.clone();
                async move {
                    let payload = AccountStatusPayload {
                        account_id: acct,
                        state: "logged_out".into(),
                        qr_svg: None,
                        pair_code: None,
                        detail: None,
                    };
                    if let Some(mgr) = app.try_state::<WaManager>() {
                        mgr.update_status(&app, payload);
                    }
                }
            })
            .on_event(move |event, _client| {
                let app = app_ev.clone();
                let acct = acct_ev.clone();
                let archive = archive_ev.clone();
                async move {
                    handle_wa_event(&app, &acct, &archive, &event).await;
                }
            });

        if let Some(phone) = pair_phone
            .map(|p| p.chars().filter(|c| c.is_ascii_digit()).collect::<String>())
            .filter(|p| p.len() >= 7)
        {
            builder = builder.with_pair_code(PairCodeOptions {
                phone_number: phone,
                ..Default::default()
            });
        }

        let bot = builder
            .build()
            .await
            .map_err(|e| format!("Failed to initialize WhatsApp client: {e}"))?;

        let client = bot.client();
        let handle = bot.spawn();

        let status = AccountStatusPayload {
            account_id: account_id.clone(),
            state: "connecting".into(),
            qr_svg: None,
            pair_code: None,
            detail: None,
        };

        {
            let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            map.insert(
                account_id.clone(),
                AccountRuntime {
                    handle,
                    client,
                    status: status.clone(),
                },
            );
        }
        let _ = app.emit("wa:status", &status);
        Ok(status)
    }

    pub async fn disconnect_account(&self, app: &AppHandle, account_id: &str) {
        let removed = {
            let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            map.remove(account_id)
        };
        if let Some(rt) = removed {
            rt.handle.abort();
        }
        let _ = app.emit(
            "wa:status",
            &AccountStatusPayload {
                account_id: account_id.to_string(),
                state: "disconnected".into(),
                qr_svg: None,
                pair_code: None,
                detail: None,
            },
        );
    }

    pub async fn logout_account(&self, app: &AppHandle, account_id: &str) -> Result<(), String> {
        self.disconnect_account(app, account_id).await;
        let path = self.session_db_path(account_id);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
        Ok(())
    }
}

fn render_qr_svg(code: &str) -> Option<String> {
    let qr = QrCode::new(code.as_bytes()).ok()?;
    let svg_xml = qr
        .render::<svg::Color<'_>>()
        .min_dimensions(240, 240)
        .dark_color(svg::Color("#111b21"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Some(svg_xml)
}

/// Sync all saved phonebook contacts (via WhatsApp App State `CriticalUnblockLow`
/// snapshot) and participating group titles into our encrypted local archive.
pub async fn sync_contacts_and_groups(
    app: &AppHandle,
    account_id: &str,
    archive: &Arc<ArchiveDb>,
    client: &Arc<Client>,
    force_snapshot: bool,
) {
    // 1. Fetch participating group titles.
    if let Ok(groups) = client.groups().list_participating().await {
        for g in groups {
            let jid = g.id.to_string();
            if let Some(subj) = g.subject.as_deref().filter(|s| !s.trim().is_empty()) {
                let _ = archive.upsert_contact_name(account_id, &jid, subj);
            }
        }
    }

    // 2. Request a full contact snapshot if we haven't synced contacts yet or user requested it.
    if force_snapshot || archive.contacts_count(account_id) == 0 {
        let _ = client
            .resync_app_state(
                [
                    WAPatchName::CriticalUnblockLow,
                    WAPatchName::RegularHigh,
                    WAPatchName::RegularLow,
                ],
                AppStateResyncMode::Snapshot,
            )
            .await;
    }

    let _ = app.emit(
        "wa:chats_updated",
        serde_json::json!({ "account_id": account_id }),
    );
}

async fn handle_wa_event(
    app: &AppHandle,
    account_id: &str,
    archive: &Arc<ArchiveDb>,
    event: &Event,
) {
    match event {
        Event::Messages(batch) => {
            for item in batch.iter() {
                if let Some(mut rec) = parse_inbound_message(account_id, &item.message, &item.info)
                {
                    let chat_str = item.info.source.chat.to_string();
                    for alt in [
                        item.info.source.sender_alt.as_ref(),
                        item.info.source.recipient_alt.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        let alt_str = alt.to_string();
                        if chat_str.ends_with("@lid") && alt_str.ends_with("@s.whatsapp.net") {
                            archive.record_lid_mapping_and_merge(account_id, &chat_str, &alt_str);
                        } else if alt_str.ends_with("@lid") && chat_str.ends_with("@s.whatsapp.net")
                        {
                            archive.record_lid_mapping_and_merge(account_id, &alt_str, &chat_str);
                        }
                    }
                    rec.chat_jid = archive.resolve_canonical_jid(account_id, &rec.chat_jid);
                    let is_group = rec.chat_jid.ends_with("@g.us");
                    let preview = preview_for_message(&rec);
                    let fallback_name = if !rec.from_me && !rec.sender_name.is_empty() && !is_group
                    {
                        rec.sender_name.clone()
                    } else {
                        friendly_jid(&rec.chat_jid)
                    };
                    let _ = archive.upsert_message(&rec);
                    if !rec.from_me
                        && !is_group
                        && !rec.sender_name.is_empty()
                        && !rec
                            .sender_name
                            .bytes()
                            .all(|b| b.is_ascii_digit() || b == b'+' || b == b' ')
                    {
                        let _ = archive.upsert_contact_name(
                            account_id,
                            &rec.chat_jid,
                            &rec.sender_name,
                        );
                    }
                    let _ = archive.touch_chat_on_message(
                        account_id,
                        &rec.chat_jid,
                        &fallback_name,
                        is_group,
                        &preview,
                        rec.timestamp,
                        !rec.from_me,
                    );
                    let _ = app.emit("wa:message", &rec);

                    // Update global unread badge & tray count.
                    let total = archive.total_unread(account_id);
                    let _ = app.emit(
                        "wa:unread",
                        serde_json::json!({ "account_id": account_id, "unread": total }),
                    );

                    // Fire native OS notification for incoming messages (hiding preview if chat is locked).
                    if !rec.from_me {
                        let locked = archive.is_chat_locked(account_id, &rec.chat_jid);
                        let notif_title = if locked {
                            "RustApp".to_string()
                        } else {
                            fallback_name.clone()
                        };
                        let notif_body = if locked {
                            "🔒 Locked chat message".to_string()
                        } else {
                            preview.clone()
                        };
                        crate::notify::deliver_native(app, account_id, &notif_title, &notif_body);
                    }
                } else if item.message.reaction_message.is_set() {
                    let rx = &*item.message.reaction_message;
                    if rx.key.is_set() {
                        let key = &*rx.key;
                        if let Some(target_id) = key.id.as_deref() {
                            let chat_jid = key
                                .remote_jid
                                .clone()
                                .unwrap_or_else(|| item.info.source.chat.to_string());
                            let sender = item.info.source.sender.to_string();
                            let emoji = rx.text.clone().unwrap_or_default();
                            if let Ok(list) = archive
                                .set_reaction(account_id, &chat_jid, target_id, &sender, &emoji)
                            {
                                let _ = app.emit(
                                    "wa:reaction",
                                    serde_json::json!({
                                        "account_id": account_id,
                                        "chat_jid": chat_jid,
                                        "message_id": target_id,
                                        "reactions": list
                                    }),
                                );
                            }
                        }
                    }
                } else if item.message.protocol_message.is_set() {
                    let proto = &*item.message.protocol_message;
                    if proto.key.is_set() {
                        let key = &*proto.key;
                        if let Some(target_id) = key.id.as_deref() {
                            let chat_jid = key
                                .remote_jid
                                .clone()
                                .unwrap_or_else(|| item.info.source.chat.to_string());
                            let is_revoke = proto
                                .r#type
                                .map(|t| format!("{t:?}").eq_ignore_ascii_case("revoke"))
                                .unwrap_or(false);
                            if is_revoke {
                                let _ =
                                    archive.mark_message_deleted(account_id, &chat_jid, target_id);
                                let _ = app.emit(
                                    "wa:message_deleted",
                                    serde_json::json!({
                                        "account_id": account_id,
                                        "chat_jid": chat_jid,
                                        "message_id": target_id
                                    }),
                                );
                            } else if proto.edited_message.is_set() {
                                if let Some(new_text) = extract_plain_text(&proto.edited_message) {
                                    let _ = archive.update_message_body_edited(
                                        account_id, &chat_jid, target_id, &new_text,
                                    );
                                    let _ = app.emit(
                                        "wa:message_edited",
                                        serde_json::json!({
                                            "account_id": account_id,
                                            "chat_jid": chat_jid,
                                            "message_id": target_id,
                                            "body": new_text
                                        }),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        Event::HistorySync(lazy_sync) => {
            let progress = lazy_sync.progress().unwrap_or(50);
            let _ = app.emit(
                "wa:history_progress",
                &HistoryProgressPayload {
                    account_id: account_id.to_string(),
                    progress,
                },
            );
            let sync_clone = lazy_sync.clone();
            let archive_bg = archive.clone();
            let acct_bg = account_id.to_string();
            let app_bg = app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(hs) = sync_clone.get() {
                    ingest_history_sync(&archive_bg, &acct_bg, hs);
                    let _ = app_bg.emit(
                        "wa:chats_updated",
                        serde_json::json!({ "account_id": acct_bg }),
                    );
                }
            })
            .await;
        }
        Event::Receipt(r) => {
            let status = match format!("{:?}", r.r#type).to_lowercase().as_str() {
                s if s.contains("read") || s.contains("played") => "read",
                _ => "delivered",
            };
            let chat_jid = r.source.chat.to_string();
            let ids: Vec<String> = r.message_ids.iter().map(|id| id.to_string()).collect();
            for mid in &ids {
                let _ = archive.update_message_status(account_id, &chat_jid, mid, status);
            }
            let _ = app.emit(
                "wa:receipt",
                &ReceiptPayload {
                    account_id: account_id.to_string(),
                    chat_jid,
                    message_ids: ids,
                    status: status.to_string(),
                },
            );
        }
        Event::ChatPresence(cp) => {
            let state = format!("{:?}", cp.state).to_lowercase();
            let _ = app.emit(
                "wa:typing",
                &TypingPayload {
                    account_id: account_id.to_string(),
                    chat_jid: cp.source.chat.to_string(),
                    sender_jid: cp.source.sender.to_string(),
                    state,
                },
            );
        }
        Event::Presence(p) => {
            let _ = app.emit(
                "wa:presence",
                &PresencePayload {
                    account_id: account_id.to_string(),
                    jid: p.from.to_string(),
                    online: p.status == PresenceStatus::Available,
                    last_seen: p.last_seen.map(|t| t.as_secs()),
                },
            );
        }
        Event::ContactUpdate(cu) => {
            if let Some(name) = cu
                .action
                .full_name
                .as_deref()
                .or(cu.action.first_name.as_deref())
                .filter(|s| !s.trim().is_empty())
            {
                let jid = cu.jid.to_string();
                let _ = archive.upsert_contact_name(account_id, &jid, name);
                if let Some(lid) = cu.action.lid_jid.as_deref() {
                    let _ = archive.upsert_contact_name(account_id, lid, name);
                }
                if let Some(pn) = cu.action.pn_jid.as_deref() {
                    let _ = archive.upsert_contact_name(account_id, pn, name);
                }
                let _ = app.emit(
                    "wa:chats_updated",
                    serde_json::json!({ "account_id": account_id }),
                );
            }
        }
        Event::Disconnected(_) => {
            if let Some(mgr) = app.try_state::<WaManager>() {
                mgr.update_status(
                    app,
                    AccountStatusPayload {
                        account_id: account_id.to_string(),
                        state: "connecting".into(),
                        qr_svg: None,
                        pair_code: None,
                        detail: Some("Reconnecting...".into()),
                    },
                );
            }
        }
        _ => {}
    }
}

fn ingest_history_sync(archive: &ArchiveDb, account_id: &str, hs: &wa::HistorySync) {
    // 1. Build LID <-> Phone Number map and ingest all pushnames.
    let mut lid_to_pn: HashMap<String, String> = HashMap::new();
    let mut pn_to_lid: HashMap<String, String> = HashMap::new();
    for m in &hs.phone_number_to_lid_mappings {
        if let (Some(pn), Some(lid)) = (m.pn_jid.as_ref(), m.lid_jid.as_ref()) {
            lid_to_pn.insert(lid.clone(), pn.clone());
            pn_to_lid.insert(pn.clone(), lid.clone());
            archive.record_lid_mapping_and_merge(account_id, lid, pn);
        }
    }

    let mut pushnames: HashMap<String, String> = HashMap::new();
    for p in &hs.pushnames {
        let jid = p.id.as_deref().unwrap_or("").trim();
        let name = p.pushname.as_deref().unwrap_or("").trim();
        if !jid.is_empty() && !name.is_empty() {
            pushnames.insert(jid.to_string(), name.to_string());
            let _ = archive.upsert_contact_name(account_id, jid, name);
            if let Some(lid) = pn_to_lid.get(jid) {
                pushnames.insert(lid.clone(), name.to_string());
                let _ = archive.upsert_contact_name(account_id, lid, name);
            }
            if let Some(pn) = lid_to_pn.get(jid) {
                pushnames.insert(pn.clone(), name.to_string());
                let _ = archive.upsert_contact_name(account_id, pn, name);
            }
        }
    }

    for conv in &hs.conversations {
        let raw_jid = conv.id.clone();
        if raw_jid.is_empty()
            || raw_jid == "status@broadcast"
            || raw_jid == "0@s.whatsapp.net"
            || raw_jid.ends_with("@newsletter")
        {
            continue;
        }
        let jid = archive.resolve_canonical_jid(account_id, &raw_jid);
        let is_group = jid.ends_with("@g.us");
        let mut msg_push_name: Option<String> = None;
        let last_ts = conv.conversation_timestamp.unwrap_or(0) as i64;
        let unread = conv.unread_count.unwrap_or(0);
        let pinned = conv.pinned.unwrap_or(0) > 0;
        let archived = conv.archived.unwrap_or(false);
        let muted = conv.mute_end_time.unwrap_or(0) > 0;

        let mut last_preview = String::new();
        let mut latest_msg_ts = last_ts;

        for hist_msg in &conv.messages {
            if !hist_msg.message.is_set() {
                continue;
            }
            let web_msg = &*hist_msg.message;
            let key = &web_msg.key;
            let Some(msg_id) = key.id.clone() else {
                continue;
            };
            if !web_msg.message.is_set() {
                continue;
            }
            let wa_msg = &*web_msg.message;
            let from_me = key.from_me.unwrap_or(false);
            let ts = web_msg.message_timestamp.unwrap_or(0) as i64;
            let sender_jid = web_msg
                .participant
                .clone()
                .or_else(|| key.participant.clone())
                .unwrap_or_else(|| jid.clone());
            if !from_me && !is_group && msg_push_name.is_none() {
                if let Some(pn) = web_msg
                    .push_name
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    msg_push_name = Some(pn.trim().to_string());
                }
            }
            let sender_name = web_msg
                .push_name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| pushnames.get(&sender_jid).cloned())
                .unwrap_or_else(|| friendly_jid(&sender_jid));

            if let Some((msg_type, body, media, quoted_id, quoted_body)) =
                extract_message_parts(wa_msg)
            {
                let rec = MessageRecord {
                    id: msg_id,
                    account_id: account_id.to_string(),
                    chat_jid: jid.clone(),
                    sender_jid,
                    sender_name,
                    from_me,
                    timestamp: ts,
                    msg_type,
                    body,
                    media,
                    quoted_id,
                    quoted_body,
                    status: "delivered".into(),
                    reactions: vec![],
                    edited: false,
                    deleted: false,
                };
                if ts >= latest_msg_ts {
                    latest_msg_ts = ts;
                    last_preview = preview_for_message(&rec);
                }
                let _ = archive.upsert_message(&rec);
            }
        }

        let name = conv
            .name
            .clone()
            .or_else(|| conv.display_name.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| pushnames.get(&jid).cloned())
            .or_else(|| {
                lid_to_pn
                    .get(&jid)
                    .and_then(|pn| pushnames.get(pn))
                    .cloned()
            })
            .or(msg_push_name)
            .unwrap_or_else(|| {
                lid_to_pn
                    .get(&jid)
                    .map(|pn| friendly_jid(pn))
                    .unwrap_or_else(|| friendly_jid(&jid))
            });

        let _ = archive.upsert_chat(&ChatRecord {
            account_id: account_id.to_string(),
            jid,
            name,
            is_group,
            avatar_path: None,
            last_message_preview: last_preview,
            last_message_ts: latest_msg_ts,
            unread_count: unread,
            pinned,
            muted,
            archived,
            locked: false,
            hidden: false,
        });
    }
}

fn friendly_jid(jid: &str) -> String {
    let user = jid.split('@').next().unwrap_or(jid);
    if jid.ends_with("@s.whatsapp.net")
        && user.len() >= 10
        && user.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("+{user}");
    }
    user.to_string()
}

fn preview_for_message(rec: &MessageRecord) -> String {
    if !rec.body.is_empty() {
        return rec.body.chars().take(120).collect();
    }
    match rec.msg_type.as_str() {
        "image" => "📷 Photo".into(),
        "video" => "🎥 Video".into(),
        "ptt" => "🎤 Voice message".into(),
        "audio" => "🎵 Audio".into(),
        "sticker" => "🎨 Sticker".into(),
        "document" => "📄 Document".into(),
        _ => String::new(),
    }
}

fn extract_plain_text(msg: &wa::Message) -> Option<String> {
    if let Some(c) = msg.conversation.as_ref() {
        return Some(c.clone());
    }
    if msg.extended_text_message.is_set() {
        return msg.extended_text_message.text.clone();
    }
    None
}

fn parse_inbound_message(
    account_id: &str,
    msg: &wa::Message,
    info: &whatsapp_rust::types::message::MessageInfo,
) -> Option<MessageRecord> {
    let (msg_type, body, media, quoted_id, quoted_body) = extract_message_parts(msg)?;
    let chat_jid = info.source.chat.to_string();
    let sender_jid = info.source.sender.to_string();
    let sender_name = if !info.push_name.trim().is_empty() {
        info.push_name.to_string()
    } else {
        friendly_jid(&sender_jid)
    };
    Some(MessageRecord {
        id: info.id.to_string(),
        account_id: account_id.to_string(),
        chat_jid,
        sender_jid,
        sender_name,
        from_me: info.source.is_from_me,
        timestamp: info.timestamp.as_secs(),
        msg_type,
        body,
        media,
        quoted_id,
        quoted_body,
        status: if info.source.is_from_me {
            "sent"
        } else {
            "delivered"
        }
        .into(),
        reactions: vec![],
        edited: false,
        deleted: false,
    })
}

fn b64_opt(bytes: Option<&Vec<u8>>) -> Option<String> {
    bytes.map(|b| base64::engine::general_purpose::STANDARD.encode(b))
}

fn extract_quote(
    ctx: &whatsapp_rust::waproto::protobuf::MessageField<wa::ContextInfo>,
) -> (Option<String>, Option<String>) {
    if !ctx.is_set() {
        return (None, None);
    }
    let qid = ctx.stanza_id.clone();
    let qbody = if ctx.quoted_message.is_set() {
        extract_plain_text(&ctx.quoted_message)
    } else {
        None
    };
    (qid, qbody)
}

#[allow(clippy::type_complexity)]
fn extract_message_parts(
    msg: &wa::Message,
) -> Option<(
    String,
    String,
    Option<MediaMeta>,
    Option<String>,
    Option<String>,
)> {
    // Note: Intentionally do NOT unwrap view_once_message / view_once_message_v2.
    if let Some(text) = msg.conversation.as_ref() {
        return Some(("text".into(), text.clone(), None, None, None));
    }
    if msg.extended_text_message.is_set() {
        let ext = &*msg.extended_text_message;
        let (qid, qbody) = extract_quote(&ext.context_info);
        return Some((
            "text".into(),
            ext.text.clone().unwrap_or_default(),
            None,
            qid,
            qbody,
        ));
    }
    if msg.image_message.is_set() {
        let img = &*msg.image_message;
        let (qid, qbody) = extract_quote(&img.context_info);
        let meta = MediaMeta {
            mime: img.mimetype.clone().unwrap_or_else(|| "image/jpeg".into()),
            file_name: None,
            file_size: img.file_length,
            duration_secs: None,
            local_path: None,
            direct_path: img.direct_path.clone(),
            media_key_b64: b64_opt(img.media_key.as_ref()),
            file_sha256_b64: b64_opt(img.file_sha256.as_ref()),
            file_enc_sha256_b64: b64_opt(img.file_enc_sha256.as_ref()),
            media_type: Some("image".into()),
        };
        return Some((
            "image".into(),
            img.caption.clone().unwrap_or_default(),
            Some(meta),
            qid,
            qbody,
        ));
    }
    if msg.video_message.is_set() {
        let vid = &*msg.video_message;
        let (qid, qbody) = extract_quote(&vid.context_info);
        let meta = MediaMeta {
            mime: vid.mimetype.clone().unwrap_or_else(|| "video/mp4".into()),
            file_name: None,
            file_size: vid.file_length,
            duration_secs: vid.seconds,
            local_path: None,
            direct_path: vid.direct_path.clone(),
            media_key_b64: b64_opt(vid.media_key.as_ref()),
            file_sha256_b64: b64_opt(vid.file_sha256.as_ref()),
            file_enc_sha256_b64: b64_opt(vid.file_enc_sha256.as_ref()),
            media_type: Some("video".into()),
        };
        return Some((
            "video".into(),
            vid.caption.clone().unwrap_or_default(),
            Some(meta),
            qid,
            qbody,
        ));
    }
    if msg.audio_message.is_set() {
        let aud = &*msg.audio_message;
        let (qid, qbody) = extract_quote(&aud.context_info);
        let is_ptt = aud.ptt.unwrap_or(false);
        let meta = MediaMeta {
            mime: aud
                .mimetype
                .clone()
                .unwrap_or_else(|| "audio/ogg; codecs=opus".into()),
            file_name: None,
            file_size: aud.file_length,
            duration_secs: aud.seconds,
            local_path: None,
            direct_path: aud.direct_path.clone(),
            media_key_b64: b64_opt(aud.media_key.as_ref()),
            file_sha256_b64: b64_opt(aud.file_sha256.as_ref()),
            file_enc_sha256_b64: b64_opt(aud.file_enc_sha256.as_ref()),
            media_type: Some("audio".into()),
        };
        return Some((
            if is_ptt { "ptt" } else { "audio" }.into(),
            String::new(),
            Some(meta),
            qid,
            qbody,
        ));
    }
    // Unwrap audioStickerMessage (FutureProofMessage wrapper for WhatsApp Sound Stickers)
    if msg.audio_sticker_message.is_set() {
        if let Some(inner) = msg.audio_sticker_message.message.as_option() {
            return extract_message_parts(inner);
        }
    }
    if msg.sticker_message.is_set() {
        let stk = &*msg.sticker_message;
        let (qid, qbody) = extract_quote(&stk.context_info);
        let meta = MediaMeta {
            mime: stk.mimetype.clone().unwrap_or_else(|| "image/webp".into()),
            file_name: None,
            file_size: stk.file_length,
            duration_secs: None,
            local_path: None,
            direct_path: stk.direct_path.clone(),
            media_key_b64: b64_opt(stk.media_key.as_ref()),
            file_sha256_b64: b64_opt(stk.file_sha256.as_ref()),
            file_enc_sha256_b64: b64_opt(stk.file_enc_sha256.as_ref()),
            media_type: Some("sticker".into()),
        };
        return Some(("sticker".into(), String::new(), Some(meta), qid, qbody));
    }
    if msg.document_message.is_set() {
        let doc = &*msg.document_message;
        let (qid, qbody) = extract_quote(&doc.context_info);
        let meta = MediaMeta {
            mime: doc
                .mimetype
                .clone()
                .unwrap_or_else(|| "application/octet-stream".into()),
            file_name: doc.file_name.clone(),
            file_size: doc.file_length,
            duration_secs: None,
            local_path: None,
            direct_path: doc.direct_path.clone(),
            media_key_b64: b64_opt(doc.media_key.as_ref()),
            file_sha256_b64: b64_opt(doc.file_sha256.as_ref()),
            file_enc_sha256_b64: b64_opt(doc.file_enc_sha256.as_ref()),
            media_type: Some("document".into()),
        };
        return Some((
            "document".into(),
            doc.caption
                .clone()
                .or_else(|| doc.file_name.clone())
                .unwrap_or_default(),
            Some(meta),
            qid,
            qbody,
        ));
    }
    None
}

pub fn parse_jid(raw: &str) -> Result<Jid, String> {
    raw.parse::<Jid>()
        .map_err(|e| format!("Invalid WhatsApp JID '{raw}': {e}"))
}

pub async fn send_text_msg(
    mgr: &WaManager,
    app: &AppHandle,
    account_id: &str,
    chat_jid: &str,
    text: &str,
    quoted_id: Option<String>,
    quoted_body: Option<String>,
) -> Result<MessageRecord, String> {
    let client = mgr.client_for(account_id)?;
    let jid = parse_jid(chat_jid)?;
    let mut wa_msg = wa::Message::default();
    if let Some(qid) = &quoted_id {
        let mut ctx = wa::ContextInfo::default();
        ctx.stanza_id = Some(qid.clone());
        if let Some(qb) = &quoted_body {
            let mut qm = wa::Message::default();
            qm.conversation = Some(qb.clone());
            ctx.quoted_message = Some(qm).into();
        }
        let mut ext = wa::message::ExtendedTextMessage::default();
        ext.text = Some(text.to_string());
        ext.context_info = Some(ctx).into();
        wa_msg.extended_text_message = Some(ext).into();
    } else {
        wa_msg.conversation = Some(text.to_string());
    }

    let res = client
        .send_message(jid, wa_msg)
        .await
        .map_err(|e| format!("Failed to send message: {e}"))?;

    let now = chrono::Utc::now().timestamp();
    let rec = MessageRecord {
        id: res.message_id.to_string(),
        account_id: account_id.to_string(),
        chat_jid: chat_jid.to_string(),
        sender_jid: "me".into(),
        sender_name: "Me".into(),
        from_me: true,
        timestamp: now,
        msg_type: "text".into(),
        body: text.to_string(),
        media: None,
        quoted_id,
        quoted_body,
        status: "sent".into(),
        reactions: vec![],
        edited: false,
        deleted: false,
    };
    let _ = mgr.archive.upsert_message(&rec);
    let _ = mgr.archive.touch_chat_on_message(
        account_id,
        chat_jid,
        &friendly_jid(chat_jid),
        chat_jid.ends_with("@g.us"),
        text,
        now,
        false,
    );
    let _ = app.emit("wa:message", &rec);
    Ok(rec)
}

#[allow(clippy::too_many_arguments)]
pub async fn send_media_bytes(
    mgr: &WaManager,
    app: &AppHandle,
    account_id: &str,
    chat_jid: &str,
    kind: &str,
    mime: &str,
    file_name: Option<String>,
    caption: String,
    duration_secs: Option<u32>,
    view_once: bool,
    is_animated_sticker: bool,
    thumbnail_bytes: Option<Vec<u8>>,
    width: Option<u32>,
    height: Option<u32>,
    sticker_audio: Option<(Vec<u8>, u32)>,
    raw_bytes: Vec<u8>,
) -> Result<MessageRecord, String> {
    let client = mgr.client_for(account_id)?;
    let jid = parse_jid(chat_jid)?;

    let (bytes, media_type, effective_mime) = match kind {
        "sticker" => (
            if is_animated_sticker {
                raw_bytes
            } else {
                media::encode_webp_sticker(&raw_bytes)?
            },
            MediaType::Sticker,
            "image/webp".to_string(),
        ),
        "image" => (raw_bytes, MediaType::Image, mime.to_string()),
        "video" | "gif" => (raw_bytes, MediaType::Video, mime.to_string()),
        "ptt" | "audio" => {
            if mime.contains("webm") || !raw_bytes.starts_with(b"OggS") {
                match ogg_remux::webm_opus_to_ogg(&raw_bytes) {
                    Ok(ogg) => (ogg, MediaType::Audio, "audio/ogg; codecs=opus".to_string()),
                    Err(_) => (raw_bytes, MediaType::Audio, mime.to_string()),
                }
            } else {
                (
                    raw_bytes,
                    MediaType::Audio,
                    "audio/ogg; codecs=opus".to_string(),
                )
            }
        }
        _ => (raw_bytes, MediaType::Document, mime.to_string()),
    };

    let now_ts = chrono::Utc::now().timestamp();
    let file_len = bytes.len() as u64;
    let upload = client
        .upload(bytes.clone(), media_type, UploadOptions::new())
        .await
        .map_err(|e| format!("Failed to upload media: {e}"))?;

    let mut wa_msg = wa::Message::default();
    match kind {
        "sticker" => {
            let mut m = wa::message::StickerMessage::default();
            m.url = Some(upload.url.clone());
            m.direct_path = Some(upload.direct_path.clone());
            m.media_key = Some(upload.media_key.to_vec());
            m.media_key_timestamp = Some(now_ts);
            m.file_sha256 = Some(upload.file_sha256.to_vec());
            m.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
            m.file_length = Some(file_len);
            m.mimetype = Some("image/webp".into());
            m.width = Some(512);
            m.height = Some(512);
            m.is_animated = Some(is_animated_sticker);
            m.is_avatar = Some(false);
            m.is_ai_sticker = Some(false);
            m.is_lottie = Some(false);
            m.sticker_sent_ts = Some(chrono::Utc::now().timestamp_millis());
            if let Some((raw_audio, audio_secs)) = sticker_audio {
                let ogg_bytes = ogg_remux::webm_opus_to_ogg(&raw_audio).unwrap_or(raw_audio);
                let aud_len = ogg_bytes.len() as u64;
                if let Ok(aud_up) = client
                    .upload(ogg_bytes, MediaType::Audio, UploadOptions::new())
                    .await
                {
                    let mut aud = wa::message::AudioMessage::default();
                    aud.url = Some(aud_up.url.clone());
                    aud.direct_path = Some(aud_up.direct_path.clone());
                    aud.media_key = Some(aud_up.media_key.to_vec());
                    aud.media_key_timestamp = Some(now_ts);
                    aud.file_sha256 = Some(aud_up.file_sha256.to_vec());
                    aud.file_enc_sha256 = Some(aud_up.file_enc_sha256.to_vec());
                    aud.file_length = Some(aud_len);
                    aud.mimetype = Some("audio/ogg; codecs=opus".into());
                    aud.ptt = Some(false);
                    aud.seconds = Some(audio_secs.max(1));
                    m.audio = Some(wa::message::sticker_message::Audio::AudioMessage(Box::new(
                        aud,
                    )));
                }
            }
            wa_msg.sticker_message = Some(m).into();
        }
        "image" => {
            let mut m = wa::message::ImageMessage::default();
            m.url = Some(upload.url.clone());
            m.direct_path = Some(upload.direct_path.clone());
            m.media_key = Some(upload.media_key.to_vec());
            m.media_key_timestamp = Some(now_ts);
            m.file_sha256 = Some(upload.file_sha256.to_vec());
            m.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
            m.file_length = Some(file_len);
            m.mimetype = Some(effective_mime.clone());
            m.width = width;
            m.height = height;
            m.jpeg_thumbnail = thumbnail_bytes;
            m.caption = (!caption.is_empty()).then_some(caption.clone());
            if view_once {
                m.view_once = Some(true);
                let mut inner = wa::Message::default();
                inner.image_message = Some(m).into();
                let mut fp = wa::message::FutureProofMessage::default();
                fp.message = Some(inner).into();
                wa_msg.view_once_message_v2 = Some(fp).into();
            } else {
                wa_msg.image_message = Some(m).into();
            }
        }
        "video" | "gif" => {
            let mut m = wa::message::VideoMessage::default();
            m.url = Some(upload.url.clone());
            m.direct_path = Some(upload.direct_path.clone());
            m.media_key = Some(upload.media_key.to_vec());
            m.media_key_timestamp = Some(now_ts);
            m.file_sha256 = Some(upload.file_sha256.to_vec());
            m.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
            m.file_length = Some(file_len);
            m.mimetype = Some(effective_mime.clone());
            m.seconds = duration_secs.or(Some(1));
            m.width = width;
            m.height = height;
            m.jpeg_thumbnail = thumbnail_bytes;
            if kind == "gif" {
                m.gif_playback = Some(true);
            }
            m.caption = (!caption.is_empty()).then_some(caption.clone());
            if view_once && kind == "video" {
                m.view_once = Some(true);
                let mut inner = wa::Message::default();
                inner.video_message = Some(m).into();
                let mut fp = wa::message::FutureProofMessage::default();
                fp.message = Some(inner).into();
                wa_msg.view_once_message_v2 = Some(fp).into();
            } else {
                wa_msg.video_message = Some(m).into();
            }
        }
        "ptt" | "audio" => {
            let mut m = wa::message::AudioMessage::default();
            m.url = Some(upload.url.clone());
            m.direct_path = Some(upload.direct_path.clone());
            m.media_key = Some(upload.media_key.to_vec());
            m.media_key_timestamp = Some(now_ts);
            m.file_sha256 = Some(upload.file_sha256.to_vec());
            m.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
            m.file_length = Some(file_len);
            m.mimetype = Some(effective_mime.clone());
            m.ptt = Some(kind == "ptt");
            m.seconds = duration_secs.or(Some(1));
            if kind == "ptt" {
                m.waveform = Some(ogg_remux::simple_waveform(&bytes));
            }
            wa_msg.audio_message = Some(m).into();
        }
        _ => {
            let mut m = wa::message::DocumentMessage::default();
            m.url = Some(upload.url.clone());
            m.direct_path = Some(upload.direct_path.clone());
            m.media_key = Some(upload.media_key.to_vec());
            m.media_key_timestamp = Some(now_ts);
            m.file_sha256 = Some(upload.file_sha256.to_vec());
            m.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
            m.file_length = Some(file_len);
            m.mimetype = Some(effective_mime.clone());
            m.file_name = file_name.clone();
            m.caption = (!caption.is_empty()).then_some(caption.clone());
            wa_msg.document_message = Some(m).into();
        }
    };

    let res = client
        .send_message(jid, wa_msg)
        .await
        .map_err(|e| format!("Failed to send media message: {e}"))?;

    let ext = mime_to_ext(&effective_mime);
    let cached_path = if view_once {
        None
    } else {
        media::save_bytes_to_dir(
            &mgr.media_dir(account_id),
            &format!("{}.{ext}", res.message_id),
            &bytes,
        )
        .ok()
        .map(|p| p.to_string_lossy().to_string())
    };

    let now = chrono::Utc::now().timestamp();
    let rec = MessageRecord {
        id: res.message_id.to_string(),
        account_id: account_id.to_string(),
        chat_jid: chat_jid.to_string(),
        sender_jid: "me".into(),
        sender_name: "Me".into(),
        from_me: true,
        timestamp: now,
        msg_type: if view_once {
            "text".into()
        } else {
            kind.to_string()
        },
        body: if view_once {
            "① Tek gönderimlik medya".to_string()
        } else {
            caption.clone()
        },
        media: if view_once {
            None
        } else {
            Some(MediaMeta {
                mime: effective_mime,
                file_name,
                file_size: Some(file_len),
                duration_secs,
                local_path: cached_path,
                direct_path: Some(upload.direct_path),
                media_key_b64: Some(
                    base64::engine::general_purpose::STANDARD.encode(upload.media_key),
                ),
                file_sha256_b64: Some(
                    base64::engine::general_purpose::STANDARD.encode(upload.file_sha256),
                ),
                file_enc_sha256_b64: Some(
                    base64::engine::general_purpose::STANDARD.encode(upload.file_enc_sha256),
                ),
                media_type: Some(kind.to_string()),
            })
        },
        quoted_id: None,
        quoted_body: None,
        status: "sent".into(),
        reactions: vec![],
        edited: false,
        deleted: false,
    };
    let preview = preview_for_message(&rec);
    let _ = mgr.archive.upsert_message(&rec);
    let _ = mgr.archive.touch_chat_on_message(
        account_id,
        chat_jid,
        &friendly_jid(chat_jid),
        chat_jid.ends_with("@g.us"),
        &preview,
        now,
        false,
    );
    let _ = app.emit("wa:message", &rec);
    Ok(rec)
}

pub async fn download_media_data_url(
    mgr: &WaManager,
    account_id: &str,
    chat_jid: &str,
    msg_id: &str,
    meta: &MediaMeta,
) -> Result<String, String> {
    if let Some(local) = meta.local_path.as_deref() {
        let p = PathBuf::from(local);
        if p.exists() {
            return media::file_to_data_url(&p, &meta.mime);
        }
    }

    let client = mgr.client_for(account_id)?;
    let direct_path = meta
        .direct_path
        .as_deref()
        .ok_or("Missing direct_path for media download")?;
    let media_key = base64::engine::general_purpose::STANDARD
        .decode(meta.media_key_b64.as_deref().ok_or("Missing media_key")?)
        .map_err(|e| e.to_string())?;
    let file_sha256 = base64::engine::general_purpose::STANDARD
        .decode(
            meta.file_sha256_b64
                .as_deref()
                .ok_or("Missing file_sha256")?,
        )
        .map_err(|e| e.to_string())?;
    let file_enc_sha256 = base64::engine::general_purpose::STANDARD
        .decode(
            meta.file_enc_sha256_b64
                .as_deref()
                .ok_or("Missing file_enc_sha256")?,
        )
        .map_err(|e| e.to_string())?;
    let mtype = match meta.media_type.as_deref().unwrap_or("document") {
        "image" => MediaType::Image,
        "video" => MediaType::Video,
        "audio" | "ptt" => MediaType::Audio,
        "sticker" => MediaType::Sticker,
        _ => MediaType::Document,
    };

    let params = DownloadParams::encrypted(
        direct_path,
        &media_key,
        &file_sha256,
        &file_enc_sha256,
        meta.file_size.unwrap_or(0),
        mtype,
    )
    .map_err(|e| format!("Invalid media download metadata: {e}"))?;

    let bytes = client
        .download(&params, DownloadLimits::default())
        .await
        .map_err(|e| format!("Media download failed: {e}"))?;

    let ext = mime_to_ext(&meta.mime);
    let saved = media::save_bytes_to_dir(
        &mgr.media_dir(account_id),
        &format!("{msg_id}.{ext}"),
        &bytes,
    )?;
    let _ = mgr.archive.update_message_media_local_path(
        account_id,
        chat_jid,
        msg_id,
        &saved.to_string_lossy(),
    );
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{};base64,{b64}", meta.mime))
}

fn mime_to_ext(mime: &str) -> &'static str {
    let m = mime.split(';').next().unwrap_or("").trim().to_lowercase();
    match m.as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/ogg" => "ogg",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/webm" => "webm",
        "audio/wav" => "wav",
        "application/pdf" => "pdf",
        _ => "bin",
    }
}
