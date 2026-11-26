import QtQuick
import GhostKit
import "profiles.mjs" as Profiles

// The EQ chip in the bar: the active profile's name, with the profile list popup under it. Collapses to no width
// while the sink has no profiles.
Item {
    id: root

    // Design pixels, from the AI chip.
    readonly property real chipPadXPx: 8
    readonly property real chipPadYPx: 3
    readonly property real textPx: 10
    readonly property real popupGapPx: 4
    // Letter spacing in em.
    readonly property real labelTracking: 0.12

    property var profiles
    property bool popupOpen: false

    readonly property bool shown: Profiles.chipVisible(profiles)

    implicitWidth: shown ? chip.width : 0
    visible: shown

    // Otherwise the popup would reopen by itself when the curves return.
    onShownChanged: {
        if (!shown) {
            popupOpen = false;
        }
    }

    // Always drawn, transparent at rest, so the chip's width does not jump when profiles stack.
    Rectangle {
        id: chip

        anchors.verticalCenter: parent.verticalCenter
        width: label.implicitWidth + Theme.d(2 * root.chipPadXPx)
        height: label.implicitHeight + Theme.d(2 * root.chipPadYPx)
        color: "transparent"
        border {
            width: Theme.d(1)
            color: Profiles.isStacked(root.profiles) ? Theme.warn : "transparent"
        }

        Text {
            id: label

            anchors.centerIn: parent
            text: Profiles.chipText(root.profiles)
            color: Profiles.isStacked(root.profiles) ? Theme.warn : Theme.hi
            font {
                family: Theme.font
                pixelSize: Theme.d(root.textPx)
                letterSpacing: Theme.d(root.textPx) * root.labelTracking
            }
        }
    }

    ClickArea {
        anchors.fill: chip
        enabled: root.shown
        onClicked: root.popupOpen = !root.popupOpen
    }

    BarPopup {
        anchorItem: chip
        gap: Theme.d(root.popupGapPx)
        open: root.popupOpen && root.shown
        catchOutside: true
        onDismissed: root.popupOpen = false
        content: Component {
            Rectangle {
                // Design pixels.
                readonly property real widthPx: 220
                readonly property real padPx: 10
                readonly property real fillAlpha: 0.98

                implicitWidth: Theme.d(widthPx)
                implicitHeight: list.implicitHeight + Theme.d(2 * padPx)
                color: Qt.alpha(Theme.ground, fillAlpha)
                border {
                    width: Theme.d(1)
                    color: Theme.hair
                }

                ProfilesList {
                    id: list

                    x: Theme.d(padPx)
                    y: Theme.d(padPx)
                    width: parent.width - Theme.d(2 * padPx)
                    profiles: root.profiles
                    onPicked: root.popupOpen = false
                }
            }
        }
    }
}
