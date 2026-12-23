const { invoke, convertFileSrc } = window.__TAURI__.core;
const { getCurrentWindow } = window.__TAURI__.window;
const appWindow = getCurrentWindow();

// ── Web Audio API Glossy Click Sound ─────────────────────────────
let soundEnabled = true;
let audioCtx = null;
const THEME_SOUNDS = {
  'liquid-glass': { type: 'sine', f1: 1150, f2: 420, dur: 0.035, vol: 0.11 },
  minecraft:      { type: 'square', f1: 660, f2: 380, dur: 0.028, vol: 0.06 },
  cyberpunk:      { type: 'sawtooth', f1: 1450, f2: 780, dur: 0.040, vol: 0.06 },
  sakura:         { type: 'triangle', f1: 1320, f2: 1760, dur: 0.055, vol: 0.09 },
  crimson:        { type: 'sawtooth', f1: 420, f2: 140, dur: 0.045, vol: 0.09 },
  snow:           { type: 'sine', f1: 1600, f2: 920, dur: 0.025, vol: 0.08 },
  gta6:           { type: 'triangle', f1: 880, f2: 1320, dur: 0.045, vol: 0.09 },
};
function playClickSound() {
  if (!soundEnabled) return;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    if (audioCtx.state === 'suspended') audioCtx.resume();
    const t = document.documentElement.dataset.theme || 'liquid-glass';
    const s = THEME_SOUNDS[t] || THEME_SOUNDS['liquid-glass'];
    const now = audioCtx.currentTime;
    const osc = audioCtx.createOscillator();
    const gain = audioCtx.createGain();
    osc.type = s.type;
    osc.frequency.setValueAtTime(s.f1, now);
    osc.frequency.exponentialRampToValueAtTime(s.f2, now + s.dur);
    gain.gain.setValueAtTime(s.vol, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + s.dur + 0.005);
    osc.connect(gain);
    gain.connect(audioCtx.destination);
    osc.start(now);
    osc.stop(now + s.dur + 0.008);
  } catch {}
}

document.addEventListener('pointerdown', (e) => {
  if (e.target.closest('button, .nav-item, .file-row, .hero-card, .hub-srv-card, .info-card.clickable, .gdrop-opt, .ctx-item, .fpill')) {
    playClickSound();
  }
});

document.getElementById('btn-sound').onclick = () => {
  soundEnabled = !soundEnabled;
  document.getElementById('sound-label').textContent = soundEnabled ? 'Sound On' : 'Muted';
};

document.getElementById('btn-tray').onclick = () => {
  invoke('hide_to_tray');
};
document.getElementById('win-min').onclick = () => appWindow.minimize();
document.getElementById('win-max').onclick = () => appWindow.toggleMaximize();
document.getElementById('win-close').onclick = () => {
  if (appSettings.minimize_to_tray_on_close) invoke('hide_to_tray');
  else invoke('quit_app');
};

// ── Wallpaper (Static Image & Live Video) ────────────────────────
function applyWallpaper(path) {
  const layer = document.getElementById('wallpaper-layer');
  layer.innerHTML = '';
  if (!path) return;
  const src = convertFileSrc(path);
  const lower = path.toLowerCase();
  if (lower.endsWith('.mp4') || lower.endsWith('.webm')) {
    const vid = document.createElement('video');
    vid.src = src; vid.autoplay = true; vid.loop = true; vid.muted = true; vid.playsInline = true;
    layer.appendChild(vid);
  } else {
    const img = document.createElement('img');
    img.src = src;
    layer.appendChild(img);
  }
}
const savedWp = localStorage.getItem('localserver_wallpaper') || '';
if (savedWp) applyWallpaper(savedWp);

document.getElementById('btn-wallpaper-quick').onclick = () => document.getElementById('wp-modal-backdrop').classList.remove('hidden');
document.getElementById('wp-close').onclick = () => document.getElementById('wp-modal-backdrop').classList.add('hidden');
document.getElementById('wp-pick').onclick = async () => {
  const picked = await invoke('pick_wallpaper');
  if (picked) { localStorage.setItem('localserver_wallpaper', picked); applyWallpaper(picked); toast('Wallpaper updated!'); }
};
document.getElementById('wp-clear').onclick = () => { localStorage.removeItem('localserver_wallpaper'); applyWallpaper(''); toast('Wallpaper reset.'); };

// ── Custom Liquid Glass Dropdowns ────────────────────────────────
const dropValues = { ver: '1.21.8', mkind: 'Paper', mver: '1.21.8', server: '0', pgmode: 'survival', pdiff: 'easy' };

function setupDropdown(id, options, onSelect) {
  const root = document.getElementById(`drop-${id}`);
  const trigger = root.querySelector('.gdrop-trigger');
  const label = document.getElementById(`drop-${id}-label`);
  const menu = document.getElementById(`drop-${id}-menu`);
  function renderOpts() {
    menu.innerHTML = '';
    options.forEach((opt) => {
      const val = typeof opt === 'string' ? opt : opt.value;
      const text = typeof opt === 'string' ? opt : opt.label;
      const b = document.createElement('button');
      b.type = 'button';
      b.className = `gdrop-opt ${String(dropValues[id]) === String(val) ? 'selected' : ''}`;
      b.textContent = text;
      b.onclick = (e) => {
        e.stopPropagation();
        dropValues[id] = val;
        label.textContent = text;
        menu.classList.add('hidden');
        renderOpts();
        if (onSelect) onSelect(val, text);
      };
      menu.appendChild(b);
    });
  }
  trigger.onclick = (e) => {
    e.stopPropagation();
    const wasHidden = menu.classList.contains('hidden');
    document.querySelectorAll('.gdrop-menu').forEach((m) => m.classList.add('hidden'));
    if (wasHidden) { renderOpts(); menu.classList.remove('hidden'); }
  };
  renderOpts();
  return {
    updateOptions(newOpts) { options = newOpts; renderOpts(); },
    setValue(v) { dropValues[id] = v; label.textContent = v; renderOpts(); },
    setLabel(t) { label.textContent = t; },
  };
}

const VERSIONS = [
  '26.4.1', '26.4', '26.3', '26.2', '26.1.2', '26.1.1',
  '1.21.11', '1.21.10', '1.21.8', '1.21.4', '1.21.1',
  '1.20.6', '1.20.4', '1.20.2', '1.20.1',
  '1.19.4', '1.19.2', '1.18.2', '1.17.1', '1.16.5',
  '1.15.2', '1.14.4', '1.13.2', '1.12.2', '1.11.2', '1.10.2', '1.9.4', '1.8.8'
];
const verDrop = setupDropdown('ver', VERSIONS);
async function refreshKindVersions(kind, targetDrop) {
  try {
    const live = await invoke('fetch_live_versions', { kind });
    if (Array.isArray(live) && live.length) {
      targetDrop.updateOptions(live);
      targetDrop.setValue(live[0]);
    }
  } catch {}
}
setupDropdown('mkind', ['Paper', 'Vanilla', 'Purpur', 'Fabric'], (kind) => refreshKindVersions(kind, mverDrop));
const mverDrop = setupDropdown('mver', VERSIONS);
refreshKindVersions('Paper', verDrop);
refreshKindVersions('Paper', mverDrop);
const pgmodeDrop = setupDropdown('pgmode', ['survival', 'adventure', 'creative', 'spectator']);
const pdiffDrop = setupDropdown('pdiff', ['peaceful', 'easy', 'normal', 'hard']);
const serverDrop = setupDropdown('server', [], async (val) => {
  await invoke('select_server', { index: Number(val) });
  currentRelPath = ''; activeEditFile = null;
  document.getElementById('editor-pane').classList.add('hidden');
  await refreshState();
  syncSecondaryPages();
  if (currentPage === 'files') loadFiles('');
  if (currentPage === 'plugins') refreshInstalledPlugins();
});

document.addEventListener('click', () => {
  document.querySelectorAll('.gdrop-menu').forEach((m) => m.classList.add('hidden'));
  document.getElementById('ctx-menu').classList.add('hidden');
});

// ── Custom Context Menu ──────────────────────────────────────────
document.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const menu = document.getElementById('ctx-menu');
  menu.innerHTML = '';
  const inEditor = e.target.closest('#editor-textarea');
  const fileRow = e.target.closest('#file-list .file-row');
  const ico = (d) => `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="flex-shrink:0;opacity:.85">${d}</svg>`;
  const items = inEditor
    ? [
        { label: 'Copy', kbd: 'Ctrl+C', fn: () => document.execCommand('copy') },
        { label: 'Cut', kbd: 'Ctrl+X', fn: () => document.execCommand('cut') },
        { label: 'Select All', kbd: 'Ctrl+A', fn: () => document.getElementById('editor-textarea').select() },
        { sep: true },
        { label: 'Save File', kbd: 'Ctrl+S', fn: () => document.getElementById('btn-editor-save').click() },
      ]
    : fileRow && fileRow.dataset.rel
    ? [
        { icon: ico('<path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>'), label: 'Rename', kbd: '', fn: () => openFsActionModal('rename', fileRow.dataset.rel, fileRow.dataset.name) },
        { icon: ico('<polyline points="5 9 2 12 5 15"/><polyline points="9 5 12 2 15 5"/><line x1="2" y1="12" x2="22" y2="12"/><line x1="12" y1="2" x2="12" y2="22"/>'), label: 'Move', kbd: '', fn: () => openFsActionModal('move', fileRow.dataset.rel, currentRelPath) },
        { icon: ico('<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><path d="M10 15l-2 2 2 2"/><path d="M14 15l2 2-2 2"/>'), label: 'Permissions', kbd: '', fn: async () => { try { toast(await invoke('toggle_fs_readonly', { relPath: fileRow.dataset.rel })); } catch (err) { toast(String(err)); } } },
        { icon: ico('<path d="M21 8v13H3V8"/><path d="M1 3h22v5H1z"/><path d="M10 12h4"/>'), label: 'Archive', kbd: '', fn: async () => { toast('Archiving...'); try { toast(await invoke('archive_fs_item', { relPath: fileRow.dataset.rel })); loadFiles(currentRelPath); } catch (err) { toast(String(err)); } } },
        { sep: true },
        { icon: ico('<polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>'), label: 'Delete', danger: true, kbd: '', fn: async () => { try { toast(await invoke('delete_fs_item', { relPath: fileRow.dataset.rel })); if (activeEditFile === fileRow.dataset.rel) { activeEditFile = null; document.getElementById('editor-pane').classList.add('hidden'); } loadFiles(currentRelPath); } catch (err) { toast(String(err)); } } },
      ]
    : [
        { label: 'Refresh View', kbd: '', fn: () => { refreshState(); if (currentPage === 'files') loadFiles(currentRelPath); } },
        { label: 'Change Wallpaper', kbd: '', fn: () => document.getElementById('wp-modal-backdrop').classList.remove('hidden') },
        { label: soundEnabled ? 'Mute Click Sound' : 'Enable Click Sound', kbd: '', fn: () => document.getElementById('btn-sound').click() },
        ...(inWorkspace ? [{ sep: true }, { label: '← All Servers', kbd: '', fn: exitToHome }] : []),
      ];
  items.forEach((it) => {
    if (it.sep) { const s = document.createElement('div'); s.className = 'ctx-sep'; menu.appendChild(s); }
    else {
      const btn = document.createElement('button');
      btn.className = 'ctx-item';
      if (it.danger) btn.style.color = '#ff7b7b';
      btn.innerHTML = `<span style="display:inline-flex;align-items:center;gap:9px">${it.icon || ''}${it.label}</span><span class="ctx-kbd">${it.kbd}</span>`;
      btn.onclick = () => { menu.classList.add('hidden'); it.fn(); };
      menu.appendChild(btn);
    }
  });
  menu.classList.remove('hidden');
  menu.style.left = `${Math.min(e.clientX, window.innerWidth - 200)}px`;
  menu.style.top = `${Math.min(e.clientY, window.innerHeight - 200)}px`;
});

