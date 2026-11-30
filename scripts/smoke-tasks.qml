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

        function findObject(object, predicate, visited) {
            const seen = visited || new Set();
            if (!object || seen.has(object)) {
                return null;
            }
            seen.add(object);
            if (predicate(object)) {
                return object;
            }
            const children = Array.from(object.data || []).concat(Array.from(object.children || []));
            if (object.item) {
                children.push(object.item);
            }
            if (object.contentItem) {
                children.push(object.contentItem);
            }
            for (const child of children) {
                const found = findObject(child, predicate, seen);
                if (found) {
                    return found;
                }
            }
            return null;
        }

        property string popupPicked: ""

        function checkPopup(open, newcomer) {
            popupPicked = "";
            open();
            input.wait(400);
            const list = findObject(tasks, object => object.appName !== undefined && object.picked !== undefined);
            check(list !== null, "the real task popup did not open");
            list.picked.connect(id => window.popupPicked = id);
            const selected = list.windows[0].id;
            const x = list.width / 2;
            const y = list.padYPx + list.rowHeightPx * 1.5;
            input.mouseMove(list, x, y);
            input.mousePress(list, x, y);
            const topic = Data.topic("windows").dataControl;
            for (let frame = 0; frame < 20; frame++) {
                if (newcomer && frame === 10) {
                    topic.value = { windows: topic.value.windows.concat([taskWindow("5", "afk-c", false)]) };
                }
                topic.value = { windows: topic.value.windows.map(record => Object.assign({}, record, { caption: "Updated caption " + frame })) };
                input.wait(20);
            }
            check(list !== null && findObject(tasks, object => object === list) !== null, "a new app destroyed the existing task popup");
            input.mouseRelease(list, x, y);
            check(popupPicked === selected, "the real popup lost its selected window: " + popupPicked);
            input.wait(30);
        }

        function checkPopupConsumers() {
            Data.topic("windows").dataControl.value = { windows: [
                taskWindow("1", "afk-a", false), taskWindow("2", "afk-a", false),
                taskWindow("3", "afk-b", false), taskWindow("4", "afk-b", false)
            ] };
            input.wait(30);
            const slot = findObject(tasks, object => object.closeLists !== undefined && object.task?.appId === "class:afk-a");
            check(slot !== null, "the grouped task cell is missing: " + taskOrder());
            const area = findObject(slot, object => object.acceptedButtons !== undefined);
            checkPopup(() => input.mouseMove(area, area.width / 2, area.height / 2), true);
            checkPopup(() => input.mouseClick(area, area.width / 2, area.height / 2));
            tasks.settings = { style: "tabs" };
            tasks.parent.width = 200;
            input.wait(30);
            const more = textItems(tasks).find(item => String(item.text).startsWith("+"));
            check(more !== undefined, "the tabs overflow control is missing");
            checkPopup(() => input.mouseClick(more, more.width / 2, more.height / 2));
            const tab = findObject(tasks, object => object.modelData?.id === "1" && object.task !== undefined);
            check(tab !== null, "the first task tab is missing");
            const tabArea = findObject(tab, object => object.acceptedButtons !== undefined);
            input.mousePress(tabArea, tabArea.width / 2, tabArea.height / 2);
            const topic = Data.topic("windows").dataControl;
            topic.value = { windows: topic.value.windows.map(record => Object.assign({}, record, { caption: "Caption during tab press" })) };
            input.wait(30);
            check(findObject(tasks, object => object === tab) !== null, "a caption update destroyed a pressed task tab");
            check(tabArea.pressed, "a caption update cancelled the task tab press");
            input.mouseRelease(tabArea, tabArea.width / 2, tabArea.height / 2);
            tasks.settings = { style: "icons" };
            tasks.parent.width = 500;
            topic.value = { windows: [taskWindow("known", "afk-match", false)] };
            input.wait(30);
            const knownSlot = findObject(tasks, object => object.closeLists !== undefined && object.task?.appId === "afk-match");
            check(knownSlot !== null, "the known app cell is missing");
            const knownArea = findObject(knownSlot, object => object.acceptedButtons !== undefined);
            input.mouseClick(knownArea, knownArea.width / 2, knownArea.height / 2, Qt.RightButton);
            input.wait(100);
            const menu = findObject(tasks, object => object.menuFont !== undefined && object.items !== undefined);
            check(menu !== null, "the app context menu did not open");
            popupPicked = "";
            menu.picked.connect(item => window.popupPicked = item.kind);
            const closeIndex = menu.items.findIndex(item => item.kind === "close");
            const menuX = menu.width / 2;
            const menuY = menu.padYPx + menu.rowHeightPx * (closeIndex + 0.5);
            input.mousePress(menu, menuX, menuY);
            for (let frame = 0; frame < 20; frame++) {
                topic.value = { windows: [Object.assign({}, topic.value.windows[0], { caption: "Menu caption " + frame })] };
                input.wait(20);
            }
            input.mouseRelease(menu, menuX, menuY);
            check(popupPicked === "close", "animated captions cancelled the context menu action");
            console.info("tasks: PASS popup consumers");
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
                for (let attempt = 0; attempt < 40 && !tasks.byApp["class:afk-a"]; attempt++) {
                    input.wait(50);
                }
            }
            console.info("tasks: PASS stable app order");
        }

        // The real widget takes its pins from ghostd's config, which this smoke has no way to send, so the icons get a
        // stand-in host with three pins.
        Item {
            y: 260
            width: 500
            height: 32

            TasksWidget.IconTasks {
                id: pinIcons

                height: parent.height
                host: QtObject {
                    id: pinHost

                    readonly property var tasks: ["pin-a", "pin-b", "pin-c"].map(id => ({ appId: id, pinned: true, windows: [], focused: false }))
                    readonly property var appIds: pinHost.tasks.map(task => task.appId)
                    readonly property var byApp: pinHost.tasks.reduce((byId, task) => { byId[task.appId] = task; return byId; }, {})
                    readonly property var launcherEntries: null
                    property var moved: null
                    property string performed: ""

                    signal listRequested(string appId)

                    function entryOf(appId) { return null; }
                    function iconOf(task) { return "application-x-executable"; }
                    function nameOf(task) { return task.appId; }
                    function launch(task) { pinHost.performed = "launch"; }
                    function perform(task, action) { pinHost.performed = action.kind; }
                    function movePin(drop) { pinHost.moved = drop; }
                }
            }
        }

        function checkPinDrag() {
            const host = pinIcons.host;
            const slot = findObject(pinIcons, object => object.closeLists !== undefined && object.task?.appId === "pin-a");
            check(slot !== null, "the first pin's cell is missing");
            const area = findObject(slot, object => object.acceptedButtons !== undefined);
            const x = area.width / 2;
            const y = area.height / 2;
            // In front of the third pin is one and a half cells right of the first cell's middle.
            const dropX = x + pinIcons.pitch * 1.5;
            input.mousePress(area, x, y);
            for (let step = 1; step <= 10; step++) {
                input.mouseMove(area, x + (dropX - x) * step / 10, y, -1, Qt.LeftButton);
            }
            const marker = findObject(pinIcons, object => object.color !== undefined && object.visible && object.width === Theme.d(pinIcons.dropMarkWidthPx));
            check(marker !== null, "no insertion mark while dragging");
            input.mouseRelease(area, dropX, y);
            check(JSON.stringify(host.moved) === JSON.stringify({ app: "pin-a", before: "pin-c" }), "the drop asked for the wrong move: " + JSON.stringify(host.moved));
            check(host.performed === "", "the release that ended a drag also clicked: " + host.performed);
            check(pinIcons.draggedApp === "" && !marker.visible, "the release left the drag running");
            host.moved = null;
            // A drag that ends back over its own cell moves nothing, and must not count as a click either.
            const nudgeX = x + Qt.styleHints.startDragDistance + 2;
            input.mousePress(area, x, y);
            input.mouseMove(area, nudgeX, y, -1, Qt.LeftButton);
            input.mouseRelease(area, nudgeX, y);
            check(host.moved === null && host.performed === "", "a drag within its own cell acted: " + host.performed);
            input.mouseClick(area, x, y);
            check(host.moved === null && host.performed === "launch", "a plain click on a pin stopped launching it");
            console.info("tasks: PASS pin drag");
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
                    window.checkPopupConsumers();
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
                    window.checkPinDrag();
                    Qt.exit(0);
                } catch (error) {
                    console.error("tasks: FAIL " + error);
                    Qt.exit(1);
                }
            }
        }
    }
}
