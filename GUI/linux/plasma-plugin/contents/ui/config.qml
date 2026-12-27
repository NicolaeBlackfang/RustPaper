/*
    SPDX-FileCopyrightText: 2026 Sajid Asim
    SPDX-License-Identifier: GPL-3.0-only
*/
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import QtQuick.Dialogs
import org.kde.kcmutils as KCM
import org.kde.kirigami as Kirigami

KCM.SimpleKCM {
    id: root

    property string cfg_Video
    property string cfg_VideoDefault
    property int cfg_FillMode
    property int cfg_FillModeDefault
    property bool cfg_Mute
    property bool cfg_MuteDefault
    property real cfg_PlaybackRate
    property real cfg_PlaybackRateDefault

    Kirigami.FormLayout {
        RowLayout {
            Kirigami.FormData.label: i18n("Video file:")
            QQC2.TextField {
                id: pathField
                Layout.fillWidth: true
                text: root.cfg_Video || ""
                placeholderText: i18n("/path/to/video.mp4")
                onTextEdited: root.cfg_Video = text
            }
            QQC2.Button {
                icon.name: "document-open"
                text: i18n("Browse…")
                onClicked: fileDialog.open()
            }
        }

        QQC2.ComboBox {
            Kirigami.FormData.label: i18n("Fill mode:")
            textRole: "label"
            valueRole: "value"
            model: [
                { label: i18n("Stretch"), value: 0 },
                { label: i18n("Keep aspect ratio"), value: 1 },
                { label: i18n("Crop (fill)"), value: 2 },
                { label: i18n("Pad"), value: 6 }
            ]
            Component.onCompleted: {
                for (var i = 0; i < model.length; i++) {
                    if (model[i].value === root.cfg_FillMode) { currentIndex = i; break; }
                }
            }
            onActivated: root.cfg_FillMode = currentValue
        }

        QQC2.CheckBox {
            Kirigami.FormData.label: i18n("Audio:")
            text: i18n("Mute")
            checked: root.cfg_Mute
            onToggled: root.cfg_Mute = checked
        }

        QQC2.SpinBox {
            Kirigami.FormData.label: i18n("Speed (%):")
            from: 10
            to: 400
            stepSize: 10
            value: Math.round((root.cfg_PlaybackRate || 1.0) * 100)
            onValueModified: root.cfg_PlaybackRate = value / 100.0
        }
    }

    FileDialog {
        id: fileDialog
        title: i18n("Select video")
        nameFilters: ["Video files (*.mp4 *.mkv *.webm *.mov *.avi *.m4v)", "All files (*)"]
        onAccepted: {
            var p = selectedFile.toString();
            if (p.startsWith("file://")) p = p.substring(7);
            root.cfg_Video = p;
            pathField.text = p;
        }
    }
}