// ── Syntax-Highlighted Editor ────────────────────────────────────
function escHtml(s) { return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;'); }
function highlightCode(text, filename) {
  const ext = (filename || '').split('.').pop().toLowerCase();
  return text.split('\n').map((line) => {
    if (ext === 'yml' || ext === 'yaml' || ext === 'properties' || ext === 'sk') {
      const trimmed = line.trimStart();
      if (trimmed.startsWith('#')) return `<span class="tok-com">${escHtml(line)}</span>`;
      const m = line.match(/^(\s*[\w.\-'"]+:)(\s*)(.*)$/);
      if (m) {
        let rest = m[3], com = '';
        const h = rest.indexOf(' #');
        if (h >= 0) { com = `<span class="tok-com">${escHtml(rest.slice(h))}</span>`; rest = rest.slice(0, h); }
        let valHtml = escHtml(rest);
        if (/^(true|false|yes|no|null)$/i.test(rest.trim())) valHtml = `<span class="tok-bool">${escHtml(rest)}</span>`;
        else if (/^-?\d+(\.\d+)?$/.test(rest.trim())) valHtml = `<span class="tok-num">${escHtml(rest)}</span>`;
        else if (rest.trim().startsWith("'") || rest.trim().startsWith('"')) valHtml = `<span class="tok-str">${escHtml(rest)}</span>`;
        return `<span class="tok-key">${escHtml(m[1])}</span>${escHtml(m[2])}${valHtml}${com}`;
      }
      if (trimmed.startsWith('- ')) {
        return `${escHtml(line.slice(0, line.indexOf('- ')))}<span class="tok-bool">- </span><span class="tok-str">${escHtml(line.slice(line.indexOf('- ') + 2))}</span>`;
      }
    }
    return escHtml(line);
  }).join('\n') + '\n';
}

const editorTa = document.getElementById('editor-textarea');
function syncEditorHighlight() {
  document.getElementById('code-highlight').innerHTML = highlightCode(editorTa.value, document.getElementById('editor-title').textContent);
  document.getElementById('line-gutter').textContent = Array.from({ length: editorTa.value.split('\n').length }, (_, i) => i + 1).join('\n');
}
editorTa.addEventListener('input', syncEditorHighlight);
editorTa.addEventListener('scroll', () => {
  document.getElementById('code-highlight').scrollTop = editorTa.scrollTop;
  document.getElementById('code-highlight').scrollLeft = editorTa.scrollLeft;
  document.getElementById('line-gutter').scrollTop = editorTa.scrollTop;
});

// ── State & Navigation ───────────────────────────────────────────
const pageTitles = { console: 'Console', players: 'Live Players', settings: 'Server Settings', motd: 'Server MOTD & Icon', files: 'Files', plugins: 'Plugins', versions: 'Version Changer', backups: 'Backups', worlds: 'Worlds Manager', logs: 'Logs & Crash Reports', network: 'Network' };

let inWorkspace = false, currentPage = 'console', modalMode = 'create', importFolder = null;
let currentRelPath = '', activeEditFile = null, fsCreateIsDir = false;
let installedPlugins = [];
let freeRamUnlocked = false, pcPhysicalRam = 16, pcSafeRam = 10, pcFreeRam = 8;
let consoleFilter = 'all', netAllAction = 'start';

const cpuHist = Array(28).fill(0), memHist = Array(28).fill(0), netHist = Array(28).fill(0);

function toast(msg) {
  const el = document.getElementById('toast');
  el.textContent = msg; el.classList.add('show');
  setTimeout(() => el.classList.remove('show'), 3000);
}

function enterWorkspace(page = 'console') {
  inWorkspace = true;
  document.getElementById('home-hub').classList.add('hidden');
  document.getElementById('workspace').classList.remove('hidden');
  switchPage(page);
}
function exitToHome() {
  inWorkspace = false;
  document.getElementById('workspace').classList.add('hidden');
  document.getElementById('home-hub').classList.remove('hidden');
  refreshState();
}
document.getElementById('btn-back-home').onclick = exitToHome;

function switchPage(page) {
  currentPage = page;
  document.querySelectorAll('#nav-list .nav-item').forEach((b) => b.classList.toggle('active', b.dataset.page === page));
  document.getElementById('page-title').textContent = pageTitles[page] || 'GLS';
  document.querySelectorAll('.view').forEach((v) => v.classList.remove('active'));
  document.getElementById(`view-${page}`).classList.add('active');
  if (page === 'files') loadFiles(currentRelPath);
  if (page === 'plugins') refreshInstalledPlugins();
  if (page === 'motd') loadMotdPage();
  if (page === 'worlds') loadWorlds();
  if (page === 'logs') loadLogs();
  if (page === 'settings' || page === 'versions' || page === 'network') syncSecondaryPages();
}
document.querySelectorAll('#nav-list .nav-item').forEach((btn) => { btn.onclick = () => switchPage(btn.dataset.page); });

// Console filters
document.querySelectorAll('.fpill').forEach((btn) => {
  btn.onclick = () => {
    consoleFilter = btn.dataset.filter;
    document.querySelectorAll('.fpill').forEach((b) => b.classList.toggle('active', b === btn));
    refreshState();
  };
});
document.getElementById('console-search').oninput = () => refreshState();
document.getElementById('btn-console-copy').onclick = async () => {
  const lines = cachedState?.console || [];
  if (!lines.length) { toast('Console is empty'); return; }
  try {
    await navigator.clipboard.writeText(lines.join('\n'));
    toast(`Copied ${lines.length} console lines!`);
  } catch (e) { toast('Copy failed'); }
};

// ── Ambient Space / Interstellar Sleep BGM Engine (0 MB, Web Audio) ──
let bgmNodes = [], bgmMaster = null, bgmCurrentMode = 'off', bgmUserStarted = false;
function stopBgm() {
  bgmNodes.forEach((n) => { try { n.stop?.(); n.disconnect?.(); } catch {} });
  bgmNodes = [];
  if (bgmMaster) { try { bgmMaster.disconnect(); } catch {} bgmMaster = null; }
  bgmCurrentMode = 'off';
}
function startBgm(mode, volPct = 35) {
  if (mode === 'off' || volPct <= 0) { stopBgm(); return; }
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    if (audioCtx.state === 'suspended') audioCtx.resume();
    if (bgmCurrentMode === mode && bgmMaster) {
      bgmMaster.gain.setTargetAtTime((volPct / 100) * 0.14, audioCtx.currentTime, 0.15);
      return;
    }
    stopBgm();
    bgmCurrentMode = mode;
    bgmMaster = audioCtx.createGain();
    bgmMaster.gain.setValueAtTime((volPct / 100) * 0.14, audioCtx.currentTime);
    const lpf = audioCtx.createBiquadFilter();
    lpf.type = 'lowpass';
    lpf.frequency.value = mode === 'rain' ? 680 : 520;
    lpf.connect(bgmMaster);
    bgmMaster.connect(audioCtx.destination);

    if (mode === 'rain') {
      const buf = audioCtx.createBuffer(1, audioCtx.sampleRate * 3, audioCtx.sampleRate);
      const data = buf.getChannelData(0);
      let lastOut = 0;
      for (let i = 0; i < data.length; i++) {
        const w = Math.random() * 2 - 1;
        data[i] = (lastOut + 0.02 * w) / 1.02;
        lastOut = data[i];
        data[i] *= 2.5;
      }
      const src = audioCtx.createBufferSource();
      src.buffer = buf; src.loop = true; src.connect(lpf); src.start();
      bgmNodes.push(src);
    }

    const freqs = mode === 'interstellar' ? [110, 164.81, 220, 261.63, 329.63]
                : mode === 'nebula'       ? [73.42, 110, 146.83, 185.0]
                : mode === 'gta6'         ? [146.83, 220.0, 293.66, 349.23, 440.0]
                :                           [110, 164.81];
    freqs.forEach((f, idx) => {
      const osc = audioCtx.createOscillator();
      const g = audioCtx.createGain();
      osc.type = mode === 'gta6' ? (idx === 0 ? 'sawtooth' : 'triangle') : (idx % 2 === 0 ? 'sine' : 'triangle');
      osc.frequency.value = f;
      g.gain.value = (mode === 'rain' ? 0.12 : 0.22) / freqs.length;
      const lfo = audioCtx.createOscillator();
      const lfoG = audioCtx.createGain();
      lfo.frequency.value = 0.06 + idx * 0.025;
      lfoG.gain.value = g.gain.value * 0.45;
      lfo.connect(lfoG); lfoG.connect(g.gain);
      osc.connect(g); g.connect(lpf);
      osc.start(); lfo.start();
      bgmNodes.push(osc, lfo, g, lfoG);
    });
  } catch {}
}
document.addEventListener('pointerdown', () => {
  if (!bgmUserStarted) {
    bgmUserStarted = true;
    const t = document.documentElement.dataset.theme || 'liquid-glass';
    startBgm(t === 'gta6' ? 'gta6' : (appSettings.bgm_mode || 'interstellar'), appSettings.bgm_volume ?? 35);
  }
}, { once: true });

function renderSparkline(svgId, data, maxVal = 100) {
  const svg = document.getElementById(svgId), w = 260, h = 64;
  const pts = data.map((v, i) => [((i / (data.length - 1)) * w).toFixed(1), (h - 6 - Math.max(0, Math.min(1, v / maxVal)) * (h - 14)).toFixed(1)]);
  const line = pts.map((p) => p.join(',')).join(' '), gradId = `g_${svgId}`;
  svg.innerHTML = `<defs><linearGradient id="${gradId}" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#3899ff" stop-opacity="0.45"/><stop offset="100%" stop-color="#3899ff" stop-opacity="0.02"/></linearGradient></defs><polygon points="0,${h} ${line} ${w},${h}" fill="url(#${gradId})"/><polyline points="${line}" fill="none" stroke="#5ac8fa" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>`;
}

let cachedState = null;

function renderHubServers(st) {
  const wrap = document.getElementById('hub-servers-wrap'), grid = document.getElementById('hub-servers-grid');
  document.getElementById('hub-server-count').textContent = `${st.servers.length} server${st.servers.length === 1 ? '' : 's'}`;
  wrap.classList.toggle('hidden', st.servers.length === 0);
  document.getElementById('hub-network-actions').classList.toggle('hidden', st.servers.length === 0);

  const runningSet = new Set(st.running_indices || []);
  const sig = st.servers.map((s, i) => `${s.name}:${s.kind}:${s.version}:${runningSet.has(i)}`).join('|');
  if (grid.dataset.sig === sig) return;
  grid.dataset.sig = sig;
  grid.innerHTML = '';
  st.servers.forEach((srv, idx) => {
    const isRun = runningSet.has(idx);
    const card = document.createElement('div');
    card.className = 'glass-card hub-srv-card';
    card.innerHTML = `<div class="hub-srv-left">${isRun ? '<span class="srv-running-dot"></span>' : ''}<svg viewBox="0 0 24 24" width="22" height="22" style="flex-shrink:0"><polygon points="12,2 21,6.5 12,11 3,6.5" fill="#64cf47"/><polygon points="3,6.5 12,11 12,21.5 3,17" fill="#7c5335"/><polygon points="21,6.5 12,11 12,21.5 21,17" fill="#654128"/></svg><div style="min-width:0"><div class="hub-srv-name">${srv.name}</div><div class="hub-srv-meta">${srv.kind} ${srv.version} • ${srv.ram_gb} GB</div></div></div><button class="hub-srv-del" title="Remove">✕</button>`;
    card.querySelector('.hub-srv-del').onclick = (e) => {
      e.stopPropagation();
      openDeleteServerModal(idx, srv);
    };
    card.onclick = async () => { await invoke('select_server', { index: idx }); currentRelPath = ''; activeEditFile = null; enterWorkspace('console'); };
    grid.appendChild(card);
  });
}

function renderPlayers(players) {
  document.getElementById('players-count').textContent = `${players.length} online player(s)`;
  const box = document.getElementById('players-list');
  if (!players.length) {
    box.innerHTML = '<div class="muted">No players online right now. Players joining the server appear here automatically.</div>';
    return;
  }
  box.innerHTML = players.map((p) => `
    <div class="mod-item">
      <strong>${escHtml(p)}</strong>
      <div class="top-actions">
        <button class="btn btn-glass btn-sm" onclick="playerCmd('op ${p}')">OP</button>
        <button class="btn btn-glass btn-sm" onclick="playerCmd('gamemode creative ${p}')">Creative</button>
        <button class="btn btn-glass btn-sm" onclick="playerCmd('gamemode adventure ${p}')">Adventure</button>
        <button class="btn btn-warn btn-sm" onclick="playerCmd('kick ${p}')">Kick</button>
        <button class="btn btn-danger btn-sm" onclick="playerCmd('ban ${p}')">Ban</button>
      </div>
    </div>
  `).join('');
}
window.playerCmd = async (cmd) => { await invoke('send_command', { command: cmd }); toast(`Ran /${cmd}`); };
document.getElementById('btn-players-sync').onclick = () => window.playerCmd('list');

async function refreshState() {
  try {
    const st = await invoke('get_state');
    cachedState = st;
    syncPluginUiForKind();
    pcPhysicalRam = st.physical_ram_gb || 16;
    pcSafeRam = st.safe_ram_gb || Math.max(1, pcPhysicalRam - 6);
    pcFreeRam = st.free_ram_gb ?? 8;

    const freePill = document.getElementById('title-free-ram');
    freePill.textContent = `Free RAM: ${pcFreeRam.toFixed(1)} / ${pcPhysicalRam} GB`;
    freePill.classList.toggle('low', pcFreeRam < 2.0);
    document.getElementById('hub-free-ram-val').textContent = pcFreeRam.toFixed(1);
    document.getElementById('hub-low-ram').classList.toggle('hidden', pcFreeRam >= 2.0);
    updateRamSliders();

    renderHubServers(st);

    const specsEl = document.getElementById('net-pc-specs');
    if (specsEl) specsEl.textContent = `PC Specs: ${pcPhysicalRam} GB Total (${pcFreeRam.toFixed(1)} GB Free) • ${st.cpu_cores || 4} CPU Threads`;
    const pubEl = document.getElementById('net-public-addr');
    if (pubEl) {
      pubEl.textContent = st.tunnel_address || (st.tunnel_running ? 'Connecting to Tunnel...' : 'Not running');
      document.getElementById('btn-copy-public').classList.toggle('hidden', !st.tunnel_address);
      document.getElementById('btn-open-claim').classList.toggle('hidden', !st.tunnel_claim_url);
      const timerEl = document.getElementById('net-timer');
      if (timerEl) {
        if (st.tunnel_remaining_secs >= 0) {
          timerEl.textContent = `${Math.ceil(st.tunnel_remaining_secs / 60)}m left`;
          timerEl.classList.remove('hidden');
        } else {
          timerEl.classList.add('hidden');
        }
      }
      const arEl = document.getElementById('tunnel-auto-reconnect');
      if (arEl && typeof st.tunnel_auto_reconnect === 'boolean') arEl.checked = st.tunnel_auto_reconnect;
      const cpEl = document.getElementById('net-custom-prefix');
      const saveCpBtn = document.getElementById('btn-save-prefix');
      const unbindCpBtn = document.getElementById('btn-unbind-prefix');
      const lockedPill = document.getElementById('net-prefix-locked');
      if (cpEl && typeof st.custom_prefix === 'string') {
        const isLocked = st.custom_prefix.length > 0;
        if (document.activeElement !== cpEl) cpEl.value = st.custom_prefix;
        cpEl.disabled = isLocked;
        saveCpBtn?.classList.toggle('hidden', isLocked);
        unbindCpBtn?.classList.toggle('hidden', !isLocked);
        lockedPill?.classList.toggle('hidden', !isLocked);
      }
    }
    const chEl = document.getElementById('crash-hint-banner');
    if (chEl) {
      if (st.crash_hint) {
        chEl.innerHTML = `<span>⚠️ <strong>Crash Detected:</strong> ${escHtml(st.crash_hint)}</span>`;
        chEl.classList.remove('hidden');
      } else {
        chEl.classList.add('hidden');
      }
    }
    const tLogs = document.getElementById('tunnel-logs');
    if (tLogs && st.tunnel_logs && st.tunnel_logs.length) {
      tLogs.innerHTML = st.tunnel_logs.map((l) => `<div class="log-line">${escHtml(l)}</div>`).join('');
      tLogs.scrollTop = tLogs.scrollHeight;
    }

    if (!st.servers.length) return;

    dropValues.server = String(st.selected);
    serverDrop.updateOptions(st.servers.map((s, i) => ({ value: String(i), label: s.name })));
    serverDrop.setLabel(st.servers[st.selected]?.name || 'Server');

    const srv = st.servers[st.selected];
    const runningNames = (st.running_indices || []).map((i) => st.servers[i]?.name).filter(Boolean);
    appWindow.setTitle(runningNames.length ? `GLS — ${runningNames.join(', ')} (Running)` : 'GLS — GalaxyLocalServer');
    document.getElementById('btn-auto-restart').textContent = `Auto-Restart: ${srv?.auto_restart ? 'ON' : 'OFF'}`;

    const pill = document.getElementById('status-pill');
    pill.className = `status-pill ${st.running ? 'running' : 'stopped'}`;
    document.getElementById('status-text').textContent = st.running ? 'Running' : 'Stopped';
    document.getElementById('btn-start').classList.toggle('active-start', !st.running);

    document.getElementById('val-address').textContent = st.address;
    document.getElementById('val-uptime').textContent = st.uptime;
    const maxGb = srv ? srv.ram_gb : 4, usedGb = st.mem_used_gb;
    const pct = maxGb > 0 ? Math.min(100, Math.round((usedGb / maxGb) * 100)) : 0;

    document.getElementById('val-mem-text').textContent = `${usedGb.toFixed(1)} GB / ${maxGb.toFixed(1)} GB`;
    document.getElementById('val-mem-pct').textContent = `${pct}%`;
    document.getElementById('mem-bar-fill').style.width = `${pct}%`;

    cpuHist.push(st.cpu_pct); if (cpuHist.length > 28) cpuHist.shift();
    memHist.push(pct); if (memHist.length > 28) memHist.shift();
    netHist.push(st.net_kbps); if (netHist.length > 28) netHist.shift();

    document.getElementById('spark-cpu-val').textContent = `${Math.round(st.cpu_pct)}%`;
    document.getElementById('spark-mem-val').innerHTML = `${usedGb.toFixed(1)} GB <small>/ ${maxGb.toFixed(1)} GB</small>`;
    document.getElementById('spark-net-val').textContent = `↓ ${st.net_rx_text}   ↑ ${st.net_tx_text}`;
    renderSparkline('svg-cpu', cpuHist, 100);
    renderSparkline('svg-mem', memHist, 100);
    renderSparkline('svg-net', netHist, Math.max(50, ...netHist));

    renderPlayers(st.players || []);

    const q = document.getElementById('console-search').value.trim().toLowerCase();
    const lines = (st.console || []).filter((l) => {
      if (consoleFilter === 'err' && !l.includes('ERROR') && !l.includes('Exception')) return false;
      if (consoleFilter === 'warn' && !l.includes('WARN')) return false;
      if (q && !l.toLowerCase().includes(q)) return false;
      return true;
    });
    const out = document.getElementById('console-output');
    const atBottom = out.scrollHeight - out.scrollTop - out.clientHeight < 40;
    out.innerHTML = lines.length
      ? lines.map((l) => `<div class="log-line ${l.includes('ERROR') || l.includes('Exception') ? 'log-err' : l.includes('WARN') ? 'log-warn' : l.startsWith('>') ? 'log-cmd' : ''}">${escHtml(l)}</div>`).join('')
      : '<div class="log-line" style="color:rgba(210,222,245,0.58)">[GLS] Ready. Click ▶ to start your server.</div>';
    if (atBottom) out.scrollTop = out.scrollHeight;
  } catch (e) { console.error(e); }
}

document.getElementById('btn-auto-restart').onclick = async () => {
  const cur = cachedState?.servers[cachedState.selected]?.auto_restart || false;
  toast(await invoke('toggle_auto_restart', { enabled: !cur }));
  refreshState();
};

document.getElementById('btn-start').onclick = async () => {
  const need = cachedState?.servers[cachedState.selected]?.ram_gb || 2;
  if (pcFreeRam < need) toast(`⚠️ Low Free RAM (${pcFreeRam.toFixed(1)} GB free for ${need} GB server)`);
  toast(await invoke('start_server'));
  refreshState();
};
document.getElementById('btn-restart').onclick = async () => { toast(await invoke('restart_server')); refreshState(); };
document.getElementById('btn-stop').onclick = async () => { toast(await invoke('stop_server')); refreshState(); };
document.getElementById('console-form').onsubmit = async (e) => {
  e.preventDefault();
  const inp = document.getElementById('console-input');
  const cmd = inp.value.trim();
  if (!cmd) return;
  inp.value = '';
  await invoke('send_command', { command: cmd });
  refreshState();
};
document.getElementById('card-address').onclick = () => { const a = document.getElementById('val-address').textContent; navigator.clipboard?.writeText(a); toast(`Copied ${a}`); };

// ── Network Start All / Stop All Warning Modal ───────────────────
function openNetAllModal(action) {
  if (!cachedState || !cachedState.servers.length) return;
  netAllAction = action;
  const totalRam = cachedState.servers.reduce((s, x) => s + x.ram_gb, 0);
  const names = cachedState.servers.map((s) => `${s.name} (${s.ram_gb} GB)`).join(', ');
  document.getElementById('net-all-badge').textContent = action === 'start' ? '⚡ NETWORK START ALL WARNING' : '🛑 NETWORK STOP ALL WARNING';
  document.getElementById('net-all-title').textContent = action === 'start' ? `Start All ${cachedState.servers.length} Servers?` : 'Stop All Running Servers?';
  document.getElementById('net-all-desc').textContent = action === 'start'
    ? `This will launch: ${names}. Combined RAM: ${totalRam} GB (Your PC currently has ${pcFreeRam.toFixed(1)} GB free out of ${pcPhysicalRam} GB).${pcFreeRam < totalRam ? ' ⚠️ LOW FREE RAM: Running all at once may freeze your PC!' : ''}`
    : `This will send /stop to all currently running servers (${(cachedState.running_indices || []).length} running).`;
  document.getElementById('net-all-backdrop').classList.remove('hidden');
}
document.getElementById('btn-start-all').onclick = () => openNetAllModal('start');
document.getElementById('btn-stop-all').onclick = () => openNetAllModal('stop');
document.getElementById('net-all-cancel').onclick = () => document.getElementById('net-all-backdrop').classList.add('hidden');
document.getElementById('net-all-confirm').onclick = async () => {
  document.getElementById('net-all-backdrop').classList.add('hidden');
  toast(await invoke(netAllAction === 'start' ? 'start_all_servers' : 'stop_all_servers'));
  refreshState();
};

// ── File Manager & Editor ────────────────────────────────────────
function fmtSize(b) { return b < 1024 ? `${b} B` : b < 1048576 ? `${(b / 1024).toFixed(1)} KB` : `${(b / 1048576).toFixed(1)} MB`; }
async function loadFiles(rel = '') {
  currentRelPath = rel;
  const res = await invoke('list_files', { relPath: rel });
  document.getElementById('files-path').textContent = res.rel_path ? `/${res.rel_path}` : res.folder || '/';
  const list = document.getElementById('file-list');
  list.innerHTML = '';
  res.entries.forEach((entry) => {
    const row = document.createElement('div');
    const itemRel = currentRelPath ? `${currentRelPath}/${entry.name}` : entry.name;
    row.className = `file-row ${activeEditFile === itemRel ? 'selected' : ''}`;
    row.dataset.rel = itemRel;
    row.dataset.name = entry.name;
    const icon = entry.is_dir
      ? '<svg viewBox="0 0 24 24" width="15" height="15" fill="#5ac8fa" stroke="#5ac8fa" stroke-width="1.5"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>'
      : '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="rgba(220,232,250,0.8)" stroke-width="1.8"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>';
    row.innerHTML = `<div class="file-left">${icon}<span class="file-name">${entry.name}</span></div><div class="file-meta"><span class="file-size">${entry.is_dir ? 'Folder' : fmtSize(entry.size)}</span><button class="file-del">Del</button></div>`;
    row.querySelector('.file-del').onclick = async (ev) => { ev.stopPropagation(); try { toast(await invoke('delete_fs_item', { relPath: itemRel })); if (activeEditFile === itemRel) { activeEditFile = null; document.getElementById('editor-pane').classList.add('hidden'); } loadFiles(currentRelPath); } catch (err) { toast(String(err)); } };
    row.onclick = async () => {
      if (entry.is_dir) loadFiles(itemRel);
      else {
        try {
          const text = await invoke('read_file_text', { relPath: itemRel });
          activeEditFile = itemRel;
          document.getElementById('editor-title').textContent = entry.name;
          document.getElementById('editor-lang').textContent = (entry.name.split('.').pop() || 'TXT').toUpperCase();
          editorTa.value = text;
          document.getElementById('editor-pane').classList.remove('hidden');
          syncEditorHighlight();
          loadFiles(currentRelPath);
        } catch (err) { toast(String(err)); }
      }
    };
    list.appendChild(row);
  });
}
document.getElementById('btn-files-up').onclick = () => { if (!currentRelPath) return; const p = currentRelPath.split('/'); p.pop(); loadFiles(p.join('/')); };
document.getElementById('btn-files-refresh').onclick = () => loadFiles(currentRelPath);
document.getElementById('btn-editor-save').onclick = async () => { if (!activeEditFile) return; try { toast(await invoke('write_file_text', { relPath: activeEditFile, content: editorTa.value })); } catch (err) { toast(String(err)); } };
const findBar = document.getElementById('editor-find-bar');
const findInput = document.getElementById('find-input');
const replaceInput = document.getElementById('replace-input');
const findCount = document.getElementById('find-count');
let findPos = 0;
function updateFindCount() {
  const q = findInput.value;
  if (!q) { findCount.textContent = ''; return; }
  const txt = editorTa.value.toLowerCase();
  const ql = q.toLowerCase();
  let c = 0, i = 0;
  while ((i = txt.indexOf(ql, i)) !== -1) { c++; i += ql.length; }
  findCount.textContent = `${c} match`;
}
function findNextMatch() {
  const q = findInput.value;
  if (!q) return;
  const txt = editorTa.value.toLowerCase();
  const ql = q.toLowerCase();
  let idx = txt.indexOf(ql, findPos);
  if (idx === -1) idx = txt.indexOf(ql, 0);
  if (idx === -1) { toast('No matches found'); return; }
  findPos = idx + q.length;
  editorTa.focus();
  editorTa.setSelectionRange(idx, idx + q.length);
  updateFindCount();
}
function toggleFindBar(open) {
  findBar.classList.toggle('hidden', !open);
  if (open) { findInput.focus(); findInput.select(); updateFindCount(); }
}
document.getElementById('btn-editor-find-toggle').onclick = () => toggleFindBar(findBar.classList.contains('hidden'));
document.getElementById('btn-find-close').onclick = () => toggleFindBar(false);
findInput.oninput = () => { findPos = 0; updateFindCount(); };
findInput.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); findNextMatch(); } if (e.key === 'Escape') toggleFindBar(false); });
document.getElementById('btn-find-next').onclick = findNextMatch;
document.getElementById('btn-replace-one').onclick = () => {
  const q = findInput.value;
  if (!q) return;
  const s = editorTa.selectionStart, e = editorTa.selectionEnd;
  if (editorTa.value.slice(s, e).toLowerCase() === q.toLowerCase()) {
    editorTa.setRangeText(replaceInput.value, s, e, 'end');
    syncEditorHighlight();
    updateFindCount();
  }
  findNextMatch();
};
document.getElementById('btn-replace-all').onclick = () => {
  const q = findInput.value;
  if (!q) return;
  const parts = editorTa.value.split(q);
  if (parts.length <= 1) { toast('No exact matches'); return; }
  editorTa.value = parts.join(replaceInput.value);
  syncEditorHighlight();
  updateFindCount();
  toast(`Replaced ${parts.length - 1} occurrence(s)`);
};
editorTa.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); document.getElementById('btn-editor-save').click(); }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') { e.preventDefault(); toggleFindBar(true); }
});
document.getElementById('btn-editor-close').onclick = () => { activeEditFile = null; document.getElementById('editor-pane').classList.add('hidden'); loadFiles(currentRelPath); };
let fsModalMode = 'create';
let fsModalTargetRel = '';
function openFsActionModal(mode, relPath, initialVal = '') {
  fsModalMode = mode;
  fsModalTargetRel = relPath;
  const titles = { rename: 'Rename Item', move: 'Move to Folder (relative path, empty = root)' };
  document.getElementById('fs-modal-title').textContent = titles[mode] || 'Create New';
  const inp = document.getElementById('fs-modal-input');
  inp.value = initialVal;
  document.getElementById('fs-modal-backdrop').classList.remove('hidden');
  inp.focus(); inp.select();
}
document.getElementById('btn-new-file').onclick = () => { fsModalMode = 'create'; fsCreateIsDir = false; document.getElementById('fs-modal-title').textContent = 'Create New File'; document.getElementById('fs-modal-input').value = ''; document.getElementById('fs-modal-backdrop').classList.remove('hidden'); };
document.getElementById('btn-new-folder').onclick = () => { fsModalMode = 'create'; fsCreateIsDir = true; document.getElementById('fs-modal-title').textContent = 'Create New Folder'; document.getElementById('fs-modal-input').value = ''; document.getElementById('fs-modal-backdrop').classList.remove('hidden'); };
document.getElementById('fs-m-cancel').onclick = () => document.getElementById('fs-modal-backdrop').classList.add('hidden');
document.getElementById('fs-m-submit').onclick = async () => {
  const val = document.getElementById('fs-modal-input').value.trim();
  if (!val && fsModalMode !== 'move') return;
  document.getElementById('fs-modal-backdrop').classList.add('hidden');
  try {
    if (fsModalMode === 'rename') toast(await invoke('rename_fs_item', { relPath: fsModalTargetRel, newName: val }));
    else if (fsModalMode === 'move') toast(await invoke('move_fs_item', { relPath: fsModalTargetRel, destDir: val }));
    else toast(await invoke('create_fs_item', { relPath: currentRelPath ? `${currentRelPath}/${val}` : val, isDir: fsCreateIsDir }));
    loadFiles(currentRelPath);
  } catch (err) { toast(String(err)); }
};

