// RustApp v2.0 — Main Frontend Controller (Native Protocol via whatsapp-rust)
import { getLangPack } from './app-i18n.js';
import {
  arrayBufferToBase64,
  initCommandPalette,
  initStickerStudio,
  initVideoTrimmer,
  initVoiceClips,
} from './app-tools.js';

const invoke = (cmd, args = {}) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, cb) => window.__TAURI__.event.listen(ev, cb);

const THEMES = [
  'default',
  'oled',
  'midnight',
  'nord',
  'dracula',
  'forest',
  'sunset',
  'espresso',
  'soft-light',
  'oceanic',
  'cyberpunk',
  'sakura',
  'catppuccin',
  'matrix',
  'royal-gold',
  'crimson',
  'manifest',
  'crush',
  'aura',
];
const VOICE_SPEEDS = [1, 1.25, 1.5, 1.75, 2, 2.5];

const state = {
  settings: null,
  lang: getLangPack('en'),
  accounts: [],
  statuses: new Map(), // accountId -> AccountStatusPayload
  unreads: new Map(),  // accountId -> number
  activeAccountId: null,
  chats: [],
  activeChatJid: null,
  messages: [],
  filter: 'all',
  showHidden: false,
  unlockedChats: new Set(), // `${accountId}:${jid}`
  replyTarget: null, // { id, body }
  selectMode: false,
  selectedMsgIds: new Set(),
  mediaCache: new Map(), // msgId -> dataUrl
  avatarCache: new Map(), // `${accountId}:${jid}` -> dataUrl | null
  avatarPending: new Set(),
  typingTimers: new Map(),
};

const avatarQueue = [];
let avatarInFlight = 0;

function applyAvatarToDom(jid, dataUrl) {
  if (!dataUrl) return;
  document.querySelectorAll(`.avatar[data-avatar-jid="${CSS.escape(jid)}"]`).forEach((el) => {
    el.innerHTML = `<img class="avatar-img" src="${dataUrl}" alt="" />`;
  });
  if (state.activeChatJid === jid) {
    const peer = document.getElementById('peer-avatar');
    if (peer) peer.innerHTML = `<img class="avatar-img" src="${dataUrl}" alt="" />`;
  }
}

function drainAvatarQueue() {
  while (avatarInFlight < 3 && avatarQueue.length > 0) {
    const { accountId, jid } = avatarQueue.shift();
    const key = `${accountId}:${jid}`;
    if (state.avatarCache.has(key)) continue;
    avatarInFlight++;
    invoke('wa_get_avatar', { accountId, chatJid: jid })
      .then((dataUrl) => {
        state.avatarCache.set(key, dataUrl || null);
        if (dataUrl && state.activeAccountId === accountId) {
          applyAvatarToDom(jid, dataUrl);
        }
      })
      .catch(() => {})
      .finally(() => {
        state.avatarPending.delete(key);
        avatarInFlight--;
        drainAvatarQueue();
      });
  }
}

function requestAvatar(accountId, jid) {
  if (!accountId || !jid) return;
  const key = `${accountId}:${jid}`;
  if (state.avatarCache.has(key) || state.avatarPending.has(key)) return;
  state.avatarPending.add(key);
  avatarQueue.push({ accountId, jid });
  drainAvatarQueue();
}

function closeActiveChatStage() {
  state.activeChatJid = null;
  state.messages = [];
  document.getElementById('stage-chat')?.classList.remove('open');
  document.getElementById('stage-empty')?.classList.remove('hidden');
}

let toastTimer = null;
function showToast(msg) {
  const el = document.getElementById('toast');
  el.textContent = msg;
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), 2600);
}

