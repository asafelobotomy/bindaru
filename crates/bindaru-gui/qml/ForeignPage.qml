// Apps from other distributions: open a .deb or .rpm, get the same app for Arch, or run the file
// in one of uQ's containers. Also lists the apps already running in containers.
import QtQuick
import org.bindaru.app
import QtQuick.Controls as QQC2
import QtQuick.Dialogs
import QtQuick.Layouts
import "foreign.js" as Foreign

UqScrollView {
    id: page

    property var store
    readonly property var fs: store.foreign
    readonly property var v: fs.view
    contentWidth: availableWidth
    clip: true

    FileDialog {
        id: picker
        title: "Open a .deb or .rpm package"
        nameFilters: ["Linux packages (*.deb *.rpm)"]
        onAccepted: page.fs.open(String(selectedFile).replace(/^file:\/\//, "").replace(/%20/g, " "))
    }

    ColumnLayout {
        width: page.availableWidth - 32
        x: 16
        spacing: 14

        Item { implicitHeight: 2 }

        Card {
            title: "Apps from other distributions"
            help: "Downloaded a .deb or .rpm? bindaru finds the same app for Arch first. If there is none, it can run the file in a container of its own distribution."
            RowLayout {
                spacing: 8
                QQC2.Button {
                    objectName: "foreign-open"
                    text: "Open a package file…"
                    highlighted: page.v === null
                    enabled: !page.store.busy && !page.fs.reading
                    onClicked: picker.open()
                }
                QQC2.BusyIndicator {
                    visible: page.fs.reading
                    running: visible
                    implicitHeight: 24
                    implicitWidth: 24
                }
                QQC2.Label {
                    visible: page.fs.reading
                    textFormat: Text.PlainText
                    text: "Reading " + page.fs.file.split("/").pop() + "…"
                    color: Theme.textMuted
                }
            }
            UqErrorLine {
                objectName: "foreign-problem"
                visible: page.fs.problem !== ""
                text: page.fs.problem
                Layout.fillWidth: true
            }
            RunStatus {
                store: page.store
                Layout.fillWidth: true
            }
        }

        Card {
            objectName: "foreign-summary"
            visible: page.v !== null
            title: page.v ? page.v.name + " " + page.v.version : ""
            help: page.v ? [page.v.summary, page.v.vendor !== "" ? "from " + page.v.vendor : "", page.v.kind].filter(s => s !== "").join(" · ") : ""
            QQC2.Label {
                objectName: "foreign-headline"
                textFormat: Text.PlainText
                text: page.v ? Foreign.headline(page.v) : ""
                wrapMode: Text.Wrap
                color: Theme.text
                font.bold: true
                Layout.fillWidth: true
            }
            QQC2.Label {
                visible: page.v !== null && page.v.unreachable.length > 0
                textFormat: Text.PlainText
                text: page.v ? "Not checked: " + page.v.unreachable.join("; ") : ""
                wrapMode: Text.Wrap
                color: Theme.warning
                Layout.fillWidth: true
            }
        }

        Card {
            objectName: "foreign-matches"
            visible: page.v !== null && page.v.matches.length > 0
            title: "The same app for Arch"
            help: "Installs like any other package, and bindleUP keeps it up to date. AUR recipes go through bindaru's review first."
            Repeater {
                model: page.v ? page.v.matches : []
                delegate: RowLayout {
                    required property var modelData
                    required property int index
                    spacing: 8
                    Layout.fillWidth: true
                    ColumnLayout {
                        spacing: 2
                        Layout.fillWidth: true
                        RowLayout {
                            spacing: 6
                            QQC2.Label { textFormat: Text.PlainText; text: modelData.name; color: Theme.text; font.bold: true }
                            Chip { text: modelData.label; tone: modelData.verified ? "ok" : "neutral" }
                            Chip { visible: modelData.compared !== ""; text: modelData.compared; tone: modelData.compared === "Same version" ? "ok" : "neutral" }
                            Chip { visible: modelData.risky; text: "Check before installing"; tone: "warn" }
                        }
                        QQC2.Label {
                            textFormat: Text.PlainText
                            text: [modelData.version, modelData.why].filter(s => s !== "").join(" · ")
                            color: Theme.textMuted
                            font.pixelSize: Theme.smallSize * 1.15
                        }
                    }
                    Chip { visible: modelData.installed; text: "Installed"; tone: "ok" }
                    QQC2.Button {
                        objectName: "foreign-install-" + index
                        visible: !modelData.installed
                        text: modelData.source === "aur" ? "Review and install" : "Install"
                        highlighted: index === 0
                        enabled: !page.store.busy
                        onClicked: page.fs.installMatch(modelData)
                    }
                }
            }
        }

        Card {
            objectName: "foreign-box"
            visible: page.v !== null
            title: page.v && page.v.inBox !== "" ? "Installed in a container" : "Run it in a container"
            help: page.v ? (page.v.inBox !== "" ? "This file's app is already installed in uQ's " + page.v.boxLabel + " box. Installing again updates it to this file." : Foreign.boxText(page.v)) : ""
            RowLayout {
                spacing: 8
                QQC2.Button {
                    objectName: "foreign-box-install"
                    visible: page.v !== null && page.v.distrobox
                    text: page.v && page.v.inBox !== "" ? "Install this file again" : "Install in a container"
                    highlighted: page.v !== null && page.v.matches.length === 0
                    enabled: !page.store.busy
                    onClicked: page.fs.installInBox()
                }
                QQC2.Label {
                    visible: page.v !== null && !page.v.distrobox
                    text: "Containers need distrobox and podman."
                    color: Theme.textMuted
                }
                QQC2.Button {
                    objectName: "foreign-get-distrobox"
                    visible: page.v !== null && !page.v.distrobox
                    text: "Install distrobox and podman"
                    enabled: !page.store.busy
                    onClicked: {
                        page.store.go("software", "all");
                        page.store.select("distrobox");
                        page.store.ask("install", { name: "distrobox", names: ["distrobox", "podman"] });
                    }
                }
            }
        }

        Card {
            objectName: "foreign-findings"
            visible: page.v !== null && page.v.findings.length > 0
            title: "What its install scripts do as root"
            help: "From the vendor's own scripts and files. In a container they change only the container; the Arch version above runs none of them."
            Repeater {
                model: page.v ? page.v.findings : []
                delegate: RowLayout {
                    required property var modelData
                    spacing: 8
                    Chip { text: modelData.tone === "danger" ? "Look closely" : "Note"; tone: modelData.tone }
                    QQC2.Label { textFormat: Text.PlainText; text: modelData.text; color: Theme.text; wrapMode: Text.Wrap; Layout.fillWidth: true }
                    QQC2.Label { textFormat: Text.PlainText; text: modelData.where; color: Theme.textMuted; font.pixelSize: Theme.smallSize * 1.15 }
                }
            }
        }

        Card {
            objectName: "foreign-apps"
            title: "Apps in containers"
            help: page.fs.apps.length === 0 ? "None yet." : "Removing the last app of a container removes the container too."
            Repeater {
                model: page.fs.apps
                delegate: RowLayout {
                    required property var modelData
                    spacing: 8
                    Layout.fillWidth: true
                    QQC2.Label { textFormat: Text.PlainText; text: modelData.name; color: Theme.text; font.bold: true }
                    QQC2.Label { textFormat: Text.PlainText; text: modelData.version; color: Theme.textMuted; Layout.fillWidth: true }
                    Chip { text: modelData.box === "uq-fedora" ? "Fedora box" : "Ubuntu box" }
                    QQC2.Button {
                        text: "Remove"
                        enabled: !page.store.busy
                        onClicked: page.fs.removeFromBox(modelData.name)
                    }
                }
            }
        }

        Item { implicitHeight: 8 }
    }
}