// ── Installed Plugins Manager + Modrinth ─────────────────────────
function isPluginInstalled(title) {
  const norm = title.toLowerCase().replace(/[^a-z0-9]/g, '');
  return norm.length >= 3 && installedPlugins.some((p) => p.name.toLowerCase().replace(/[^a-z0-9]/g, '').includes(norm));
}

function syncPluginUiForKind() {
  const kind = cachedState?.servers?.[cachedState.selected]?.kind || 'Paper';
  const isMod = kind === 'Fabric';
  const isVan = kind === 'Vanilla';
  document.getElementById('nav-plugins-label').textContent = isMod ? 'Mods' : 'Plugins';
  document.getElementById('plugins-heading').textContent = isMod ? `Mods Manager (${kind})` : isVan ? 'Plugins (Not supported on Vanilla)' : `Plugins Manager (${kind})`;
  document.getElementById('mod-query').placeholder = isMod
    ? 'Search Modrinth Fabric mods (e.g. Lithium, Fabric API)...'
    : isVan
    ? 'Switch to Paper/Purpur/Fabric in Version Changer to use plugins or mods'
    : `Search Modrinth ${kind} plugins (e.g. LuckPerms, EssentialsX, ViaVersion)...`;
  if (currentPage === 'plugins') document.getElementById('page-title').textContent = isMod ? 'Mods' : 'Plugins';
}