function fmtTime(unixSecs) {
  if (!unixSecs) return '';
  const d = new Date(unixSecs * 1000);
  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function initials(name) {
  const clean = String(name || '').trim();
  if (!clean) return '?';
  const words = clean
    .split(/\s+/)
    .map((w) => Array.from(w).filter((ch) => /[\p{L}\p{N}]/u.test(ch)).join(''))
    .filter(Boolean);
  if (words.length >= 2) {
    return (Array.from(words[0])[0] + Array.from(words[1])[0]).toUpperCase();
  }
  if (words.length === 1) {
    return Array.from(words[0]).slice(0, 2).join('').toUpperCase();
  }
  return Array.from(clean)[0] || '?';
}

function avatarColorClass(key) {
  let h = 0;
  const s = String(key || '');
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0;
  return `avatar-c${h % 8}`;
}

function escapeHtml(s) {
  return String(s || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

const AVATAR_COLORS = [
  '#10b981',
  '#3b82f6',
  '#8b5cf6',
  '#ec4899',
  '#f59e0b',
  '#06b6d4',
  '#ef4444',
  '#14b8a6',
];

function avatarColor(key) {
  let h = 0;
  const s = String(key || '');
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0;
  return AVATAR_COLORS[h % AVATAR_COLORS.length];
}

function detectDefaultLang() {
  const nav = (navigator.language || 'en').toLowerCase();
  if (nav.startsWith('tr')) return 'tr';
  if (nav.startsWith('es')) return 'es';
  if (nav.startsWith('pt')) return 'pt-BR';
  if (nav.startsWith('de')) return 'de';
  if (nav.startsWith('fr')) return 'fr';
  if (nav.startsWith('ar')) return 'ar';
  if (nav.startsWith('id')) return 'id';
  return 'en';
}

// ---------------------------------------------------------------------------
// Theme, Language & Appearance
// ---------------------------------------------------------------------------
function resolveColorMode(modePref, visualTheme) {
  if (visualTheme === 'soft-light') return 'light';
  if (modePref === 'light' || modePref === 'dark') return modePref;
  return window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches
    ? 'light'
    : 'dark';
}

function applyAppearance(settings) {
  state.settings = settings;
  const theme = THEMES.includes(settings.visual_theme) ? settings.visual_theme : 'default';
  const mode = resolveColorMode(settings.theme || 'dark', theme);
  document.documentElement.setAttribute('data-theme', theme);
  document.documentElement.setAttribute('data-mode', mode);
  document.body.classList.toggle('compact', Boolean(settings.compact_mode));
  document.getElementById('rustapp-custom-css').textContent = settings.custom_css || '';

  const langCode = settings.language || detectDefaultLang();
  state.lang = getLangPack(langCode);
  document.documentElement.lang = langCode;
  document.documentElement.dir = langCode === 'ar' ? 'rtl' : 'ltr';
  applyTranslations();
}

function applyTranslations() {
  const t = state.lang;
  const isTr = document.documentElement.lang === 'tr';
  document.querySelectorAll('[data-i18n]').forEach((el) => {
    const key = el.getAttribute('data-i18n');
    if (t[key]) el.textContent = t[key];
  });
  document.getElementById('chat-search').placeholder = t.searchPlaceholder;
  document.getElementById('composer-input').placeholder = t.typeMessage;
  document.getElementById('pairing-title').textContent = t.connectTitle;
  document.getElementById('pairing-sub').textContent = t.connectSubtitle;
  document.getElementById('pair-phone-input').placeholder = t.phonePlaceholder;
  document.getElementById('btn-pair-phone').textContent = t.requestCode;
  document.getElementById('btn-connect-now').textContent = t.reconnect;
  document.getElementById('btn-logout-now').textContent = t.logout;
  const sendLbl = document.getElementById('btn-send-label');
  if (sendLbl) sendLbl.textContent = t.send;
  document.getElementById('palette-input').placeholder = t.palettePlaceholder;

  // Tooltips & remaining UI buttons
  const tips = {
    'btn-add-account': t.addAccount,
    'btn-palette': t.commandPalette,
    'btn-theme-cycle': t.themeSwitcher,
    'btn-read-receipts': isTr ? 'Okundu Bilgisi (Mavi Tik)' : 'Read Receipts (Blue Ticks)',
    'btn-privacy-blur': t.privacyBlur,
    'btn-open-settings': t.settings,
    'btn-open-contacts': isTr ? 'Kişiler / Yeni Sohbet' : 'Contacts / New Chat',
    'btn-reconnect': t.reconnect,
    'btn-show-hidden': t.showHidden,
    'btn-select-mode': t.selectMode,
    'btn-chat-lock': t.lockChat,
    'btn-chat-hide': t.hideChat,
    'btn-chat-export': t.exportChat,
    'btn-attach': t.attachFile,
    'btn-open-stickers': t.stickerStudio,
    'btn-open-trimmer': t.videoTrimmer,
    'btn-open-voice-clips': t.voiceClips,
    'btn-translate-draft': t.translateOutgoing,
    'btn-record-ptt': t.recordVoice,
  };
  for (const [id, label] of Object.entries(tips)) {
    const el = document.getElementById(id);
    if (el && label) el.title = label;
  }

  const doCopy = document.getElementById('btn-do-cross-copy');
  if (doCopy) doCopy.textContent = t.crossCopy;
  const cancelSel = document.getElementById('btn-cancel-select');
  if (cancelSel) cancelSel.textContent = t.cancel;
  const pinSub = document.getElementById('btn-pin-submit');
  if (pinSub) pinSub.textContent = t.unlockChat;
  const pasteTitle = document.getElementById('paste-modal-title');
  if (pasteTitle) pasteTitle.textContent = isTr ? 'Görsel Gönder (Yapıştır)' : 'Send Pasted Image';
  const pasteCancel = document.getElementById('btn-paste-cancel');
  if (pasteCancel) pasteCancel.textContent = t.cancel;
  const pasteSend = document.getElementById('btn-paste-send');
  if (pasteSend) pasteSend.textContent = t.send;

  // Reflect read receipts toggle active state
  const rrBtn = document.getElementById('btn-read-receipts');
  if (rrBtn) {
    const on = state.settings?.send_read_receipts !== false;
    rrBtn.classList.toggle('active', on);
  }
}

async function setTheme(themeName) {
  if (!state.settings) return;
  const updated = { ...state.settings, visual_theme: themeName };
  applyAppearance(updated);
  try {
    await invoke('set_settings', { settings: updated });
  } catch {
    // Non-fatal if settings save is busy.
  }
  showToast(`🎨 ${state.lang.themes?.[themeName] || themeName}`);
}

// ---------------------------------------------------------------------------
// Account Rail & Connection Status
// ---------------------------------------------------------------------------
function renderAccountRail() {
  const rail = document.getElementById('rail-accounts');
  rail.innerHTML = '';
  for (const acct of state.accounts) {
    const btn = document.createElement('button');
    btn.className = 'rail-item' + (acct.id === state.activeAccountId ? ' active' : '');
    btn.style.setProperty('--acct-color', acct.color || '#25d366');
    btn.title = acct.name;
    const st = state.statuses.get(acct.id)?.state || 'disconnected';
    const unread = state.unreads.get(acct.id) || 0;
    btn.innerHTML = `
      <span>${escapeHtml(initials(acct.name))}</span>
      <span class="status-dot ${st}"></span>
      ${unread > 0 ? `<span class="unread-badge">${unread > 99 ? '99+' : unread}</span>` : ''}
    `;
    btn.addEventListener('click', () => switchAccount(acct.id));
    rail.appendChild(btn);
  }
}

function updateHeaderStatus() {
  const acct = state.accounts.find((a) => a.id === state.activeAccountId);
  document.getElementById('active-account-name').textContent = acct?.name || 'RustApp';
  const st = state.statuses.get(state.activeAccountId) || { state: 'disconnected' };
  const labelMap = {
    connected: `● ${state.lang.connected}`,
    connecting: `◌ ${state.lang.connecting}`,
    qr: `◌ QR / Pair Code`,
    logged_out: `✕ ${state.lang.logout}`,
    disconnected: `○ ${state.lang.disconnected}`,
  };
  document.getElementById('active-account-status').textContent =
    labelMap[st.state] || st.state;

  // Update QR / Pair code card when no chat is open.
  const qrBox = document.getElementById('qr-box');
  const pairBox = document.getElementById('pair-code-display');
  if (st.qr_svg) {
    qrBox.innerHTML = st.qr_svg;
    qrBox.style.display = 'grid';
  } else if (st.state === 'connected') {
    qrBox.innerHTML = `<span style="color:#16a34a;font-weight:700;font-size:15px;">✓ ${escapeHtml(state.lang.connected)}</span>`;
  } else if (st.state === 'connecting') {
    qrBox.innerHTML = `<span style="color:#64748b;font-size:13px;">${escapeHtml(state.lang.connecting)}</span>`;
  }
  if (st.pair_code) {
    pairBox.textContent = st.pair_code;
    pairBox.classList.add('show');
  } else {
    pairBox.classList.remove('show');
  }
}

async function switchAccount(accountId) {
  state.activeAccountId = accountId;
  state.activeChatJid = null;
  state.messages = [];
  state.selectMode = false;
  state.selectedMsgIds.clear();
  document.getElementById('stage-chat').classList.remove('open');
  document.getElementById('stage-empty').classList.remove('hidden');

  renderAccountRail();
  updateHeaderStatus();
  await loadChats();
}

// ---------------------------------------------------------------------------
// Chat List & Encrypted Offline Archive Search
// ---------------------------------------------------------------------------
async function loadChats() {
  if (!state.activeAccountId) return;
  try {
    state.chats = (
      await invoke('wa_list_chats', {
        accountId: state.activeAccountId,
        includeHidden: state.showHidden,
      })
    ).filter((c) => !c.jid.endsWith('@newsletter') && c.jid !== 'status@broadcast');
    const total = state.chats.reduce((acc, c) => acc + (c.muted || c.archived || c.hidden ? 0 : c.unread_count), 0);
    state.unreads.set(state.activeAccountId, total);
    renderAccountRail();
    renderChatList();
  } catch (e) {
    console.error('loadChats error', e);
  }
}

function renderChatList(searchHits = null) {
  const listEl = document.getElementById('chat-list');
  listEl.innerHTML = '';

  if (searchHits) {
    for (const hit of searchHits) {
      const row = document.createElement('div');
      row.className = 'chat-row';
      row.innerHTML = `
        <div class="avatar">🔎</div>
        <div class="chat-row-body">
          <div class="chat-row-top">
            <span class="chat-name">${escapeHtml(hit.chat_name)}</span>
            <span class="chat-time">${fmtTime(hit.timestamp)}</span>
          </div>
          <div class="chat-row-bottom">
            <span class="chat-preview">${escapeHtml(hit.body)}</span>
          </div>
        </div>`;
      row.addEventListener('click', () => {
        document.getElementById('chat-search').value = '';
        openChat(hit.chat_jid);
      });
      listEl.appendChild(row);
    }
    return;
  }

  const q = document.getElementById('chat-search').value.trim().toLowerCase();
  const hiddenBar = document.getElementById('hidden-bar');
  const hideCurrentBtn = document.getElementById('btn-hide-current-inline');
  const hiddenBarTitle = document.getElementById('hidden-bar-title');
  const isTr = document.documentElement.lang === 'tr';

  const visible = state.chats.filter((c) => {
    if (state.showHidden) {
      if (!c.hidden) return false;
      if (q && !c.name.toLowerCase().includes(q) && !c.jid.toLowerCase().includes(q)) return false;
      return true;
    }
    if (c.hidden) return false;
    if (state.filter === 'unread' && c.unread_count === 0) return false;
    if (state.filter === 'groups' && !c.is_group) return false;
    if (state.filter === 'archived' && !c.archived) return false;
    if (state.filter === 'locked' && !c.locked) return false;
    if (state.filter === 'all' && (c.archived || c.is_group)) return false;
    if (q && !c.name.toLowerCase().includes(q) && !c.jid.toLowerCase().includes(q)) return false;
    return true;
  });

  if (hiddenBar) {
    hiddenBar.classList.toggle('sr-hidden', !state.showHidden);
    if (hiddenBarTitle) {
      hiddenBarTitle.textContent = isTr
        ? `🙈 Gizli Sohbetler (${visible.length})`
        : `🙈 Hidden Chats (${visible.length})`;
    }
    if (hideCurrentBtn) {
      const activeChat = state.chats.find((c) => c.jid === state.activeChatJid);
      const canHideCurrent = Boolean(state.showHidden && activeChat && !activeChat.hidden);
      hideCurrentBtn.classList.toggle('sr-hidden', !canHideCurrent);
    }
  }

  if (state.showHidden && visible.length === 0) {
    listEl.innerHTML = `<div class="muted-sub" style="padding:18px 14px;text-align:center;">${
      isTr
        ? 'Henüz gizli sohbet yok. Gizlemek istediğin sohbeti seçip buradaki butona bas veya sohbete sağ tıkla.'
        : 'No hidden chats yet. Right-click any chat or use the hide button.'
    }</div>`;
    return;
  }

  for (const chat of visible) {
    const row = document.createElement('div');
    row.className = 'chat-row' + (chat.jid === state.activeChatJid ? ' active' : '');
    const preview = chat.locked ? '🔒 ••••••' : chat.last_message_preview || '';
    const colorCls = avatarColorClass(chat.jid);
    const avKey = `${state.activeAccountId}:${chat.jid}`;
    const cachedAv = state.avatarCache.get(avKey);
    const avatarInner = cachedAv
      ? `<img class="avatar-img" src="${cachedAv}" alt="" />`
      : escapeHtml(initials(chat.name));
    row.innerHTML = `
      <div class="avatar ${colorCls}" data-avatar-jid="${escapeHtml(chat.jid)}">${avatarInner}</div>
      <div class="chat-row-body">
        <div class="chat-row-top">
          <span class="chat-name">${chat.pinned ? '📌 ' : ''}${escapeHtml(chat.name)}</span>
          <span class="chat-time">${fmtTime(chat.last_message_ts)}</span>
        </div>
        <div class="chat-row-bottom">
          <span class="chat-preview">${escapeHtml(preview)}</span>
          <span class="chat-badges">
            ${chat.hidden ? `<button class="btn-mini unhide-row-btn" title="Gizliliği Kaldır">👁 ${isTr ? 'Göster' : 'Unhide'}</button>` : ''}
            ${chat.muted ? '<span title="Muted">🔇</span>' : ''}
            ${chat.locked ? '<span title="Locked">🔒</span>' : ''}
            ${chat.unread_count > 0 ? `<span class="chat-unread">${chat.unread_count}</span>` : ''}
          </span>
        </div>
      </div>`;
    if (cachedAv === undefined) requestAvatar(state.activeAccountId, chat.jid);
    row.querySelector('.unhide-row-btn')?.addEventListener('click', async (ev) => {
      ev.stopPropagation();
      await toggleChatFlagFor(chat, 'hidden', false);
    });
    row.addEventListener('click', () => openChat(chat.jid));
    row.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      openChatContextMenu(e.clientX, e.clientY, chat);
    });
    listEl.appendChild(row);
  }
}

function openChatContextMenu(x, y, chat) {
  const menu = document.getElementById('chat-ctx-menu');
  if (!menu) return;
  const isTr = document.documentElement.lang === 'tr';
  const items = [
    {
      label: chat.pinned
        ? isTr ? '📌 Sabitlemeyi Kaldır' : '📌 Unpin Chat'
        : isTr ? '📌 En Üste Sabitle' : '📌 Pin to Top',
      run: () => toggleChatFlagFor(chat, 'pinned', !chat.pinned),
    },
    {
      label: chat.archived
        ? isTr ? '📦 Arşivden Çıkar' : '📦 Unarchive'
        : isTr ? '📦 Arşivle' : '📦 Archive',
      run: () => toggleChatFlagFor(chat, 'archived', !chat.archived),
    },
    {
      label: chat.locked
        ? isTr ? '🔓 Kilidi Kaldır' : '🔓 Unlock Chat'
        : isTr ? '🔒 Sohbeti Kilitle' : '🔒 Lock Chat',
      run: () => toggleChatFlagFor(chat, 'locked', !chat.locked),
    },
    {
      label: chat.hidden
        ? isTr ? '👁 Gizlemeyi Kaldır' : '👁 Unhide Chat'
        : isTr ? '🙈 Sohbeti Gizle' : '🙈 Hide Chat',
      run: () => toggleChatFlagFor(chat, 'hidden', !chat.hidden),
    },
  ];
  menu.innerHTML = '';
  for (const item of items) {
    const btn = document.createElement('button');
    btn.className = 'chat-ctx-item';
    btn.textContent = item.label;
    btn.addEventListener('click', async () => {
      menu.classList.add('sr-hidden');
      await item.run();
    });
    menu.appendChild(btn);
  }
  menu.classList.remove('sr-hidden');
  const maxX = Math.max(8, window.innerWidth - 210);
  const maxY = Math.max(8, window.innerHeight - 190);
  menu.style.left = `${Math.min(x, maxX)}px`;
  menu.style.top = `${Math.min(y, maxY)}px`;
}

async function toggleChatFlagFor(chat, flag, value) {
  try {
    await invoke('wa_set_chat_flag', {
      accountId: state.activeAccountId,
      chatJid: chat.jid,
      flag,
      value,
    });
    if (flag === 'hidden') {
      const isTr = document.documentElement.lang === 'tr';
      if (value && state.activeChatJid === chat.jid && !state.showHidden) {
        closeActiveChatStage();
      }
      showToast(
        value
          ? isTr
            ? '🙈 Sohbet gizlendi — görmek için sol üstteki 👁 ikonuna tıkla'
            : '🙈 Chat hidden — click 👁 at top-left to view'
          : isTr
            ? '👁 Sohbet artık gizli değil'
            : '👁 Chat unhidden'
      );
    }
    await loadChats();
  } catch (e) {
    showToast(String(e));
  }
}

// ---------------------------------------------------------------------------
// Per-Chat Lock PIN Modal
// ---------------------------------------------------------------------------
function askPinModal(isSettingNew) {
  return new Promise((resolve) => {
    const modal = document.getElementById('modal-pin');
    const title = document.getElementById('pin-modal-title');
    const desc = document.getElementById('pin-modal-desc');
    const input = document.getElementById('pin-input');
    const err = document.getElementById('pin-error');
    const submitBtn = document.getElementById('btn-pin-submit');

    title.textContent = isSettingNew ? state.lang.lockChat : state.lang.unlockChat;
    desc.textContent = isSettingNew ? state.lang.setPinPrompt : state.lang.lockedPrompt;
    input.value = '';
    err.classList.remove('show');
    modal.classList.add('open');
    input.focus();

    const cleanup = (val) => {
      modal.classList.remove('open');
      submitBtn.onclick = null;
      input.onkeydown = null;
      resolve(val);
    };

    const submit = async () => {
      const pin = input.value.trim();
      if (isSettingNew) {
        if (pin.length < 4) {
          err.textContent = state.lang.setPinPrompt;
          err.classList.add('show');
          return;
        }
        try {
          await invoke('wa_set_chat_lock_pin', { pin });
          cleanup(true);
        } catch (e) {
          err.textContent = String(e);
          err.classList.add('show');
        }
      } else {
        const ok = await invoke('wa_verify_chat_lock_pin', { pin }).catch(() => false);
        if (ok) cleanup(true);
        else {
          err.textContent = state.lang.wrongPin;
          err.classList.add('show');
        }
      }
    };

    submitBtn.onclick = submit;
    input.onkeydown = (e) => {
      if (e.key === 'Enter') submit();
      if (e.key === 'Escape') cleanup(false);
    };
  });
}

// ---------------------------------------------------------------------------
// Open Chat & Render Messages (with Voice Speeds, Download, Translate, Cross-Copy)
// ---------------------------------------------------------------------------
async function openChat(jid) {
  const chat = state.chats.find((c) => c.jid === jid);
  const lockKey = `${state.activeAccountId}:${jid}`;
  if (chat?.locked && !state.unlockedChats.has(lockKey)) {
    const ok = await askPinModal(false);
    if (!ok) return;
    state.unlockedChats.add(lockKey);
  }

  state.activeChatJid = jid;
  state.replyTarget = null;
  state.selectMode = false;
  state.selectedMsgIds.clear();
  updateCrossCopyBar();
  document.getElementById('reply-preview-bar').classList.remove('show');
  document.getElementById('stage-empty').classList.add('hidden');
  document.getElementById('stage-chat').classList.add('open');

  const peerAvatar = document.getElementById('peer-avatar');
  peerAvatar.className = `avatar ${avatarColorClass(jid)}`;
  const cachedPeerAv = state.avatarCache.get(`${state.activeAccountId}:${jid}`);
  if (cachedPeerAv) {
    peerAvatar.innerHTML = `<img class="avatar-img" src="${cachedPeerAv}" alt="" />`;
  } else {
    peerAvatar.textContent = initials(chat?.name || jid);
    if (cachedPeerAv === undefined) requestAvatar(state.activeAccountId, jid);
  }
  document.getElementById('peer-name').textContent = chat?.name || jid;
  document.getElementById('peer-status').textContent = '';

  renderChatList();
  await invoke('wa_mark_read', { accountId: state.activeAccountId, chatJid: jid }).catch(() => {});
  await loadMessages();
}

async function loadMessages() {
  if (!state.activeAccountId || !state.activeChatJid) return;
  state.messages = await invoke('wa_get_messages', {
    accountId: state.activeAccountId,
    chatJid: state.activeChatJid,
    limit: 120,
    beforeTs: null,
  }).catch(() => []);
  renderMessages(true);
}

function fmtDateDivider(unixSecs) {
  if (!unixSecs) return '';
  const d = new Date(unixSecs * 1000);
  const now = new Date();
  const sameDay = (a, b) =>
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate();
  if (sameDay(d, now)) return document.documentElement.lang === 'tr' ? 'Bugün' : 'Today';
  const yest = new Date(now);
  yest.setDate(now.getDate() - 1);
  if (sameDay(d, yest)) return document.documentElement.lang === 'tr' ? 'Dün' : 'Yesterday';
  return d.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
}

function renderMessages(scrollToBottom = false) {
  const pane = document.getElementById('messages-pane');
  pane.innerHTML = '';

  let lastDayKey = '';
  let prevMsg = null;

  for (const m of state.messages) {
    const dayKey = m.timestamp ? new Date(m.timestamp * 1000).toDateString() : '';
    if (dayKey && dayKey !== lastDayKey) {
      lastDayKey = dayKey;
      prevMsg = null;
      const div = document.createElement('div');
      div.className = 'date-divider';
      div.textContent = fmtDateDivider(m.timestamp);
      pane.appendChild(div);
    }

    const isGrouped =
      prevMsg &&
      prevMsg.from_me === m.from_me &&
      prevMsg.sender_jid === m.sender_jid &&
      Math.abs((m.timestamp || 0) - (prevMsg.timestamp || 0)) < 180;
    prevMsg = m;

    const row = document.createElement('div');
    row.className =
      'msg-row ' +
      (m.from_me ? 'out' : 'in') +
      (isGrouped ? ' grouped' : '') +
      (state.selectedMsgIds.has(m.id) ? ' selected' : '');
    row.dataset.msgId = m.id;

    if (state.selectMode) {
      row.style.cursor = 'pointer';
      row.addEventListener('click', () => {
        if (state.selectedMsgIds.has(m.id)) state.selectedMsgIds.delete(m.id);
        else state.selectedMsgIds.add(m.id);
        row.classList.toggle('selected', state.selectedMsgIds.has(m.id));
        updateCrossCopyBar();
      });
    }

    const bubble = document.createElement('div');
    bubble.className = 'msg-bubble';

    // Hover action toolbar (Reply, React, Translate, Copy, Delete)
    const actions = document.createElement('div');
    actions.className = 'msg-hover-actions';
    actions.innerHTML = `
      <button class="msg-act-btn" data-act="reply" title="${state.lang.reply}">↩</button>
      <button class="msg-act-btn" data-act="react" title="👍">👍</button>
      <button class="msg-act-btn" data-act="translate" title="${state.lang.translateIncoming}">🌐</button>
      <button class="msg-act-btn" data-act="copy" title="${state.lang.copy}">📋</button>
      <button class="msg-act-btn" data-act="del" title="${state.lang.delete}">🗑</button>
    `;
    actions.addEventListener('click', (e) => {
      e.stopPropagation();
      const act = e.target.closest('button')?.dataset?.act;
      if (!act) return;
      handleMessageAction(act, m, bubble);
    });
    bubble.appendChild(actions);

    if (!m.from_me && state.activeChatJid?.endsWith('@g.us')) {
      const sender = document.createElement('div');
      sender.className = 'msg-sender';
      sender.textContent = m.sender_name;
      bubble.appendChild(sender);
    }

    if (m.quoted_body) {
      const q = document.createElement('div');
      q.className = 'msg-quote';
      q.textContent = m.quoted_body;
      bubble.appendChild(q);
    }

    if (m.deleted) {
      const del = document.createElement('div');
      del.className = 'msg-text';
      del.style.fontStyle = 'italic';
      del.style.opacity = '0.7';
      del.textContent = state.lang.deletedMsg;
      bubble.appendChild(del);
    } else {
      if (m.media) {
        bubble.appendChild(renderMediaBlock(m));
      }
      if (m.body) {
        const txt = document.createElement('div');
        txt.className = 'msg-text';
        txt.textContent = m.body;
        bubble.appendChild(txt);
      }
    }

    const ticks = m.from_me
      ? m.status === 'read'
        ? '<span class="ticks-read">✓✓</span>'
        : m.status === 'delivered'
          ? '✓✓'
          : '✓'
      : '';
    const footer = document.createElement('div');
    footer.className = 'msg-footer';
    footer.innerHTML = `
      ${m.edited ? `<span>${escapeHtml(state.lang.edited)}</span>` : ''}
      <span>${fmtTime(m.timestamp)}</span>
      ${ticks}
    `;
    bubble.appendChild(footer);
    row.appendChild(bubble);

    if (m.reactions?.length) {
      const rxWrap = document.createElement('div');
      rxWrap.className = 'msg-reactions';
      for (const r of m.reactions) {
        const chip = document.createElement('span');
        chip.className = 'reaction-chip';
        chip.textContent = r.emoji;
        rxWrap.appendChild(chip);
      }
      row.appendChild(rxWrap);
    }

    pane.appendChild(row);
  }

  if (scrollToBottom) {
    pane.scrollTop = pane.scrollHeight;
  }
}

let lightboxDataUrl = null;
let lightboxFileName = 'image.png';
let lbScale = 1;
let lbX = 0;
let lbY = 0;

function applyLightboxTransform() {
  const img = document.getElementById('lightbox-img');
  const resetBtn = document.getElementById('btn-lightbox-zoom-reset');
  if (img) img.style.transform = `translate(${lbX}px, ${lbY}px) scale(${lbScale})`;
  if (resetBtn) resetBtn.textContent = `${Math.round(lbScale * 100)}%`;
}

function openLightbox(dataUrl, fileName) {
  lightboxDataUrl = dataUrl;
  lightboxFileName = fileName || `RustApp_${Date.now()}.png`;
  lbScale = 1;
  lbX = 0;
  lbY = 0;
  document.getElementById('lightbox-img').src = dataUrl;
  applyLightboxTransform();
  document.getElementById('modal-lightbox').classList.add('open');
}

function renderMediaBlock(m) {
  const wrap = document.createElement('div');
  wrap.className = 'msg-media ' + m.msg_type;
  const cached = state.mediaCache.get(m.id);

  const renderLoaded = (dataUrl) => {
    wrap.innerHTML = '';
    if (m.msg_type === 'image' || m.msg_type === 'sticker') {
      const img = document.createElement('img');
      img.src = dataUrl;
      if (m.msg_type === 'image') {
        img.addEventListener('click', (e) => {
          e.stopPropagation();
          openLightbox(dataUrl, `photo_${m.id}.jpg`);
        });
      }
      wrap.appendChild(img);
    } else if (m.msg_type === 'video') {
      const vid = document.createElement('video');
      vid.src = dataUrl;
      vid.controls = true;
      wrap.appendChild(vid);
    } else if (m.msg_type === 'ptt' || m.msg_type === 'audio') {
      const vp = document.createElement('div');
      vp.className = 'voice-player';
      const audio = document.createElement('audio');
      audio.src = dataUrl;
      audio.controls = true;
      let speedIdx = 0;
      const speedBtn = document.createElement('button');
      speedBtn.className = 'speed-btn';
      speedBtn.textContent = '1x';
      speedBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        speedIdx = (speedIdx + 1) % VOICE_SPEEDS.length;
        const rate = VOICE_SPEEDS[speedIdx];
        audio.playbackRate = rate;
        speedBtn.textContent = `${rate}x`;
      });
      const dlBtn = document.createElement('button');
      dlBtn.className = 'speed-btn';
      dlBtn.textContent = '⬇';
      dlBtn.title = state.lang.download;
      dlBtn.addEventListener('click', async (e) => {
        e.stopPropagation();
        const b64 = dataUrl.split(',')[1];
        const saved = await invoke('wa_save_media_to_downloads', {
          fileName: `voice_${m.id}.ogg`,
          dataB64: b64,
        });
        showToast(`Saved: ${saved}`);
      });
      vp.append(audio, speedBtn, dlBtn);
      wrap.appendChild(vp);
    } else {
      const dl = document.createElement('button');
      dl.className = 'btn';
      dl.textContent = `📄 ${m.media.file_name || 'Document'} — ⬇ ${state.lang.download}`;
      dl.addEventListener('click', async (e) => {
        e.stopPropagation();
        const b64 = dataUrl.split(',')[1];
        const saved = await invoke('wa_save_media_to_downloads', {
          fileName: m.media.file_name || `file_${m.id}`,
          dataB64: b64,
        });
        showToast(`Saved: ${saved}`);
      });
      wrap.appendChild(dl);
    }
  };

  if (cached) {
    renderLoaded(cached);
  } else {
    const autoLoad =
      m.msg_type === 'image' ||
      m.msg_type === 'sticker' ||
      m.msg_type === 'ptt' ||
      m.msg_type === 'audio' ||
      (m.msg_type === 'video' && (m.media.file_size || 0) < 15 * 1024 * 1024);

    const doLoad = async () => {
      wrap.innerHTML = `<div class="media-loading-pill">⏳ ${escapeHtml(m.msg_type.toUpperCase())}…</div>`;
      try {
        const url = await invoke('wa_download_media', {
          accountId: state.activeAccountId,
          chatJid: state.activeChatJid,
          messageId: m.id,
          meta: m.media,
        });
        state.mediaCache.set(m.id, url);
        renderLoaded(url);
      } catch {
        wrap.innerHTML = '';
        const retryBtn = document.createElement('button');
        retryBtn.className = 'btn';
        retryBtn.textContent = `⬇ ${state.lang.loadMedia} (${m.msg_type.toUpperCase()})`;
        retryBtn.addEventListener('click', (e) => {
          e.stopPropagation();
          doLoad();
        });
        wrap.appendChild(retryBtn);
      }
    };

    if (autoLoad) {
      doLoad();
    } else {
      const loadBtn = document.createElement('button');
      loadBtn.className = 'btn';
      loadBtn.textContent = `⬇ ${state.lang.loadMedia} (${m.msg_type.toUpperCase()})`;
      loadBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        doLoad();
      });
      wrap.appendChild(loadBtn);
    }
  }
  return wrap;
}

