const invoke = window.__TAURI__?.core?.invoke;

let state = {
  config: { folder: '', last_video: '', fps: 0, width: 0, height: 0, mute: true, output: '', pause_on_battery: false, hwaccel: 'off', backend: 'av' },
  videos: [],
  running: false,
  autostart: false,
  player_pid: null,
  active_video: '',
};
let outputs = [];
let appInfo = null;
let probedDims = {};
let resAutoPath = '';
let selectedPath = '';
let busy = false;
let pendingUpdate = null;

const $ = (id) => document.getElementById(id);
function setStatus(msg, kind = 'info') {
  const el = $('statusMsg');
  el.textContent = msg;
  el.className = `status-msg ${kind}`;
}
function fmtMb(n) { return `${(Math.round(n * 10) / 10).toFixed(1)} MB`; }
function baseName(p) { return (p || '').split(/[\\/]/).pop() || ''; }
function esc(s) { return (s || '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c])); }
function isWindows() { return !!(appInfo && appInfo.platform.startsWith('Windows')); }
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
    output: $('outputSelect').value.trim(),
    pause_on_battery: $('batterySwitch').classList.contains('on'),
    hwaccel: $('hwaccelSelect').value.trim() || 'off',
    backend: $('backendSelect').value.trim() || 'av',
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
function updateModeUi() {
  const backend = ($('backendSelect').value || 'av').trim();
  const plasma = backend === 'plasma' || backend === 'plugin';
  const ffmpeg = backend === 'ffmpeg';
  const hwField = $('hwaccelSelect').closest('.field');
  const batteryField = $('batterySwitch').closest('.toggle-row') || $('batterySwitch').parentElement;
  if (hwField) hwField.style.opacity = plasma ? '0.5' : '1';
  if (batteryField) batteryField.style.opacity = plasma ? '0.5' : '1';
  $('hwaccelSelect').disabled = plasma;
  $('batterySwitch').style.pointerEvents = plasma ? 'none' : '';
  $('batterySwitch').setAttribute('aria-disabled', plasma ? 'true' : 'false');
  const help = $('backendHelp');
  if (help) help.innerHTML = plasma
    ? '<code>plasma</code> uses the KDE wallpaper plugin (keeps desktop icons/context menu). It ignores RustPaper decoder backend, hwaccel, and pause-on-battery; pause-on-cover is handled by the KWin policy script.'
    : (ffmpeg
      ? '<code>ffmpeg</code> uses the external ffmpeg process fallback (higher RAM). GUI RAM is irrelevant (close GUI after applying).'
      : '<code>av</code> (default) uses the RustPaper layer-shell player with in-process single-threaded libav decode straight into SHM (lowest RAM). GUI RAM is irrelevant (close GUI after applying).');
}

function updateRamNote() {
  let w = parseInt($('widthInput').value || '0', 10) || 0;
  let h = parseInt($('heightInput').value || '0', 10) || 0;
  if (!(w > 0 && h > 0)) { w = 1920; h = 1080; }
  const backend = ($('backendSelect').value || 'av').trim();
  if (backend === 'plasma' || backend === 'plugin') {
    $('ramNote').textContent = 'Plasma plugin mode: playback runs inside plasmashell (not the RustPaper layer-shell player). Backend/hwaccel/pause-on-battery settings do not apply.';
    return;
  }
  const pss = Math.round(52 + (w * h) / (1920 * 1080) * 7);
  $('ramNote').textContent = `~${pss} MB PSS @ ${w}x${h} with GUI closed (layer-shell av backend, measured).`;
}

let outputsSig = '';
function renderOutputs() {
  const saved = state.config?.output || '';
  const sig = JSON.stringify([saved, outputs, isWindows()]);
  if (sig === outputsSig) return;
  outputsSig = sig;
  const sel = $('outputSelect');
  const options = [{ value: '', label: 'Auto (first monitor)' }];
  if (isWindows()) options.push({ value: 'all', label: 'All monitors' });
  for (const o of outputs) {
    options.push({ value: o.name, label: `${o.name} · ${o.width}x${o.height}` });
  }
  if (saved && saved !== 'all' && !outputs.some(o => o.name === saved)) {
    options.push({ value: saved, label: `${saved} (saved)` });
  }
  sel.innerHTML = options
    .map(o => `<option value="${esc(o.value)}">${esc(o.label)}</option>`)
    .join('');
  sel.value = saved;
  $('outputValue').textContent = options.find(o => o.value === sel.value)?.label || 'Auto';
  $('outputHelp').textContent = outputs.length
    ? `${outputs.length} monitor${outputs.length > 1 ? 's' : ''} detected. Auto uses the primary one.`
    : 'No monitors detected; Auto uses the primary one (or type a name in the config file).';
}

async function loadSystemInfo() {
  try {
    const [outs, info] = await Promise.all([invoke('list_outputs'), invoke('app_info')]);
    outputs = outs || [];
    appInfo = info;
    if (isWindows()) {
      const bf = $('backendSelect').closest('.field'); if (bf) bf.style.display = 'none';
      const hf = $('hwaccelSelect').closest('.field'); if (hf) hf.style.display = 'none';
    }
    $('sideVersion').textContent = `v${info.version}`;
    const mode = (state.config?.backend || 'av').trim();
    const backendLabel = mode === 'plasma' ? `${info.backend} · mode: plasma plugin` : `${info.backend} · mode: layer-shell ${mode}`;
    $('sideBackend').textContent = backendLabel;
    $('aboutVersion').textContent = `v${info.version}`;
    $('aboutDescription').textContent = info.description;
    $('aboutAuthor').textContent = info.author;
    $('aboutLicense').textContent = info.license;
    $('aboutPlatform').textContent = info.platform;
    $('aboutBackend').textContent = backendLabel;
    renderOutputs();
  } catch (e) {
    setStatus(`System info failed: ${e}`, 'err');
  }
}

async function ensureResolutionFor(path, force = false) {
  if (!path || (!force && resAutoPath === path)) return;
  resAutoPath = path;
  let dims = probedDims[path];
  if (dims === undefined) {
    try { dims = await invoke('probe_video', { path }); }
    catch (_) { dims = null; }
    probedDims[path] = dims;
  }
  if (dims && dims.width > 0 && dims.height > 0 && resAutoPath === path) {
    $('widthInput').value = dims.width;
    $('heightInput').value = dims.height;
    $('resDetected').textContent = `Detected: ${dims.width}x${dims.height}`;
  } else {
    $('resDetected').textContent = '(from video)';
  }
  updateResLabel();
  updateRamNote();
  renderList();
}

function render(payload, syncInputs = true) {
  state = payload;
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

  renderOutputs();
  const ae = document.activeElement;
  const editing = ae && (ae.tagName === 'INPUT');
  if (syncInputs && !editing) {
    $('folderInput').value = payload.config.folder || '';
    $('fpsRange').value = payload.config.fps ?? 0;
    if (!resAutoPath) {
      $('widthInput').value = payload.config.width || 0;
      $('heightInput').value = payload.config.height || 0;
    }
  }
  setSwitch('muteSwitch', !!payload.config.mute);
  setSwitch('batterySwitch', !!payload.config.pause_on_battery);
  setSwitch('autoSwitch', !!payload.autostart);
  $('backendSelect').value = payload.config.backend || 'av';
  $('hwaccelSelect').value = payload.config.hwaccel || 'off';
  updateFpsLabel();
  updateResLabel();
  updateModeUi();
  updateRamNote();
  if (appInfo) {
    const mode = (state.config?.backend || 'av').trim();
    const backendLabel = mode === 'plasma' ? `${appInfo.backend} · mode: plasma plugin` : `${appInfo.backend} · mode: layer-shell ${mode}`;
    $('sideBackend').textContent = backendLabel;
    $('aboutBackend').textContent = backendLabel;
  }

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
    const dims = probedDims[v.path];
    const dimStr = dims ? ` · ${dims.width}x${dims.height}` : '';
    return `
      <div class="media-item ${sel ? 'selected' : ''} ${isActive ? 'active' : ''}" data-path="${esc(v.path)}">
        <div class="media-icon">${isActive ? '▶' : (sel ? '✓' : (v.is_video ? '▢' : '▣'))}</div>
        <div style="min-width:0">
          <div class="media-name" title="${esc(v.name)}">${esc(v.name)}</div>
          <div class="media-meta">${esc(v.ext || 'MEDIA')}${esc(dimStr)}${isActive ? ' <span class="active-tag">ACTIVE</span>' : ''}</div>
        </div>
        <div class="media-size">${fmtMb(v.size_mb)}</div>
      </div>`;
  }).join('');

  list.querySelectorAll('.media-item').forEach(el => {
    el.addEventListener('click', () => {
      selectedPath = el.getAttribute('data-path') || '';
      renderList();
      updateFooter();
      ensureResolutionFor(selectedPath);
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
    render(payload, false);
  } catch (e) {
    setStatus(`Error: ${e}`, 'err');
  }
}

async function saveConfigOnly() {
  try {
    const payload = await invoke('save_config', { config: configFromUI() });
    render(payload, true);
  } catch (e) {
    setStatus(`Save failed: ${e}`, 'err');
  }
}

async function applyWallpaper() {
  if (busy) return;
  const cfg = configFromUI();
  if (!cfg.last_video) { setStatus('Pick a video first.', 'err'); return; }
  await ensureResolutionFor(cfg.last_video);
  const finalCfg = configFromUI();
  busy = true;
  setStatus('Applying wallpaper...', 'info');
  try {
    const payload = await invoke('apply_wallpaper', { config: finalCfg });
    render(payload, true);
    const name = baseName(payload.active_video || finalCfg.last_video) || 'video';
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
    render(payload, true);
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
      render(payload, true);
      setStatus('Folder updated.', 'info');
    }
  } catch (e) { setStatus(`Folder pick failed: ${e}`, 'err'); }
}

async function setAutostart(enabled) {
  try {
    const payload = await invoke('set_autostart_cmd', { enabled, config: configFromUI() });
    render(payload, true);
    setStatus(enabled ? 'Autostart enabled.' : 'Autostart disabled.', 'ok');
  } catch (e) {
    setSwitch('autoSwitch', !enabled);
    setStatus(`Autostart error: ${e}`, 'err');
  }
}

async function openExternal(url) {
  try { await invoke('open_external', { url }); }
  catch (e) { setStatus(String(e), 'err'); }
}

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
  document.querySelectorAll('.nav-item').forEach(btn => {
    btn.addEventListener('click', () => {
      const mod = btn.getAttribute('data-module');
      document.querySelectorAll('.nav-item').forEach(b => b.classList.toggle('active', b === btn));
      document.querySelectorAll('.module').forEach(m => m.classList.toggle('active', m.id === `module-${mod}`));
    });
  });

  $('btnUpdate').addEventListener('click', installUpdate);
  $('btnBrowseFolder').addEventListener('click', pickFolder);
  $('btnRefresh').addEventListener('click', async () => {
    await loadSystemInfo();
    await saveConfigOnly();
    await refreshState();
    setStatus('Refreshed.', 'info');
  });
  $('btnOpenFolder').addEventListener('click', async () => {
    const folder = $('folderInput').value.trim() || state.config.folder;
    if (folder) { try { await invoke('open_folder', { path: folder }); } catch(e) { setStatus(String(e), 'err'); } }
  });
  $('btnApply').addEventListener('click', applyWallpaper);
  $('btnStop').addEventListener('click', stopWallpaper);

  $('folderInput').addEventListener('change', saveConfigOnly);
  $('filterInput').addEventListener('input', renderList);
  $('fpsRange').addEventListener('input', () => { updateFpsLabel(); updateRamNote(); });
  $('widthInput').addEventListener('input', () => { resAutoPath = ''; updateResLabel(); updateRamNote(); });
  $('heightInput').addEventListener('input', () => { resAutoPath = ''; updateResLabel(); updateRamNote(); });
  $('outputSelect').addEventListener('change', () => {
    $('outputValue').textContent = $('outputSelect').selectedOptions[0]?.textContent || 'Auto';
    saveConfigOnly();
  });
  $('btnNativeRes').addEventListener('click', () => {
    $('widthInput').value = 0; $('heightInput').value = 0;
    resAutoPath = '';
    $('resDetected').textContent = '(native)';
    updateResLabel(); updateRamNote();
  });

  $('muteSwitch').addEventListener('click', () => { toggleSwitch('muteSwitch'); });
  $('batterySwitch').addEventListener('click', () => { if ($('batterySwitch').getAttribute('aria-disabled') === 'true') return; toggleSwitch('batterySwitch'); saveConfigOnly(); });
  $('autoSwitch').addEventListener('click', () => { const on = toggleSwitch('autoSwitch'); setAutostart(on); });
  $('backendSelect').addEventListener('change', () => { updateModeUi(); updateRamNote(); saveConfigOnly(); });
  $('hwaccelSelect').addEventListener('change', () => { saveConfigOnly(); });

  $('presetOriginal').addEventListener('click', () => {
    $('fpsRange').value = 0; $('widthInput').value = 0; $('heightInput').value = 0;
    resAutoPath = ''; $('resDetected').textContent = '(native)';
    updateFpsLabel(); updateResLabel(); updateRamNote();
  });
  $('presetBalanced').addEventListener('click', () => {
    $('fpsRange').value = 20; updateFpsLabel();
    ensureResolutionFor(selectedPath, true);
  });
  $('presetLow').addEventListener('click', () => {
    $('fpsRange').value = 15; $('widthInput').value = 1280; $('heightInput').value = 720;
    resAutoPath = ''; $('resDetected').textContent = '(downscaled)';
    updateFpsLabel(); updateResLabel(); updateRamNote();
  });

  $('btnRepo').addEventListener('click', () => appInfo && openExternal(appInfo.repo));
  $('btnReleases').addEventListener('click', () => appInfo && openExternal(appInfo.repo + '/releases'));
  $('btnIssues').addEventListener('click', () => appInfo && openExternal(appInfo.repo + '/issues/new'));
  $('btnFullLicense').addEventListener('click', () => appInfo && openExternal(appInfo.repo + '/blob/main/LICENSE'));
  $('btnGpl').addEventListener('click', () => openExternal('https://www.gnu.org/licenses/gpl-3.0.html'));
}

window.addEventListener('DOMContentLoaded', async () => {
  wire();
  updateFpsLabel(); updateResLabel(); updateRamNote();
  await loadSystemInfo();
  const payload = await invoke('get_state');
  render(payload, true);
  await ensureResolutionFor(selectedPath);
  setStatus(state.active_video ? `Live: ${baseName(state.active_video)}` : 'Ready.', state.active_video ? 'ok' : 'info');
  setInterval(refreshState, 2500);
  checkForUpdates();
});