async function refreshInstalledPlugins() {
  syncPluginUiForKind();
  installedPlugins = await invoke('list_installed_plugins');
  const isMod = (cachedState?.servers?.[cachedState.selected]?.kind || 'Paper') === 'Fabric';
  document.getElementById('installed-count').textContent = `${installedPlugins.length} ${isMod ? 'mod(s)' : 'plugin(s)'} found (active + disabled)`;
  if (!document.getElementById('mod-query').value.trim()) renderInstalledList();
}

const GLS_PLUGIN_SVG = 'data:image/svg+xml;utf8,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="38" height="38" viewBox="0 0 38 38"><rect width="38" height="38" rx="9" fill="#132238"/><rect x="8" y="9" width="22" height="8" rx="2.5" fill="#38bdf8"/><rect x="8" y="21" width="22" height="8" rx="2.5" fill="#0284c7"/><text x="19" y="23" text-anchor="middle" fill="#fff" font-family="sans-serif" font-size="8" font-weight="800">GLS</text></svg>`);

function renderInstalledList() {
  const box = document.getElementById('mod-results');
  box.innerHTML = installedPlugins.map((p) => `
    <div class="mod-item">
      <div class="mod-left">
        <img class="mod-icon" src="${GLS_PLUGIN_SVG}" alt="" />
        <div style="min-width:0"><strong>${escHtml(p.name)}</strong><div class="muted">${fmtSize(p.size)}</div></div>
      </div>
      <div class="top-actions">
        <span class="${p.enabled ? 'installed-pill' : 'disabled-pill'}">${p.enabled ? 'Enabled' : 'Disabled'}</span>
        <button class="btn btn-glass btn-sm" data-pl-toggle="${escHtml(p.name)}" data-enable="${!p.enabled}">${p.enabled ? 'Disable' : 'Enable'}</button>
        <button class="btn btn-danger btn-sm" data-pl-del="${escHtml(p.name)}" data-enabled="${p.enabled}">Delete</button>
      </div>
    </div>
  `).join('') || '<div class="muted">No plugins installed yet.</div>';
  box.querySelectorAll('[data-pl-toggle]').forEach((b) => { b.onclick = () => window.togglePl(b.dataset.plToggle, b.dataset.enable === 'true'); });
  box.querySelectorAll('[data-pl-del]').forEach((b) => { b.onclick = () => window.delPl(b.dataset.plDel, b.dataset.enabled === 'true'); });
}

window.togglePl = async (name, enable) => { try { toast(await invoke('toggle_plugin', { name, enable })); refreshInstalledPlugins(); } catch (e) { toast(String(e)); } };
window.delPl = async (name, enabled) => { try { toast(await invoke('delete_plugin', { name, enabled })); refreshInstalledPlugins(); } catch (e) { toast(String(e)); } };
document.getElementById('btn-show-installed').onclick = () => { document.getElementById('mod-query').value = ''; refreshInstalledPlugins(); };
document.getElementById('btn-import-jar').onclick = async () => { toast(await invoke('import_jar')); refreshInstalledPlugins(); };
document.getElementById('btn-open-bin-plugins').onclick = () => invoke('open_bin_folder');

document.getElementById('mod-search-form').onsubmit = async (e) => {
  e.preventDefault();
  const q = document.getElementById('mod-query').value.trim();
  if (!q) { refreshInstalledPlugins(); return; }
  await refreshInstalledPlugins();
  const hits = await invoke('search_modrinth', { query: q });
  document.getElementById('mod-results').innerHTML = hits.map((h) => {
    const inst = isPluginInstalled(h.title);
    const ico = h.icon_url ? escHtml(h.icon_url) : GLS_PLUGIN_SVG;
    return `<div class="mod-item"><div class="mod-left"><img class="mod-icon" loading="lazy" src="${ico}" onerror="this.src='${GLS_PLUGIN_SVG}'" alt="" /><div style="min-width:0"><strong>${escHtml(h.title)}</strong><div class="muted">${escHtml(h.description || '')}</div></div></div>${inst ? '<span class="installed-pill">✓ Installed</span>' : `<button class="btn btn-primary btn-sm" onclick="installMod('${h.project_id}', '${h.title.replace(/'/g, '')}')">Install</button>`}</div>`;
  }).join('') || '<div class="muted">No results found.</div>';
};
window.installMod = async (projectId, title) => { toast(`Installing ${title}...`); toast(await invoke('install_modrinth', { projectId, title })); refreshInstalledPlugins(); };
document.getElementById('btn-pack-smp').onclick = async () => { toast('Installing SMP Starter Pack (LuckPerms, EssentialsX, Vault, ViaVersion)...'); toast(await invoke('install_starter_pack', { pack: 'smp' })); refreshInstalledPlugins(); };
document.getElementById('btn-pack-voice').onclick = async () => { toast('Installing Simple Voice Chat...'); toast(await invoke('install_starter_pack', { pack: 'voice' })); refreshInstalledPlugins(); };
document.getElementById('btn-pack-lag').onclick = async () => { toast('Installing Spark + Chunky...'); toast(await invoke('install_starter_pack', { pack: 'lag' })); refreshInstalledPlugins(); };

// ── RAM Sliders, Low RAM Check & Create/Import Modal ────────────
function updateRamSliders() {
  const maxAllowed = freeRamUnlocked ? pcPhysicalRam : pcSafeRam;
  const mSlider = document.getElementById('m-ram'), sSlider = document.getElementById('set-ram');
  if (mSlider) {
    mSlider.max = maxAllowed;
    if (Number(mSlider.value) > maxAllowed) mSlider.value = maxAllowed;
    document.getElementById('m-ram-val').textContent = `${mSlider.value} GB`;
    const banner = document.getElementById('modal-low-ram');
    const need = Number(mSlider.value);
    if (pcFreeRam < need) {
      banner.textContent = `⚠️ LOW FREE RAM: Only ${pcFreeRam.toFixed(1)} GB free! Free up RAM before creating/running a ${need} GB server.`;
      banner.classList.remove('hidden');
    } else banner.classList.add('hidden');
  }
  const hint = document.getElementById('m-ram-hint');
  if (hint) hint.textContent = freeRamUnlocked ? `Unlocked Max: ${pcPhysicalRam} GB` : `Detected: ${pcPhysicalRam} GB • Safe Max: ${pcSafeRam} GB`;
  if (sSlider) { sSlider.max = maxAllowed; if (Number(sSlider.value) > maxAllowed) sSlider.value = maxAllowed; document.getElementById('set-ram-val').textContent = `${sSlider.value} GB`; }
}
document.getElementById('m-ram').oninput = () => updateRamSliders();
document.getElementById('set-ram').oninput = (e) => { document.getElementById('set-ram-val').textContent = `${e.target.value} GB`; };

function openRamWarning() {
  document.getElementById('ram-warn-desc').textContent = `Your PC has ${pcPhysicalRam} GB total RAM (Safe limit: ${pcSafeRam} GB, currently ${pcFreeRam.toFixed(1)} GB free). Allocating up to ${pcPhysicalRam} GB leaves almost no memory for Windows, your Minecraft client, and background apps — this could cause severe lag, system freezes, or crashes.`;
  document.getElementById('ram-warn-backdrop').classList.remove('hidden');
}
document.getElementById('btn-free-ram-modal').onclick = openRamWarning;
document.getElementById('btn-free-ram-settings').onclick = openRamWarning;
document.getElementById('ram-warn-cancel').onclick = () => document.getElementById('ram-warn-backdrop').classList.add('hidden');
document.getElementById('ram-warn-confirm').onclick = () => { freeRamUnlocked = true; document.getElementById('ram-warn-backdrop').classList.add('hidden'); updateRamSliders(); toast(`Full ${pcPhysicalRam} GB RAM unlocked!`); };

