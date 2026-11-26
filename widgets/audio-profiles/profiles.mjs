const PREFIX = 'EQ';
const OFF_TEXT = 'OFF';
const STACKED_MARK = '×';
const TITLE_SEPARATOR = ' · ';

function enabledCount(topic) {
  return topic ? topic.profiles.filter((profile) => profile.enabled).length : 0;
}

export function chipVisible(topic) {
  return Boolean(topic && topic.sink && topic.profiles.length > 0);
}

export function isStacked(topic) {
  return enabledCount(topic) > 1;
}

export function chipText(topic) {
  const on = enabledCount(topic);
  if (on === 0) {
    return `${PREFIX} ${OFF_TEXT}`;
  }
  if (on > 1) {
    return `${PREFIX} ${STACKED_MARK}${on}`;
  }
  return `${PREFIX} ${topic.profiles.find((profile) => profile.enabled).label.toUpperCase()}`;
}

export function title(topic) {
  return topic && topic.sink ? `${PREFIX}${TITLE_SEPARATOR}${topic.sink.description.toUpperCase()}` : PREFIX;
}

export function panelEmpty(topic) {
  return !topic || topic.profiles.length === 0;
}

export function rows(topic) {
  const profiles = topic ? topic.profiles : [];
  return [
    ...profiles.map((profile) => ({ name: profile.name, text: profile.label.toUpperCase(), active: profile.enabled })),
    { name: null, text: OFF_TEXT, active: enabledCount(topic) === 0 },
  ];
}
