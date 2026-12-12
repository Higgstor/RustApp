//! Local per-chat CRM notes and reminders stored in `<app_config_dir>/chat_notes.json`.
//! Never leaves this device.

use crate::i18n::trf;
use chrono::{Datelike, Timelike};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const MAX_NOTES: usize = 500;
const MAX_KEY_CHARS: usize = 160;
const MAX_TITLE_CHARS: usize = 120;
const MAX_CONTENT_CHARS: usize = 8_000;

static NOTES_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatNote {
    pub chat_key: String,
    pub chat_title: String,
    pub content: String,
    #[serde(default)]
    pub reminder_at: Option<String>,
    #[serde(default)]
    pub reminder_fired: bool,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatNotesFile {
    pub notes: Vec<ChatNote>,
}

pub fn normalize_key(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .take(MAX_KEY_CHARS)
        .collect()
}

/// Validates `"YYYY-MM-DDTHH:MM"` local datetime string.
pub fn sanitize_reminder(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.len() != 16 {
        return None;
    }
    let b = s.as_bytes();
    let ok = b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15]
            .iter()
            .all(|&i| b[i].is_ascii_digit());
    ok.then(|| s.to_string())
}

/// Insert, update, or remove (when content and reminder are both empty) a chat note.
pub fn upsert(
    file: &mut ChatNotesFile,
    chat_key: &str,
    chat_title: &str,
    content: &str,
    reminder_at: Option<&str>,
    now_unix: i64,
) -> Option<ChatNote> {
    let key = normalize_key(chat_key);
    if key.is_empty() {
        return None;
    }
    let title: String = chat_title.trim().chars().take(MAX_TITLE_CHARS).collect();
    let title = if title.is_empty() { key.clone() } else { title };
    let body: String = content.trim().chars().take(MAX_CONTENT_CHARS).collect();
    let reminder = sanitize_reminder(reminder_at);

    if body.is_empty() && reminder.is_none() {
        file.notes.retain(|n| n.chat_key != key);
        return None;
    }

    if let Some(existing) = file.notes.iter_mut().find(|n| n.chat_key == key) {
        let reminder_changed = existing.reminder_at != reminder;
        existing.chat_title = title;
        existing.content = body;
        existing.reminder_at = reminder;
        if reminder_changed {
            existing.reminder_fired = false;
        }
        existing.updated_at = now_unix;
        return Some(existing.clone());
    }

    if file.notes.len() >= MAX_NOTES {
        file.notes.sort_by_key(|n| n.updated_at);
        file.notes.remove(0);
    }
    let note = ChatNote {
        chat_key: key,
        chat_title: title,
        content: body,
        reminder_at: reminder,
        reminder_fired: false,
        updated_at: now_unix,
    };
    file.notes.push(note.clone());
    Some(note)
}

pub fn remove(file: &mut ChatNotesFile, chat_key: &str) -> bool {
    let key = normalize_key(chat_key);
    let before = file.notes.len();
    file.notes.retain(|n| n.chat_key != key);
    file.notes.len() != before
}

/// Return `(chat_title, content)` for reminders whose `reminder_at <= now_local`
/// and mark them as fired so they do not repeat.
pub fn collect_due_reminders(file: &mut ChatNotesFile, now_local: &str) -> Vec<(String, String)> {
    let mut due = Vec::new();
    for note in &mut file.notes {
        if note.reminder_fired {
            continue;
        }
        if let Some(at) = &note.reminder_at {
            if at.as_str() <= now_local {
                note.reminder_fired = true;
                due.push((note.chat_title.clone(), note.content.clone()));
            }
        }
    }
    due
}

fn notes_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    let dir = app.path().app_config_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("chat_notes.json"))
}

pub fn load(app: &AppHandle) -> ChatNotesFile {
    use crate::jsonfile::Loaded;
    let Ok(path) = notes_path(app) else {
        return ChatNotesFile::default();
    };
    match crate::jsonfile::read::<ChatNotesFile>(&path) {
        Loaded::Ok(f) | Loaded::Recovered(f) => f,
        Loaded::Missing => ChatNotesFile::default(),
        Loaded::Corrupt => {
            crate::jsonfile::preserve_corrupt(&path);
            ChatNotesFile::default()
        }
    }
}