function openModal(mode, folder = null, defaultName = '') {
  modalMode = mode; importFolder = folder;
  document.getElementById('modal-title').textContent = mode === 'import' ? 'Import Server' : 'Create New Server';
  document.getElementById('modal-sub').textContent = mode === 'import' ? `Folder: ${folder}` : 'Creates a local Minecraft server workspace.';
  document.getElementById('m-name').value = defaultName || 'Survival';
  updateRamSliders();
  document.getElementById('modal-backdrop').classList.remove('hidden');
}
let pendingDeleteIdx = null;
function openDeleteServerModal(idx, srv) {
  pendingDeleteIdx = idx;
  document.getElementById('del-srv-title').textContent = `Delete "${srv.name}"?`;
  document.getElementById('del-srv-desc').textContent =
    `WARNING: Clicking "OK — Permanent Delete" will permanently delete "${srv.name}" and ALL its worlds, plugins, configs, and files from your PC:\n${srv.folder}\n\nThis action cannot be undone!`;
  document.getElementById('del-srv-backdrop').classList.remove('hidden');
}
document.getElementById('del-srv-cancel').onclick = () => {
  pendingDeleteIdx = null;
  document.getElementById('del-srv-backdrop').classList.add('hidden');
};
document.getElementById('del-srv-listonly').onclick = async () => {
  if (pendingDeleteIdx === null) return;
  const idx = pendingDeleteIdx; pendingDeleteIdx = null;
  document.getElementById('del-srv-backdrop').classList.add('hidden');
  toast(await invoke('remove_server', { index: idx, deleteFiles: false }));
  document.getElementById('hub-servers-grid').dataset.sig = '';
  refreshState();
};
document.getElementById('del-srv-ok').onclick = async () => {
  if (pendingDeleteIdx === null) return;
  const idx = pendingDeleteIdx; pendingDeleteIdx = null;
  document.getElementById('del-srv-backdrop').classList.add('hidden');
  toast(await invoke('remove_server', { index: idx, deleteFiles: true }));
  document.getElementById('hub-servers-grid').dataset.sig = '';
  refreshState();
};

document.getElementById('m-cancel').onclick = () => document.getElementById('modal-backdrop').classList.add('hidden');
document.getElementById('m-submit').onclick = async () => {
  const name = document.getElementById('m-name').value.trim() || 'Server';
  const ramGb = Number(document.getElementById('m-ram').value) || 4;
  document.getElementById('modal-backdrop').classList.add('hidden');
  try {
    const res = modalMode === 'import' && importFolder
      ? await invoke('import_server', { name, kind: dropValues.mkind, version: dropValues.mver, folder: importFolder, ramGb })
      : await invoke('create_server', { name, kind: dropValues.mkind, version: dropValues.mver, ramGb });
    toast(res);
    await refreshState();
    enterWorkspace('console');
  } catch (e) { toast(`Create failed: ${e}`); }
};
async function triggerImport() { const p = await invoke('pick_folder'); if (p) { const parts = p.split(/[\\/]/); openModal('import', p, parts[parts.length - 1] || 'Imported'); } }
document.getElementById('hero-import').onclick = triggerImport;
document.getElementById('hero-create').onclick = () => openModal('create');

// ── Visual server.properties & Network Tunnel ────────────────────
async function syncSecondaryPages() {
  if (!cachedState || !cachedState.servers.length) return;
  const srv = cachedState.servers[cachedState.selected];
  document.getElementById('set-name').value = srv.name;
  document.getElementById('set-ram').value = srv.ram_gb;
  document.getElementById('set-ram-val').textContent = `${srv.ram_gb} GB`;
  document.getElementById('set-pc-info').textContent = `Detected PC: ${pcPhysicalRam} GB Total (${pcFreeRam.toFixed(1)} GB Free) • Safe Max: ${pcSafeRam} GB`;
  document.getElementById('set-folder').value = srv.folder;
  document.getElementById('sched-backup').value = srv.backup_hours || 0;
  document.getElementById('sched-restart').value = srv.restart_hours || 0;
  document.getElementById('ver-current').textContent = `Current: ${srv.kind} ${srv.version}`;
  document.getElementById('net-addr').textContent = cachedState.address;
  updateRamSliders();
  try {
    const props = await invoke('read_server_props');
    document.getElementById('prop-port').value = props.port;
    document.getElementById('prop-max').value = props.max_players;
    document.getElementById('prop-motd').value = props.motd;
    pgmodeDrop.setValue(props.gamemode);
    pdiffDrop.setValue(props.difficulty);
    document.getElementById('prop-online').checked = props.online_mode;
    document.getElementById('prop-pvp').checked = props.pvp;
    document.getElementById('prop-whitelist').checked = props.white_list;
    document.getElementById('prop-rp-url').value = props.resource_pack || '';
    document.getElementById('prop-rp-sha1').value = props.resource_pack_sha1 || '';
    document.getElementById('prop-rp-req').checked = !!props.require_resource_pack;
  } catch {}
  loadWhitelist();
  loadBackups();
}

document.getElementById('btn-save-settings').onclick = async () => { toast(await invoke('save_settings', { name: document.getElementById('set-name').value.trim(), ramGb: Number(document.getElementById('set-ram').value) || 4 })); refreshState(); };
async function saveServerProps(msgOverride = null) {
  try {
    const res = await invoke('write_server_props', {
      props: {
        port: document.getElementById('prop-port').value.trim() || '25565',
        max_players: document.getElementById('prop-max').value.trim() || '20',
        motd: document.getElementById('prop-motd').value,
        gamemode: dropValues.pgmode,
        difficulty: dropValues.pdiff,
        online_mode: document.getElementById('prop-online').checked,
        pvp: document.getElementById('prop-pvp').checked,
        white_list: document.getElementById('prop-whitelist').checked,
        resource_pack: document.getElementById('prop-rp-url').value.trim(),
        resource_pack_sha1: document.getElementById('prop-rp-sha1').value.trim(),
        require_resource_pack: document.getElementById('prop-rp-req').checked,
      }
    });
    toast(msgOverride || res);
  } catch (e) { toast(String(e)); }
}
document.getElementById('btn-compute-sha1').onclick = async () => {
  const url = document.getElementById('prop-rp-url').value.trim();
  if (!url) { toast('Enter Resource Pack URL first!'); return; }
  toast('Computing SHA-1 hash...');
  try {
    const h = await invoke('compute_url_sha1', { url });
    document.getElementById('prop-rp-sha1').value = h;
    toast(`SHA-1 computed: ${h.slice(0, 12)}...`);
  } catch (e) { toast(String(e)); }
};
document.getElementById('btn-save-props').onclick = () => saveServerProps();
async function loadWhitelist() {
  const el = document.getElementById('wl-list');
  if (!el) return;
  try {
    const items = await invoke('list_whitelist');
    el.innerHTML = items.map((w) => `<span class="installed-pill" style="display:inline-flex;align-items:center;gap:6px">${escHtml(w.name)} <button type="button" data-wl-rm="${escHtml(w.name)}" style="background:none;border:none;color:inherit;cursor:pointer;padding:0;font-weight:700">×</button></span>`).join('') || '<span class="muted" style="font-size:12px">No whitelisted players yet.</span>';
    el.querySelectorAll('[data-wl-rm]').forEach((b) => { b.onclick = async () => { toast(await invoke('remove_whitelist', { name: b.dataset.wlRm })); loadWhitelist(); }; });
  } catch {}
}
document.getElementById('btn-wl-add').onclick = async () => {
  const inp = document.getElementById('wl-add-input');
  const name = inp.value.trim();
  if (!name) return;
  try { toast(await invoke('add_whitelist', { name })); inp.value = ''; loadWhitelist(); } catch (e) { toast(String(e)); }
};
document.getElementById('prop-online').onchange = async (e) => { try { toast(await invoke('toggle_server_prop_bool', { key: 'online-mode', value: e.target.checked })); } catch (err) { toast(String(err)); } };
document.getElementById('prop-pvp').onchange = async (e) => { try { toast(await invoke('toggle_server_prop_bool', { key: 'pvp', value: e.target.checked })); } catch (err) { toast(String(err)); } };
document.getElementById('prop-whitelist').onchange = async (e) => {
  const on = e.target.checked;
  try { toast(await invoke('toggle_server_prop_bool', { key: 'white-list', value: on })); } catch (err) { toast(String(err)); }
  if (cachedState?.running) invoke('send_command', { command: on ? 'whitelist on' : 'whitelist off' });
};

document.getElementById('btn-tunnel-instant').onclick = async () => { toast('Starting Instant Public IP (No Login)...'); try { toast(await invoke('start_instant_tunnel')); refreshState(); } catch (e) { toast(String(e)); } };
document.getElementById('btn-tunnel-start').onclick = async () => { toast('Starting Playit.gg tunnel...'); toast(await invoke('start_tunnel')); refreshState(); };
document.getElementById('btn-playit-inapp').onclick = async () => { toast(await invoke('open_playit_in_app', { url: cachedState?.tunnel_claim_url || null })); };
document.getElementById('btn-tunnel-stop').onclick = async () => { toast(await invoke('stop_tunnel')); refreshState(); };
document.getElementById('tunnel-auto-reconnect').onchange = async (e) => { toast(await invoke('toggle_tunnel_autoreconnect', { enabled: e.target.checked })); };
document.getElementById('btn-save-prefix').onclick = async () => {
  const prefix = document.getElementById('net-custom-prefix').value.trim();
  try { toast(await invoke('set_custom_prefix', { prefix })); refreshState(); } catch (e) { toast(String(e)); }
};
document.getElementById('btn-unbind-prefix').onclick = async () => {
  try { toast(await invoke('unbind_custom_prefix')); refreshState(); } catch (e) { toast(String(e)); }
};
document.getElementById('btn-copy-public').onclick = () => { const a = document.getElementById('net-public-addr').textContent; navigator.clipboard?.writeText(a); toast(`Copied ${a}`); };
document.getElementById('btn-open-claim').onclick = () => { if (cachedState?.tunnel_claim_url) invoke('open_url', { url: cachedState.tunnel_claim_url }); };
document.getElementById('btn-install-ver').onclick = async () => { const v = dropValues.ver; toast(`Downloading Paper ${v}...`); toast(await invoke('install_paper_version', { version: v })); refreshState(); };
async function loadBackups() {
  const el = document.getElementById('backups-list');
  if (!el) return;
  try {
    const items = await invoke('list_backups');
    el.innerHTML = items.map((b) => `
      <div class="mod-item">
        <div><strong>${escHtml(b.name)}</strong><div class="muted">${b.created ? new Date(b.created * 1000).toLocaleString() : ''}</div></div>
        <div class="top-actions">
          <button class="btn btn-primary btn-sm" data-bk-res="${escHtml(b.name)}">Restore</button>
          <button class="btn btn-danger btn-sm" data-bk-del="${escHtml(b.name)}">Delete</button>
        </div>
      </div>
    `).join('') || '<div class="muted">No backups yet.</div>';
    el.querySelectorAll('[data-bk-res]').forEach((btn) => { btn.onclick = async () => { toast('Restoring backup...'); toast(await invoke('restore_backup', { backupName: btn.dataset.bkRes })); }; });
    el.querySelectorAll('[data-bk-del]').forEach((btn) => { btn.onclick = async () => { toast(await invoke('delete_backup', { backupName: btn.dataset.bkDel })); loadBackups(); }; });
  } catch {}
}
document.getElementById('btn-create-backup').onclick = async () => { toast('Creating backup...'); toast(await invoke('create_backup')); loadBackups(); };
document.getElementById('btn-refresh-backups').onclick = () => loadBackups();
document.getElementById('btn-save-sched').onclick = async () => {
  const backupHours = Math.max(0, Number(document.getElementById('sched-backup').value) || 0);
  const restartHours = Math.max(0, Number(document.getElementById('sched-restart').value) || 0);
  try { toast(await invoke('save_schedules', { backupHours, restartHours })); refreshState(); } catch (e) { toast(String(e)); }
};

async function loadWorlds() {
  const el = document.getElementById('worlds-list');
  try {
    const items = await invoke('list_worlds');
    el.innerHTML = '';
    if (!items.length) { el.innerHTML = '<div class="muted" style="padding:12px">No world folders found.</div>'; return; }
    items.forEach((w) => {
      const row = document.createElement('div');
      row.className = 'mod-item';
      row.innerHTML = `<div class="mod-info"><div class="mod-title">🌍 ${escHtml(w.name)}</div><div class="mod-sub">${w.size_mb.toFixed(1)} MB</div></div><div class="top-actions"><button class="btn btn-primary btn-sm w-upl" title="Replace this world with a folder from PC (old world goes to Bin)">Upload</button><button class="btn btn-glass btn-sm w-bkp">Backup</button><button class="btn btn-danger btn-sm w-del">Delete</button></div>`;
      row.querySelector('.w-upl').onclick = async () => { toast(`Select folder to replace ${w.name}...`); try { toast(await invoke('replace_world_from_folder', { worldName: w.name })); loadWorlds(); } catch (e) { toast(String(e)); } };
      row.querySelector('.w-bkp').onclick = async () => { toast(`Backing up ${w.name}...`); try { toast(await invoke('backup_world', { worldName: w.name })); } catch (e) { toast(String(e)); } };
      row.querySelector('.w-del').onclick = async () => { try { toast(await invoke('delete_world', { worldName: w.name })); loadWorlds(); } catch (e) { toast(String(e)); } };
      el.appendChild(row);
    });
  } catch (e) { el.innerHTML = `<div class="muted" style="padding:12px">${escHtml(String(e))}</div>`; }
}
document.getElementById('btn-world-refresh').onclick = loadWorlds;
document.getElementById('btn-world-import').onclick = async () => { try { toast(await invoke('import_world_zip', {})); loadWorlds(); } catch (e) { toast(String(e)); } };
document.getElementById('btn-world-upload').onclick = async () => { try { toast(await invoke('upload_world_folder')); loadWorlds(); } catch (e) { toast(String(e)); } };
document.getElementById('btn-open-bin-worlds').onclick = () => invoke('open_bin_folder');

