// What is running and how it went, live: the step it is on ("Step 2 of 4 · Build btop-git"), the
// last line the tools printed, then the result. Inspector, Repositories and Scan share it, so a
// run started on one page shows the same way wherever you look.
import QtQuick
import org.bindaru.app
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import "logic.js" as Logic

ColumnLayout {
    id: status

    property var store
    readonly property bool running: store.progress !== null
    readonly property string stepText: running ? Logic.progressStep(store.progress, store.progressTotal) : ""

    visible: running || store.note !== ""
    spacing: 6

    QQC2.ProgressBar {
        objectName: "run-progress"
        visible: status.running
        indeterminate: true
        Layout.fillWidth: true
    }
    QQC2.Label {
        objectName: "run-step"
        visible: status.stepText !== ""
        textFormat: Text.PlainText
        text: status.stepText
        font.bold: true
        color: Theme.text
        elide: Text.ElideRight
        Layout.fillWidth: true
    }
    UqErrorLine {
        objectName: "run-line"
        text: status.running ? Logic.progressLine(status.store.progress) : status.store.note
        visible: text !== ""
        wrapMode: Text.Wrap
        label.maximumLineCount: status.running ? 2 : 8
        label.elide: Text.ElideRight
        color: status.running ? Theme.textMuted : status.store.noteFailed ? Theme.error : Theme.text
        Layout.fillWidth: true
        copyText: !status.running && status.store.noteFailed ? status.store.note : ""
    }
    QQC2.Button {
        objectName: "failure-open-bindleup"
        visible: !status.running && status.store.noteNeedsUpgrade
        text: "Open bindleUP"
        icon.name: "system-software-update"
        onClicked: status.store.openBindleUp()
    }
}
