//! Encrypted local SQLite archive for RustApp v2.0.
//!
//! Stores chats, messages (AES-256-GCM encrypted bodies), contacts, local
//! Sticker Studio items, Quick Voice Clips, and Per-Chat Lock / Hidden flags.

use super::crypto::ArchiveCipher;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRecord {
    pub account_id: String,
    pub jid: String,
    pub name: String,
    pub is_group: bool,
    pub avatar_path: Option<String>,
    pub last_message_preview: String,
    pub last_message_ts: i64,
    pub unread_count: u32,
    pub pinned: bool,
    pub muted: bool,
    pub archived: bool,
    pub locked: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaMeta {
    pub mime: String,
    pub file_name: Option<String>,
    pub file_size: Option<u64>,
    pub duration_secs: Option<u32>,
    pub local_path: Option<String>,
    pub direct_path: Option<String>,
    pub media_key_b64: Option<String>,
    pub file_sha256_b64: Option<String>,
    pub file_enc_sha256_b64: Option<String>,
    pub media_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReactionItem {
    pub sender: String,
    pub emoji: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageRecord {
    pub id: String,
    pub account_id: String,
    pub chat_jid: String,
    pub sender_jid: String,
    pub sender_name: String,
    pub from_me: bool,
    pub timestamp: i64,
    /// `text`, `image`, `video`, `audio`, `ptt`, `sticker`, `document`, `system`
    pub msg_type: String,
    pub body: String,
    pub media: Option<MediaMeta>,
    pub quoted_id: Option<String>,
    pub quoted_body: Option<String>,
    /// `pending`, `sent`, `delivered`, `read`, `failed`
    pub status: String,
    pub reactions: Vec<ReactionItem>,
    pub edited: bool,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactRecord {
    pub account_id: String,
    pub jid: String,
    pub name: String,
    pub avatar_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub chat_jid: String,
    pub chat_name: String,
    pub message_id: String,
    pub sender_name: String,
    pub body: String,
    pub timestamp: i64,
    pub from_me: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StickerItem {
    pub id: String,
    pub name: String,
    pub file_path: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceClipItem {
    pub id: String,
    pub name: String,
    pub file_path: String,
    pub mime: String,
    pub duration_secs: u32,
    pub created_at: i64,
}

pub struct ArchiveDb {
    conn: Mutex<Connection>,
    cipher: ArchiveCipher,
}

impl ArchiveDb {
    pub fn open(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("Failed to create archive dir: {e}"))?;
        let cipher = ArchiveCipher::load_or_create(dir)?;
        let db_path = dir.join("archive.db");
        let conn =
            Connection::open(&db_path).map_err(|e| format!("Failed to open archive.db: {e}"))?;
        let db = Self {
            conn: Mutex::new(conn),
            cipher,
        };
        db.migrate()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let db = Self {
            conn: Mutex::new(conn),
            cipher: ArchiveCipher::from_bytes([42u8; 32]),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;

             CREATE TABLE IF NOT EXISTS chats (
                 account_id TEXT NOT NULL,
                 jid TEXT NOT NULL,
                 name TEXT NOT NULL,
                 is_group INTEGER NOT NULL DEFAULT 0,
                 avatar_path TEXT,
                 last_preview_enc TEXT NOT NULL DEFAULT '',
                 last_ts INTEGER NOT NULL DEFAULT 0,
                 unread_count INTEGER NOT NULL DEFAULT 0,
                 pinned INTEGER NOT NULL DEFAULT 0,
                 muted INTEGER NOT NULL DEFAULT 0,
                 archived INTEGER NOT NULL DEFAULT 0,
                 locked INTEGER NOT NULL DEFAULT 0,
                 hidden INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (account_id, jid)
             );

             CREATE INDEX IF NOT EXISTS idx_chats_sort
                 ON chats (account_id, pinned DESC, last_ts DESC);

             CREATE TABLE IF NOT EXISTS messages (
                 account_id TEXT NOT NULL,
                 id TEXT NOT NULL,
                 chat_jid TEXT NOT NULL,
                 sender_jid TEXT NOT NULL,
                 sender_name TEXT NOT NULL,
                 from_me INTEGER NOT NULL DEFAULT 0,
                 timestamp INTEGER NOT NULL,
                 msg_type TEXT NOT NULL DEFAULT 'text',
                 body_enc TEXT NOT NULL DEFAULT '',
                 media_json TEXT,
                 quoted_id TEXT,
                 quoted_body_enc TEXT,
                 status TEXT NOT NULL DEFAULT 'sent',
                 reactions_json TEXT NOT NULL DEFAULT '[]',
                 edited INTEGER NOT NULL DEFAULT 0,
                 deleted INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (account_id, chat_jid, id)
             );

             CREATE INDEX IF NOT EXISTS idx_messages_chat_ts
                 ON messages (account_id, chat_jid, timestamp DESC);

             CREATE TABLE IF NOT EXISTS contacts (
                 account_id TEXT NOT NULL,
                 jid TEXT NOT NULL,
                 name TEXT NOT NULL,
                 avatar_path TEXT,
                 PRIMARY KEY (account_id, jid)
             );

             CREATE TABLE IF NOT EXISTS lid_map (
                 account_id TEXT NOT NULL,
                 lid_jid TEXT NOT NULL,
                 pn_jid TEXT NOT NULL,
                 PRIMARY KEY (account_id, lid_jid)
             );

             CREATE TABLE IF NOT EXISTS stickers (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 file_path TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS voice_clips (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 file_path TEXT NOT NULL,
                 mime TEXT NOT NULL,
                 duration_secs INTEGER NOT NULL DEFAULT 0,
                 created_at INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS kv_meta (
                 k TEXT PRIMARY KEY,
                 v TEXT NOT NULL
             );",
        )
        .map_err(|e| format!("Archive DB migration failed: {e}"))
    }

    pub fn upsert_chat(&self, chat: &ChatRecord) -> Result<(), String> {
        let preview_enc = self.cipher.encrypt(&chat.last_message_preview)?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO chats (
                 account_id, jid, name, is_group, avatar_path, last_preview_enc,
                 last_ts, unread_count, pinned, muted, archived, locked, hidden
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(account_id, jid) DO UPDATE SET
                 name = CASE WHEN excluded.name != '' AND excluded.name != excluded.jid THEN excluded.name ELSE chats.name END,
                 avatar_path = COALESCE(excluded.avatar_path, chats.avatar_path),
                 last_preview_enc = CASE WHEN excluded.last_ts >= chats.last_ts AND excluded.last_preview_enc != '' THEN excluded.last_preview_enc ELSE chats.last_preview_enc END,
                 last_ts = MAX(chats.last_ts, excluded.last_ts),
                 unread_count = excluded.unread_count,
                 pinned = excluded.pinned,
                 muted = excluded.muted,
                 archived = excluded.archived",
            params![
                chat.account_id,
                chat.jid,
                chat.name,
                chat.is_group as i32,
                chat.avatar_path,
                preview_enc,
                chat.last_message_ts,
                chat.unread_count,
                chat.pinned as i32,
                chat.muted as i32,
                chat.archived as i32,
                chat.locked as i32,
                chat.hidden as i32,
            ],
        )
        .map_err(|e| format!("upsert_chat failed: {e}"))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn touch_chat_on_message(
        &self,
        account_id: &str,
        chat_jid: &str,
        fallback_name: &str,
        is_group: bool,
        preview: &str,
        ts: i64,
        increment_unread: bool,
    ) -> Result<(), String> {
        let preview_enc = self.cipher.encrypt(preview)?;
        let inc: u32 = if increment_unread { 1 } else { 0 };
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO chats (
                 account_id, jid, name, is_group, last_preview_enc, last_ts, unread_count
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(account_id, jid) DO UPDATE SET
                 name = CASE WHEN chats.name = chats.jid AND excluded.name != '' THEN excluded.name ELSE chats.name END,
                 last_preview_enc = CASE WHEN excluded.last_ts >= chats.last_ts THEN excluded.last_preview_enc ELSE chats.last_preview_enc END,
                 last_ts = MAX(chats.last_ts, excluded.last_ts),
                 unread_count = chats.unread_count + ?7",
            params![account_id, chat_jid, fallback_name, is_group as i32, preview_enc, ts, inc],
        )
        .map_err(|e| format!("touch_chat_on_message failed: {e}"))?;
        Ok(())
    }

    pub fn resolve_canonical_jid(&self, account_id: &str, raw_jid: &str) -> String {
        if !raw_jid.ends_with("@lid") {
            return raw_jid.to_string();
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row(
            "SELECT pn_jid FROM lid_map WHERE account_id = ?1 AND lid_jid = ?2",
            params![account_id, raw_jid],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or_else(|| raw_jid.to_string())
    }

    /// Record a `lid_jid -> pn_jid` mapping and merge any existing duplicate `@lid`
    /// chat/messages into the canonical `@s.whatsapp.net` chat. Returns `true` if a
    /// duplicate `@lid` chat row was merged and removed.
    pub fn record_lid_mapping_and_merge(
        &self,
        account_id: &str,
        lid_raw: &str,
        pn_raw: &str,
    ) -> bool {
        let strip_dev = |s: &str| -> String {
            if let Some((user_dev, domain)) = s.split_once('@') {
                let user = user_dev.split(':').next().unwrap_or(user_dev);
                format!("{user}@{domain}")
            } else {
                s.to_string()
            }
        };
        let lid = strip_dev(lid_raw.trim());
        let pn = strip_dev(pn_raw.trim());
        if !lid.ends_with("@lid") || !pn.ends_with("@s.whatsapp.net") || lid == pn {
            return false;
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let _ = conn.execute(
            "INSERT OR REPLACE INTO lid_map (account_id, lid_jid, pn_jid) VALUES (?1, ?2, ?3)",
            params![account_id, lid, pn],
        );

        // Copy contact name from lid -> pn if pn has no contact entry yet.
        if let Ok(Some(lid_cname)) = conn
            .query_row(
                "SELECT name FROM contacts WHERE account_id = ?1 AND jid = ?2",
                params![account_id, lid],
                |r| r.get::<_, String>(0),
            )
            .optional()
        {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO contacts (account_id, jid, name) VALUES (?1, ?2, ?3)",
                params![account_id, pn, lid_cname],
            );
        }

        // Check if a duplicate @lid chat row exists.
        type ChatRowTuple = (String, i64, String, i64, i64, i64, i64, i64, i64, i64);
        let lid_chat: Option<ChatRowTuple> = conn
            .query_row(
                "SELECT name, is_group, last_preview_enc, last_ts, unread_count, pinned, muted, archived, locked, hidden
                 FROM chats WHERE account_id = ?1 AND jid = ?2",
                params![account_id, lid],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten();

        // Move any messages from @lid -> @s.whatsapp.net.
        let _ = conn.execute(
            "UPDATE OR IGNORE messages SET chat_jid = ?1 WHERE account_id = ?2 AND chat_jid = ?3",
            params![pn, account_id, lid],
        );
        let _ = conn.execute(
            "DELETE FROM messages WHERE account_id = ?1 AND chat_jid = ?2",
            params![account_id, lid],
        );

        let Some((
            lid_name,
            lid_is_group,
            lid_preview,
            lid_ts,
            lid_unread,
            lid_pinned,
            lid_muted,
            lid_archived,
            lid_locked,
            lid_hidden,
        )) = lid_chat
        else {
            return false;
        };

        let pn_chat: Option<(String, String, i64)> = conn
            .query_row(
                "SELECT name, last_preview_enc, last_ts FROM chats WHERE account_id = ?1 AND jid = ?2",
                params![account_id, pn],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();

        if let Some((_pn_name, _pn_preview, pn_ts)) = pn_chat {
            let _ = conn.execute(
                "UPDATE chats SET
                    last_preview_enc = CASE WHEN ?3 >= last_ts AND ?4 != '' THEN ?4 ELSE last_preview_enc END,
                    last_ts = MAX(last_ts, ?3),
                    unread_count = unread_count + ?5,
                    pinned = MAX(pinned, ?6),
                    muted = MAX(muted, ?7),
                    archived = MAX(archived, ?8),
                    locked = MAX(locked, ?9),
                    hidden = MAX(hidden, ?10)
                 WHERE account_id = ?1 AND jid = ?2",
                params![
                    account_id,
                    pn,
                    lid_ts.max(pn_ts),
                    lid_preview,
                    lid_unread,
                    lid_pinned,
                    lid_muted,
                    lid_archived,
                    lid_locked,
                    lid_hidden
                ],
            );
        } else {
            let _ = conn.execute(
                "INSERT INTO chats (account_id, jid, name, is_group, last_preview_enc, last_ts, unread_count, pinned, muted, archived, locked, hidden)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    account_id,
                    pn,
                    lid_name,
                    lid_is_group,
                    lid_preview,
                    lid_ts,
                    lid_unread,
                    lid_pinned,
                    lid_muted,
                    lid_archived,
                    lid_locked,
                    lid_hidden
                ],
            );
        }

        let _ = conn.execute(
            "DELETE FROM chats WHERE account_id = ?1 AND jid = ?2",
            params![account_id, lid],
        );
        true
    }

    pub fn upsert_contact_name(
        &self,
        account_id: &str,
        jid: &str,
        name: &str,
    ) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() || jid.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO contacts (account_id, jid, name) VALUES (?1, ?2, ?3)
             ON CONFLICT(account_id, jid) DO UPDATE SET name = excluded.name",
            params![account_id, jid, trimmed],
        )
        .map_err(|e| e.to_string())?;
        // Upgrade chat display name if it is still a raw JID or phone/LID digits.
        conn.execute(
            "UPDATE chats SET name = ?1
             WHERE account_id = ?2 AND jid = ?3
               AND (name = jid OR name GLOB '[0-9+ ]*')",
            params![trimmed, account_id, jid],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_contacts(&self, account_id: &str) -> Result<Vec<ContactRecord>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT account_id, jid, name, avatar_path
                 FROM contacts
                 WHERE account_id = ?1 AND jid != '0@s.whatsapp.net' AND jid != 'status@broadcast'
                 ORDER BY LOWER(name) ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![account_id], |r| {
                Ok(ContactRecord {
                    account_id: r.get(0)?,
                    jid: r.get(1)?,
                    name: r.get(2)?,
                    avatar_path: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn contacts_count(&self, account_id: &str) -> u32 {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row(
            "SELECT COUNT(*) FROM contacts WHERE account_id = ?1",
            params![account_id],
            |r| r.get::<_, u32>(0),
        )
        .unwrap_or(0)
    }

    pub fn list_chats(
        &self,
        account_id: &str,
        include_hidden: bool,
    ) -> Result<Vec<ChatRecord>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let sql = if include_hidden {
            "SELECT c.account_id, c.jid,
                    CASE WHEN (c.name = c.jid OR c.name GLOB '[0-9+ ]*') AND ct.name IS NOT NULL AND ct.name != ''
                         THEN ct.name ELSE c.name END AS display_name,
                    c.is_group, c.avatar_path, c.last_preview_enc,
                    c.last_ts, c.unread_count, c.pinned, c.muted, c.archived, c.locked, c.hidden
             FROM chats c
             LEFT JOIN contacts ct ON ct.account_id = c.account_id AND ct.jid = c.jid
             WHERE c.account_id = ?1 AND c.jid != '0@s.whatsapp.net' AND c.jid != 'status@broadcast'
             ORDER BY c.pinned DESC, c.last_ts DESC"
        } else {
            "SELECT c.account_id, c.jid,
                    CASE WHEN (c.name = c.jid OR c.name GLOB '[0-9+ ]*') AND ct.name IS NOT NULL AND ct.name != ''
                         THEN ct.name ELSE c.name END AS display_name,
                    c.is_group, c.avatar_path, c.last_preview_enc,
                    c.last_ts, c.unread_count, c.pinned, c.muted, c.archived, c.locked, c.hidden
             FROM chats c
             LEFT JOIN contacts ct ON ct.account_id = c.account_id AND ct.jid = c.jid
             WHERE c.account_id = ?1 AND c.hidden = 0 AND c.jid != '0@s.whatsapp.net' AND c.jid != 'status@broadcast'
             ORDER BY c.pinned DESC, c.last_ts DESC"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![account_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i32>(3)? != 0,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, u32>(7)?,
                    row.get::<_, i32>(8)? != 0,
                    row.get::<_, i32>(9)? != 0,
                    row.get::<_, i32>(10)? != 0,
                    row.get::<_, i32>(11)? != 0,
                    row.get::<_, i32>(12)? != 0,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut out = Vec::new();
        for r in rows {
            let (
                account_id,
                jid,
                name,
                is_group,
                avatar_path,
                preview_enc,
                last_message_ts,
                unread_count,
                pinned,
                muted,
                archived,
                locked,
                hidden,
            ) = r.map_err(|e| e.to_string())?;
            let preview = self.cipher.decrypt(&preview_enc).unwrap_or_default();
            out.push(ChatRecord {
                account_id,
                jid,
                name,
                is_group,
                avatar_path,
                last_message_preview: preview,
                last_message_ts,
                unread_count,
                pinned,
                muted,
                archived,
                locked,
                hidden,
            });
        }
        Ok(out)
    }

    pub fn total_unread(&self, account_id: &str) -> u32 {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row(
            "SELECT COALESCE(SUM(unread_count), 0) FROM chats WHERE account_id = ?1 AND muted = 0 AND archived = 0",
            params![account_id],
            |r| r.get::<_, u32>(0),
        )
        .unwrap_or(0)
    }

    pub fn mark_chat_read(&self, account_id: &str, chat_jid: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE chats SET unread_count = 0 WHERE account_id = ?1 AND jid = ?2",
            params![account_id, chat_jid],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_chat_flag(
        &self,
        account_id: &str,
        chat_jid: &str,
        column: &str,
        value: bool,
    ) -> Result<(), String> {
        let col = match column {
            "pinned" => "pinned",
            "muted" => "muted",
            "archived" => "archived",
            "locked" => "locked",
            "hidden" => "hidden",
            _ => return Err("Invalid chat flag".into()),
        };
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let sql = format!("UPDATE chats SET {col} = ?1 WHERE account_id = ?2 AND jid = ?3");
        conn.execute(&sql, params![value as i32, account_id, chat_jid])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn is_chat_locked(&self, account_id: &str, chat_jid: &str) -> bool {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row(
            "SELECT locked FROM chats WHERE account_id = ?1 AND jid = ?2",
            params![account_id, chat_jid],
            |r| r.get::<_, i32>(0),
        )
        .map(|v| v != 0)
        .unwrap_or(false)
    }

    pub fn upsert_message(&self, msg: &MessageRecord) -> Result<(), String> {
        let body_enc = self.cipher.encrypt(&msg.body)?;
        let quoted_body_enc = match &msg.quoted_body {
            Some(q) if !q.is_empty() => Some(self.cipher.encrypt(q)?),
            _ => None,
        };
        let media_json = match &msg.media {
            Some(m) => Some(serde_json::to_string(m).map_err(|e| e.to_string())?),
            None => None,
        };
        let reactions_json = serde_json::to_string(&msg.reactions).map_err(|e| e.to_string())?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO messages (
                 account_id, id, chat_jid, sender_jid, sender_name, from_me,
                 timestamp, msg_type, body_enc, media_json, quoted_id,
                 quoted_body_enc, status, reactions_json, edited, deleted
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(account_id, chat_jid, id) DO UPDATE SET
                 body_enc = excluded.body_enc,
                 media_json = COALESCE(excluded.media_json, messages.media_json),
                 status = excluded.status,
                 reactions_json = excluded.reactions_json,
                 edited = excluded.edited,
                 deleted = excluded.deleted",
            params![
                msg.account_id,
                msg.id,
                msg.chat_jid,
                msg.sender_jid,
                msg.sender_name,
                msg.from_me as i32,
                msg.timestamp,
                msg.msg_type,
                body_enc,
                media_json,
                msg.quoted_id,
                quoted_body_enc,
                msg.status,
                reactions_json,
                msg.edited as i32,
                msg.deleted as i32,
            ],
        )
        .map_err(|e| format!("upsert_message failed: {e}"))?;
        Ok(())
    }

    pub fn get_messages(
        &self,
        account_id: &str,
        chat_jid: &str,
        limit: u32,
        before_ts: Option<i64>,
    ) -> Result<Vec<MessageRecord>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let cap = limit.clamp(1, 500);
        let mut stmt = if before_ts.is_some() {
            conn.prepare(
                "SELECT id, account_id, chat_jid, sender_jid, sender_name, from_me,
                        timestamp, msg_type, body_enc, media_json, quoted_id,
                        quoted_body_enc, status, reactions_json, edited, deleted
                 FROM messages
                 WHERE account_id = ?1 AND chat_jid = ?2 AND timestamp < ?3
                 ORDER BY timestamp DESC
                 LIMIT ?4",
            )
            .map_err(|e| e.to_string())?
        } else {
            conn.prepare(
                "SELECT id, account_id, chat_jid, sender_jid, sender_name, from_me,
                        timestamp, msg_type, body_enc, media_json, quoted_id,
                        quoted_body_enc, status, reactions_json, edited, deleted
                 FROM messages
                 WHERE account_id = ?1 AND chat_jid = ?2
                 ORDER BY timestamp DESC
                 LIMIT ?3",
            )
            .map_err(|e| e.to_string())?
        };

        type RawRow = (
            String,
            String,
            String,
            String,
            String,
            bool,
            i64,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            String,
            String,
            bool,
            bool,
        );

        let mapper = |row: &rusqlite::Row<'_>| -> rusqlite::Result<RawRow> {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get::<_, i32>(5)? != 0,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
                row.get(12)?,
                row.get(13)?,
                row.get::<_, i32>(14)? != 0,
                row.get::<_, i32>(15)? != 0,
            ))
        };

        let raw_rows: Vec<RawRow> = if let Some(ts) = before_ts {
            stmt.query_map(params![account_id, chat_jid, ts, cap], mapper)
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        } else {
            stmt.query_map(params![account_id, chat_jid, cap], mapper)
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        };

        let mut out = Vec::with_capacity(raw_rows.len());
        for (
            id,
            account_id,
            chat_jid,
            sender_jid,
            sender_name,
            from_me,
            timestamp,
            msg_type,
            body_enc,
            media_json,
            quoted_id,
            quoted_body_enc,
            status,
            reactions_json,
            edited,
            deleted,
        ) in raw_rows.into_iter().rev()
        {
            let body = self.cipher.decrypt(&body_enc).unwrap_or_default();
            let quoted_body = quoted_body_enc
                .as_deref()
                .and_then(|s| self.cipher.decrypt(s).ok());
            let media = media_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<MediaMeta>(s).ok());
            let reactions =
                serde_json::from_str::<Vec<ReactionItem>>(&reactions_json).unwrap_or_default();
            out.push(MessageRecord {
                id,
                account_id,
                chat_jid,
                sender_jid,
                sender_name,
                from_me,
                timestamp,
                msg_type,
                body,
                media,
                quoted_id,
                quoted_body,
                status,
                reactions,
                edited,
                deleted,
            });
        }
        Ok(out)
    }

    pub fn update_message_status(
        &self,
        account_id: &str,
        _chat_jid: &str,
        msg_id: &str,
        status: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        // Match by (account_id, id) because WhatsApp may deliver receipts under
        // either a @lid or @s.whatsapp.net chat JID, and never downgrade 'read' -> 'delivered'.
        conn.execute(
            "UPDATE messages SET status = ?1 WHERE account_id = ?2 AND id = ?3 AND (status != 'read' OR ?1 = 'read')",
            params![status, account_id, msg_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_message_body_edited(
        &self,
        account_id: &str,
        chat_jid: &str,
        msg_id: &str,
        new_body: &str,
    ) -> Result<(), String> {
        let enc = self.cipher.encrypt(new_body)?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE messages SET body_enc = ?1, edited = 1 WHERE account_id = ?2 AND chat_jid = ?3 AND id = ?4",
            params![enc, account_id, chat_jid, msg_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_message_deleted(
        &self,
        account_id: &str,
        chat_jid: &str,
        msg_id: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE messages SET deleted = 1, body_enc = '' WHERE account_id = ?1 AND chat_jid = ?2 AND id = ?3",
            params![account_id, chat_jid, msg_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_message_media_local_path(
        &self,
        account_id: &str,
        chat_jid: &str,
        msg_id: &str,
        local_path: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let existing: Option<String> = conn
            .query_row(
                "SELECT media_json FROM messages WHERE account_id = ?1 AND chat_jid = ?2 AND id = ?3",
                params![account_id, chat_jid, msg_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .flatten();
        let mut meta = existing
            .as_deref()
            .and_then(|s| serde_json::from_str::<MediaMeta>(s).ok())
            .unwrap_or(MediaMeta {
                mime: "application/octet-stream".into(),
                file_name: None,
                file_size: None,
                duration_secs: None,
                local_path: None,
                direct_path: None,
                media_key_b64: None,
                file_sha256_b64: None,
                file_enc_sha256_b64: None,
                media_type: None,
            });
        meta.local_path = Some(local_path.to_string());
        let json = serde_json::to_string(&meta).map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE messages SET media_json = ?1 WHERE account_id = ?2 AND chat_jid = ?3 AND id = ?4",
            params![json, account_id, chat_jid, msg_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_reaction(
        &self,
        account_id: &str,
        chat_jid: &str,
        msg_id: &str,
        sender: &str,
        emoji: &str,
    ) -> Result<Vec<ReactionItem>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let existing: Option<String> = conn
            .query_row(
                "SELECT reactions_json FROM messages WHERE account_id = ?1 AND chat_jid = ?2 AND id = ?3",
                params![account_id, chat_jid, msg_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let mut list: Vec<ReactionItem> = existing
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        list.retain(|r| r.sender != sender);
        if !emoji.trim().is_empty() {
            list.push(ReactionItem {
                sender: sender.to_string(),
                emoji: emoji.to_string(),
            });
        }
        let json = serde_json::to_string(&list).map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE messages SET reactions_json = ?1 WHERE account_id = ?2 AND chat_jid = ?3 AND id = ?4",
            params![json, account_id, chat_jid, msg_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(list)
    }

    /// Offline full-text search across the encrypted archive (excluding locked/hidden chats
    /// unless `include_locked` is true).
    pub fn search_messages(
        &self,
        account_id: &str,
        query: &str,
        chat_jid: Option<&str>,
        include_locked: bool,
        limit: usize,
    ) -> Result<Vec<SearchHit>, String> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let sql = match (chat_jid.is_some(), include_locked) {
            (true, _) => {
                "SELECT m.chat_jid, COALESCE(c.name, m.chat_jid), m.id, m.sender_name, m.body_enc, m.timestamp, m.from_me
                 FROM messages m
                 LEFT JOIN chats c ON c.account_id = m.account_id AND c.jid = m.chat_jid
                 WHERE m.account_id = ?1 AND m.chat_jid = ?2 AND m.deleted = 0 AND m.body_enc != ''
                 ORDER BY m.timestamp DESC LIMIT 5000"
            }
            (false, true) => {
                "SELECT m.chat_jid, COALESCE(c.name, m.chat_jid), m.id, m.sender_name, m.body_enc, m.timestamp, m.from_me
                 FROM messages m
                 LEFT JOIN chats c ON c.account_id = m.account_id AND c.jid = m.chat_jid
                 WHERE m.account_id = ?1 AND m.deleted = 0 AND m.body_enc != ''
                 ORDER BY m.timestamp DESC LIMIT 5000"
            }
            (false, false) => {
                "SELECT m.chat_jid, COALESCE(c.name, m.chat_jid), m.id, m.sender_name, m.body_enc, m.timestamp, m.from_me
                 FROM messages m
                 LEFT JOIN chats c ON c.account_id = m.account_id AND c.jid = m.chat_jid
                 WHERE m.account_id = ?1 AND m.deleted = 0 AND m.body_enc != ''
                   AND COALESCE(c.locked, 0) = 0 AND COALESCE(c.hidden, 0) = 0
                 ORDER BY m.timestamp DESC LIMIT 5000"
            }
        };
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let mut hits = Vec::new();
        let cap = limit.clamp(1, 200);

        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<(String, String, String, String, String, i64, bool)> {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get::<_, i32>(6)? != 0,
            ))
        };

        let rows: Vec<_> = if let Some(jid) = chat_jid {
            stmt.query_map(params![account_id, jid], mapper)
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        } else {
            stmt.query_map(params![account_id], mapper)
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        };

        for (cid, cname, mid, sname, body_enc, ts, from_me) in rows {
            if let Ok(body) = self.cipher.decrypt(&body_enc) {
                if body.to_lowercase().contains(&needle) {
                    hits.push(SearchHit {
                        chat_jid: cid,
                        chat_name: cname,
                        message_id: mid,
                        sender_name: sname,
                        body,
                        timestamp: ts,
                        from_me,
                    });
                    if hits.len() >= cap {
                        break;
                    }
                }
            }
        }
        Ok(hits)
    }

    pub fn save_sticker(&self, item: &StickerItem) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR REPLACE INTO stickers (id, name, file_path, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![item.id, item.name, item.file_path, item.created_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_stickers(&self) -> Result<Vec<StickerItem>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, name, file_path, created_at FROM stickers ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(StickerItem {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    file_path: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn delete_sticker(&self, id: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let path: Option<String> = conn
            .query_row(
                "SELECT file_path FROM stickers WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM stickers WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn save_voice_clip(&self, item: &VoiceClipItem) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR REPLACE INTO voice_clips (id, name, file_path, mime, duration_secs, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                item.id,
                item.name,
                item.file_path,
                item.mime,
                item.duration_secs,
                item.created_at
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_voice_clips(&self) -> Result<Vec<VoiceClipItem>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, name, file_path, mime, duration_secs, created_at
                 FROM voice_clips ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(VoiceClipItem {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    file_path: r.get(2)?,
                    mime: r.get(3)?,
                    duration_secs: r.get(4)?,
                    created_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn delete_voice_clip(&self, id: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let path: Option<String> = conn
            .query_row(
                "SELECT file_path FROM voice_clips WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM voice_clips WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn get_meta(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row("SELECT v FROM kv_meta WHERE k = ?1", params![key], |r| {
            r.get(0)
        })
        .optional()
        .ok()
        .flatten()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR REPLACE INTO kv_meta (k, v) VALUES (?1, ?2)",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_archive_roundtrip_and_search() {
        let db = ArchiveDb::open_in_memory().unwrap();
        db.touch_chat_on_message(
            "default",
            "90555@s.whatsapp.net",
            "Ali",
            false,
            "Selam!",
            1000,
            true,
        )
        .unwrap();
        db.upsert_message(&MessageRecord {
            id: "m1".into(),
            account_id: "default".into(),
            chat_jid: "90555@s.whatsapp.net".into(),
            sender_jid: "90555@s.whatsapp.net".into(),
            sender_name: "Ali".into(),
            from_me: false,
            timestamp: 1000,
            msg_type: "text".into(),
            body: "RustApp v2.0 çok hızlı!".into(),
            media: None,
            quoted_id: None,
            quoted_body: None,
            status: "delivered".into(),
            reactions: vec![],
            edited: false,
            deleted: false,
        })
        .unwrap();

        let chats = db.list_chats("default", false).unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].unread_count, 1);

        let msgs = db
            .get_messages("default", "90555@s.whatsapp.net", 50, None)
            .unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].body, "RustApp v2.0 çok hızlı!");

        let hits = db
            .search_messages("default", "hızlı", None, false, 20)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].message_id, "m1");

        // Locking the chat excludes it from global search unless unlocked.
        db.set_chat_flag("default", "90555@s.whatsapp.net", "locked", true)
            .unwrap();
        let locked_hits = db
            .search_messages("default", "hızlı", None, false, 20)
            .unwrap();
        assert!(locked_hits.is_empty());
    }
}
