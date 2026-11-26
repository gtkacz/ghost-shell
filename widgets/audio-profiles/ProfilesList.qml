import QtQuick
import GhostKit
import "profiles.mjs" as Profiles

// The sink's title, then one row per EQ profile and a closing OFF row; a click turns that profile on, OFF turns
// them all off. A sink without profiles shows only the title and a notice.
Column {
    id: root

    // Design pixels.
    readonly property real textPx: 10
    readonly property real rowGapPx: 4
    readonly property real cellGapPx: 8
    // Letter spacing in em.
    readonly property real tracking: 0.08
    readonly property string activeMark: "▸"
    readonly property string activeText: "ACTIVE"
    readonly property string emptyText: "NO EQ PROFILES"

    property var profiles

    signal picked

    spacing: Theme.d(rowGapPx)

    component Line: Text {
        color: Theme.dim
        font {
            family: Theme.font
            pixelSize: Theme.d(root.textPx)
            letterSpacing: Theme.d(root.textPx) * root.tracking
        }
    }

    Line {
        text: Profiles.title(root.profiles)
        color: Theme.hi
    }

    Line {
        visible: Profiles.panelEmpty(root.profiles)
        text: root.emptyText
    }

    Repeater {
        model: Profiles.panelEmpty(root.profiles) ? [] : Profiles.rows(root.profiles)

        Item {
            id: row

            required property var modelData

            width: root.width
            height: line.implicitHeight

            Row {
                id: line

                spacing: Theme.d(root.cellGapPx)

                Line {
                    text: row.modelData.active ? root.activeMark : ""
                    color: Theme.hi
                    width: Theme.d(root.textPx)
                }

                Line {
                    text: row.modelData.text
                    color: row.modelData.active ? Theme.hi : Theme.text
                }

                Line {
                    visible: row.modelData.active
                    text: root.activeText
                }
            }

            ClickArea {
                anchors.fill: parent
                onClicked: {
                    Data.call("audio.profile_set", {
                        name: row.modelData.name
                    });
                    root.picked();
                }
            }
        }
    }
}
