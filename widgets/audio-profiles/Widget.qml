import QtQuick
import GhostKit

// The smart-filter EQ profiles of the default sink: the chip in the bar or, with style "panel", a dashboard panel
// such as a tab.
Panel {
    id: root

    readonly property string panelStyle: "panel"

    property var settings

    readonly property bool inBar: settings.style !== panelStyle
    readonly property var profiles: Data.topic("audio.profiles").value

    anchors.fill: parent
    header: !inBar
    framed: !inBar
    padding: inBar ? 0 : Theme.d(paddingPx)
    label: "EQ"
    tagKey: "audio-profiles"
    implicitWidth: inBar ? styled.implicitWidth : 0

    Component {
        id: chip

        ProfilesChip {
            profiles: root.profiles
        }
    }

    Component {
        id: panel

        ProfilesList {
            profiles: root.profiles
        }
    }

    Loader {
        id: styled

        anchors.fill: parent
        sourceComponent: root.inBar ? chip : panel
    }
}