async function loadLogs() {
  const listEl = document.getElementById('logs-list');
  const viewEl = document.getElementById('logs-viewer');
  try {
    const items = await invoke('list_logs');
    listEl.innerHTML = '';
    if (!items.length) { listEl.innerHTML = '<div class="muted" style="padding:12px">No logs or crash reports found.</div>'; return; }
    items.forEach((rel) => {
      const row = document.createElement('div');
      row.className = 'file-row';
      row.innerHTML = `<span class="file-name">${rel.startsWith('crash-reports') ? '💥' : '📄'} ${escHtml(rel)}</span>`;
      row.onclick = async () => {
        try {
          const text = await invoke('read_file_text', { relPath: rel });
          viewEl.textContent = text.length > 120000 ? text.slice(-120000) : text;
          viewEl.scrollTop = viewEl.scrollHeight;
        } catch (e) { viewEl.textContent = String(e); }
      };
      listEl.appendChild(row);
    });
  } catch (e) { listEl.innerHTML = `<div class="muted" style="padding:12px">${escHtml(String(e))}</div>`; }
}
document.getElementById('btn-logs-refresh').onclick = loadLogs;

// ── Server MOTD & Icon Studio ────────────────────────────────────
const MC_COLORS = {
  '0':'#000000','1':'#0000aa','2':'#00aa00','3':'#00aaaa','4':'#aa0000','5':'#aa00aa',
  '6':'#ffaa00','7':'#aaaaaa','8':'#555555','9':'#5555ff','a':'#55ff55','b':'#55ffff',
  'c':'#ff5555','d':'#ff55ff','e':'#ffff55','f':'#ffffff'
};
function renderMcMotdLine(raw) {
  let color = '#aaaaaa', bold = false, italic = false, under = false, out = '', buf = '';
  const flush = () => {
    if (!buf) return;
    let st = `color:${color};`;
    if (bold) st += 'font-weight:700;';
    if (italic) st += 'font-style:italic;';
    if (under) st += 'text-decoration:underline;';
    out += `<span style="${st}">${escHtml(buf)}</span>`;
    buf = '';
  };
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if ((ch === '&' || ch === '§') && i + 1 < raw.length) {
      const code = raw[i + 1].toLowerCase();
      if (MC_COLORS[code]) { flush(); color = MC_COLORS[code]; bold = italic = under = false; i++; continue; }
      if (code === 'l') { flush(); bold = true; i++; continue; }
      if (code === 'o') { flush(); italic = true; i++; continue; }
      if (code === 'n') { flush(); under = true; i++; continue; }
      if (code === 'r') { flush(); color = '#aaaaaa'; bold = italic = under = false; i++; continue; }
    }
    buf += ch;
  }
  flush();
  return out || '&nbsp;';
}

const MOTD_TEMPLATES = [
  { name: 'Survival SMP', l1: '&a&lSURVIVAL SMP &8| &f1.21+', l2: '&7Cozy Economy, Land Claim & Events' },
  { name: 'PvP & Duels', l1: '&c&lKHATARNAK PVP &8| &fFFA & Duels', l2: '&e1v1 Kits, Leaderboards & Zero Lag!' },
  { name: 'Bedwars', l1: '&b&lBEDWARS &8| &eSolo • Doubles • 4v4', l2: '&fFast Queue & Custom Arenas!' },
  { name: 'Skyblock', l1: '&e&lSKYBLOCK &8| &aSeason 1 Live!', l2: '&7Custom Islands, Minions & Co-op' },
  { name: 'Lifesteal', l1: '&4&lLIFESTEAL SMP &8| &cSteal Hearts!', l2: '&fPvP Enabled • Custom Enchants' },
  { name: 'Minigames', l1: '&d&lARCADE &8| &fTNT Run • Spleef', l2: '&bParkour, Party Games & Rewards!' },
  { name: 'Hub Network', l1: '&6&lMY NETWORK &8| &aJava + Bedrock', l2: '&fCrossplay Enabled • Join Now!' },
  { name: 'Practice PvP', l1: '&9&lPRACTICE PVP &8| &fRanked & Unranked', l2: '&7Low Ping • Smooth Knockback' },
  { name: 'Maintenance', l1: '&c&lMAINTENANCE &8| &7Updating Server...', l2: '&eWe will be back online shortly!' },
  { name: 'Chill Friends', l1: '&a&lPRIVATE SMP &8| &fFriends Only', l2: '&7Build, Explore & Have Fun Together' },
];
const tplBox = document.getElementById('motd-templates');
MOTD_TEMPLATES.forEach((t) => {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'fpill';
  b.textContent = t.name;
  b.onclick = () => {
    document.getElementById('motd-line1').value = t.l1;
    document.getElementById('motd-line2').value = t.l2;
    updateMotdPreview();
    markMotdUnsaved(true);
    toast(`Template "${t.name}" loaded in preview — click Save to apply!`);
  };
  tplBox.appendChild(b);
});

let motdPendingIcon = null, motdIconDirty = false, motdIconFromUpload = false;
let lastMotdInput = document.getElementById('motd-line1');
document.getElementById('motd-line1').addEventListener('focus', () => { lastMotdInput = document.getElementById('motd-line1'); });
document.getElementById('motd-line2').addEventListener('focus', () => { lastMotdInput = document.getElementById('motd-line2'); });

function updateMotdPreview() {
  const l1 = document.getElementById('motd-line1').value;
  const l2 = document.getElementById('motd-line2').value;
  document.getElementById('motd-preview-line1').innerHTML = renderMcMotdLine(l1);
  document.getElementById('motd-preview-line2').innerHTML = renderMcMotdLine(l2);
}
function markMotdUnsaved(flag = true) {
  document.getElementById('motd-unsaved').textContent = flag ? '● Unsaved changes (click Save)' : '';
}
document.getElementById('motd-line1').oninput = () => { updateMotdPreview(); markMotdUnsaved(true); };
document.getElementById('motd-line2').oninput = () => { updateMotdPreview(); markMotdUnsaved(true); };

document.querySelectorAll('.motd-code-btn').forEach((btn) => {
  btn.onclick = () => {
    const inp = lastMotdInput || document.getElementById('motd-line1');
    const s = inp.selectionStart ?? inp.value.length;
    const e = inp.selectionEnd ?? inp.value.length;
    inp.setRangeText(btn.dataset.code, s, e, 'end');
    inp.focus();
    updateMotdPreview();
    markMotdUnsaved(true);
  };
});

async function loadMotdPage() {
  try {
    const st = await invoke('get_motd_state');
    const lines = (st.motd || '').split('\n');
    document.getElementById('motd-line1').value = lines[0] || '';
    document.getElementById('motd-line2').value = lines.slice(1).join(' ') || '';
    document.getElementById('motd-preview-name').textContent = st.server_name;
    document.getElementById('motd-preview-players').textContent = `0/${st.max_players || '20'}`;
    const iconEl = document.getElementById('motd-preview-icon');
    iconEl.src = st.current_icon || 'data:image/svg+xml;utf8,<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="%23222836"/><text x="50%25" y="55%25" dominant-baseline="middle" text-anchor="middle" fill="%237ac4ff" font-family="sans-serif" font-size="20">MC</text></svg>';
    motdPendingIcon = null; motdIconDirty = false; motdIconFromUpload = false;
    markMotdUnsaved(false);
    updateMotdPreview();

    const plBtn = document.getElementById('btn-install-motd-plugin');
    const plStat = document.getElementById('motd-plugin-status');
    if (st.motd_plugin_installed) {
      plBtn.textContent = '✓ ImageMOTD Plugin Installed';
      plStat.textContent = `MiniMOTD / MOTD plugin detected for ${st.server_kind} ${st.server_version}.`;
    } else {
      plBtn.textContent = `Install ImageMOTD (${st.server_kind} ${st.server_version})`;
      plStat.textContent = `Click to install MiniMOTD for ${st.server_kind} ${st.server_version} or upload a 64×64 server-icon.png.`;
    }

    const grid = document.getElementById('motd-history-grid');
    if (!st.history_icons || !st.history_icons.length) {
      grid.innerHTML = '<span class="muted" style="font-size:12px">No previous icons yet.</span>';
    } else {
      grid.innerHTML = '';
      st.history_icons.forEach((src) => {
        const img = document.createElement('img');
        img.src = src; img.className = 'motd-hist-thumb'; img.title = 'Click to select, then click Save';
        img.onclick = () => {
          motdPendingIcon = src; motdIconDirty = true; motdIconFromUpload = false;
          iconEl.src = src;
          markMotdUnsaved(true);
          toast('Icon selected in preview — click Save MOTD & Icon to apply!');
        };
        grid.appendChild(img);
      });
    }
  } catch (e) { toast(String(e)); }
}

document.getElementById('btn-upload-motd-img').onclick = () => document.getElementById('motd-file-input').click();
document.getElementById('motd-file-input').onchange = (e) => {
  const file = e.target.files?.[0];
  if (!file) return;
  const reader = new FileReader();
  reader.onload = () => {
    const img = new Image();
    img.onload = () => {
      const c = document.createElement('canvas');
      c.width = 64; c.height = 64;
      c.getContext('2d').drawImage(img, 0, 0, 64, 64);
      const dataUrl = c.toDataURL('image/png');
      motdPendingIcon = dataUrl; motdIconDirty = true; motdIconFromUpload = true;
      document.getElementById('motd-preview-icon').src = dataUrl;
      markMotdUnsaved(true);
      toast('Image resized to 64×64 in preview — click Save MOTD & Icon to apply!');
    };
    img.src = reader.result;
  };
  reader.readAsDataURL(file);
  e.target.value = '';
};

document.getElementById('btn-install-motd-plugin').onclick = async () => {
  toast('Installing MiniMOTD for your server version...');
  try { toast(await invoke('install_motd_plugin')); loadMotdPage(); } catch (e) { toast(String(e)); }
};

document.getElementById('btn-save-motd').onclick = async () => {
  const l1 = document.getElementById('motd-line1').value;
  const l2 = document.getElementById('motd-line2').value;
  const fullMotd = l2.trim() ? `${l1}\n${l2}` : l1;
  try {
    let msg = await invoke('save_motd_only', { motd: fullMotd });
    if (motdIconDirty && motdPendingIcon) {
      msg = await invoke('save_server_icon', { dataUrl: motdPendingIcon, saveToHistory: motdIconFromUpload });
    }
    toast(msg);
    loadMotdPage();
  } catch (e) { toast(String(e)); }
};

document.addEventListener('visibilitychange', () => { if (!document.hidden) refreshState(); });

let appSettings = {
  theme: 'liquid-glass',
  default_servers_dir: '',
  low_ram_mode: true,
  minimize_to_tray_on_close: false,
  sound_enabled: true,
  bgm_mode: 'interstellar',
  bgm_volume: 35
};

