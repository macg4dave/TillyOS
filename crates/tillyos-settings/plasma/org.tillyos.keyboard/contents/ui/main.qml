import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as Plasma5Support

PlasmoidItem {
    id: root

    readonly property string program: "/usr/bin/tillyos-settings"
    readonly property string keyboardIconName: "input-keyboard-symbolic"
    readonly property string statusCommand: program + " keyboard status"
    property string pendingCommand: ""
    property string errorText: ""
    property var keyboard: ({})
    readonly property bool available: keyboard.available === "true"
    readonly property bool functionKeys: keyboard["top-row"] === "function"
    readonly property bool capsLock: keyboard["search-key"] === "caps-lock"

    Plasmoid.icon: keyboardIconName
    Plasmoid.status: available ? PlasmaCore.Types.ActiveStatus : PlasmaCore.Types.HiddenStatus
    toolTipMainText: i18n("TillyOS Keyboard")
    toolTipSubText: functionKeys ? i18n("Function keys") : i18n("Media keys")
    preferredRepresentation: compactRepresentation
    // Plasma treats applets with no full representation as inline items.
    // The compact view owns the click target and opens its own small dialog.
    fullRepresentation: Item {}

    function run(command) {
        if (pendingCommand.length)
            return;
        pendingCommand = command;
        commands.connectSource(command);
    }

    function change(command) {
        errorText = "";
        run("/usr/bin/pkexec " + program + " keyboard " + command);
    }

    Plasma5Support.DataSource {
        id: commands
        engine: "executable"

        onNewData: (source, data) => {
            disconnectSource(source);
            root.pendingCommand = "";
            if (source === root.statusCommand) {
                const status = {};
                if (data["exit code"] === 0) {
                    for (const line of data.stdout.split("\n")) {
                        const separator = line.indexOf("=");
                        if (separator > 0)
                            status[line.slice(0, separator)] = line.slice(separator + 1);
                    }
                }
                root.keyboard = status;
            } else {
                if (data["exit code"] !== 0)
                    root.errorText = data.stderr.trim() || i18n("Could not change the keyboard setting.");
                root.run(root.statusCommand);
            }
        }
    }

    Timer {
        interval: 5000
        repeat: true
        running: true
        triggeredOnStart: true
        onTriggered: root.run(root.statusCommand)
    }

    compactRepresentation: MouseArea {
        id: keyboardIcon
        implicitWidth: Kirigami.Units.iconSizes.smallMedium
        implicitHeight: implicitWidth
        Layout.minimumWidth: implicitWidth
        Layout.minimumHeight: implicitHeight
        activeFocusOnTab: true
        hoverEnabled: true
        Accessible.role: Accessible.Button
        Accessible.name: root.toolTipMainText

        function togglePopup() {
            popup.visible = !popup.visible;
            if (popup.visible)
                root.run(root.statusCommand);
        }

        onPressed: {}
        onClicked: togglePopup()
        Keys.onSpacePressed: togglePopup()
        Keys.onReturnPressed: togglePopup()
        Accessible.onPressAction: togglePopup()

        Kirigami.Icon {
            anchors.fill: parent
            source: root.keyboardIconName
            active: keyboardIcon.containsMouse
        }
    }

    PlasmaCore.Dialog {
        id: popup
        objectName: "tillyosKeyboardPopup"
        type: PlasmaCore.Dialog.PopupMenu
        flags: Qt.WindowStaysOnTopHint
        location: Plasmoid.location === PlasmaCore.Types.Floating
            ? PlasmaCore.Types.BottomEdge : Plasmoid.location
        visualParent: root.compactRepresentationItem
        hideOnWindowDeactivate: true

        mainItem: Item {
            implicitWidth: Kirigami.Units.gridUnit * 12
            implicitHeight: switches.implicitHeight + 2 * Kirigami.Units.smallSpacing
            width: implicitWidth
            height: implicitHeight
            Layout.minimumWidth: implicitWidth
            Layout.minimumHeight: implicitHeight
            focus: true
            Keys.onEscapePressed: popup.visible = false

            ColumnLayout {
                id: switches
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents.Switch {
                    Layout.fillWidth: true
                    enabled: root.available && !root.pendingCommand.length
                    text: i18n("Function keys")
                    checked: root.functionKeys
                    onToggled: {
                        const mode = checked ? "function" : "media";
                        checked = Qt.binding(() => root.functionKeys);
                        root.change("top-row " + mode);
                    }
                }
                PlasmaComponents.Switch {
                    Layout.fillWidth: true
                    visible: root.keyboard["search-key"] !== undefined
                    enabled: root.available && !root.pendingCommand.length
                    text: i18n("Search as Caps Lock")
                    checked: root.capsLock
                    onToggled: {
                        const mode = checked ? "caps-lock" : "search";
                        checked = Qt.binding(() => root.capsLock);
                        root.change("search-key " + mode);
                    }
                }
                PlasmaComponents.Label {
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: root.errorText
                    wrapMode: Text.Wrap
                }
            }
        }
    }
}