async function handleMessageAction(act, m, bubble) {
  if (act === 'reply') {
    state.replyTarget = { id: m.id, body: m.body || `[${m.msg_type}]` };
    document.getElementById('reply-preview-text').textContent = `↩ ${state.replyTarget.body.slice(0, 80)}`;
    document.getElementById('reply-preview-bar').classList.add('show');
    document.getElementById('composer-input').focus();
  } else if (act === 'react') {
    await invoke('wa_send_reaction', {
      accountId: state.activeAccountId,
      chatJid: state.activeChatJid,
      messageId: m.id,
      fromMe: m.from_me,
      emoji: '👍',
    }).catch((e) => showToast(String(e)));
  } else if (act === 'copy') {
    await navigator.clipboard.writeText(m.body || '');
    showToast(state.lang.copy + ' ✓');
  } else if (act === 'del') {
    await invoke('wa_delete_message', {
      accountId: state.activeAccountId,
      chatJid: state.activeChatJid,
      messageId: m.id,
      fromMe: m.from_me,
    }).catch((e) => showToast(String(e)));
  } else if (act === 'translate' && m.body) {
    let box = bubble.querySelector('.msg-translated');
    if (!box) {
      box = document.createElement('div');
      box.className = 'msg-translated';
      bubble.insertBefore(box, bubble.querySelector('.msg-footer'));
    }
    box.textContent = state.lang.translating;
    try {
      const res = await invoke('translate_text', {
        text: m.body,
        targetLang: state.settings?.translate_target_lang || state.settings?.language || 'tr',
      });
      box.textContent = `🌐 [${res.detected_lang} → ${res.target_lang}] ${res.translated}`;
    } catch (e) {
      box.textContent = String(e);
    }
  }
}

