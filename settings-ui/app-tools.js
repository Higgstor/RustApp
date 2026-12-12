// RustApp v2.0 — Creative & Productivity Tools:
// 1. Sticker Studio (512x512 WebP, Square/Circle crop, Border, Text Overlay, Saved Collection)
// 2. In-App Video Trimmer (HTML5 video segment preview + real MediaRecorder trim & send)
// 3. Quick Voice Clips Panel (record/upload short audio clips & send in 1 click as PTT)
// 4. Command Palette (Ctrl+K fuzzy actions across chats, themes, accounts & tools)

const invoke = (cmd, args = {}) => window.__TAURI__.core.invoke(cmd, args);

function pickVideoRecorderMime(withAudio) {
  const candidates = withAudio
    ? [
        'video/mp4;codecs=avc1.42E01E,mp4a.40.2',
        'video/mp4;codecs=avc1,mp4a.40.2',
        'video/mp4',
        'video/webm;codecs=vp8,opus',
        'video/webm',
      ]
    : [
        'video/mp4;codecs=avc1.42E01E',
        'video/mp4;codecs=avc1',
        'video/mp4',
        'video/webm;codecs=vp8',
        'video/webm',
      ];
  for (const c of candidates) {
    if (typeof MediaRecorder !== 'undefined' && MediaRecorder.isTypeSupported(c)) return c;
  }
  return 'video/mp4';
}

