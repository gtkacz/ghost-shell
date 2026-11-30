const MAX_MARKS = 4;
const UNMATCHED_PREFIX = 'class:';
const NO_BADGE = Object.freeze({ count: null, progress: null, urgent: false });

// The app a window belongs to, by the plan's order: its desktop file name, an entry's startup class, the lower-cased
// resource class, and last the desktop entries' own guess. Lookups are injected so the order is testable.
// A pinned app goes first: several entries can share one startup class, and the user's pin is the one they meant.
// An exact id still beats a class, since a browser's web apps carry the browser's class but their own desktop file name.
export function matchOrder(window, { hasId, byStartupClass, heuristic, pinned = [] }) {
  const windowId = window.app_id.toLowerCase();
  const windowClass = window.resource_class.toLowerCase();
  const pinnedById = pinned.find(({ id }) => id.toLowerCase() === windowId);
  if (pinnedById) {
    return pinnedById.id;
  }
  if (hasId(window.app_id)) {
    return window.app_id;
  }
  const claimedByClass = pinned.find(({ id, startupClass }) => {
    return id.toLowerCase() === windowClass || (startupClass !== '' && startupClass.toLowerCase() === windowClass);
  });
  if (claimedByClass) {
    return claimedByClass.id;
  }
  const fromStartupClass = byStartupClass(window.resource_class);
  if (fromStartupClass) {
    return fromStartupClass;
  }
  const lowered = window.resource_class.toLowerCase();
  if (hasId(lowered)) {
    return lowered;
  }
  return heuristic(window.resource_class) ?? null;
}

// Pinned apps in config order, then surviving unpinned apps in their previous order, then newcomers.
// Windows keep the feed's most-recently-used order within each app.
export function buildTasks({ pinned, windows, findEntry, previous = [] }) {
  const tasks = [];
  const byApp = new Map();
  const taskOf = (appId, isPinned) => {
    if (!byApp.has(appId)) {
      const task = { appId, pinned: isPinned, windows: [], focused: false };
      byApp.set(appId, task);
      tasks.push(task);
    }
    return byApp.get(appId);
  };
  for (const appId of new Set(pinned)) {
    taskOf(appId, true);
  }
  for (const window of windows) {
    const task = taskOf(findEntry(window) ?? UNMATCHED_PREFIX + window.resource_class, false);
    task.windows.push(window);
    task.focused = task.focused || window.active;
  }
  const surviving = previous
    .filter((task) => !task.pinned)
    .map((task) => byApp.get(task.appId))
    .filter((task) => task && !task.pinned);
  const held = new Set(surviving.map((task) => task.appId));
  return [
    ...tasks.filter((task) => task.pinned),
    ...surviving,
    ...tasks.filter((task) => !task.pinned && !held.has(task.appId)),
  ];
}

export function clickAction(task) {
  if (task.windows.length === 0) {
    return { kind: 'launch' };
  }
  if (task.windows.length > 1) {
    return { kind: 'list' };
  }
  const [only] = task.windows;
  return { kind: only.active ? 'minimize' : 'activate', id: only.id };
}

export function marks(task) {
  return { count: Math.min(task.windows.length, MAX_MARKS), focusedFirst: task.focused };
}

export function badge(entries, appId) {
  const entry = entries?.[appId];
  return entry ? { count: entry.count ?? null, progress: entry.progress ?? null, urgent: entry.urgent === true } : NO_BADGE;
}

// The pinned app a task shortcut asks for, or null past the end of the pins or for a press that names none.
export function pinnedTask(tasks, index) {
  const task = Number.isInteger(index) ? tasks[index] : undefined;
  return task?.pinned ? task : null;
}

// The gap between pinned cells (0 is before the first) nearest a pointer `x` px from the first cell's left edge.
export function pinGap(x, pitch, count) {
  return Math.max(0, Math.min(count, Math.round(x / pitch)));
}

// The `bar.move` arguments that put a dragged pin into `gap`, or null when the gap is on either side of it already.
export function pinDrop(pinnedIds, appId, gap) {
  const from = pinnedIds.indexOf(appId);
  if (from < 0 || gap === from || gap === from + 1) {
    return null;
  }
  return { app: appId, before: pinnedIds[gap] ?? null };
}

const TAB_PX = 128;
const MORE_PX = 32;

// The windows that fit as tabs in the given width, keeping the feed's most-recently-used order. Once any window is
// hidden the "+N" label needs its own room, so a tab gives way to it.
export function tabsFor(windows, availablePx, tabPx = TAB_PX, morePx = MORE_PX) {
  const fitting = Math.max(0, Math.floor(availablePx / tabPx));
  if (windows.length <= fitting) {
    return { shown: windows, hidden: 0 };
  }
  const shownCount = Math.max(0, Math.floor((availablePx - morePx) / tabPx));
  return { shown: windows.slice(0, shownCount), hidden: windows.length - shownCount };
}

export function tabClick(window) {
  return { kind: window.active ? 'minimize' : 'activate', id: window.id };
}

export function pad2(number) {
  return String(number).padStart(2, '0');
}