const THEME_PETS = {
  sakura: `<svg width="46" height="38" viewBox="0 0 64 52"><path d="M12 36 Q4 26 10 18" fill="none" stroke="#ffd6e3" stroke-width="5" stroke-linecap="round"/><ellipse cx="32" cy="34" rx="16" ry="11" fill="#fff5f8"/><circle cx="44" cy="22" r="11" fill="#fff5f8"/><polygon points="36,14 39,4 44,12" fill="#fff5f8"/><polygon points="46,12 52,4 54,15" fill="#fff5f8"/><polygon points="38,13 40,7 43,12" fill="#ff8fab"/><polygon points="48,12 51,7 53,14" fill="#ff8fab"/><circle cx="41" cy="21" r="1.8" fill="#2a1628"/><circle cx="49" cy="21" r="1.8" fill="#2a1628"/><ellipse cx="45" cy="24" rx="1.6" ry="1" fill="#ff5c8a"/><circle cx="38" cy="24" r="2" fill="rgba(255,120,160,0.45)"/><circle cx="52" cy="24" r="2" fill="rgba(255,120,160,0.45)"/><rect x="20" y="42" width="5" height="7" rx="2.5" fill="#ffd6e3"/><rect x="30" y="42" width="5" height="7" rx="2.5" fill="#ffd6e3"/><rect x="40" y="42" width="5" height="7" rx="2.5" fill="#ffd6e3"/></svg>`,
  cyberpunk: `<svg width="76" height="34" viewBox="0 0 96 42"><ellipse cx="48" cy="37" rx="40" ry="3.5" fill="rgba(0,245,212,0.48)"/><path d="M8 28 L12 18 L28 16 L40 9 L64 9 L78 18 L89 21 L91 28 Z" fill="#10162d" stroke="#00f5d4" stroke-width="1.6"/><path d="M32 16 L42 11 L61 11 L72 17 Z" fill="rgba(0,245,212,0.28)"/><rect x="82" y="21" width="7" height="3.5" rx="1.5" fill="#00f5d4"/><rect x="8" y="22" width="5" height="3" rx="1" fill="#ff2a85"/><rect x="88" y="24" width="2" height="4" fill="#00f5d4"/><circle cx="26" cy="30" r="7" fill="#070914" stroke="#ff2a85" stroke-width="2"/><circle cx="26" cy="30" r="2.5" fill="#00f5d4"/><circle cx="71" cy="30" r="7" fill="#070914" stroke="#ff2a85" stroke-width="2"/><circle cx="71" cy="30" r="2.5" fill="#00f5d4"/></svg>`,
  minecraft: `<svg width="34" height="44" viewBox="0 0 36 48"><rect x="8" y="2" width="20" height="20" fill="#4aa832" stroke="#1e4d14" stroke-width="1.5"/><rect x="12" y="7" width="4" height="4" fill="#111"/><rect x="20" y="7" width="4" height="4" fill="#111"/><rect x="16" y="11" width="4" height="4" fill="#111"/><rect x="14" y="13" width="8" height="6" fill="#111"/><rect x="14" y="17" width="2" height="3" fill="#4aa832"/><rect x="20" y="17" width="2" height="3" fill="#4aa832"/><rect x="10" y="22" width="16" height="16" fill="#3c8527" stroke="#1e4d14" stroke-width="1.5"/><rect x="7" y="38" width="9" height="8" fill="#2e6b1e" stroke="#16380d" stroke-width="1.5"/><rect x="20" y="38" width="9" height="8" fill="#2e6b1e" stroke="#16380d" stroke-width="1.5"/></svg>`,
  crimson: `<svg width="56" height="40" viewBox="0 0 72 52"><path d="M10 28 Q2 18 14 14 Q22 20 26 24" fill="#ff9500" opacity="0.85"/><path d="M24 22 L12 6 L34 16 L44 10 L38 24 Z" fill="#ff3b30" stroke="#ff9500" stroke-width="1.5"/><ellipse cx="38" cy="30" rx="16" ry="9" fill="#9e1b18" stroke="#ff5533" stroke-width="1.5"/><circle cx="54" cy="24" r="7" fill="#c9241e"/><polygon points="58,22 66,24 58,26" fill="#ffaa00"/><circle cx="56" cy="22" r="1.6" fill="#ffff66"/><path d="M22 32 L10 38 L20 35 Z" fill="#ff7b00"/></svg>`,
  snow: `<svg width="36" height="42" viewBox="0 0 44 50"><ellipse cx="22" cy="28" rx="14" ry="17" fill="#1e293b"/><ellipse cx="22" cy="30" rx="9" ry="13" fill="#f8fafc"/><circle cx="22" cy="14" r="10" fill="#1e293b"/><circle cx="18" cy="12" r="2" fill="#fff"/><circle cx="26" cy="12" r="2" fill="#fff"/><circle cx="18.5" cy="12" r="1" fill="#0f172a"/><circle cx="26.5" cy="12" r="1" fill="#0f172a"/><polygon points="20,15 24,15 22,19" fill="#f59e0b"/><ellipse cx="15" cy="45" rx="4.5" ry="2.5" fill="#f59e0b"/><ellipse cx="29" cy="45" rx="4.5" ry="2.5" fill="#f59e0b"/></svg>`,
  'liquid-glass': `<svg width="40" height="44" viewBox="0 0 48 52"><path d="M8 24 C8 10 40 10 40 24 Z" fill="rgba(90,200,250,0.45)" stroke="rgba(255,255,255,0.75)" stroke-width="1.5"/><path d="M14 24 Q12 36 16 44 M24 24 Q26 36 22 46 M34 24 Q36 36 32 44" fill="none" stroke="rgba(125,249,255,0.72)" stroke-width="2" stroke-linecap="round"/><circle cx="18" cy="18" r="2" fill="#fff" opacity="0.8"/><circle cx="28" cy="16" r="1.5" fill="#fff" opacity="0.7"/></svg>`,
  gta6: `<svg width="78" height="34" viewBox="0 0 96 42"><ellipse cx="48" cy="37" rx="40" ry="3.5" fill="rgba(255,77,166,0.48)"/><path d="M7 28 L12 19 L34 17 L44 12 L64 13 L79 19 L90 22 L91 28 Z" fill="#ff4da6" stroke="#ff9e44" stroke-width="1.6"/><path d="M36 17 L44 13 L60 14 L68 18 Z" fill="#00f5d4" opacity="0.7"/><rect x="83" y="22" width="6" height="3" rx="1.5" fill="#fff7ae"/><circle cx="25" cy="30" r="7" fill="#180a22" stroke="#00f5d4" stroke-width="2"/><circle cx="71" cy="30" r="7" fill="#180a22" stroke="#00f5d4" stroke-width="2"/></svg>`
};

const PET_REACTIONS = {
  sakura:         { angry: '💢 Meow!!',    play: '♡ Purr~',   speed: 1.4 },
  cyberpunk:      { angry: '💢 BEEP BEEP!',play: '✨ Drift!', speed: 2.3 },
  minecraft:      { angry: '💢 Tsssss...', play: '♥ Hop!',    speed: 1.2 },
  crimson:        { angry: '💢 ROAR!!',    play: '✨ Swoop!', speed: 1.7 },
  snow:           { angry: '💢 Noot Noot!',play: '♡ Slide!',  speed: 1.3 },
  'liquid-glass': { angry: '💢 Zzzap!',    play: '✨ Float!', speed: 1.1 },
  gta6:           { angry: '💢 VROOM!!',   play: '🌴 Vice!',  speed: 2.2 },
};

let petState = {
  x: 160, y: 200, vx: 1.4, vy: 0, dir: 1, w: 50, h: 42,
  dragging: false, dragMoved: false, startX: 0, startY: 0, offX: 0, offY: 0,
  angryUntil: 0, playful: false, surfaces: [], lastScan: 0,
};

function showPetBubble(txt, ms = 1400) {
  const b = document.getElementById('pet-bubble');
  if (!b) return;
  b.textContent = txt;
  b.classList.add('show');
  clearTimeout(b._t);
  b._t = setTimeout(() => b.classList.remove('show'), ms);
}

const GTA6_EXPIRY = Date.UTC(2027, 0, 20, 23, 59, 59);
const isGta6Active = () => Date.now() < GTA6_EXPIRY;
if (isGta6Active()) {
  const days = Math.max(1, Math.ceil((GTA6_EXPIRY - Date.now()) / 86400000));
  const card = document.getElementById('theme-card-gta6');
  const lbl = document.getElementById('gta6-days-left');
  if (card) card.classList.remove('hidden');
  if (lbl) lbl.textContent = `(Limited • ${days}d left)`;
}

const DEFAULT_BRAND_SVG = `<svg class="grass-icon" viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><defs><linearGradient id="glsBlade" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="rgba(130,210,255,0.92)"/><stop offset="100%" stop-color="rgba(10,115,240,0.82)"/></linearGradient></defs><rect x="3" y="4" width="18" height="7" rx="2.2" fill="url(#glsBlade)" stroke="rgba(255,255,255,0.65)" stroke-width="1"/><rect x="3" y="13" width="18" height="7" rx="2.2" fill="rgba(40,95,180,0.72)" stroke="rgba(255,255,255,0.45)" stroke-width="1"/><circle cx="6.8" cy="7.5" r="1.2" fill="#7df9ff"/><circle cx="10.2" cy="7.5" r="1.2" fill="#7df9ff"/><circle cx="6.8" cy="16.5" r="1.2" fill="#5ac8fa"/><circle cx="10.2" cy="16.5" r="1.2" fill="#5ac8fa"/></svg>`;
const GTA6_BRAND_SVG = `<svg class="grass-icon" viewBox="0 0 28 24" width="26" height="22" aria-hidden="true"><defs><linearGradient id="viG" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#ff4da6"/><stop offset="55%" stop-color="#ff9e44"/><stop offset="100%" stop-color="#00f5d4"/></linearGradient></defs><rect x="1" y="1" width="26" height="22" rx="6" fill="#1b092c" stroke="url(#viG)" stroke-width="1.6"/><text x="14" y="17" text-anchor="middle" font-family="Impact,Arial Black,sans-serif" font-size="14" font-weight="900" fill="url(#viG)">VI</text></svg>`;

function applyTheme(themeId) {
  let t = themeId || 'liquid-glass';
  if (t === 'gta6' && !isGta6Active()) t = 'liquid-glass';
  document.documentElement.dataset.theme = t;
  document.querySelectorAll('#theme-grid .theme-card').forEach((c) => c.classList.toggle('active', c.dataset.theme === t));
  const brandWrap = document.getElementById('brand-logo-wrap');
  const brandTag = document.getElementById('brand-tag');
  if (brandWrap) brandWrap.innerHTML = t === 'gta6' ? GTA6_BRAND_SVG : DEFAULT_BRAND_SVG;
  if (brandTag) brandTag.textContent = t === 'gta6' ? 'VICE EDITION' : 'GalaxyLocalServer';
  if (bgmUserStarted) {
    startBgm(t === 'gta6' ? 'gta6' : (appSettings.bgm_mode || 'interstellar'), appSettings.bgm_volume ?? 35);
  }
  const pet = document.getElementById('theme-pet');
  if (pet) {
    const svg = THEME_PETS[t] || THEME_PETS['liquid-glass'];
    pet.innerHTML = `<span class="pet-bubble" id="pet-bubble"></span><span class="pet-body" id="pet-body">${svg}</span>`;
    const r = pet.getBoundingClientRect();
    if (r.width > 10) { petState.w = r.width; petState.h = r.height; }
  }
}

(function initInteractivePet() {
  const pet = document.getElementById('theme-pet');
  if (!pet) return;

  pet.addEventListener('pointerdown', (e) => {
    e.stopPropagation();
    petState.dragging = true;
    petState.dragMoved = false;
    petState.startX = e.clientX;
    petState.startY = e.clientY;
    petState.offX = e.clientX - petState.x;
    petState.offY = e.clientY - petState.y;
    pet.setPointerCapture(e.pointerId);
    pet.classList.add('dragging');
    pet.classList.remove('playful');
  });

  pet.addEventListener('pointermove', (e) => {
    if (petState.dragging) {
      if (Math.hypot(e.clientX - petState.startX, e.clientY - petState.startY) > 5) petState.dragMoved = true;
      petState.x = Math.max(4, Math.min(window.innerWidth - petState.w - 4, e.clientX - petState.offX));
      petState.y = Math.max(4, Math.min(window.innerHeight - petState.h - 4, e.clientY - petState.offY));
      petState.vx = 0; petState.vy = 0;
    } else if (Date.now() > petState.angryUntil) {
      if (!petState.playful) {
        petState.playful = true;
        const t = document.documentElement.dataset.theme || 'liquid-glass';
        showPetBubble((PET_REACTIONS[t] || PET_REACTIONS['liquid-glass']).play, 1200);
      }
    }
  });

  pet.addEventListener('pointerleave', () => { petState.playful = false; });

  pet.addEventListener('pointerup', (e) => {
    if (!petState.dragging) return;
    petState.dragging = false;
    pet.classList.remove('dragging');
    try { pet.releasePointerCapture(e.pointerId); } catch {}
    if (!petState.dragMoved) {
      const t = document.documentElement.dataset.theme || 'liquid-glass';
      petState.angryUntil = Date.now() + 1800;
      petState.playful = false;
      petState.vy = -7.5;
      petState.vx = (Math.random() < 0.5 ? -1 : 1) * 3.2;
      showPetBubble((PET_REACTIONS[t] || PET_REACTIONS['liquid-glass']).angry, 1700);
    }
  });

  function scanSurfaces() {
    const out = [{ left: 0, right: window.innerWidth, top: window.innerHeight - 6 }];
    document.querySelectorAll('.btn, .nav-item, .glass-card, .titlebar').forEach((el) => {
      const r = el.getBoundingClientRect();
      if (r.width >= 36 && r.height >= 20 && r.top > 36 && r.top < window.innerHeight - 30) {
        out.push({ left: r.left, right: r.right, top: r.top });
      }
    });
    petState.surfaces = out;
  }

  function step() {
    requestAnimationFrame(step);
    if (document.hidden) return;
    const now = Date.now();
    if (now - petState.lastScan > 450) { petState.lastScan = now; scanSurfaces(); }

    const t = document.documentElement.dataset.theme || 'liquid-glass';
    const cfg = PET_REACTIONS[t] || PET_REACTIONS['liquid-glass'];
    const isAngry = now < petState.angryUntil;

    if (!petState.dragging) {
      if (petState.playful && !isAngry) {
        petState.vx *= 0.85;
      } else {
        if (Math.abs(petState.vx) < 0.2) petState.vx = petState.dir * cfg.speed;
        petState.dir = petState.vx >= 0 ? 1 : -1;
      }

      const prevBottom = petState.y + petState.h;
      petState.x += petState.vx;
      petState.vy = Math.min(11, petState.vy + 0.45);
      petState.y += petState.vy;

      if (petState.x <= 4) { petState.x = 4; petState.vx = Math.abs(cfg.speed); petState.dir = 1; }
      if (petState.x >= window.innerWidth - petState.w - 4) { petState.x = window.innerWidth - petState.w - 4; petState.vx = -Math.abs(cfg.speed); petState.dir = -1; }

      const newBottom = petState.y + petState.h;
      const cx = petState.x + petState.w * 0.5;
      let landed = false;
      if (petState.vy >= 0) {
        for (const s of petState.surfaces) {
          if (cx >= s.left && cx <= s.right && prevBottom <= s.top + 8 && newBottom >= s.top) {
            petState.y = s.top - petState.h;
            petState.vy = 0;
            landed = true;
            break;
          }
        }
      }
      if (petState.y > window.innerHeight - petState.h - 4) {
        petState.y = window.innerHeight - petState.h - 4;
        petState.vy = 0;
        landed = true;
      }
      if (landed && !petState.playful && !isAngry && Math.random() < 0.012) {
        petState.vy = -8.5 - Math.random() * 4.5;
        if (Math.random() < 0.35) petState.vx = (Math.random() < 0.5 ? -1 : 1) * cfg.speed * 1.25;
      }
    }

    pet.classList.toggle('angry', isAngry);
    pet.classList.toggle('playful', petState.playful && !isAngry && !petState.dragging);
    pet.classList.toggle('walking', !petState.playful && !isAngry && !petState.dragging && Math.abs(petState.vx) > 0.2);
    pet.style.transform = `translate3d(${petState.x.toFixed(1)}px, ${petState.y.toFixed(1)}px, 0)`;
    const body = document.getElementById('pet-body');
    if (body && !petState.playful && !isAngry) {
      body.style.transform = petState.dir < 0 ? 'scaleX(-1)' : 'scaleX(1)';
    } else if (body && petState.playful) {
      body.style.transform = '';
    }
  }
  requestAnimationFrame(step);
})();

