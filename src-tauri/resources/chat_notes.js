(function (root) {
  "use strict";

  var LABELS = {
    en: {
      toggle: "Chat notes",
      title: "Chat notes",
      current: "This chat",
      all: "All notes",
      noChat: "Open a chat to attach local notes and reminders.",
      placeholder: "Write private notes about this contact or group…",
      reminder: "Reminder (optional)",
      save: "Save note",
      del: "Delete",
      saved: "Saved ✓",
      deleted: "Deleted",
      empty: "No saved chat notes yet."
    },
    tr: {
      toggle: "Sohbet notları",
      title: "Sohbet notları",
      current: "Bu sohbet",
      all: "Tüm notlar",
      noChat: "Yerel not ve hatırlatıcı eklemek için bir sohbet açın.",
      placeholder: "Bu kişi veya grup hakkında yerel notlar yazın…",
      reminder: "Hatırlatıcı (isteğe bağlı)",
      save: "Notu kaydet",
      del: "Sil",
      saved: "Kaydedildi ✓",
      deleted: "Silindi",
      empty: "Henüz kayıtlı sohbet notu yok."
    },
    "pt-BR": {
      toggle: "Notas do chat",
      title: "Notas do chat",
      current: "Esta conversa",
      all: "Todas as notas",
      noChat: "Abra uma conversa para adicionar notas e lembretes locais.",
      placeholder: "Escreva notas privadas sobre este contato ou grupo…",
      reminder: "Lembrete (opcional)",
      save: "Salvar nota",
      del: "Excluir",
      saved: "Salvo ✓",
      deleted: "Excluído",
      empty: "Nenhuma nota salva ainda."
    },
    es: {
      toggle: "Notas del chat",
      title: "Notas del chat",
      current: "Este chat",
      all: "Todas las notas",
      noChat: "Abre un chat para añadir notas y recordatorios locales.",
      placeholder: "Escribe notas privadas sobre este contacto o grupo…",
      reminder: "Recordatorio (opcional)",
      save: "Guardar nota",
      del: "Eliminar",
      saved: "Guardado ✓",
      deleted: "Eliminado",
      empty: "Aún no hay notas guardadas."
    },
    de: {
      toggle: "Chat-Notizen",
      title: "Chat-Notizen",
      current: "Dieser Chat",
      all: "Alle Notizen",
      noChat: "Öffne einen Chat, um lokale Notizen und Erinnerungen hinzuzufügen.",
      placeholder: "Private Notizen zu diesem Kontakt oder dieser Gruppe…",
      reminder: "Erinnerung (optional)",
      save: "Notiz speichern",
      del: "Löschen",
      saved: "Gespeichert ✓",
      deleted: "Gelöscht",
      empty: "Noch keine Chat-Notizen gespeichert."
    },
    fr: {
      toggle: "Notes de discussion",
      title: "Notes de discussion",
      current: "Cette discussion",
      all: "Toutes les notes",
      noChat: "Ouvrez une discussion pour ajouter des notes et rappels locaux.",
      placeholder: "Écrivez des notes privées sur ce contact ou groupe…",
      reminder: "Rappel (optionnel)",
      save: "Enregistrer",
      del: "Supprimer",
      saved: "Enregistré ✓",
      deleted: "Supprimé",
      empty: "Aucune note enregistrée pour le moment."
    },
    ar: {
      toggle: "ملاحظات المحادثة",
      title: "ملاحظات المحادثة",
      current: "هذه المحادثة",
      all: "كل الملاحظات",
      noChat: "افتح محادثة لإضافة ملاحظات وتذكيرات محلية.",
      placeholder: "اكتب ملاحظات خاصة حول هذه الجهة أو المجموعة…",
      reminder: "تذكير (اختياري)",
      save: "حفظ الملاحظة",
      del: "حذف",
      saved: "تم الحفظ ✓",
      deleted: "تم الحذف",
      empty: "لا توجد ملاحظات محفوظة بعد."
    },
    id: {
      toggle: "Catatan obrolan",
      title: "Catatan obrolan",
      current: "Obrolan ini",
      all: "Semua catatan",
      noChat: "Buka obrolan untuk menambahkan catatan dan pengingat lokal.",
      placeholder: "Tulis catatan pribadi tentang kontak atau grup ini…",
      reminder: "Pengingat (opsional)",
      save: "Simpan catatan",
      del: "Hapus",
      saved: "Tersimpan ✓",
      deleted: "Dihapus",
      empty: "Belum ada catatan obrolan."
    }
  };

  function L(key) {
    var lang = root.__WR_LANG || "en";
    var pack = LABELS[lang] || LABELS.en;
    return pack[key] || LABELS.en[key] || key;
  }

  function detectChatTitle(doc) {
    if (!doc || !doc.querySelector) return "";
    var header = doc.querySelector("#main header");
    if (!header) return "";
    var el = header.querySelector("span[dir='auto'][title], span[dir='auto']");
    return el ? String(el.textContent || "").trim() : "";
  }

  function normalizeKey(title) {
    return String(title || "").trim().toLowerCase().slice(0, 160);
  }

  var api = {
    LABELS: LABELS,
    L: L,
    detectChatTitle: detectChatTitle,
    normalizeKey: normalizeKey
  };

  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
    return;
  }

  if (root.location && root.location.origin !== "https://web.whatsapp.com") return;
  if (root.__rustappNotesLoaded) return;
  root.__rustappNotesLoaded = true;

  function invoke(cmd, args) {
    var t = root.__TAURI__;
    if (!t || !t.core) return Promise.reject(new Error("IPC unavailable"));
    return t.core.invoke(cmd, args);
  }

  var notes = [], open = false, tab = "current", activeTitle = "", activeKey = "";
  var host, fab, drawer, headerTitle, tabCurrent, tabAll, bodyWrap, statusEl, textarea, reminderInput, saveBtn, delBtn;

  function buildUi() {
    if (host) return;
    host = document.createElement("div");
    host.id = "__rustapp_notes_host";
    var sr = host.attachShadow({ mode: "open" });
    var style = document.createElement("style");
    style.textContent =
      ":host{all:initial;font:13px/1.4 -apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif;color:#e9edef;}" +
      ".fab{position:fixed;inset-inline-end:12px;top:66px;z-index:2147483644;width:36px;height:36px;border-radius:50%;" +
      "border:1px solid #21c06388;background:#1d2226ee;color:#e9edef;cursor:pointer;display:grid;place-items:center;" +
      "font-size:16px;box-shadow:0 4px 14px rgba(0,0,0,.35);transition:transform .12s ease,background .12s ease;}" +
      ".fab:hover{transform:scale(1.06);background:#21c063;color:#0a0a0a;}" +
      ".fab.has-note{border-color:#f59e0b;box-shadow:0 0 0 2px #f59e0b44;}" +
      ".drawer{position:fixed;inset-inline-end:12px;top:110px;z-index:2147483645;width:320px;max-height:calc(100vh - 140px);" +
      "display:none;flex-direction:column;background:#1b1f23;border:1px solid #ffffff1e;border-radius:12px;" +
      "box-shadow:0 12px 36px rgba(0,0,0,.55);overflow:hidden;}" +
      ".drawer.open{display:flex;}" +
      ".hd{display:flex;align-items:center;justify-content:space-between;padding:10px 14px;border-bottom:1px solid #ffffff14;}" +
      ".hd strong{font-size:14px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}" +
      ".x{border:0;background:transparent;color:#9ea7ad;cursor:pointer;font-size:18px;line-height:1;}" +
      ".tabs{display:flex;border-bottom:1px solid #ffffff14;}" +
      ".tabs button{flex:1;border:0;background:transparent;color:#9ea7ad;padding:8px;cursor:pointer;font:500 12px inherit;border-bottom:2px solid transparent;}" +
      ".tabs button.on{color:#25d366;border-bottom-color:#25d366;}" +
      ".bd{padding:12px 14px;overflow-y:auto;display:flex;flex-direction:column;gap:10px;}" +
      "textarea{width:100%;min-height:110px;resize:vertical;box-sizing:border-box;border:1px solid #ffffff22;border-radius:8px;" +
      "background:#111417;color:#f1f5f9;padding:8px 10px;font:inherit;}" +
      "label{font-size:11px;color:#9ea7ad;display:flex;flex-direction:column;gap:4px;}" +
      "input[type=datetime-local]{border:1px solid #ffffff22;border-radius:8px;background:#111417;color:#f1f5f9;padding:6px 8px;font:inherit;color-scheme:dark;}" +
      ".acts{display:flex;align-items:center;gap:8px;}" +
      ".btn{border:0;border-radius:16px;padding:7px 14px;cursor:pointer;font:500 12px inherit;background:#21c063;color:#0a0a0a;}" +
      ".btn.del{background:transparent;color:#ff707a;border:1px solid #ff707a55;}" +
      ".st{font-size:12px;color:#25d366;margin-inline-start:auto;}" +
      ".card{padding:8px 10px;border-radius:8px;background:#121518;border:1px solid #ffffff12;display:flex;flex-direction:column;gap:4px;}" +
      ".card-top{display:flex;justify-content:space-between;align-items:center;gap:8px;}" +
      ".card-title{font-weight:600;font-size:13px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}" +
      ".card-rem{font-size:11px;color:#f59e0b;}" +
      ".card-txt{font-size:12px;color:#cbd5e1;white-space:pre-wrap;word-break:break-word;}" +
      ".muted{font-size:12px;color:#9ea7ad;text-align:center;padding:16px 6px;}";

    fab = document.createElement("button");
    fab.type = "button";
    fab.className = "fab";
    fab.textContent = "📝";
    fab.title = L("toggle");
    fab.setAttribute("aria-label", L("toggle"));
    fab.onclick = function () {
      open = !open;
      drawer.classList.toggle("open", open);
      if (open) loadNotes();
    };

    drawer = document.createElement("div");
    drawer.className = "drawer";
    drawer.setAttribute("role", "dialog");

    var hd = document.createElement("div");
    hd.className = "hd";
    headerTitle = document.createElement("strong");
    headerTitle.textContent = L("title");
    var closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "x";
    closeBtn.textContent = "×";
    closeBtn.onclick = function () { open = false; drawer.classList.remove("open"); };
    hd.append(headerTitle, closeBtn);

    var tabs = document.createElement("div");
    tabs.className = "tabs";
    tabCurrent = document.createElement("button");
    tabCurrent.type = "button";
    tabCurrent.onclick = function () { tab = "current"; renderBody(); };
    tabAll = document.createElement("button");
    tabAll.type = "button";
    tabAll.onclick = function () { tab = "all"; renderBody(); };
    tabs.append(tabCurrent, tabAll);

    bodyWrap = document.createElement("div");
    bodyWrap.className = "bd";

    drawer.append(hd, tabs, bodyWrap);
    sr.append(style, fab, drawer);
    (document.body || document.documentElement).appendChild(host);
  }

  function updateFabBadge() {
    if (!fab) return;
    var has = !!activeKey && notes.some(function (n) { return n.chat_key === activeKey; });
    fab.classList.toggle("has-note", has);
    fab.title = L("toggle") + (activeTitle ? " — " + activeTitle : "");
  }

  function renderBody() {
    if (!bodyWrap) return;
    headerTitle.textContent = activeTitle ? L("title") + " · " + activeTitle : L("title");
    tabCurrent.textContent = L("current");
    tabAll.textContent = L("all") + (notes.length ? " (" + notes.length + ")" : "");
    tabCurrent.classList.toggle("on", tab === "current");
    tabAll.classList.toggle("on", tab === "all");
    bodyWrap.replaceChildren();

    if (tab === "current") {
      if (!activeKey) {
        var msg = document.createElement("div");
        msg.className = "muted";
        msg.textContent = L("noChat");
        bodyWrap.appendChild(msg);
        return;
      }
      var existing = notes.find(function (n) { return n.chat_key === activeKey; });
      textarea = document.createElement("textarea");
      textarea.placeholder = L("placeholder");
      textarea.value = existing ? existing.content : "";

      var remLabel = document.createElement("label");
      remLabel.textContent = L("reminder");
      reminderInput = document.createElement("input");
      reminderInput.type = "datetime-local";
      reminderInput.value = existing && existing.reminder_at ? existing.reminder_at : "";
      remLabel.appendChild(reminderInput);

      var acts = document.createElement("div");
      acts.className = "acts";
      saveBtn = document.createElement("button");
      saveBtn.type = "button";
      saveBtn.className = "btn";
      saveBtn.textContent = L("save");
      saveBtn.onclick = function () {
        invoke("save_chat_note", {
          chatKey: activeKey,
          chatTitle: activeTitle || activeKey,
          content: textarea.value,
          reminderAt: reminderInput.value || null
        }).then(function () {
          statusEl.textContent = L("saved");
          return loadNotes(false);
        }).catch(function (e) { statusEl.textContent = String(e); });
      };

      delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "btn del";
      delBtn.textContent = L("del");
      delBtn.hidden = !existing;
      delBtn.onclick = function () {
        invoke("delete_chat_note", { chatKey: activeKey }).then(function () {
          textarea.value = "";
          reminderInput.value = "";
          statusEl.textContent = L("deleted");
          return loadNotes(false);
        }).catch(function () {});
      };

      statusEl = document.createElement("span");
      statusEl.className = "st";
      acts.append(saveBtn, delBtn, statusEl);
      bodyWrap.append(textarea, remLabel, acts);
    } else {
      if (!notes.length) {
        var empty = document.createElement("div");
        empty.className = "muted";
        empty.textContent = L("empty");
        bodyWrap.appendChild(empty);
        return;
      }
      notes.forEach(function (n) {
        var card = document.createElement("div");
        card.className = "card";
        var top = document.createElement("div");
        top.className = "card-top";
        var t = document.createElement("span");
        t.className = "card-title";
        t.textContent = n.chat_title || n.chat_key;
        var rm = document.createElement("button");
        rm.type = "button";
        rm.className = "x";
        rm.textContent = "×";
        rm.title = L("del");
        rm.onclick = function () {
          invoke("delete_chat_note", { chatKey: n.chat_key }).then(function () { loadNotes(); }).catch(function () {});
        };
        top.append(t, rm);
        card.appendChild(top);
        if (n.reminder_at) {
          var r = document.createElement("div");
          r.className = "card-rem";
          r.textContent = "⏰ " + n.reminder_at.replace("T", " ");
          card.appendChild(r);
        }
        if (n.content) {
          var txt = document.createElement("div");
          txt.className = "card-txt";
          txt.textContent = n.content;
          card.appendChild(txt);
        }
        bodyWrap.appendChild(card);
      });
    }
  }

  function loadNotes(redraw) {
    return invoke("get_chat_notes").then(function (list) {
      notes = Array.isArray(list) ? list : [];
      updateFabBadge();
      if (redraw !== false && open) renderBody();
    }).catch(function () {});
  }

  function syncActiveChat() {
    var nextTitle = detectChatTitle(document);
    var nextKey = normalizeKey(nextTitle);
    if (nextKey !== activeKey || nextTitle !== activeTitle) {
      activeTitle = nextTitle;
      activeKey = nextKey;
      updateFabBadge();
      if (open && tab === "current") renderBody();
    }
  }

  function start() {
    buildUi();
    loadNotes(false);
    syncActiveChat();
    var timer = 0;
    var obs = new MutationObserver(function () {
      if (timer) return;
      timer = setTimeout(function () { timer = 0; syncActiveChat(); }, 300);
    });
    obs.observe(document.documentElement, { childList: true, subtree: true });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start, { once: true });
  } else {
    start();
  }
})(typeof window !== "undefined" ? window : globalThis);