// ---------------------------------------------------------------------------
// Two-Way Outgoing Draft Translation (Ctrl+Shift+T)
// ---------------------------------------------------------------------------
async function translateOutgoingDraft() {
  const input = document.getElementById('composer-input');
  const raw = input.value.trim();
  if (!raw) return;
  const targetLang = document.getElementById('outgoing-lang').value || 'en';
  showToast(state.lang.translating);
  try {
    const res = await invoke('translate_text', { text: raw, targetLang });
    input.value = res.translated;
    showToast(`🌐 ${res.detected_lang} → ${res.target_lang}`);
  } catch (e) {
    showToast(String(e));
  }
}

// ---------------------------------------------------------------------------
// Quick Replies (/snippet) Autocomplete
// ---------------------------------------------------------------------------
function updateSnippetPopup() {
  const input = document.getElementById('composer-input');
  const popup = document.getElementById('snippet-popup');
  const snippets = state.settings?.snippets || [];
  const val = input.value;
  const match = val.match(/(^|\s)(\/[^\s]*)$/);
  if (!match || !snippets.length) {
    popup.classList.remove('show');
    return;
  }
  const needle = match[2].toLowerCase();
  const hits = snippets.filter((s) => s.trigger.toLowerCase().startsWith(needle));
  if (!hits.length) {
    popup.classList.remove('show');
    return;
  }
  popup.innerHTML = '';
  hits.slice(0, 8).forEach((s, idx) => {
    const opt = document.createElement('div');
    opt.className = 'snippet-opt' + (idx === 0 ? ' active' : '');
    opt.innerHTML = `<span class="snippet-trig">${escapeHtml(s.trigger)}</span><span class="snippet-txt">${escapeHtml(s.text)}</span>`;
    opt.addEventListener('click', () => {
      input.value = val.slice(0, val.length - match[2].length) + s.text;
      popup.classList.remove('show');
      input.focus();
    });
    popup.appendChild(opt);
  });
  popup.classList.add('show');
}

// ---------------------------------------------------------------------------
// Cross-Copy Selection Bar
// ---------------------------------------------------------------------------
function updateCrossCopyBar() {
  const bar = document.getElementById('cross-copy-bar');
  bar.classList.toggle('show', state.selectMode);
  document.getElementById('cross-copy-count').textContent = `${state.selectedMsgIds.size} selected`;
}

// ---------------------------------------------------------------------------
// Send Message & Direct PTT Mic Recorder
// ---------------------------------------------------------------------------
async function sendCurrentText() {
  const input = document.getElementById('composer-input');
  const text = input.value.trim();
  if (!text || !state.activeAccountId || !state.activeChatJid) return;
  input.value = '';
  document.getElementById('snippet-popup').classList.remove('show');
  const quoted = state.replyTarget;
  state.replyTarget = null;
  document.getElementById('reply-preview-bar').classList.remove('show');
  try {
    await invoke('wa_send_text', {
      accountId: state.activeAccountId,
      chatJid: state.activeChatJid,
      text,
      quotedId: quoted?.id || null,
      quotedBody: quoted?.body || null,
    });
  } catch (e) {
    showToast(String(e));
    input.value = text;
  }
}

