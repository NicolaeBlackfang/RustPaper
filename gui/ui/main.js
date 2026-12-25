const invoke = window.__TAURI__?.core?.invoke;

let state = {
  config: { folder: '', last_video: '', fps: 0, width: 0, height: 0, mute: true, output: '' },
  videos: [],
  running: false,
  autostart: false,
  player_pid: null,
  active_video: '',
};
let selectedPath = '';
let busy = false;

const $ = (id) => document.getElementById(id);
function setStatus(msg, kind = 'info') {
  const el = $('statusMsg');
  el.textContent = msg;
  el.className = `status-msg ${kind}`;
}
function fmtMb(n) { return `${(Math.round(n * 10) / 10).toFixed(1)} MB`; }
function baseName(p) { return (p || '').split(/[\\/]/).pop() || ''; }
function esc(s) { return (s || '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c])); }
function updateFooter() {
  const active = state.active_video || '';
  $('footerRight').textContent = active
    ? 'Active: ' + baseName(active)
    : (selectedPath ? baseName(selectedPath) : 'No media selected');
  $('footerRight').title = active || selectedPath || '';
}

function configFromUI() {
  return {
    folder: $('folderInput').value.trim(),
    last_video: selectedPath || state.config.last_video || '',
    fps: parseInt($('fpsRange').value || '0', 10) || 0,
    width: parseInt($('widthInput').value || '0', 10) || 0,
    height: parseInt($('heightInput').value || '0', 10) || 0,
    mute: $('muteSwitch').classList.contains('on'),
    output: $('outputInput').value.trim(),
  };
}

function setSwitch(id, on) {
  const el = $(id);
  el.classList.toggle('on', !!on);
  el.setAttribute('aria-pressed', on ? 'true' : 'false');
}
function toggleSwitch(id) { setSwitch(id, !$(id).classList.contains('on')); return $(id).classList.contains('on'); }

function updateFpsLabel() {
  const v = parseInt($('fpsRange').value || '0', 10) || 0;
  $('fpsValue').textContent = v === 0 ? 'Original' : `${v} fps`;
}
function updateResLabel() {
  const w = parseInt($('widthInput').value || '0', 10) || 0;
  const h = parseInt($('heightInput').value || '0', 10) || 0;
  $('resValue').textContent = (w > 0 && h > 0) ? `${w}x${h}` : 'Native';
}
function updateRamNote() {
  let w = parseInt($('widthInput').value || '0', 10) || 0;
  let h = parseInt($('heightInput').value || '0', 10) || 0;
  if (!(w > 0 && h > 0)) { w = 1920; h = 1080; }
  const mb = Math.round(10 + (w * h) / (1920 * 1080) * 95);
  $('ramNote').textContent = `~${mb} MB RAM @ ${w}x${h} (player + decoder, measured).`;
}

function render(payload) {
  state = payload;
  // Keep the user's current list selection across periodic state refreshes;
  // fall back to the active/saved video only when the selection is empty or gone.
  const paths = (payload.videos || []).map(v => v.path);
  if (!selectedPath || (paths.length && !paths.includes(selectedPath))) {
    selectedPath = payload.active_video || payload.config?.last_video || '';
  }

  $('runDot').classList.toggle('on', !!payload.running);
  $('runText').textContent = payload.running ? 'Running' : 'Stopped';
  const active = payload.active_video || '';
  const activeEl = $('activeName');
  activeEl.textContent = active ? baseName(active) : 'None';
  activeEl.title = active || '';
  activeEl.classList.toggle('live', !!active);

  const ae = document.activeElement;
  const editing = ae && (ae.tagName === 'INPUT');
  if (!editing) {
    $('folderInput').value = payload.config.folder || '';
    $('fpsRange').value = payload.config.fps ?? 0;
    $('widthInput').value = payload.config.width || 0;
    $('heightInput').value = payload.config.height || 0;
    $('outputInput').value = payload.config.output || '';
  }
  setSwitch('muteSwitch', !!payload.config.mute);
  setSwitch('autoSwitch', !!payload.autostart);
  updateFpsLabel();
  updateResLabel();
  updateRamNote();

  renderList();
  updateFooter();
}

function renderList() {
  const list = $('mediaList');
  const filter = ($('filterInput').value || '').toLowerCase().trim();
  const videos = (state.videos || []).filter(v => !filter || v.name.toLowerCase().includes(filter));
  const active = state.active_video || '';
  $('count').textContent = String((state.videos || []).length);

  if (!videos.length) {
    list.innerHTML = `<div class="empty"><div class="big">No media found</div><div>Supported: mp4, mkv, webm, mov, avi, gif, webp, png, jpg</div></div>`;
    return;
  }

  list.innerHTML = videos.map(v => {
    const sel = v.path === selectedPath;
    const isActive = !!active && v.path === active;
    return `
      <div class="media-item ${sel ? 'selected' : ''} ${isActive ? 'active' : ''}" data-path="${esc(v.path)}">
        <div class="media-icon">${isActive ? '▶' : (sel ? '✓' : (v.is_video ? '▢' : '▣'))}</div>
        <div style="min-width:0">
          <div class="media-name" title="${esc(v.name)}">${esc(v.name)}</div>
          <div class="media-meta">${esc(v.ext || 'MEDIA')}${isActive ? ' <span class="active-tag">ACTIVE</span>' : ''}</div>
        </div>
        <div class="media-size">${fmtMb(v.size_mb)}</div>
      </div>`;
  }).join('');

  list.querySelectorAll('.media-item').forEach(el => {
    el.addEventListener('click', () => {
      selectedPath = el.getAttribute('data-path') || '';
      renderList();
      updateFooter();
    });
    el.addEventListener('dblclick', () => {
      selectedPath = el.getAttribute('data-path') || '';
      renderList();
      applyWallpaper();
    });
  });
}


async function refreshState() {
  try {
    const payload = await invoke('get_state');
    render(payload);
  } catch (e) {
    setStatus(`Error: ${e}`, 'err');
  }
}

async function saveConfigOnly() {
  try {
    const payload = await invoke('save_config', { config: configFromUI() });
    render(payload);
  } catch (e) {
    setStatus(`Save failed: ${e}`, 'err');
  }
}

async function applyWallpaper() {
  if (busy) return;
  const cfg = configFromUI();
  if (!cfg.last_video) { setStatus('Pick a video first.', 'err'); return; }
  busy = true;
  setStatus('Applying wallpaper...', 'info');
  try {
    const payload = await invoke('apply_wallpaper', { config: cfg });
    render(payload);
    const name = baseName(payload.active_video || cfg.last_video) || 'video';
    setStatus(`Playing: ${name}`, 'ok');
  } catch (e) {
    setStatus(`Apply failed: ${e}`, 'err');
  } finally {
    busy = false;
  }
}

async function stopWallpaper() {
  if (busy) return;
  busy = true;
  try {
    const payload = await invoke('stop_wallpaper');
    render(payload);
    setStatus('Wallpaper stopped.', 'info');
  } catch (e) {
    setStatus(`Stop failed: ${e}`, 'err');
  } finally {
    busy = false;
  }
}

async function pickFolder() {
  try {
    const folder = await invoke('pick_folder_cmd');
    if (folder) {
      $('folderInput').value = folder;
      const cfg = configFromUI();
      cfg.folder = folder;
      const payload = await invoke('save_config', { config: cfg });
      render(payload);
      setStatus('Folder updated.', 'info');
    }
  } catch (e) { setStatus(`Folder pick failed: ${e}`, 'err'); }
}

async function pickFile() {
  try {
    const path = await invoke('pick_file_cmd');
    if (path) {
      selectedPath = path;
      const cfg = configFromUI();
      cfg.last_video = path;
      const parts = path.split(/[\\/]/);
      parts.pop();
      if (parts.length) cfg.folder = parts.join(/\\/.test(path) ? '\\' : '/');
      $('folderInput').value = cfg.folder;
      const payload = await invoke('save_config', { config: cfg });
      render(payload);
      await applyWallpaper();
    }
  } catch (e) { setStatus(`File pick failed: ${e}`, 'err'); }
}

async function setAutostart(enabled) {
  try {
    const payload = await invoke('set_autostart_cmd', { enabled, config: configFromUI() });
    render(payload);
    setStatus(enabled ? 'Autostart enabled.' : 'Autostart disabled.', 'ok');
  } catch (e) {
    setSwitch('autoSwitch', !enabled);
    setStatus(`Autostart error: ${e}`, 'err');
  }
}

let pendingUpdate = null;

async function checkForUpdates() {
  try {
    const info = await invoke('check_update');
    if (!info) return;
    pendingUpdate = info;
    $('updateText').textContent = `Update available: v${info.version}`;
    $('updateBanner').hidden = false;
  } catch (_) { /* offline or Linux: ignore */ }
}

async function installUpdate() {
  if (!pendingUpdate || busy) return;
  busy = true;
  setStatus('Downloading and installing update...', 'info');
  try {
    await invoke('install_update', { info: pendingUpdate });
  } catch (e) {
    setStatus(`Update failed: ${e}`, 'err');
  } finally {
    busy = false;
  }
}

function wire() {
  $('btnUpdate').addEventListener('click', installUpdate);
  $('btnBrowseFolder').addEventListener('click', pickFolder);
  $('btnRefresh').addEventListener('click', async () => { await saveConfigOnly(); await refreshState(); setStatus('Refreshed.', 'info'); });
  $('btnOpenFile').addEventListener('click', pickFile);
  $('btnOpenFolder').addEventListener('click', async () => {
    const folder = $('folderInput').value.trim() || state.config.folder;
    if (folder) { try { await invoke('open_folder', { path: folder }); } catch(e) { setStatus(String(e), 'err'); } }
  });
  $('btnApply').addEventListener('click', applyWallpaper);
  $('btnStop').addEventListener('click', stopWallpaper);

  $('folderInput').addEventListener('change', saveConfigOnly);
  $('filterInput').addEventListener('input', renderList);
  $('fpsRange').addEventListener('input', () => { updateFpsLabel(); updateRamNote(); });
  $('widthInput').addEventListener('input', () => { updateResLabel(); updateRamNote(); });
  $('heightInput').addEventListener('input', () => { updateResLabel(); updateRamNote(); });

  $('muteSwitch').addEventListener('click', () => { toggleSwitch('muteSwitch'); });
  $('autoSwitch').addEventListener('click', () => { const on = toggleSwitch('autoSwitch'); setAutostart(on); });

  $('presetOriginal').addEventListener('click', () => { $('fpsRange').value = 0; $('widthInput').value = 0; $('heightInput').value = 0; updateFpsLabel(); updateResLabel(); updateRamNote(); });
  $('presetBalanced').addEventListener('click', () => { $('fpsRange').value = 20; $('widthInput').value = 0; $('heightInput').value = 0; updateFpsLabel(); updateResLabel(); updateRamNote(); });
  $('presetLow').addEventListener('click', () => { $('fpsRange').value = 15; $('widthInput').value = 1280; $('heightInput').value = 720; updateFpsLabel(); updateResLabel(); updateRamNote(); });
}

window.addEventListener('DOMContentLoaded', async () => {
  wire();
  updateFpsLabel(); updateResLabel(); updateRamNote();
  await refreshState();
  setStatus(state.active_video ? `Live: ${baseName(state.active_video)}` : 'Ready.', state.active_video ? 'ok' : 'info');
  setInterval(refreshState, 2500);
  checkForUpdates();
});
