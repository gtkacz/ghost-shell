import QtQuick
import GhostKit
import "agents.mjs" as Agents

// The AI chip in the bar: "AI" alone, plus how many sessions wait, boxed in warn while any do. The usage and
// sessions popup under it carries the rest.
Item {
    id: root

    // Design pixels, from the reference mockup's .chip and .st.
    readonly property real chipGapPx: 8
    readonly property real chipPadXPx: 8
    readonly property real chipPadYPx: 3
    readonly property real textPx: 10
    readonly property real popupGapPx: 4
    // Letter spacing in em.
    readonly property real labelTracking: 0.12

    property var usage
    property var sessions
    property bool popupOpen: false

    readonly property int waiting: sessions ? Agents.waitingCount(sessions.sessions) : 0

    implicitWidth: chip.width

    // Always drawn, transparent at rest, so the chip's width does not jump when a session starts waiting.
    Rectangle {
        id: chip

        anchors.verticalCenter: parent.verticalCenter
        width: row.implicitWidth + Theme.d(2 * root.chipPadXPx)
        height: row.implicitHeight + Theme.d(2 * root.chipPadYPx)
        color: "transparent"
        border {
            width: Theme.d(1)
            color: root.waiting > 0 ? Theme.warn : "transparent"
        }

        Row {
            id: row

            anchors.centerIn: parent
            spacing: Theme.d(root.chipGapPx)

            Text {
                text: "AI"
                color: Theme.hi
                font {
                    family: Theme.font
                    pixelSize: Theme.d(root.textPx)
                    letterSpacing: Theme.d(root.textPx) * root.labelTracking
                }
            }

            Text {
                visible: root.waiting > 0
                text: root.waiting
                color: Theme.warn
                font {
                    family: Theme.font
                    pixelSize: Theme.d(root.textPx)
                }
            }
        }
    }

    ClickArea {
        anchors.fill: chip
        onClicked: root.popupOpen = !root.popupOpen
    }

    BarPopup {
        anchorItem: chip
        gap: Theme.d(root.popupGapPx)
        open: root.popupOpen
        catchOutside: true
        onDismissed: root.popupOpen = false
        content: Component {
            AgentsPopup {
                usage: root.usage
                sessions: root.sessions
            }
        }
    }
}