// ---------------------------------------------------------------------------
// Boot & Event Wiring
// ---------------------------------------------------------------------------
async function boot() {
  // Modal close handlers
  document.querySelectorAll('.modal-close').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.getElementById(btn.dataset.close).classList.remove('open');
    });
  });
  document.querySelectorAll('.modal-backdrop').forEach((bg) => {
    bg.addEventListener('click', (e) => {
      if (e.target === bg) bg.classList.remove('open');
    });
  });

  // Load Settings, Accounts, Notes, and live statuses
  const [settingsView, accounts, statuses] = await Promise.all([
    invoke('get_settings').catch(() => ({ settings: { visual_theme: 'default', language: 'en', snippets: [] } })),
    invoke('list_accounts').catch(() => [{ id: 'default', name: 'WhatsApp', color: '#25d366' }]),
    invoke('wa_all_statuses').catch(() => []),
  ]);
  const settings = settingsView?.settings || settingsView;
  applyAppearance(settings);
  state.accounts = accounts;
  for (const s of statuses) state.statuses.set(s.account_id, s);

  // Initialize Creative & Productivity Tools
  const getActiveChat = () =>
    state.activeAccountId && state.activeChatJid
      ? { accountId: state.activeAccountId, jid: state.activeChatJid }
      : null;

  const stickerStudio = initStickerStudio({ getActiveChat, showToast, onSent: loadMessages });
  initVideoTrimmer({ getActiveChat, showToast, onSent: loadMessages });
  const voiceClips = initVoiceClips({ getActiveChat, showToast, onSent: loadMessages });
  const palette = initCommandPalette({
    getActions: () => {
      const items = [];
      for (const c of state.chats.slice(0, 25)) {
        items.push({ label: `💬 ${c.name}`, hint: 'Chat', run: () => openChat(c.jid) });
      }
      for (const t of THEMES) {
        items.push({
          label: `🎨 Theme: ${state.lang.themes?.[t] || t}`,
          hint: 'Theme',
          run: () => setTheme(t),
        });
      }
      for (const a of state.accounts) {
        items.push({
          label: `👤 Switch Account: ${a.name}`,
          hint: 'Account',
          run: () => switchAccount(a.id),
        });
      }
      items.push(
        {
          label: `🎨 ${state.lang.stickerStudio}`,
          hint: 'Tool',
          run: () => {
            stickerStudio.refreshGrid();
            document.getElementById('modal-sticker').classList.add('open');
          },
        },
        {
          label: `✂ ${state.lang.videoTrimmer}`,
          hint: 'Tool',
          run: () => document.getElementById('modal-trimmer').classList.add('open'),
        },
        {
          label: `🔊 ${state.lang.voiceClips}`,
          hint: 'Tool',
          run: () => {
            voiceClips.refreshList();
            document.getElementById('modal-voice-clips').classList.add('open');
          },
        },
        {
          label: `👁 ${state.lang.privacyBlur}`,
          hint: 'Ctrl+Shift+P',
          run: () => document.body.classList.toggle('privacy-blur'),
        },
        {
          label: `⚙ ${state.lang.settings}`,
          hint: 'Settings',
          run: () => invoke('open_settings'),
        }
      );
      return items;
    },
  });

  // Rail buttons
  document.getElementById('btn-palette').addEventListener('click', () => palette.open());
  document.getElementById('btn-read-receipts').addEventListener('click', async () => {
    if (!state.settings) return;
    const next = state.settings.send_read_receipts === false;
    const updated = { ...state.settings, send_read_receipts: next };
    applyAppearance(updated);
    await invoke('set_settings', { settings: updated }).catch(() => {});
    const isTr = document.documentElement.lang === 'tr';
    showToast(
      next
        ? isTr
          ? '✓✓ Mavi Tik (Okundu Bilgisi): Açık'
          : '✓✓ Read Receipts (Blue Ticks): ON'
        : isTr
          ? '✓✓ Mavi Tik (Okundu Bilgisi): Kapalı'
          : '✓✓ Read Receipts (Blue Ticks): OFF'
    );
  });
  document.getElementById('btn-privacy-blur').addEventListener('click', () => {
    document.body.classList.toggle('privacy-blur');
  });
  document.getElementById('btn-open-settings').addEventListener('click', () => {
    invoke('open_settings').catch((e) => showToast(String(e)));
  });

  // Visual 19-Theme Picker Modal (+ Light / Dark / System Mode Switch)
  async function setColorMode(mode) {
    const curTheme = document.documentElement.getAttribute('data-theme') || 'default';
    document.documentElement.setAttribute('data-mode', resolveColorMode(mode, curTheme));
    try {
      const next = { ...(state.settings || (await invoke('get_settings'))), theme: mode };
      state.settings = next;
      await invoke('set_settings', { settings: next });
    } catch {
      // Non-fatal
    }
    renderThemePicker();
  }

  function renderThemePicker() {
    const grid = document.getElementById('theme-grid');
    if (!grid) return;
    const cur = document.documentElement.getAttribute('data-theme') || 'default';
    const curMode = state.settings?.theme || 'dark';
    document.querySelectorAll('#theme-mode-switch .mode-btn').forEach((b) => {
      b.classList.toggle('active', b.dataset.tmode === curMode);
      b.onclick = () => setColorMode(b.dataset.tmode);
    });
    grid.innerHTML = '';
    for (const t of THEMES) {
      const btn = document.createElement('button');
      btn.className = 'theme-card' + (t === cur ? ' active' : '');
      const label = state.lang.themes?.[t] || t;
      btn.innerHTML = `<span class="theme-dot td-${t}"></span><span>${escapeHtml(label)}</span>`;
      btn.addEventListener('click', async () => {
        await setTheme(t);
        document.documentElement.setAttribute('data-mode', resolveColorMode(state.settings?.theme || 'dark', t));
        renderThemePicker();
      });
      grid.appendChild(btn);
    }
  }
  document.getElementById('btn-theme-cycle').addEventListener('click', () => {
    renderThemePicker();
    document.getElementById('modal-themes').classList.add('open');
  });

  // Add Account Modal (replaces window.prompt which is blocked in WebView)
  const addAcctModal = document.getElementById('modal-add-account');
  const addAcctInput = document.getElementById('add-account-name');
  document.getElementById('btn-add-account').addEventListener('click', () => {
    addAcctInput.value = `Hesap ${state.accounts.length + 1}`;
    addAcctModal.classList.add('open');
    addAcctInput.focus();
    addAcctInput.select();
  });
  async function confirmAddAccount() {
    const name = addAcctInput.value.trim();
    if (!name) return;
    addAcctModal.classList.remove('open');
    try {
      const acct = await invoke('add_account', { name });
      state.accounts.push(acct);
      await switchAccount(acct.id);
      await invoke('wa_connect_account', { accountId: acct.id, pairPhone: null });
    } catch (e) {
      showToast(String(e));
    }
  }
  document.getElementById('btn-confirm-add-account').addEventListener('click', confirmAddAccount);
  addAcctInput.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') confirmAddAccount();
  });

  // Saved Contacts / New Chat Modal
  let cachedContacts = [];
  function renderContactsModal() {
    const q = document.getElementById('contacts-search').value.trim().toLowerCase();
    const listEl = document.getElementById('contacts-list');
    listEl.innerHTML = '';
    const filtered = q
      ? cachedContacts.filter(
          (c) => c.name.toLowerCase().includes(q) || c.jid.toLowerCase().includes(q)
        )
      : cachedContacts;
    if (!filtered.length) {
      listEl.innerHTML = `<div style="padding:18px;text-align:center;color:var(--text-secondary);font-size:13px;">Kayıtlı kişi bulunamadı — yukarıdan "🔄 Eşitle / Sync" butonuna basın.</div>`;
      return;
    }
    for (const c of filtered.slice(0, 200)) {
      const row = document.createElement('div');
      row.className = 'chat-row';
      const colorCls = avatarColorClass(c.jid);
      row.innerHTML = `
        <div class="avatar ${colorCls}">${escapeHtml(initials(c.name))}</div>
        <div class="chat-row-body">
          <div class="chat-row-top">
            <span class="chat-name">${escapeHtml(c.name)}</span>
          </div>
          <div class="chat-row-bottom">
            <span class="chat-preview">${escapeHtml(c.jid.split('@')[0])}</span>
          </div>
        </div>`;
      row.addEventListener('click', () => {
        document.getElementById('modal-contacts').classList.remove('open');
        openChat(c.jid);
      });
      listEl.appendChild(row);
    }
  }
  async function openContactsModal() {
    document.getElementById('modal-contacts').classList.add('open');
    document.getElementById('contacts-search').value = '';
    cachedContacts = await invoke('wa_list_contacts', {
      accountId: state.activeAccountId,
    }).catch(() => []);
    renderContactsModal();
    document.getElementById('contacts-search').focus();
  }
  document.getElementById('btn-open-contacts').addEventListener('click', openContactsModal);
  document.getElementById('contacts-search').addEventListener('input', renderContactsModal);
  document.getElementById('btn-sync-contacts').addEventListener('click', async () => {
    showToast('🔄 Kişiler ve gruplar eşitleniyor…');
    try {
      const count = await invoke('wa_sync_contacts', { accountId: state.activeAccountId });
      cachedContacts = await invoke('wa_list_contacts', {
        accountId: state.activeAccountId,
      }).catch(() => []);
      renderContactsModal();
      await loadChats();
      showToast(`✓ ${count} kişi / grup eşitlendi`);
    } catch (e) {
      showToast(String(e));
    }
  });

  // Sidebar actions & filters
  document.getElementById('btn-reconnect').addEventListener('click', () => {
    if (state.activeAccountId) {
      invoke('wa_connect_account', { accountId: state.activeAccountId, pairPhone: null }).catch((e) =>
        showToast(String(e))
      );
    }
  });
  async function toggleHiddenMode(forceState) {
    const isTr = document.documentElement.lang === 'tr';
    const next = forceState !== undefined ? forceState : !state.showHidden;
    if (next && !state.showHidden) {
      const hasPin = await invoke('wa_has_chat_lock_pin').catch(() => false);
      if (hasPin) {
        const ok = await askPinModal(false);
        if (!ok) return;
      }
    }
    state.showHidden = next;
    document.getElementById('btn-show-hidden')?.classList.toggle('active', state.showHidden);
    if (!state.showHidden && state.activeChatJid) {
      const cur = state.chats.find((c) => c.jid === state.activeChatJid);
      if (cur?.hidden) closeActiveChatStage();
    }
    await loadChats();
    showToast(
      state.showHidden
        ? isTr ? '👁 Gizli sohbetler açıldı' : '👁 Hidden chats opened'
        : isTr ? '🙈 Normal sohbetlere dönüldü' : '🙈 Returned to normal chats'
    );
  }

  document.getElementById('btn-show-hidden').addEventListener('click', () => toggleHiddenMode());
  document.getElementById('btn-exit-hidden')?.addEventListener('click', () => toggleHiddenMode(false));
  document.getElementById('btn-hide-current-inline')?.addEventListener('click', async () => {
    if (!state.activeChatJid) return;
    const chat = state.chats.find((c) => c.jid === state.activeChatJid);
    if (!chat) return;
    await toggleChatFlagFor(chat, 'hidden', true);
  });

  document.querySelectorAll('#filter-pills .pill').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('#filter-pills .pill').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      state.filter = btn.dataset.filter;
      renderChatList();
    });
  });

  // Offline Encrypted Full-Text Search
  let searchTimer = null;
  document.getElementById('chat-search').addEventListener('input', (e) => {
    const q = e.target.value.trim();
    clearTimeout(searchTimer);
    if (!q) {
      renderChatList();
      return;
    }
    renderChatList();
    if (q.length >= 2) {
      searchTimer = setTimeout(async () => {
        const hits = await invoke('wa_search_messages', {
          accountId: state.activeAccountId,
          query: q,
          chatJid: null,
          includeLocked: false,
        }).catch(() => []);
        if (hits.length > 0 && document.getElementById('chat-search').value.trim() === q) {
          renderChatList(hits);
        }
      }, 220);
    }
  });

  // Pairing buttons
  document.getElementById('btn-connect-now').addEventListener('click', () => {
    invoke('wa_connect_account', { accountId: state.activeAccountId, pairPhone: null }).catch((e) =>
      showToast(String(e))
    );
  });
  document.getElementById('btn-pair-phone').addEventListener('click', () => {
    const phone = document.getElementById('pair-phone-input').value.trim();
    if (!phone) return showToast(state.lang.phonePlaceholder);
    invoke('wa_connect_account', { accountId: state.activeAccountId, pairPhone: phone }).catch((e) =>
      showToast(String(e))
    );
  });
  document.getElementById('btn-logout-now').addEventListener('click', async () => {
    await invoke('wa_logout_account', { accountId: state.activeAccountId }).catch((e) =>
      showToast(String(e))
    );
    showToast(state.lang.logout);
  });

  // Stage header actions
  document.getElementById('btn-select-mode').addEventListener('click', () => {
    state.selectMode = !state.selectMode;
    state.selectedMsgIds.clear();
    updateCrossCopyBar();
    renderMessages(false);
  });
  document.getElementById('btn-cancel-select').addEventListener('click', () => {
    state.selectMode = false;
    state.selectedMsgIds.clear();
    updateCrossCopyBar();
    renderMessages(false);
  });
  document.getElementById('btn-do-cross-copy').addEventListener('click', async () => {
    const chosen = state.messages.filter((m) => state.selectedMsgIds.has(m.id));
    if (!chosen.length) return;
    const text = chosen
      .map((m) => `[${fmtTime(m.timestamp)}] ${m.from_me ? 'Me' : m.sender_name}: ${m.body || `[${m.msg_type}]`}`)
      .join('\n');
    await navigator.clipboard.writeText(text);
    state.selectMode = false;
    state.selectedMsgIds.clear();
    updateCrossCopyBar();
    renderMessages(false);
    showToast(state.lang.crossCopyDone);
  });

  document.getElementById('btn-chat-lock').addEventListener('click', async () => {
    if (!state.activeChatJid) return;
    const chat = state.chats.find((c) => c.jid === state.activeChatJid);
    const nextLocked = !chat?.locked;
    if (nextLocked) {
      const hasPin = await invoke('wa_has_chat_lock_pin').catch(() => false);
      if (!hasPin) {
        const setOk = await askPinModal(true);
        if (!setOk) return;
      }
    }
    await invoke('wa_set_chat_flag', {
      accountId: state.activeAccountId,
      chatJid: state.activeChatJid,
      flag: 'locked',
      value: nextLocked,
    });
    await loadChats();
    showToast(nextLocked ? `🔒 ${state.lang.lockChat}` : `🔓 ${state.lang.unlockChat}`);
  });

  document.getElementById('btn-chat-hide').addEventListener('click', async () => {
    if (!state.activeChatJid) return;
    const chat = state.chats.find((c) => c.jid === state.activeChatJid);
    if (!chat) return;
    await toggleChatFlagFor(chat, 'hidden', !chat.hidden);
  });

  document.getElementById('btn-chat-export').addEventListener('click', () => {
    document.getElementById('modal-export').classList.add('open');
  });
  document.querySelectorAll('[data-export-fmt]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      if (!state.activeChatJid) return;
      const chat = state.chats.find((c) => c.jid === state.activeChatJid);
      try {
        const path = await invoke('wa_export_chat', {
          accountId: state.activeAccountId,
          chatJid: state.activeChatJid,
          chatName: chat?.name || state.activeChatJid,
          format: btn.dataset.exportFmt,
        });
        document.getElementById('modal-export').classList.remove('open');
        showToast(`Exported: ${path}`);
      } catch (e) {
        showToast(String(e));
      }
    });
  });

  // Composer tools
  document.getElementById('btn-cancel-reply').addEventListener('click', () => {
    state.replyTarget = null;
    document.getElementById('reply-preview-bar').classList.remove('show');
  });
  document.getElementById('btn-send-msg').addEventListener('click', sendCurrentText);
  document.getElementById('btn-translate-draft').addEventListener('click', translateOutgoingDraft);

  const composer = document.getElementById('composer-input');
  composer.addEventListener('input', () => {
    composer.style.height = 'auto';
    composer.style.height = Math.min(composer.scrollHeight, 132) + 'px';
    updateSnippetPopup();
  });

  // Scroll-to-bottom floating button
  const msgPane = document.getElementById('messages-pane');
  const scrollBtn = document.getElementById('btn-scroll-bottom');
  msgPane.addEventListener('scroll', () => {
    const dist = msgPane.scrollHeight - msgPane.scrollTop - msgPane.clientHeight;
    scrollBtn.classList.toggle('show', dist > 180);
  });
  scrollBtn.addEventListener('click', () => {
    msgPane.scrollTo({ top: msgPane.scrollHeight, behavior: 'smooth' });
  });
  composer.addEventListener('keydown', (e) => {
    if (e.key === 'Tab') {
      const first = document.querySelector('#snippet-popup.show .snippet-opt');
      if (first) {
        e.preventDefault();
        first.click();
        return;
      }
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      sendCurrentText();
    }
  });

  // Clipboard Image Paste (Ctrl+V) + Drag & Drop Image/File
  let pendingPasteFile = null;
  const pasteModal = document.getElementById('modal-paste');
  const pasteImg = document.getElementById('paste-preview-img');
  const pasteCaption = document.getElementById('paste-caption-input');

  function openPasteImagePreview(file) {
    if (!state.activeChatJid) return;
    pendingPasteFile = file;
    pasteImg.src = URL.createObjectURL(file);
    pasteCaption.value = '';
    const vo = document.getElementById('paste-view-once');
    if (vo) vo.checked = false;
    pasteModal.classList.add('open');
    pasteCaption.focus();
  }

  async function sendPastedImage() {
    if (!pendingPasteFile || !state.activeAccountId || !state.activeChatJid) return;
    const file = pendingPasteFile;
    pendingPasteFile = null;
    const viewOnce = Boolean(document.getElementById('paste-view-once')?.checked);
    pasteModal.classList.remove('open');
    try {
      const b64 = arrayBufferToBase64(await file.arrayBuffer());
      await invoke('wa_send_media', {
        accountId: state.activeAccountId,
        chatJid: state.activeChatJid,
        kind: 'image',
        mime: file.type || 'image/png',
        fileName: file.name || `image_${Date.now()}.png`,
        caption: pasteCaption.value.trim(),
        durationSecs: null,
        viewOnce,
        dataB64: b64,
      });
    } catch (e) {
      showToast(String(e));
    }
  }

  document.getElementById('btn-paste-send').addEventListener('click', sendPastedImage);
  pasteCaption.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      sendPastedImage();
    }
  });

  document.addEventListener('paste', (e) => {
    if (!state.activeChatJid) return;
    const items = e.clipboardData?.items;
    if (!items) return;
    for (const item of items) {
      if (item.kind === 'file' && item.type.startsWith('image/')) {
        const file = item.getAsFile();
        if (file) {
          e.preventDefault();
          openPasteImagePreview(file);
          return;
        }
      }
    }
  });

  const stageChatEl = document.getElementById('stage-chat');
  stageChatEl.addEventListener('dragover', (e) => e.preventDefault());
  stageChatEl.addEventListener('drop', async (e) => {
    e.preventDefault();
    const f = e.dataTransfer?.files?.[0];
    if (!f || !state.activeChatJid) return;
    if (f.type.startsWith('image/')) {
      openPasteImagePreview(f);
    } else {
      const b64 = arrayBufferToBase64(await f.arrayBuffer());
      const kind = f.type.startsWith('video/')
        ? 'video'
        : f.type.startsWith('audio/')
          ? 'audio'
          : 'document';
      await invoke('wa_send_media', {
        accountId: state.activeAccountId,
        chatJid: state.activeChatJid,
        kind,
        mime: f.type || 'application/octet-stream',
        fileName: f.name,
        caption: '',
        durationSecs: null,
        dataB64: b64,
      }).catch((err) => showToast(String(err)));
    }
  });

  // Attach file
  const attachInput = document.getElementById('attach-file-input');
  document.getElementById('btn-attach').addEventListener('click', () => attachInput.click());
  attachInput.addEventListener('change', async () => {
    const f = attachInput.files?.[0];
    if (!f || !state.activeChatJid) return;
    attachInput.value = '';
    if (f.type.startsWith('image/')) {
      openPasteImagePreview(f);
      return;
    }
    const b64 = arrayBufferToBase64(await f.arrayBuffer());
    const kind = f.type.startsWith('video/')
      ? 'video'
      : f.type.startsWith('audio/')
        ? 'audio'
        : 'document';
    try {
      await invoke('wa_send_media', {
        accountId: state.activeAccountId,
        chatJid: state.activeChatJid,
        kind,
        mime: f.type || 'application/octet-stream',
        fileName: f.name,
        caption: '',
        durationSecs: null,
        viewOnce: false,
        dataB64: b64,
      });
    } catch (e) {
      showToast(String(e));
    }
  });

  document.getElementById('btn-open-stickers').addEventListener('click', () => {
    stickerStudio.refreshGrid();
    document.getElementById('modal-sticker').classList.add('open');
  });
  document.getElementById('btn-open-trimmer').addEventListener('click', () => {
    document.getElementById('modal-trimmer').classList.add('open');
  });
  document.getElementById('btn-open-voice-clips').addEventListener('click', () => {
    voiceClips.refreshList();
    document.getElementById('modal-voice-clips').classList.add('open');
  });

  // Direct PTT Mic Recorder
  let pttRec = null;
  let pttChunks = [];
  let pttStart = 0;
  const pttBtn = document.getElementById('btn-record-ptt');
  pttBtn.addEventListener('click', async () => {
    if (!state.activeChatJid) return;
    if (pttRec && pttRec.state === 'recording') {
      pttRec.stop();
      pttBtn.classList.remove('active');
      pttBtn.textContent = '🎤';
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      pttChunks = [];
      pttStart = Date.now();
      const pttMime = MediaRecorder.isTypeSupported('audio/ogg;codecs=opus')
        ? 'audio/ogg;codecs=opus'
        : MediaRecorder.isTypeSupported('audio/webm;codecs=opus')
          ? 'audio/webm;codecs=opus'
          : 'audio/webm';
      pttRec = new MediaRecorder(stream, { mimeType: pttMime });
      pttRec.ondataavailable = (e) => {
        if (e.data.size > 0) pttChunks.push(e.data);
      };
      pttRec.onstop = async () => {
        stream.getTracks().forEach((t) => t.stop());
        const blob = new Blob(pttChunks, { type: pttMime });
        const dur = Math.max(1, Math.round((Date.now() - pttStart) / 1000));
        const b64 = arrayBufferToBase64(await blob.arrayBuffer());
        await invoke('wa_send_media', {
          accountId: state.activeAccountId,
          chatJid: state.activeChatJid,
          kind: 'ptt',
          mime: pttMime,
          fileName: 'voice.ogg',
          caption: '',
          durationSecs: dur,
          viewOnce: false,
          dataB64: b64,
        }).catch((e) => showToast(String(e)));
      };
      pttRec.start();
      pttBtn.classList.add('active');
      pttBtn.textContent = '⏹';
    } catch (e) {
      showToast('Mic error: ' + String(e));
    }
  });

  // Lightbox controls (Zoom In/Out/Wheel + Drag Pan + Download)
  const lb = document.getElementById('modal-lightbox');
  const lbStage = document.getElementById('lightbox-stage');
  document.getElementById('btn-lightbox-close')?.addEventListener('click', () => {
    lb.classList.remove('open');
  });
  lb?.addEventListener('click', (e) => {
    if (e.target === lb || e.target === lbStage) lb.classList.remove('open');
  });
  document.getElementById('btn-lightbox-zoom-in')?.addEventListener('click', () => {
    lbScale = Math.min(5, +(lbScale + 0.35).toFixed(2));
    applyLightboxTransform();
  });
  document.getElementById('btn-lightbox-zoom-out')?.addEventListener('click', () => {
    lbScale = Math.max(0.5, +(lbScale - 0.35).toFixed(2));
    if (lbScale <= 1) {
      lbX = 0;
      lbY = 0;
    }
    applyLightboxTransform();
  });
  document.getElementById('btn-lightbox-zoom-reset')?.addEventListener('click', () => {
    lbScale = 1;
    lbX = 0;
    lbY = 0;
    applyLightboxTransform();
  });
  lbStage?.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      const delta = e.deltaY < 0 ? 0.2 : -0.2;
      lbScale = Math.min(5, Math.max(0.5, +(lbScale + delta).toFixed(2)));
      if (lbScale <= 1) {
        lbX = 0;
        lbY = 0;
      }
      applyLightboxTransform();
    },
    { passive: false }
  );
  let draggingLb = false;
  let dragStartX = 0;
  let dragStartY = 0;
  lbStage?.addEventListener('mousedown', (e) => {
    if (lbScale <= 1) return;
    draggingLb = true;
    dragStartX = e.clientX - lbX;
    dragStartY = e.clientY - lbY;
    lbStage.classList.add('dragging');
  });
  window.addEventListener('mousemove', (e) => {
    if (!draggingLb) return;
    lbX = e.clientX - dragStartX;
    lbY = e.clientY - dragStartY;
    applyLightboxTransform();
  });
  window.addEventListener('mouseup', () => {
    draggingLb = false;
    lbStage?.classList.remove('dragging');
  });
  document.getElementById('btn-lightbox-download')?.addEventListener('click', async () => {
    if (!lightboxDataUrl) return;
    const b64 = lightboxDataUrl.split(',')[1];
    const saved = await invoke('wa_save_media_to_downloads', {
      fileName: lightboxFileName,
      dataB64: b64,
    }).catch((e) => {
      showToast(String(e));
      return null;
    });
    if (saved) showToast(`✓ ${saved}`);
  });

  // -------------------------------------------------------------------------
  // Contact / Group Profile Modal (clickable chat header)
  // -------------------------------------------------------------------------
  async function openContactProfile() {
    if (!state.activeAccountId || !state.activeChatJid) return;
    const chat = state.chats.find((c) => c.jid === state.activeChatJid);
    const modal = document.getElementById('modal-profile');
    const titleEl = document.getElementById('profile-modal-title');
    const avatarWrap = document.getElementById('profile-avatar-wrap');
    const nameEl = document.getElementById('profile-name');
    const phoneEl = document.getElementById('profile-phone');
    const badgesEl = document.getElementById('profile-badges');
    const aboutLbl = document.getElementById('profile-about-label');
    const aboutEl = document.getElementById('profile-about');
    const pinBtn = document.getElementById('btn-profile-pin');
    const lockBtn = document.getElementById('btn-profile-lock');

    const isTr = document.documentElement.lang === 'tr';
    const displayName = chat?.name || state.activeChatJid;
    titleEl.textContent = chat?.is_group
      ? isTr ? 'Grup Bilgisi' : 'Group Info'
      : isTr ? 'Kişi Bilgisi' : 'Contact Info';
    nameEl.textContent = displayName;
    phoneEl.textContent = state.activeChatJid.split('@')[0];
    badgesEl.innerHTML = '';
    avatarWrap.innerHTML = escapeHtml(initials(displayName));
    avatarWrap.onclick = null;
    aboutLbl.textContent = chat?.is_group
      ? isTr ? 'Grup Detayı' : 'Group Details'
      : isTr ? 'Hakkında' : 'About';
    aboutEl.textContent = isTr ? 'Yükleniyor…' : 'Loading…';
    if (pinBtn) {
      pinBtn.textContent = chat?.pinned
        ? isTr ? '📌 Sabitlemeyi Kaldır' : '📌 Unpin'
        : isTr ? '📌 Sabitle' : '📌 Pin';
    }
    if (lockBtn) {
      lockBtn.textContent = chat?.locked
        ? isTr ? '🔓 Kilidi Aç' : '🔓 Unlock'
        : isTr ? '🔒 Kilitle' : '🔒 Lock';
    }
    modal.classList.add('open');

    try {
      const info = await invoke('wa_get_contact_info', {
        accountId: state.activeAccountId,
        chatJid: state.activeChatJid,
      });
      if (info.group_subject) nameEl.textContent = info.group_subject;
      if (!info.is_group && info.phone && /^\d+$/.test(info.phone)) {
        phoneEl.textContent = `+${info.phone}`;
      }
      if (info.avatar_data_url) {
        avatarWrap.innerHTML = `<img src="${info.avatar_data_url}" alt="" />`;
        avatarWrap.onclick = () => openLightbox(info.avatar_data_url, `${displayName}_avatar.jpg`);
        state.avatarCache.set(`${state.activeAccountId}:${state.activeChatJid}`, info.avatar_data_url);
        applyAvatarToDom(state.activeChatJid, info.avatar_data_url);
      }
      const badges = [];
      if (info.is_business) badges.push(isTr ? '🏢 İşletme Hesabı' : '🏢 Business Account');
      if (info.is_group && info.participant_count) {
        badges.push(isTr ? `👥 ${info.participant_count} üye` : `👥 ${info.participant_count} members`);
      }
      if (chat?.pinned) badges.push(isTr ? '📌 Sabitli' : '📌 Pinned');
      badgesEl.innerHTML = badges.map((b) => `<span class="profile-badge">${escapeHtml(b)}</span>`).join('');

      if (info.is_group) {
        aboutEl.textContent = info.participant_count
          ? isTr
            ? `${info.participant_count} katılımcılı WhatsApp grubu.`
            : `WhatsApp group with ${info.participant_count} participants.`
          : isTr
            ? 'WhatsApp grubu.'
            : 'WhatsApp group.';
      } else {
        aboutEl.textContent =
          info.about ||
          (isTr ? 'Hakkında bilgisi gizli veya ayarlanmamış.' : 'About is private or not set.');
      }
    } catch {
      aboutEl.textContent = isTr ? 'Bilgi alınamadı.' : 'Could not load profile info.';
    }
  }

  document.getElementById('stage-peer-btn')?.addEventListener('click', openContactProfile);
  document.getElementById('btn-profile-gallery')?.addEventListener('click', () => {
    document.getElementById('modal-profile').classList.remove('open');
    openChatGallery();
  });
  document.getElementById('btn-profile-pin')?.addEventListener('click', async () => {
    const chat = state.chats.find((c) => c.jid === state.activeChatJid);
    if (!chat) return;
    await toggleChatFlagFor(chat, 'pinned', !chat.pinned);
    document.getElementById('modal-profile').classList.remove('open');
    showToast(chat.pinned ? 'Sabitleme kaldırıldı' : 'Sohbet en üste sabitlendi 📌');
  });
  document.getElementById('btn-profile-lock')?.addEventListener('click', () => {
    document.getElementById('modal-profile').classList.remove('open');
    document.getElementById('btn-chat-lock')?.click();
  });
  document.getElementById('btn-profile-export')?.addEventListener('click', () => {
    document.getElementById('modal-profile').classList.remove('open');
    document.getElementById('btn-chat-export')?.click();
  });

  // -------------------------------------------------------------------------
  // In-Chat Media / Links / Docs Gallery
  // -------------------------------------------------------------------------
  let galleryMessages = [];
  let galleryActiveTab = 'media';

  function renderGalleryTab() {
    const body = document.getElementById('gallery-body');
    if (!body) return;
    const isTr = document.documentElement.lang === 'tr';
    body.innerHTML = '';

    if (galleryActiveTab === 'media') {
      const items = galleryMessages.filter(
        (m) => !m.deleted && m.media && ['image', 'video', 'gif', 'sticker'].includes(m.msg_type)
      );
      if (items.length === 0) {
        body.innerHTML = `<div class="muted-sub">${isTr ? 'Bu sohbette medya bulunamadı.' : 'No media found in this chat.'}</div>`;
        return;
      }
      const grid = document.createElement('div');
      grid.className = 'gallery-media-grid';
      for (const m of items.slice().reverse()) {
        const tile = document.createElement('div');
        tile.className = 'gallery-thumb';
        tile.textContent = m.msg_type === 'video' ? '🎬' : m.msg_type === 'sticker' ? '✨' : '🖼';
        grid.appendChild(tile);
        if (m.msg_type === 'image' || m.msg_type === 'sticker') {
          invoke('wa_download_media', {
            accountId: state.activeAccountId,
            chatJid: state.activeChatJid,
            messageId: m.id,
            meta: m.media,
          })
            .then((dataUrl) => {
              tile.innerHTML = `<img src="${dataUrl}" alt="" />`;
              tile.addEventListener('click', () => openLightbox(dataUrl, m.media?.file_name));
            })
            .catch(() => {});
        } else {
          tile.addEventListener('click', () => {
            document.getElementById('modal-gallery').classList.remove('open');
            const row = document.querySelector(`[data-msg-id="${CSS.escape(m.id)}"]`);
            row?.scrollIntoView({ behavior: 'smooth', block: 'center' });
          });
        }
      }
      body.appendChild(grid);
      return;
    }

    if (galleryActiveTab === 'links') {
      const urlRe = /https?:\/\/[^\s<>"]+/gi;
      const links = [];
      for (const m of galleryMessages.slice().reverse()) {
        if (m.deleted || !m.body) continue;
        const found = m.body.match(urlRe);
        if (found) {
          for (const url of found) links.push({ url, ts: m.timestamp });
        }
      }
      if (links.length === 0) {
        body.innerHTML = `<div class="muted-sub">${isTr ? 'Bu sohbette link bulunamadı.' : 'No links found.'}</div>`;
        return;
      }
      for (const item of links) {
        const row = document.createElement('div');
        row.className = 'gallery-list-row';
        row.innerHTML = `<a href="${escapeHtml(item.url)}" target="_blank" rel="noopener noreferrer">${escapeHtml(item.url)}</a><span class="muted-sub">${fmtTime(item.ts)}</span>`;
        body.appendChild(row);
      }
      return;
    }

    const docs = galleryMessages.filter((m) => !m.deleted && m.msg_type === 'document' && m.media);
    if (docs.length === 0) {
      body.innerHTML = `<div class="muted-sub">${isTr ? 'Bu sohbette belge bulunamadı.' : 'No documents found.'}</div>`;
      return;
    }
    for (const m of docs.slice().reverse()) {
      const row = document.createElement('div');
      row.className = 'gallery-list-row';
      const fname = m.media.file_name || m.body || 'document';
      row.innerHTML = `<span>📄 ${escapeHtml(fname)}</span><span class="muted-sub">${fmtTime(m.timestamp)}</span>`;
      body.appendChild(row);
    }
  }

  async function openChatGallery() {
    if (!state.activeAccountId || !state.activeChatJid) return;
    const modal = document.getElementById('modal-gallery');
    modal.classList.add('open');
    const body = document.getElementById('gallery-body');
    body.innerHTML = '<div class="muted-sub">Yükleniyor…</div>';
    try {
      galleryMessages = await invoke('wa_get_messages', {
        accountId: state.activeAccountId,
        chatJid: state.activeChatJid,
        limit: 400,
        beforeTs: null,
      });
    } catch {
      galleryMessages = [...state.messages];
    }
    renderGalleryTab();
  }

  document.getElementById('btn-chat-gallery')?.addEventListener('click', openChatGallery);
  document.getElementById('gallery-tabs')?.addEventListener('click', (e) => {
    const btn = e.target.closest('[data-gtab]');
    if (!btn) return;
    galleryActiveTab = btn.dataset.gtab;
    document.querySelectorAll('#gallery-tabs .pill').forEach((p) => p.classList.toggle('active', p === btn));
    renderGalleryTab();
  });

  // -------------------------------------------------------------------------
  // In-Chat Message Search (🔍 button + Ctrl+Shift+F)
  // -------------------------------------------------------------------------
  const chatSearchBar = document.getElementById('chat-search-bar');
  const chatSearchInput = document.getElementById('chat-search-input');
  const chatSearchCount = document.getElementById('chat-search-count');
  let chatSearchHits = [];
  let chatSearchIdx = -1;

  function clearChatSearchHighlights() {
    document.querySelectorAll('.msg-row.search-hit').forEach((el) => el.classList.remove('search-hit'));
  }

  function jumpToSearchHit(idx) {
    clearChatSearchHighlights();
    if (chatSearchHits.length === 0) {
      if (chatSearchCount) chatSearchCount.textContent = '0 / 0';
      return;
    }
    chatSearchIdx = ((idx % chatSearchHits.length) + chatSearchHits.length) % chatSearchHits.length;
    if (chatSearchCount) chatSearchCount.textContent = `${chatSearchIdx + 1} / ${chatSearchHits.length}`;
    const targetId = chatSearchHits[chatSearchIdx];
    const el = document.querySelector(`[data-msg-id="${CSS.escape(targetId)}"]`);
    if (el) {
      el.classList.add('search-hit');
      el.scrollIntoView({ behavior: 'smooth', block: 'center' });
    }
  }

  function runInChatSearch() {
    const q = (chatSearchInput?.value || '').trim().toLowerCase();
    if (!q) {
      chatSearchHits = [];
      chatSearchIdx = -1;
      clearChatSearchHighlights();
      if (chatSearchCount) chatSearchCount.textContent = '0 / 0';
      return;
    }
    chatSearchHits = state.messages
      .filter((m) => !m.deleted && (m.body || '').toLowerCase().includes(q))
      .map((m) => m.id);
    jumpToSearchHit(chatSearchHits.length - 1);
  }

  function toggleInChatSearch(forceOpen) {
    if (!chatSearchBar) return;
    const open = forceOpen !== undefined ? forceOpen : chatSearchBar.classList.contains('sr-hidden');
    chatSearchBar.classList.toggle('sr-hidden', !open);
    if (open) {
      chatSearchInput?.focus();
      chatSearchInput?.select();
    } else {
      clearChatSearchHighlights();
      if (chatSearchInput) chatSearchInput.value = '';
      if (chatSearchCount) chatSearchCount.textContent = '0 / 0';
    }
  }

  document.getElementById('btn-chat-search')?.addEventListener('click', () => toggleInChatSearch());
  document.getElementById('btn-chat-search-close')?.addEventListener('click', () => toggleInChatSearch(false));
  document.getElementById('btn-chat-search-prev')?.addEventListener('click', () => jumpToSearchHit(chatSearchIdx - 1));
  document.getElementById('btn-chat-search-next')?.addEventListener('click', () => jumpToSearchHit(chatSearchIdx + 1));
  chatSearchInput?.addEventListener('input', runInChatSearch);
  chatSearchInput?.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      jumpToSearchHit(e.shiftKey ? chatSearchIdx - 1 : chatSearchIdx + 1);
    } else if (e.key === 'Escape') {
      toggleInChatSearch(false);
    }
  });

  // -------------------------------------------------------------------------
  // Built-in Emoji Picker (😊 button)
  // -------------------------------------------------------------------------
  const EMOJI_CATS = [
    {
      icon: '⭐',
      list: ['😂', '🤣', '❤️', '😍', '🔥', '👍', '🙏', '😭', '😊', '🥰', '😎', '🤔', '😅', '🎉', '✨', '💯', '👏', '🙌', '😢', '😡', '🤝', '💪', '👀', '🫶'],
    },
    {
      icon: '😀',
      list: ['😀', '😃', '😄', '😁', '😆', '🥹', '😅', '😂', '🤣', '😊', '😇', '🙂', '😉', '😌', '😍', '🥰', '😘', '😋', '😜', '🤪', '🤨', '🧐', '🤓', '😎', '🥳', '😏', '😒', '😞', '😔', '😟', '😕', '🙁', '😣', '😖', '😫', '😩', '🥺', '😢', '😭', '😤', '😠', '😡', '🤬', '🤯', '😳', '🥵', '🥶', '😱', '😨', '😰', '🤔', '🫣', '🤭', '🤫', '🤥', '😶', '😐', '😑', '😬', '🙄', '😴', '🤤', '🤒', '🤕', '🤢', '🤮', '🤧', '😵', '🤡', '👻', '💀', '🤖'],
    },
    {
      icon: '❤️',
      list: ['❤️', '🧡', '💛', '💚', '💙', '💜', '🖤', '🤍', '🤎', '💔', '❤️‍🔥', '💕', '💞', '💓', '💗', '💖', '💘', '💝', '💋', '💌', '💐', '🌹', '🥀', '🌸'],
    },
    {
      icon: '👍',
      list: ['👍', '👎', '👌', '🤌', '🤏', '✌️', '🤞', '🤟', '🤘', '🤙', '👈', '👉', '👆', '👇', '☝️', '✋', '🤚', '🖐', '🖖', '👋', '👏', '🙌', '🫶', '👐', '🤲', '🤝', '🙏', '✍️', '💪', '🦾', '👀', '🧠'],
    },
    {
      icon: '🎉',
      list: ['🎉', '🎊', '🎈', '🎁', '🎂', '🏆', '🥇', '⚽', '🏀', '🎮', '🎧', '🎵', '🎬', '📷', '💻', '📱', '☕', '🍵', '🍕', '🍔', '🍟', '🍰', '🚗', '✈️', '🚀', '🌍', '🌙', '⭐', '⚡', '🔥', '💧', '❄️', '✅', '❌', '⚠️', '📌'],
    },
  ];
  const emojiPopover = document.getElementById('emoji-popover');
  const emojiTabsEl = document.getElementById('emoji-tabs');
  const emojiGridEl = document.getElementById('emoji-grid');
  let activeEmojiCat = 0;

  function renderEmojiPicker() {
    if (!emojiTabsEl || !emojiGridEl) return;
    emojiTabsEl.innerHTML = '';
    EMOJI_CATS.forEach((cat, idx) => {
      const t = document.createElement('button');
      t.className = 'emoji-tab' + (idx === activeEmojiCat ? ' active' : '');
      t.textContent = cat.icon;
      t.addEventListener('click', (e) => {
        e.stopPropagation();
        activeEmojiCat = idx;
        renderEmojiPicker();
      });
      emojiTabsEl.appendChild(t);
    });
    emojiGridEl.innerHTML = '';
    for (const em of EMOJI_CATS[activeEmojiCat].list) {
      const b = document.createElement('button');
      b.className = 'emoji-cell';
      b.textContent = em;
      b.addEventListener('click', (e) => {
        e.stopPropagation();
        const inp = document.getElementById('composer-input');
        if (!inp) return;
        const start = inp.selectionStart ?? inp.value.length;
        const end = inp.selectionEnd ?? inp.value.length;
        inp.value = inp.value.slice(0, start) + em + inp.value.slice(end);
        inp.selectionStart = inp.selectionEnd = start + em.length;
        inp.focus();
      });
      emojiGridEl.appendChild(b);
    }
  }

  document.getElementById('btn-emoji')?.addEventListener('click', (e) => {
    e.stopPropagation();
    if (!emojiPopover) return;
    const willOpen = emojiPopover.classList.contains('sr-hidden');
    if (willOpen) renderEmojiPicker();
    emojiPopover.classList.toggle('sr-hidden', !willOpen);
  });

  // Dismiss floating context menu & emoji popover on outside click
  document.addEventListener('click', (e) => {
    const ctxMenu = document.getElementById('chat-ctx-menu');
    if (ctxMenu && !ctxMenu.classList.contains('sr-hidden') && !ctxMenu.contains(e.target)) {
      ctxMenu.classList.add('sr-hidden');
    }
    if (emojiPopover && !emojiPopover.classList.contains('sr-hidden') && !emojiPopover.contains(e.target)) {
      emojiPopover.classList.add('sr-hidden');
    }
  });

  // Global keyboard shortcuts (Ctrl+K, Ctrl+Shift+P, Ctrl+Shift+T, Ctrl+Shift+F, Ctrl+F, Esc)
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      document.getElementById('chat-ctx-menu')?.classList.add('sr-hidden');
      emojiPopover?.classList.add('sr-hidden');
      if (lb?.classList.contains('open')) {
        lb.classList.remove('open');
        return;
      }
    }
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      palette.open();
    } else if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'p') {
      e.preventDefault();
      document.body.classList.toggle('privacy-blur');
    } else if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 't') {
      e.preventDefault();
      translateOutgoingDraft();
    } else if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      if (state.activeChatJid) toggleInChatSearch(true);
    } else if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      document.getElementById('chat-search').focus();
    }
  });

  // Live Tauri Backend Events
  await listen('rustapp:settings-updated', ({ payload }) => {
    if (payload) applyAppearance(payload);
  });
  await listen('rustapp:toggle-privacy-blur', () => {
    document.body.classList.toggle('privacy-blur');
  });
  await listen('wa:status', ({ payload }) => {
    state.statuses.set(payload.account_id, payload);
    renderAccountRail();
    if (payload.account_id === state.activeAccountId) {
      updateHeaderStatus();
      if (payload.state === 'connected') {
        // Clear any pre-connection null avatar entries and load real PPs now!
        for (const [k, v] of state.avatarCache.entries()) {
          if (v === null && k.startsWith(`${payload.account_id}:`)) {
            state.avatarCache.delete(k);
          }
        }
        renderChatList();
      }
    }
  });
  await listen('wa:history_progress', ({ payload }) => {
    if (payload.account_id !== state.activeAccountId) return;
    const banner = document.getElementById('sync-banner');
    document.getElementById('sync-banner-text').textContent = state.lang.syncingHistory;
    document.getElementById('sync-banner-pct').textContent = `${payload.progress}%`;
    banner.classList.toggle('show', payload.progress < 100);
  });
  await listen('wa:chats_updated', ({ payload }) => {
    if (payload.account_id === state.activeAccountId) loadChats();
  });
  await listen('wa:unread', ({ payload }) => {
    state.unreads.set(payload.account_id, payload.unread);
    renderAccountRail();
  });
  await listen('wa:message', ({ payload }) => {
    if (payload.account_id !== state.activeAccountId) return;
    loadChats();
    if (payload.chat_jid === state.activeChatJid) {
      const idx = state.messages.findIndex((x) => x.id === payload.id);
      if (idx >= 0) state.messages[idx] = payload;
      else state.messages.push(payload);
      renderMessages(true);
      if (!payload.from_me) {
        invoke('wa_mark_read', {
          accountId: state.activeAccountId,
          chatJid: state.activeChatJid,
        }).catch(() => {});
      }
    }
  });
  await listen('wa:receipt', ({ payload }) => {
    if (payload.account_id !== state.activeAccountId) return;
    let changed = false;
    for (const mid of payload.message_ids) {
      const m = state.messages.find((x) => x.id === mid);
      if (m && (m.status !== 'read' || payload.status === 'read')) {
        m.status = payload.status;
        changed = true;
      }
    }
    if (changed) renderMessages(false);
  });
  await listen('wa:reaction', ({ payload }) => {
    if (payload.account_id !== state.activeAccountId || payload.chat_jid !== state.activeChatJid) return;
    const m = state.messages.find((x) => x.id === payload.message_id);
    if (m) {
      m.reactions = payload.reactions;
      renderMessages(false);
    }
  });
  await listen('wa:message_deleted', ({ payload }) => {
    if (payload.account_id !== state.activeAccountId || payload.chat_jid !== state.activeChatJid) return;
    const m = state.messages.find((x) => x.id === payload.message_id);
    if (m) {
      m.deleted = true;
      m.body = '';
      renderMessages(false);
    }
  });
  await listen('wa:message_edited', ({ payload }) => {
    if (payload.account_id !== state.activeAccountId || payload.chat_jid !== state.activeChatJid) return;
    const m = state.messages.find((x) => x.id === payload.message_id);
    if (m) {
      m.body = payload.body;
      m.edited = true;
      renderMessages(false);
    }
  });
  await listen('wa:typing', ({ payload }) => {
    if (payload.account_id !== state.activeAccountId || payload.chat_jid !== state.activeChatJid) return;
    const el = document.getElementById('peer-status');
    el.textContent = payload.state.includes('compos') ? state.lang.typing : '';
  });

  // Open first account and auto-start its whatsapp-rust session!
  if (state.accounts.length > 0) {
    await switchAccount(state.accounts[0].id);
    invoke('wa_connect_account', { accountId: state.accounts[0].id, pairPhone: null }).catch(() => {});
  }
}

boot();
