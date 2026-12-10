// bindaru's window. The layout is AppView; this wires it to the backend and the theme.
import QtQuick
import org.kde.kirigami as Kirigami
import org.bindaru.app

Kirigami.ApplicationWindow {
    id: win

    width: 1180
    height: 740
    visible: true
    title: "bindaru"
    color: Theme.bg

    Backend { id: backend }

    // `bindaru-gui --remove NAME` from a later start (uQ's app menu "Uninstall…"), passed on by
    // the window that was already open (cpp/app.cpp).
    function requestRemove(name) {
        store.askRemove(String(name));
    }
    // `bindaru-gui --open FILE` from a later start (uQportal's "Install…" on a .deb or .rpm).
    function requestOpen(path) {
        store.foreign.open(String(path));
    }
    // `bindaru-gui --search TEXT` from a later start ("Open in bindaru" links).
    function requestSearch(text) {
        store.openSearch(String(text));
    }
    Store {
        id: store
        backend: backend
        Component.onCompleted: {
            store.load();
            if (backend.startQuery !== "")
                store.openSearch(backend.startQuery);
            if (backend.startRemove !== "")
                store.askRemove(backend.startRemove);
            if (backend.startOpen !== "")
                store.foreign.open(backend.startOpen);
        }
    }
    Binding {
        target: Theme
        property: "tokens"
        value: backend.themeJson !== "" ? JSON.parse(backend.themeJson) : ({ present: false })
    }

    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None
    pageStack.initialPage: Kirigami.Page {
        padding: 0
        Kirigami.ColumnView.fillWidth: true
        AppView {
            anchors.fill: parent
            store: store
        }
    }
}
