// A page of a StackLayout that is built the first time it is shown, so opening the window doesn't
// wait for pages nobody has looked at yet. It stays once built.
import QtQuick
import QtQuick.Layouts

Loader {
    id: page
    default property alias content: page.sourceComponent
    readonly property bool shown: StackLayout.isCurrentItem

    active: false
    onShownChanged: if (shown) active = true
}
