/*
    SPDX-FileCopyrightText: 2026 Sajid Asim
    SPDX-License-Identifier: GPL-3.0-only

    Event-driven KWin watcher for RustPaper. Writes a boolean `Paused` key into
    the org.rustpaper.video Plasma wallpaper config when a fullscreen or
    full-output window hides the desktop. Both the QML wallpaper plugin and the
    layer-shell player read that key; no polling daemon is needed.
*/
const PLUGIN = "org.rustpaper.video";
let lastPaused = null;
let lastEval = 0;

function setPaused(paused) {
    if (paused === lastPaused) {
        return;
    }
    lastPaused = paused;
    const value = paused ? "true" : "false";
    const script =
        'var ds = desktops(); for (var i = 0; i < ds.length; i++) {' +
        ' var d = ds[i]; d.currentConfigGroup = Array("Wallpaper", "' + PLUGIN + '", "General");' +
        ' d.writeConfig("Paused", ' + value + '); }';
    callDBus(
        "org.kde.plasmashell", "/PlasmaShell",
        "org.kde.PlasmaShell", "evaluateScript", script
    );
}

function coversScreen(w) {
    const g = w.frameGeometry;
    if (!g || g.width < 100 || g.height < 100) {
        return false;
    }
    if (w.fullScreen) {
        return true;
    }
    if (w.normalWindow === false) {
        return false;
    }
    // clientArea(0, ...) is the work area on this screen (full output minus panels).
    // A maximized window covers ~95% of the desktop, so pausing is worthwhile.
    const area = workspace.clientArea(0, w.screen, w.desktop);
    return area && area.width > 0 && g.width >= area.width - 4 && g.height >= area.height - 4;
}

function evaluate() {
    const now = Date.now();
    if (now - lastEval < 120) {
        return;
    }
    lastEval = now;
    let paused = false;
    const wins = workspace.windowList();
    for (let i = 0; i < wins.length; i++) {
        const w = wins[i];
        if (!w || w.minimized || w.deleted) {
            continue;
        }
        if (coversScreen(w)) {
            paused = true;
            break;
        }
    }
    setPaused(paused);
}

const signals = [
    "windowActivated", "windowAdded", "windowRemoved", "windowChanged",
    "windowMinimizedChanged", "windowFullScreenChanged", "windowMaximizedChanged"
];
for (const sig of signals) {
    if (typeof workspace[sig] !== "undefined" && workspace[sig]) {
        workspace[sig].connect(evaluate);
    }
}
evaluate();