function applyAppSettings(s) {
  appSettings = { ...appSettings, ...s };
  applyTheme(appSettings.theme);
  soundEnabled = appSettings.sound_enabled !== false;
  document.getElementById('sound-label').textContent = soundEnabled ? 'Sound On' : 'Muted';
  if (bgmUserStarted) startBgm(appSettings.bgm_mode || 'interstellar', appSettings.bgm_volume ?? 35);
}

function fillSettingsModal() {
  applyTheme(appSettings.theme);
  document.getElementById('aset-servers-dir').value = appSettings.default_servers_dir || '';
  const bm = appSettings.bgm_mode || 'interstellar';
  document.querySelectorAll('#bgm-mode-row .bgm-opt').forEach((b) => b.classList.toggle('active', b.dataset.bgm === bm));
  const bv = appSettings.bgm_volume ?? 35;
  document.getElementById('aset-bgm-vol').value = bv;
  document.getElementById('aset-bgm-vol-val').textContent = `${bv}%`;
  document.getElementById('aset-lowram').checked = appSettings.low_ram_mode !== false;
  document.getElementById('aset-tray-close').checked = !!appSettings.minimize_to_tray_on_close;
  document.getElementById('aset-sound').checked = appSettings.sound_enabled !== false;
  document.getElementById('aset-cf-domain').value = appSettings.cf_domain || '';
  document.getElementById('aset-cf-zone').value = appSettings.cf_zone_id || '';
  document.getElementById('aset-cf-token').value = appSettings.cf_api_token || '';
}

document.querySelectorAll('#bgm-mode-row .bgm-opt').forEach((btn) => {
  btn.onclick = () => {
    document.querySelectorAll('#bgm-mode-row .bgm-opt').forEach((b) => b.classList.toggle('active', b === btn));
    startBgm(btn.dataset.bgm, Number(document.getElementById('aset-bgm-vol').value));
  };
});
document.getElementById('aset-bgm-vol').oninput = (e) => {
  const v = Number(e.target.value);
  document.getElementById('aset-bgm-vol-val').textContent = `${v}%`;
  const activeBgm = document.querySelector('#bgm-mode-row .bgm-opt.active')?.dataset.bgm || 'interstellar';
  startBgm(activeBgm, v);
};

document.getElementById('btn-app-settings').onclick = async () => {
  try { applyAppSettings(await invoke('get_app_settings')); } catch {}
  fillSettingsModal();
  document.getElementById('app-settings-backdrop').classList.remove('hidden');
};
document.getElementById('aset-close').onclick = () => {
  applyTheme(appSettings.theme);
  startBgm(appSettings.bgm_mode || 'interstellar', appSettings.bgm_volume ?? 35);
  document.getElementById('app-settings-backdrop').classList.add('hidden');
};
document.querySelectorAll('#theme-grid .theme-card').forEach((btn) => {
  btn.onclick = () => applyTheme(btn.dataset.theme);
});
document.getElementById('aset-browse-dir').onclick = async () => {
  const p = await invoke('pick_folder');
  if (p) document.getElementById('aset-servers-dir').value = p;
};
document.getElementById('aset-open-data').onclick = () => invoke('open_app_data_dir');
document.getElementById('aset-open-bin').onclick = () => invoke('open_bin_folder');
document.getElementById('aset-reset').onclick = async () => {
  const def = await invoke('reset_app_settings');
  applyAppSettings(def);
  fillSettingsModal();
  toast('App settings reset to defaults!');
};
document.getElementById('aset-save').onclick = async () => {
  const activeTheme = document.querySelector('#theme-grid .theme-card.active')?.dataset.theme || 'liquid-glass';
  const activeBgm = document.querySelector('#bgm-mode-row .bgm-opt.active')?.dataset.bgm || 'interstellar';
  const next = {
    theme: activeTheme,
    default_servers_dir: document.getElementById('aset-servers-dir').value.trim(),
    low_ram_mode: document.getElementById('aset-lowram').checked,
    minimize_to_tray_on_close: document.getElementById('aset-tray-close').checked,
    sound_enabled: document.getElementById('aset-sound').checked,
    bgm_mode: activeBgm,
    bgm_volume: Number(document.getElementById('aset-bgm-vol').value) || 0,
    cf_domain: document.getElementById('aset-cf-domain').value.trim(),
    cf_zone_id: document.getElementById('aset-cf-zone').value.trim(),
    cf_api_token: document.getElementById('aset-cf-token').value.trim(),
    custom_prefix: appSettings.custom_prefix || '',
  };
  try {
    toast(await invoke('save_app_settings', { settings: next }));
    applyAppSettings(next);
    document.getElementById('app-settings-backdrop').classList.add('hidden');
  } catch (e) { toast(String(e)); }
};

invoke('get_app_settings').then(applyAppSettings).catch(() => {});

// ── In-App Background Self-Updater ──────────────────────────────
let pendingUpdateUrl = '';
document.getElementById('aset-check-update').onclick = async () => {
  const stEl = document.getElementById('aset-update-status');
  const dlBtn = document.getElementById('aset-dl-update');
  const rsBtn = document.getElementById('aset-restart-update');
  stEl.textContent = 'Checking GitHub Releases...';
  rsBtn.classList.add('hidden');
  try {
    const res = await invoke('check_app_update');
    document.getElementById('aset-current-ver').textContent = `GLS Version: v${res.current}`;
    stEl.textContent = res.message;
    if (res.has_update && res.download_url) {
      pendingUpdateUrl = res.download_url;
      dlBtn.textContent = `Update Now (v${res.latest})`;
      dlBtn.disabled = false;
      dlBtn.classList.remove('hidden');
    } else {
      dlBtn.classList.add('hidden');
    }
  } catch (e) { stEl.textContent = String(e); }
};
document.getElementById('aset-dl-update').onclick = async () => {
  if (!pendingUpdateUrl) return;
  const stEl = document.getElementById('aset-update-status');
  const dlBtn = document.getElementById('aset-dl-update');
  const rsBtn = document.getElementById('aset-restart-update');
  dlBtn.disabled = true;
  dlBtn.textContent = 'Downloading...';
  stEl.textContent = 'Downloading update in background...';
  try {
    await invoke('download_app_update', { url: pendingUpdateUrl });
    dlBtn.classList.add('hidden');
    rsBtn.classList.remove('hidden');
    stEl.textContent = 'Update downloaded & ready! Click Restart GLS Now.';
    toast('Update ready! Click Restart GLS Now.');
  } catch (e) {
    dlBtn.disabled = false;
    dlBtn.textContent = 'Retry Update';
    stEl.textContent = String(e);
  }
};
document.getElementById('aset-restart-update').onclick = async () => {
  const stEl = document.getElementById('aset-update-status');
  stEl.textContent = 'Installing update & restarting GLS...';
  try { await invoke('apply_app_update'); } catch (e) { stEl.textContent = String(e); }
};
document.getElementById('aset-fix-java').onclick = async () => {
  toast('Downloading & installing Java 21 (Adoptium Temurin)...');
  try { toast(await invoke('install_java21')); } catch (e) { toast(String(e)); }
};

async function openActiveIpsModal() {
  document.getElementById('aips-local').textContent = cachedState?.address || 'localhost:25565';
  const pub = cachedState?.tunnel_address || (cachedState?.tunnel_running ? 'Connecting...' : 'Not running');
  document.getElementById('aips-public').textContent = pub;
  document.getElementById('aips-copy-public').classList.toggle('hidden', !cachedState?.tunnel_address);
  document.getElementById('aips-stop-tunnel').classList.toggle('hidden', !cachedState?.tunnel_running);
  const cp = cachedState?.custom_prefix ? `${cachedState.custom_prefix}.galaxylocalserver.dpdns.org` : 'None';
  document.getElementById('aips-custom').textContent = cp;
  document.getElementById('aips-unbind-custom').classList.toggle('hidden', !cachedState?.custom_prefix);
  try {
    const ports = await invoke('get_all_ports');
    document.getElementById('aips-ports-list').innerHTML = ports.map((p) => `
      <div class="mod-item">
        <div><strong>${escHtml(p.name)}</strong> <span class="muted">(${escHtml(p.kind)})</span></div>
        <div class="top-actions"><span class="${p.running ? 'installed-pill' : 'disabled-pill'}">${p.running ? 'Running' : 'Stopped'}</span><code>:${p.port}</code></div>
      </div>
    `).join('') || '<div class="muted">No servers yet.</div>';
  } catch {}
  document.getElementById('active-ips-backdrop').classList.remove('hidden');
}
document.getElementById('btn-active-ips').onclick = openActiveIpsModal;
document.getElementById('aips-close').onclick = () => document.getElementById('active-ips-backdrop').classList.add('hidden');
document.getElementById('aips-copy-local').onclick = () => { const a = document.getElementById('aips-local').textContent; navigator.clipboard?.writeText(a); toast(`Copied ${a}`); };
document.getElementById('aips-copy-public').onclick = () => { const a = document.getElementById('aips-public').textContent; navigator.clipboard?.writeText(a); toast(`Copied ${a}`); };
document.getElementById('aips-stop-tunnel').onclick = async () => { toast(await invoke('stop_tunnel')); await refreshState(); openActiveIpsModal(); };
document.getElementById('aips-unbind-custom').onclick = async () => { try { toast(await invoke('unbind_custom_prefix')); await refreshState(); openActiveIpsModal(); } catch (e) { toast(String(e)); } };
async function runFixPing() {
  toast('Optimizing ping, chunks & flushing DNS...');
  try { toast(await invoke('fix_ping_lag')); } catch (e) { toast(String(e)); }
}
document.getElementById('btn-fix-ping').onclick = runFixPing;
document.getElementById('aips-fix-ping').onclick = runFixPing;

// ── Startup Splash Screen (Clean Native Minimal) ─────────────────
(function runSplash() {
  const sp = document.getElementById('gls-splash');
  const bar = document.getElementById('splash-bar');
  const sub = document.getElementById('splash-status');
  if (!sp || !bar || !sub) return;
  const steps = [
    [80,   28, 'Starting engine...'],
    [1100, 62, 'Checking system memory...'],
    [2300, 88, 'Loading workspaces...'],
    [3400, 100, 'Ready'],
  ];
  steps.forEach(([ms, pct, txt]) => setTimeout(() => {
    bar.style.width = `${pct}%`;
    sub.textContent = txt;
  }, ms));
  setTimeout(() => sp.classList.add('done'), 4000);
})();

// ── Remote GitHub Ads / Sponsor Banner ───────────────────────────
invoke('fetch_remote_promo').then((p) => {
  if (!p || !p.enabled) return;
  const card = document.getElementById('hub-promo-card');
  if (!card) return;
  document.getElementById('promo-badge').textContent = p.badge || 'SPONSORED';
  document.getElementById('promo-title').textContent = p.title || 'Featured Partner';
  document.getElementById('promo-desc').textContent = p.description || '';
  const cta = document.getElementById('promo-cta');
  cta.textContent = p.cta_text || 'Check Offer';
  cta.onclick = () => { if (p.url) invoke('open_url', { url: p.url }); };
  document.getElementById('promo-close').onclick = () => card.classList.add('hidden');
  card.classList.remove('hidden');
}).catch(() => {});

async function loopTick() {
  if (!(document.hidden && appSettings.low_ram_mode)) await refreshState();
  const busy = (cachedState?.running_indices?.length || 0) > 0 || cachedState?.tunnel_running;
  setTimeout(loopTick, (document.hidden && appSettings.low_ram_mode) ? 5000 : (busy ? 900 : 2500));
}
loopTick();
