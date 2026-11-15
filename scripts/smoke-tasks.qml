import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import GhostKit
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

        Item {
            y: 200
            width: 500
            height: 32

            TasksWidget.Widget {
                id: tasks

                settings: ({ style: "icons" })
            }
        }

        function taskWindow(id, app, active) {
            return { id: id, app_id: app, resource_class: app, caption: id, active: active, minimized: false };
        }

        function taskOrder() {
            return tasks.appIds.join(",");
        }

        function checkTaskOrder() {
            const topic = Data.topic("windows").dataControl;
            topic.value = { windows: [taskWindow("1", "afk-a", false), taskWindow("2", "afk-b", false)] };
            input.wait(30);
            check(taskOrder() === "class:afk-a,class:afk-b", "initial task order: " + taskOrder());
            topic.value = { windows: [taskWindow("2", "afk-b", true), taskWindow("1", "afk-a", false)] };
            input.wait(30);
            check(taskOrder() === "class:afk-a,class:afk-b", "focusing an app moved it: " + taskOrder());
            check(tasks.byApp["class:afk-b"].focused, "the focused mark stopped updating");
            topic.value = { windows: [taskWindow("3", "afk-c", true), taskWindow("2", "afk-b", false), taskWindow("1", "afk-a", false)] };
            input.wait(30);
            check(taskOrder() === "class:afk-a,class:afk-b,class:afk-c", "a new app moved the survivors: " + taskOrder());
            topic.value = { windows: [taskWindow("3", "afk-c", true), taskWindow("1", "afk-a", false)] };
            input.wait(30);
            check(taskOrder() === "class:afk-a,class:afk-c", "closing an app moved the survivors: " + taskOrder());
            const entry = DesktopEntries.byId("afk-match");
            check(entry !== null, "no desktop entry available for the matching regression");
            const original = desktopFile.text();
            try {
                desktopFile.setText(original.replace("afk-original", "afk-a"));
                for (let attempt = 0; attempt < 40 && !tasks.byApp["afk-match"]; attempt++) {
                    input.wait(50);
                }
                check(DesktopEntries.byId("afk-match").startupClass === "afk-a", "desktop-entry watcher did not read the fixture update");
                check(tasks.byApp["afk-match"] !== undefined, "a desktop-entry update did not rematch the unchanged windows: " + taskOrder() + " map=" + tasks.startupClasses.get("afk-a"));
            } finally {
                desktopFile.setText(original);
            }
            console.info("tasks: PASS stable app order");
        }

        FileView {
            id: desktopFile

            path: Quickshell.env("XDG_DATA_HOME") + "/applications/afk-match.desktop"
            blockLoading: true
            blockWrites: true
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
                    window.checkTaskOrder();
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
