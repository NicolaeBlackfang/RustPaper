/*
    SPDX-FileCopyrightText: 2026 Sajid Asim
    SPDX-License-Identifier: GPL-3.0-only

    KDE Plasma 6 wallpaper plugin that plays a video as the real desktop
    background. Desktop icons and the desktop context menu work normally.
    Requires QtMultimedia (ffmpeg backend).
*/
import QtQuick
import QtMultimedia
import org.kde.plasma.plasmoid

WallpaperItem {
    id: root

    function toUrl(p) {
        if (!p || p.length === 0) return "";
        p = String(p);
        if (p.indexOf("://") !== -1) return p;
        var parts = p.split("/");
        for (var i = 0; i < parts.length; i++) parts[i] = encodeURIComponent(parts[i]);
        return "file://" + parts.join("/");
    }

    Rectangle {
        anchors.fill: parent
        color: "black"
    }

    Video {
        id: video
        anchors.fill: parent
        source: root.toUrl(root.configuration.Video || "")
        muted: root.configuration.Mute !== false
        volume: root.configuration.Mute !== false ? 0.0 : 1.0
        loops: MediaPlayer.Infinite
        fillMode: {
            var m = Number(root.configuration.FillMode);
            if (m === 0) return VideoOutput.Stretch;
            if (m === 1) return VideoOutput.PreserveAspectFit;
            if (m === 6) return VideoOutput.PreserveAspectFit;
            return VideoOutput.PreserveAspectCrop; // 2 = crop/fill (default)
        }
        playbackRate: (root.configuration.PlaybackRate > 0) ? root.configuration.PlaybackRate : 1.0
        autoPlay: true
        onErrorOccurred: function(error, errorString) {
            console.warn("RustPaper wallpaper error:", error, errorString);
        }
    }

    // Re-apply when config changes (e.g. user picks a new video from GUI).
    Connections {
        target: root.configuration
        function onVideoChanged() {
            video.source = root.toUrl(root.configuration.Video || "");
            if (root.configuration.Paused !== true) video.play();
        }
        function onMuteChanged() { video.muted = root.configuration.Mute !== false; video.volume = video.muted ? 0.0 : 1.0; }
        // Set by the RustPaper KWin policy watcher while a fullscreen/covering
        // window hides the desktop; keeps the last frame with no decoding CPU.
        function onPausedChanged() {
            if (root.configuration.Paused === true) video.pause();
            else video.play();
        }
    }

    Component.onCompleted: {
        if (root.configuration.Paused === true) video.pause();
    }
}
