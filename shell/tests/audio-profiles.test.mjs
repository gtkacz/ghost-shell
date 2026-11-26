import assert from 'node:assert/strict';
import test from 'node:test';
import { chipText, chipVisible, isStacked, panelEmpty, rows, title } from '../../widgets/audio-profiles/profiles.mjs';

const p = (name, label, enabled) => ({ name, label, enabled });
const sink = { name: 's', description: 'BlackShark V3 Pro PS USB' };
const topic = (...profiles) => ({ sink, profiles });
const t = topic(p('a', 'Music', false), p('b', 'FPS', true));

test('the chip names the active profile in capitals', () => {
  assert.equal(chipText(t), 'EQ FPS');
});

test('no profile on reads EQ OFF', () => {
  assert.equal(chipText(topic(p('a', 'Music', false))), 'EQ OFF');
  assert.equal(isStacked(topic(p('a', 'Music', false))), false);
});

test('two on reads EQ ×2 and is stacked', () => {
  const both = topic(p('a', 'Music', true), p('b', 'FPS', true));
  assert.equal(chipText(both), 'EQ ×2');
  assert.equal(isStacked(both), true);
  assert.equal(isStacked(t), false);
});

test('the chip hides without profiles or without a sink', () => {
  assert.equal(chipVisible(t), true);
  assert.equal(chipVisible({ sink, profiles: [] }), false);
  assert.equal(chipVisible({ sink: null, profiles: [] }), false);
  assert.equal(chipVisible(null), false);
});

test('the panel is empty but shown when the sink has no profiles', () => {
  const empty = { sink, profiles: [] };
  assert.equal(panelEmpty(empty), true);
  assert.equal(panelEmpty(t), false);
  assert.equal(title(empty), 'EQ · BLACKSHARK V3 PRO PS USB');
  assert.equal(title(null), 'EQ');
});

test('rows end with OFF, active when nothing is on', () => {
  assert.deepEqual(rows(t), [
    { name: 'a', text: 'MUSIC', active: false },
    { name: 'b', text: 'FPS', active: true },
    { name: null, text: 'OFF', active: false },
  ]);
  const off = rows(topic(p('a', 'Music', false)));
  assert.equal(off[off.length - 1].active, true);
});

test('rows with two profiles on mark both active and not OFF', () => {
  const both = rows(topic(p('a', 'Music', true), p('b', 'FPS', true)));
  assert.deepEqual(
    both.map((row) => row.active),
    [true, true, false],
  );
});
