// The Settings tab of the Software page: bindaru's own settings. `host` is the page (Page.qml).
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.uq.settings
import "logic.js" as Logic

SettingsTab {
    id: tab

    /// The page (Page.qml): its state and what it does.
    property var host

    title: "Settings"
    iconName: "configure"

    SettingsCard {
        title: "Browsing"
        iconName: "view-list-details"
        Layout.fillWidth: true

        component Choice: SettingRow {
            id: choice
            property string key
            property var names: []
            property var values: []
            settingId: "layout"
            highlight: tab.host.highlight
            Layout.fillWidth: true
            UqComboBox {
                objectName: "set-" + choice.key
                model: choice.names
                currentIndex: choice.values.indexOf(tab.host.setting(choice.key))
                onActivated: i => tab.host.setConfig(choice.key, choice.values[i])
            }
        }
        component Toggle: SwitchRow {
            id: toggle
            property string key
            settingId: "layout"
            highlight: tab.host.highlight
            value: tab.host.setting(toggle.key) === true
            onChosen: v => tab.host.setConfig(toggle.key, v)
            Layout.fillWidth: true
        }

        Choice { label: "Layout"; key: "view"; names: ["List", "Grid", "Compact"]; values: ["list", "grid", "compact"]; iconName: "view-list-icons" }
        Choice { label: "Spacing"; key: "density"; names: ["Comfortable", "Compact"]; values: ["comfortable", "compact"]; iconName: "format-line-spacing-normal" }
        Choice { label: "Sort by"; key: "sort"; names: ["Name", "Size", "Version", "Source", "Popularity"]; values: ["name", "size", "version", "repo", "popularity"]; iconName: "view-sort" }
        Toggle { label: "Sort in descending order"; key: "sort_descending"; iconName: "view-sort-descending" }
        Choice { label: "Group by"; key: "group_by"; names: ["Nothing", "Repository", "Source (repositories or AUR)"]; values: ["none", "repo", "source"]; iconName: "view-group" }
        Choice { label: "Start on"; key: "start_filter"; names: ["Installed software", "Browse the Arch repositories", "Browse the AUR"]; values: ["installed", "repos", "aur"]; iconName: "go-home" }
        Choice { label: "Search in"; key: "search_in"; names: ["Names only", "Names and descriptions"]; values: ["name", "name-description"]; iconName: "edit-find" }
        Toggle { label: "Show the inspector"; key: "show_inspector"; iconName: "view-sidetree" }
        Toggle { label: "Show packages that were only installed as dependencies"; key: "show_dependencies"; iconName: "package-x-generic" }
    }

    SettingsCard {
        title: "Removing software"
        iconName: "edit-delete"
        Layout.fillWidth: true

        SwitchRow {
            settingId: "installed"
            label: "Ask before removing"
            iconName: "dialog-question"
            highlight: tab.host.highlight
            value: tab.host.setting("confirm_removals") === true
            onChosen: v => tab.host.setConfig("confirm_removals", v)
            Layout.fillWidth: true
        }
    }

    SettingsCard {
        title: "The AUR"
        iconName: "security-medium"
        help: "The Arch User Repository is made by users and isn't checked by Arch. bindaru always shows you the recipe before it builds anything from it: there is no setting to skip that."
        Layout.fillWidth: true

        SwitchRow {
            settingId: "aur"
            label: "Use the AUR"
            iconName: "globe"
            highlight: tab.host.highlight
            value: tab.host.setting("aur_enabled") === true
            onChosen: v => tab.host.setConfig("aur_enabled", v)
            Layout.fillWidth: true
        }
        SwitchRow {
            settingId: "aur-risky"
            label: "Show AUR packages with warnings"
            iconName: "dialog-warning"
            highlight: tab.host.highlight
            value: tab.host.setting("aur_show_risky") === true
            onChosen: v => tab.host.setConfig("aur_show_risky", v)
            Layout.fillWidth: true
        }
    }

    Outcome {
        host: tab.host
        noteKey: "config"
        Layout.fillWidth: true
    }
}
