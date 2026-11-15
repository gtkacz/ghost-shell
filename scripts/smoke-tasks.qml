import QtQuick
import QtTest
import Quickshell
import "tasks" as TasksWidget

ShellRoot {
    PanelWindow {
        id: window

        implicitWidth: 640
        implicitHeight: 480
        visible: true
        anchors {
            top: true
            left: true
        }
        exclusionMode: ExclusionMode.Ignore

        TasksWidget.TitleList {
            id: titles

            appName: "Ghostty"
            width: implicitWidth
            height: implicitHeight
            windows: [
                { id: "a", caption: "Animated title", active: false },
                { id: "b", caption: "Second window", active: true }
            ]
            property string pickedId: ""
            onPicked: id => pickedId = id
        }

        TestCase {
            id: input

            when: false
        }

        function check(condition, message) {
            if (!condition) {
                throw new Error(message);
            }
        }

        function textItems(item) {
            let found = item.text !== undefined ? [item] : [];
            for (const child of item.children) {
                found = found.concat(textItems(child));
            }
            return found;
        }

        function clickDuringUpdates(row, id) {
            titles.pickedId = "";
            const x = titles.width / 2;
            const y = titles.padYPx + titles.rowHeightPx * (row + 1.5);
            input.mousePress(titles, x, y);
            for (let frame = 0; frame < 30; frame++) {
                titles.windows = [
                    { id: "a", caption: frame % 2 ? "Animated title ..." : "Animated title", active: false },
                    { id: "b", caption: "Second window", active: true }
                ];
                input.wait(15);
            }
            input.mouseRelease(titles, x, y);
            check(titles.pickedId === id, "title updates lost the mouse press for " + id);
            check(textItems(titles).some(item => item.text === "Animated title ..."), "the animated title stopped updating");
        }

        Timer {
            interval: 200
            running: true
            onTriggered: {
                try {
                    window.clickDuringUpdates(0, "a");
                    window.clickDuringUpdates(1, "b");
                    titles.windows = [ { id: "c", caption: "<b>New window</b>", active: false } ];
                    input.wait(30);
                    titles.pickedId = "";
                    input.mouseClick(titles, titles.width / 2, titles.padYPx + titles.rowHeightPx * 1.5);
                    window.check(titles.pickedId === "c", "a new window did not replace the closed ones");
                    window.check(window.textItems(titles).some(item => item.text === "<b>New window</b>" && item.textFormat === Text.PlainText), "a caption was interpreted as markup");
                    titles.windows = [];
                    input.wait(30);
                    window.check(window.textItems(titles).some(item => item.text.includes("NOT RUNNING")), "the empty app state disappeared");
                    console.info("tasks: PASS animated title click");
                    Qt.exit(0);
                } catch (error) {
                    console.error("tasks: FAIL " + error);
                    Qt.exit(1);
                }
            }
        }
    }
}