pub fn save(app: &AppHandle, file: &ChatNotesFile) -> tauri::Result<()> {
    let path = notes_path(app)?;
    crate::jsonfile::save(&path, file)?;
    Ok(())
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn get_chat_notes(window: tauri::Webview, app: AppHandle) -> Result<Vec<ChatNote>, String> {
    if window.label() != "main" {
        crate::integration::remote(&window)?;
    }
    crate::lock::require_unlocked(&app)?;
    let _g = crate::lock::guard(&NOTES_LOCK);
    let mut notes = load(&app).notes;
    notes.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
    Ok(notes)
}

#[tauri::command]
pub fn save_chat_note(
    window: tauri::Webview,
    app: AppHandle,
    chat_key: String,
    chat_title: String,
    content: String,
    reminder_at: Option<String>,
) -> Result<Option<ChatNote>, String> {
    if window.label() != "main" {
        crate::integration::remote(&window)?;
    }
    crate::lock::require_unlocked(&app)?;
    let _g = crate::lock::guard(&NOTES_LOCK);
    let mut file = load(&app);
    let saved = upsert(
        &mut file,
        &chat_key,
        &chat_title,
        &content,
        reminder_at.as_deref(),
        now_unix(),
    );
    save(&app, &file).map_err(|e| e.to_string())?;
    Ok(saved)
}

#[tauri::command]
pub fn delete_chat_note(
    window: tauri::Webview,
    app: AppHandle,
    chat_key: String,
) -> Result<bool, String> {
    if window.label() != "main" {
        crate::integration::remote(&window)?;
    }
    crate::lock::require_unlocked(&app)?;
    let _g = crate::lock::guard(&NOTES_LOCK);
    let mut file = load(&app);
    let removed = remove(&mut file, &chat_key);
    if removed {
        save(&app, &file).map_err(|e| e.to_string())?;
    }
    Ok(removed)
}

/// Poll local chat reminders every 30 seconds and raise a native notification
/// when a reminder's scheduled local time arrives.
pub fn start_reminder_watcher(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        if !crate::lock::is_unlocked(&handle) {
            continue;
        }
        let now = chrono::Local::now();
        let now_str = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}",
            now.year(),
            now.month(),
            now.day(),
            now.hour(),
            now.minute()
        );
        let due = {
            let _g = crate::lock::guard(&NOTES_LOCK);
            let mut file = load(&handle);
            let due = collect_due_reminders(&mut file, &now_str);
            if !due.is_empty() {
                let _ = save(&handle, &file);
            }
            due
        };
        for (title, body) in due {
            let heading = trf("Lembrete de conversa — {0}", &[&title]);
            let text = if body.is_empty() { title } else { body };
            crate::notify::show(&handle, &heading, &text);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_updates_and_clears_when_empty() {
        let mut f = ChatNotesFile::default();
        let n = upsert(&mut f, "Ahmet", "Ahmet Yılmaz", "Fatura gönder", None, 100).unwrap();
        assert_eq!(n.chat_key, "ahmet");
        assert_eq!(n.content, "Fatura gönder");
        assert_eq!(f.notes.len(), 1);

        let updated = upsert(
            &mut f,
            "AHMET",
            "Ahmet Yılmaz",
            "Fatura gönderildi",
            Some("2026-12-07T15:30"),
            200,
        )
        .unwrap();
        assert_eq!(updated.reminder_at.as_deref(), Some("2026-12-07T15:30"));
        assert_eq!(f.notes.len(), 1);

        let cleared = upsert(&mut f, "ahmet", "Ahmet Yılmaz", "   ", None, 300);
        assert!(cleared.is_none());
        assert!(f.notes.is_empty());
    }

    #[test]
    fn due_reminders_fire_once_and_reset_on_edit() {
        let mut f = ChatNotesFile::default();
        upsert(
            &mut f,
            "proje",
            "Proje Grubu",
            "Toplantı",
            Some("2026-12-07T14:00"),
            100,
        );
        assert!(collect_due_reminders(&mut f, "2026-12-07T13:59").is_empty());
        let due = collect_due_reminders(&mut f, "2026-12-07T14:00");
        assert_eq!(due, vec![("Proje Grubu".into(), "Toplantı".into())]);
        assert!(collect_due_reminders(&mut f, "2026-12-07T14:05").is_empty());

        // Rescheduling resets reminder_fired.
        upsert(
            &mut f,
            "proje",
            "Proje Grubu",
            "Toplantı",
            Some("2026-12-07T16:00"),
            200,
        );
        assert!(!f.notes[0].reminder_fired);
    }

    #[test]
    fn reminder_validation_rejects_bad_formats() {
        assert_eq!(
            sanitize_reminder(Some("2026-12-07T14:30")).as_deref(),
            Some("2026-12-07T14:30")
        );
        assert!(sanitize_reminder(Some("not-a-date")).is_none());
        assert!(sanitize_reminder(Some("")).is_none());
    }
}