export function arrayBufferToBase64(buf) {
  const bytes = new Uint8Array(buf);
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

// ---------------------------------------------------------------------------
// 1. Sticker Studio
// ---------------------------------------------------------------------------
export function initStickerStudio({ getActiveChat, showToast, onSent }) {
  const fileEl = document.getElementById('sticker-file');
  const shapeEl = document.getElementById('sticker-shape');
  const borderEl = document.getElementById('sticker-border-color');
  const textEl = document.getElementById('sticker-text');
  const nameEl = document.getElementById('sticker-name');
  const canvas = document.getElementById('sticker-canvas');
  const ctx = canvas.getContext('2d');
  const grid = document.getElementById('sticker-grid');

  let loadedImg = null;

  function renderCanvas() {
    ctx.clearRect(0, 0, 512, 512);
    if (!loadedImg) return;

    const isCircle = shapeEl.value === 'circle';
    const borderColor = borderEl.value;
    ctx.save();
    if (isCircle) {
      ctx.beginPath();
      ctx.arc(256, 256, 240, 0, Math.PI * 2);
      ctx.closePath();
      ctx.clip();
    } else {
      ctx.beginPath();
      ctx.roundRect(16, 16, 480, 480, 36);
      ctx.closePath();
      ctx.clip();
    }

    const scale = Math.max(480 / loadedImg.width, 480 / loadedImg.height);
    const dw = loadedImg.width * scale;
    const dh = loadedImg.height * scale;
    ctx.drawImage(loadedImg, (512 - dw) / 2, (512 - dh) / 2, dw, dh);
    ctx.restore();

    // Border stroke
    ctx.save();
    ctx.strokeStyle = borderColor;
    ctx.lineWidth = 14;
    if (isCircle) {
      ctx.beginPath();
      ctx.arc(256, 256, 236, 0, Math.PI * 2);
      ctx.stroke();
    } else {
      ctx.beginPath();
      ctx.roundRect(18, 18, 476, 476, 36);
      ctx.stroke();
    }
    ctx.restore();

    // Optional overlay text
    const caption = textEl.value.trim();
    if (caption) {
      ctx.save();
      ctx.font = 'bold 54px "Segoe UI", sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'bottom';
      ctx.lineWidth = 10;
      ctx.strokeStyle = '#000000';
      ctx.fillStyle = '#ffffff';
      ctx.strokeText(caption, 256, 470, 440);
      ctx.fillText(caption, 256, 470, 440);
      ctx.restore();
    }
  }

  const imgControls = document.getElementById('sticker-image-controls');
  const vidControls = document.getElementById('sticker-video-controls');
  const stkVideoEl = document.getElementById('sticker-video-el');
  const stkStartEl = document.getElementById('stk-vid-start');
  const stkEndEl = document.getElementById('stk-vid-end');
  const stkVidTextEl = document.getElementById('stk-vid-text');
  const stkAudioEl = document.getElementById('stk-vid-audio');
  const stkAudioLbl = document.getElementById('stk-vid-audio-lbl');
  let selectedVideoFile = null;

  stkAudioEl?.addEventListener('change', () => {
    const isTr = document.documentElement.lang === 'tr';
    if (stkAudioLbl) {
      stkAudioLbl.textContent = stkAudioEl.checked
        ? isTr
          ? '🔊 Sesli'
          : '🔊 Sound'
        : isTr
          ? '🔇 Sessiz'
          : '🔇 Muted';
    }
  });

  document.getElementById('btn-pick-sticker-file')?.addEventListener('click', () => fileEl.click());

  fileEl.addEventListener('change', () => {
    const f = fileEl.files?.[0];
    if (!f) return;
    const trigger = document.getElementById('btn-pick-sticker-file');
    if (trigger) trigger.textContent = `${f.type.startsWith('video/') ? '🎬' : '🖼'} ${f.name}`;

    if (f.type.startsWith('video/')) {
      selectedVideoFile = f;
      imgControls?.classList.add('sr-hidden');
      vidControls?.classList.remove('sr-hidden');
      stkVideoEl.src = URL.createObjectURL(f);
      stkVideoEl.onloadedmetadata = () => {
        stkStartEl.value = '0';
        stkEndEl.value = String(Math.min(3, Math.max(0.8, Number(stkVideoEl.duration.toFixed(1)))));
      };
      return;
    }

    selectedVideoFile = null;
    vidControls?.classList.add('sr-hidden');
    imgControls?.classList.remove('sr-hidden');
    const img = new Image();
    img.onload = () => {
      loadedImg = img;
      renderCanvas();
    };
    img.src = URL.createObjectURL(f);
  });

  document.getElementById('btn-send-video-sticker')?.addEventListener('click', async () => {
    const ctxChat = getActiveChat();
    if (!ctxChat) return showToast('Önce bir sohbet seçin');
    if (!selectedVideoFile || !stkVideoEl) return showToast('Önce bir video seçin');
    const startSec = Math.max(0, Number(stkStartEl.value) || 0);
    const maxEnd = Math.min(stkVideoEl.duration || 3, startSec + 3.0);
    const endSec = Math.max(startSec + 0.4, Math.min(maxEnd, Number(stkEndEl.value) || maxEnd));
    const span = endSec - startSec;
    const targetFps = 12;
    const frameCount = Math.min(36, Math.max(8, Math.round(span * targetFps)));
    const delayMs = Math.max(66, Math.round((span * 1000) / frameCount));
    const overlayText = (stkVidTextEl?.value || '').trim();
    const wantAudio = stkAudioEl ? stkAudioEl.checked : true;

    try {
      let audioB64 = null;
      if (wantAudio && typeof stkVideoEl.captureStream === 'function') {
        showToast(
          document.documentElement.lang === 'tr'
            ? `Sesli çıkartma sesi kaydediliyor (${span.toFixed(1)} sn)…`
            : `Capturing sticker audio (${span.toFixed(1)}s)…`
        );
        try {
          stkVideoEl.muted = false;
          stkVideoEl.currentTime = startSec;
          await new Promise((r) => {
            stkVideoEl.onseeked = r;
          });
          await stkVideoEl.play();
          const vStream = stkVideoEl.captureStream();
          const aTracks = vStream.getAudioTracks();
          if (aTracks.length > 0) {
            const aStream = new MediaStream(aTracks);
            const recMime = MediaRecorder.isTypeSupported('audio/webm;codecs=opus')
              ? 'audio/webm;codecs=opus'
              : 'audio/webm';
            const rec = new MediaRecorder(aStream, { mimeType: recMime });
            const aChunks = [];
            rec.ondataavailable = (ev) => {
              if (ev.data && ev.data.size > 0) aChunks.push(ev.data);
            };
            const recDone = new Promise((resolve) => {
              rec.onstop = resolve;
            });
            rec.start();
            await new Promise((r) => setTimeout(r, Math.round(span * 1000)));
            if (rec.state !== 'inactive') rec.stop();
            stkVideoEl.pause();
            await recDone;
            const aBlob = new Blob(aChunks, { type: recMime });
            if (aBlob.size > 0) {
              audioB64 = arrayBufferToBase64(await aBlob.arrayBuffer());
            }
          } else {
            stkVideoEl.pause();
          }
        } catch {
          stkVideoEl.pause();
        }
      }

      showToast(
        document.documentElement.lang === 'tr'
          ? `Akıcı hareketli sticker hazırlanıyor (${frameCount} kare, 12 FPS)…`
          : `Building smooth animated sticker (${frameCount} frames, 12 FPS)…`
      );
      stkVideoEl.pause();
      const framesB64 = [];
      let quality = 0.44;
      const maxBudgetPerFrame = Math.floor(470_000 / frameCount);

      for (let i = 0; i < frameCount; i++) {
        const t = startSec + (span * i) / frameCount;
        stkVideoEl.currentTime = t;
        await new Promise((resolve) => {
          stkVideoEl.onseeked = resolve;
        });
        ctx.clearRect(0, 0, 512, 512);
        ctx.save();
        ctx.beginPath();
        ctx.roundRect(8, 8, 496, 496, 36);
        ctx.closePath();
        ctx.clip();
        const vw = stkVideoEl.videoWidth || 512;
        const vh = stkVideoEl.videoHeight || 512;
        const scale = Math.max(512 / vw, 512 / vh);
        const dw = vw * scale;
        const dh = vh * scale;
        ctx.drawImage(stkVideoEl, (512 - dw) / 2, (512 - dh) / 2, dw, dh);
        ctx.restore();

        if (overlayText) {
          ctx.save();
          ctx.font = 'bold 54px "Segoe UI", sans-serif';
          ctx.textAlign = 'center';
          ctx.textBaseline = 'bottom';
          ctx.lineWidth = 10;
          ctx.strokeStyle = '#000000';
          ctx.fillStyle = '#ffffff';
          ctx.strokeText(overlayText, 256, 474, 456);
          ctx.fillText(overlayText, 256, 474, 456);
          ctx.restore();
        }

        let blob = await new Promise((res) => canvas.toBlob(res, 'image/webp', quality));
        if (i === 0 && blob && blob.size > maxBudgetPerFrame) {
          for (const q of [0.34, 0.26, 0.18]) {
            const smaller = await new Promise((res) => canvas.toBlob(res, 'image/webp', q));
            if (smaller) {
              blob = smaller;
              quality = q;
              if (smaller.size <= maxBudgetPerFrame) break;
            }
          }
        }
        if (blob) {
          framesB64.push(arrayBufferToBase64(await blob.arrayBuffer()));
        }
      }
      await invoke('wa_send_animated_sticker', {
        accountId: ctxChat.accountId,
        chatJid: ctxChat.jid,
        framesB64,
        delayMs,
        audioB64,
        audioDurationSecs: Math.max(1, Math.round(span)),
      });
      document.getElementById('modal-sticker').classList.remove('open');
      showToast(
        document.documentElement.lang === 'tr'
          ? 'Akıcı hareketli sticker gönderildi ✓'
          : 'Smooth animated sticker sent ✓'
      );
      onSent?.();
    } catch (e) {
      showToast(String(e));
    }
  });

  [shapeEl, borderEl, textEl].forEach((el) => el.addEventListener('input', renderCanvas));

  async function canvasToB64() {
    // Use WebView2's native libwebp lossy encoder so 512x512 stickers stay ~20-45 KB
    // (well below WhatsApp's strict 100 KB static sticker limit).
    for (const q of [0.8, 0.6, 0.4]) {
      const blob = await new Promise((res) => canvas.toBlob(res, 'image/webp', q));
      if (blob && blob.size <= 95_000) {
        return arrayBufferToBase64(await blob.arrayBuffer());
      }
    }
    const fallback = await new Promise((res) => canvas.toBlob(res, 'image/webp', 0.3));
    if (!fallback) throw new Error('Canvas is empty');
    return arrayBufferToBase64(await fallback.arrayBuffer());
  }

  async function refreshGrid() {
    const list = await invoke('wa_list_stickers').catch(() => []);
    grid.innerHTML = '';
    for (const s of list) {
      const tile = document.createElement('div');
      tile.className = 'sticker-tile';
      tile.innerHTML = `<img src="${s.data_url}" alt="" /><span style="font-size:11px;max-width:74px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${s.name}</span>`;
      tile.addEventListener('click', async () => {
        const ctxChat = getActiveChat();
        if (!ctxChat) return showToast('Select a chat first');
        const b64 = s.data_url.split(',')[1];
        await invoke('wa_send_media', {
          accountId: ctxChat.accountId,
          chatJid: ctxChat.jid,
          kind: 'sticker',
          mime: 'image/webp',
          fileName: `${s.name}.webp`,
          caption: '',
          durationSecs: null,
          dataB64: b64,
        });
        showToast('Sticker sent!');
        onSent?.();
      });
      tile.addEventListener('contextmenu', async (e) => {
        e.preventDefault();
        await invoke('wa_delete_sticker', { id: s.id });
        refreshGrid();
      });
      grid.appendChild(tile);
    }
  }

  document.getElementById('btn-save-sticker').addEventListener('click', async () => {
    if (!loadedImg) return showToast('Choose an image first');
    try {
      const b64 = await canvasToB64();
      await invoke('wa_save_sticker', {
        name: nameEl.value.trim() || 'Sticker',
        dataB64: b64,
      });
      showToast('Sticker saved!');
      refreshGrid();
    } catch (e) {
      showToast(String(e));
    }
  });

  document.getElementById('btn-send-sticker').addEventListener('click', async () => {
    const ctxChat = getActiveChat();
    if (!ctxChat) return showToast('Select a chat first');
    if (!loadedImg) return showToast('Choose an image first');
    try {
      const b64 = await canvasToB64();
      await invoke('wa_send_media', {
        accountId: ctxChat.accountId,
        chatJid: ctxChat.jid,
        kind: 'sticker',
        mime: 'image/webp',
        fileName: 'sticker.webp',
        caption: '',
        durationSecs: null,
        dataB64: b64,
      });
      document.getElementById('modal-sticker').classList.remove('open');
      showToast('Sticker sent!');
      onSent?.();
    } catch (e) {
      showToast(String(e));
    }
  });

  return { refreshGrid };
}

// ---------------------------------------------------------------------------
// 2. In-App Video Trimmer
// ---------------------------------------------------------------------------
export function initVideoTrimmer({ getActiveChat, showToast, onSent }) {
  const fileEl = document.getElementById('trim-file');
  const videoEl = document.getElementById('trim-video');
  const startEl = document.getElementById('trim-start');
  const endEl = document.getElementById('trim-end');
  const modeEl = document.getElementById('trim-mode');
  const audioToggle = document.getElementById('trim-audio-toggle');
  const audioLabel = document.getElementById('trim-audio-label');
  const captionEl = document.getElementById('trim-caption');
  let selectedFile = null;

  audioToggle?.addEventListener('change', () => {
    const isTr = document.documentElement.lang === 'tr';
    if (audioLabel) {
      audioLabel.textContent = audioToggle.checked
        ? isTr
          ? '🔊 Sesli'
          : '🔊 With Sound'
        : isTr
          ? '🔇 Sessiz'
          : '🔇 Muted';
    }
  });

  document.getElementById('btn-pick-trim-file')?.addEventListener('click', () => fileEl.click());

  fileEl.addEventListener('change', () => {
    selectedFile = fileEl.files?.[0] || null;
    if (!selectedFile) return;
    const trigger = document.getElementById('btn-pick-trim-file');
    if (trigger) trigger.textContent = `🎬 ${selectedFile.name}`;
    videoEl.src = URL.createObjectURL(selectedFile);
    videoEl.onloadedmetadata = () => {
      startEl.value = '0';
      endEl.value = String(Math.max(1, Math.floor(videoEl.duration)));
      endEl.max = String(Math.ceil(videoEl.duration));
    };
  });

  document.getElementById('btn-trim-preview').addEventListener('click', () => {
    if (!videoEl.src) return;
    const s = Math.max(0, Number(startEl.value) || 0);
    const e = Math.max(s + 0.5, Number(endEl.value) || videoEl.duration || 5);
    videoEl.currentTime = s;
    videoEl.play();
    const stopAt = () => {
      if (videoEl.currentTime >= e) {
        videoEl.pause();
        videoEl.removeEventListener('timeupdate', stopAt);
      }
    };
    videoEl.addEventListener('timeupdate', stopAt);
  });

  document.getElementById('btn-trim-send').addEventListener('click', async () => {
    const ctxChat = getActiveChat();
    if (!ctxChat) return showToast('Select a chat first');
    if (!selectedFile) return showToast('Choose a video first');

    const startSec = Math.max(0, Number(startEl.value) || 0);
    const endSec = Math.max(startSec + 0.5, Number(endEl.value) || videoEl.duration || 5);
    const dur = Math.round(endSec - startSec);
    const withAudio = audioToggle ? audioToggle.checked : true;
    const isGifMode = modeEl?.value === 'gif';
    // WhatsApp `gif_playback: true` is silent looping; if user explicitly chooses
    // Sound ON in GIF/Sticker mode, send as a short looping-ready audio video clip!
    const sendKind = isGifMode && !withAudio ? 'gif' : 'video';

    try {
      // If full video selected AND user wants original audio in normal video mode, send original bytes.
      if (
        !isGifMode &&
        withAudio &&
        startSec <= 0.1 &&
        videoEl.duration &&
        endSec >= videoEl.duration - 0.2
      ) {
        const b64 = arrayBufferToBase64(await selectedFile.arrayBuffer());
        await invoke('wa_send_media', {
          accountId: ctxChat.accountId,
          chatJid: ctxChat.jid,
          kind: 'video',
          mime: selectedFile.type || 'video/mp4',
          fileName: selectedFile.name,
          caption: captionEl.value.trim(),
          durationSecs: dur,
          dataB64: b64,
        });
      } else if (typeof videoEl.captureStream === 'function') {
        showToast(document.documentElement.lang === 'tr' ? 'Video kırpılıyor…' : 'Trimming video…');
        videoEl.muted = !withAudio;
        videoEl.currentTime = startSec;
        await new Promise((r) => {
          videoEl.onseeked = r;
        });
        const rawStream = videoEl.captureStream();
        const tracks = withAudio
          ? rawStream.getTracks()
          : rawStream.getVideoTracks();
        const stream = new MediaStream(tracks);
        const recMime = pickVideoRecorderMime(withAudio);
        const isMp4 = recMime.startsWith('video/mp4');
        const recorder = new MediaRecorder(stream, { mimeType: recMime });
        const chunks = [];
        recorder.ondataavailable = (ev) => {
          if (ev.data.size > 0) chunks.push(ev.data);
        };
        const done = new Promise((resolve) => {
          recorder.onstop = resolve;
        });
        recorder.start();
        videoEl.play();
        await new Promise((resolve) => {
          const check = () => {
            if (videoEl.currentTime >= endSec || videoEl.ended) {
              videoEl.pause();
              videoEl.removeEventListener('timeupdate', check);
              resolve();
            }
          };
          videoEl.addEventListener('timeupdate', check);
        });
        recorder.stop();
        await done;
        videoEl.muted = false;
        const outMime = isMp4 ? 'video/mp4' : 'video/webm';
        const outExt = isMp4 ? 'mp4' : 'webm';
        const blob = new Blob(chunks, { type: outMime });
        const b64 = arrayBufferToBase64(await blob.arrayBuffer());
        await invoke('wa_send_media', {
          accountId: ctxChat.accountId,
          chatJid: ctxChat.jid,
          kind: sendKind,
          mime: outMime,
          fileName: sendKind === 'gif' ? `sticker.${outExt}` : `clip.${outExt}`,
          caption: captionEl.value.trim(),
          durationSecs: dur,
          viewOnce: false,
          dataB64: b64,
        });
      }
      document.getElementById('modal-trimmer').classList.remove('open');
      showToast(document.documentElement.lang === 'tr' ? 'Gönderildi ✓' : 'Sent ✓');
      onSent?.();
    } catch (e) {
      videoEl.muted = false;
      showToast(String(e));
    }
  });
}

// ---------------------------------------------------------------------------
// 3. Quick Voice Clips / Audio Reaction Panel
// ---------------------------------------------------------------------------
export function initVoiceClips({ getActiveChat, showToast, onSent }) {
  const nameEl = document.getElementById('clip-name-input');
  const recBtn = document.getElementById('btn-clip-record');
  const upBtn = document.getElementById('btn-clip-upload');
  const fileEl = document.getElementById('clip-file-input');
  const listEl = document.getElementById('clip-list');

  let recorder = null;
  let recChunks = [];
  let recStart = 0;

  async function refreshList() {
    const clips = await invoke('wa_list_voice_clips').catch(() => []);
    listEl.innerHTML = '';
    for (const c of clips) {
      const row = document.createElement('div');
      row.className = 'clip-row';
      row.innerHTML = `
        <div style="min-width:0;flex:1;">
          <div style="font-weight:600;font-size:13px;">🔊 ${c.name}</div>
          <audio src="${c.data_url}" controls style="height:28px;margin-top:4px;max-width:220px;"></audio>
        </div>
        <div style="display:flex;gap:6px;">
          <button class="btn primary" data-send>Send</button>
          <button class="btn danger" data-del>✕</button>
        </div>`;
      row.querySelector('[data-send]').addEventListener('click', async () => {
        const ctxChat = getActiveChat();
        if (!ctxChat) return showToast('Select a chat first');
        const b64 = c.data_url.split(',')[1];
        await invoke('wa_send_media', {
          accountId: ctxChat.accountId,
          chatJid: ctxChat.jid,
          kind: 'ptt',
          mime: c.mime || 'audio/webm',
          fileName: `${c.name}.webm`,
          caption: '',
          durationSecs: c.duration_secs || 2,
          dataB64: b64,
        });
        document.getElementById('modal-voice-clips').classList.remove('open');
        showToast('Voice clip sent!');
        onSent?.();
      });
      row.querySelector('[data-del]').addEventListener('click', async () => {
        await invoke('wa_delete_voice_clip', { id: c.id });
        refreshList();
      });
      listEl.appendChild(row);
    }
  }

  upBtn.addEventListener('click', () => fileEl.click());
  fileEl.addEventListener('change', async () => {
    const f = fileEl.files?.[0];
    if (!f) return;
    const b64 = arrayBufferToBase64(await f.arrayBuffer());
    await invoke('wa_save_voice_clip', {
      name: nameEl.value.trim() || f.name.replace(/\.[^.]+$/, ''),
      mime: f.type || 'audio/ogg',
      durationSecs: 3,
      dataB64: b64,
    });
    nameEl.value = '';
    fileEl.value = '';
    refreshList();
  });

  recBtn.addEventListener('click', async () => {
    if (recorder && recorder.state === 'recording') {
      recorder.stop();
      recBtn.textContent = '🎤 Record';
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      recChunks = [];
      recStart = Date.now();
      recorder = new MediaRecorder(stream);
      recorder.ondataavailable = (e) => {
        if (e.data.size > 0) recChunks.push(e.data);
      };
      recorder.onstop = async () => {
        stream.getTracks().forEach((t) => t.stop());
        const blob = new Blob(recChunks, { type: 'audio/webm' });
        const dur = Math.max(1, Math.round((Date.now() - recStart) / 1000));
        const b64 = arrayBufferToBase64(await blob.arrayBuffer());
        await invoke('wa_save_voice_clip', {
          name: nameEl.value.trim() || `Clip ${new Date().toLocaleTimeString()}`,
          mime: 'audio/webm',
          durationSecs: dur,
          dataB64: b64,
        });
        nameEl.value = '';
        refreshList();
      };
      recorder.start();
      recBtn.textContent = '⏹ Stop';
    } catch (e) {
      showToast('Mic error: ' + String(e));
    }
  });

  return { refreshList };
}

// ---------------------------------------------------------------------------
// 4. Command Palette (Ctrl+K)
// ---------------------------------------------------------------------------
export function initCommandPalette({ getActions }) {
  const modal = document.getElementById('modal-palette');
  const input = document.getElementById('palette-input');
  const listEl = document.getElementById('palette-list');
  let filtered = [];
  let idx = 0;

  function render() {
    const q = input.value.trim().toLowerCase();
    const all = getActions();
    filtered = q
      ? all.filter((a) => a.label.toLowerCase().includes(q) || (a.hint || '').toLowerCase().includes(q))
      : all;
    idx = Math.min(idx, Math.max(0, filtered.length - 1));
    listEl.innerHTML = '';
    filtered.slice(0, 40).forEach((item, i) => {
      const row = document.createElement('div');
      row.className = 'palette-item' + (i === idx ? ' active' : '');
      row.innerHTML = `<span>${item.label}</span><span style="font-size:11px;color:var(--text-muted);">${item.hint || ''}</span>`;
      row.addEventListener('click', () => {
        modal.classList.remove('open');
        item.run();
      });
      listEl.appendChild(row);
    });
  }

  function open() {
    input.value = '';
    idx = 0;
    modal.classList.add('open');
    render();
    input.focus();
  }

  input.addEventListener('input', () => {
    idx = 0;
    render();
  });

  input.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      idx = (idx + 1) % Math.max(1, filtered.length);
      render();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      idx = (idx - 1 + Math.max(1, filtered.length)) % Math.max(1, filtered.length);
      render();
    } else if (e.key === 'Enter' && filtered[idx]) {
      e.preventDefault();
      modal.classList.remove('open');
      filtered[idx].run();
    } else if (e.key === 'Escape') {
      modal.classList.remove('open');
    }
  });

  return { open };
}
