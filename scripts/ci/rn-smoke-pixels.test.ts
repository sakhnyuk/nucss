import { expect, test } from 'bun:test';
import { SmokeRecorder } from '../../apps/rn-bench-shared/smokeRunner';
import { captureScene, checkBorder, comparePair, emptyEdge, FILL, type BorderSample } from '../../apps/rn-bench-shared/smokePixels';

const blue = 0x0000ff;
const expected = { left: { width: 4, color: blue }, right: emptyEdge };
const density = 2.625;

function sample(left = 11, right = 0): BorderSample {
  const width = Math.round(120 * density);
  const pixels = new Array<number>(width).fill(FILL).fill(blue, 0, left).fill(blue, width - right);
  return { x: 13, y: 91, width, height: 105, leftInset: 10, rightInset: 0, pixels };
}

test('fractional density and independently rounded bounds stay within one device pixel', () => {
  const rec = new SmokeRecorder(density);
  checkBorder(rec, 'updated', sample(), expected, density);
  comparePair(rec, 'pair', sample(), sample(10), density);
  expect(rec.failed).toBe(false);
});

test('wrong color or direction fails paint with the same correct layout', () => {
  const red = sample();
  red.pixels.fill(0xff0000, 0, 11);
  for (const wrong of [red, sample(0, 11), sample(11, 11), sample(0)]) {
    const rec = new SmokeRecorder(density);
    checkBorder(rec, 'updated', wrong, expected, density);
    expect(rec.checks.filter((c) => !c.ok && c.name.includes('layout'))).toEqual([]);
    expect(rec.checks.some((c) => !c.ok && c.name.includes('paint'))).toBe(true);
  }
});

test('a missing or reversed hairline is a failure even at one pixel', () => {
  for (const [left, right] of [[0, 0], [0, 1], [1, 0]] as const) {
    const rec = new SmokeRecorder(density);
    checkBorder(rec, 'hairline', { ...sample(left, right), leftInset: 1 }, {
      left: { color: blue, width: 0.5 }, right: emptyEdge,
    }, density);
    expect(rec.failed).toBe(left === 0);
  }
});

test('a layout mismatch fails even when both colors are right', () => {
  const rec = new SmokeRecorder(density);
  checkBorder(rec, 'updated', { ...sample(), leftInset: 0 }, expected, density);
  expect(rec.checks.filter((c) => !c.ok).map((c) => c.name)).toEqual(['updated layout left']);
});

test('only a matching RN reference permits extra paint thickness', () => {
  for (const [reference, pass] of [[undefined, false], [sample(17), false], [sample(22), true]] as const) {
    const rec = new SmokeRecorder(density);
    checkBorder(rec, 'updated', sample(22), expected, density, reference);
    expect(!rec.failed).toBe(pass);
  }
});

test('an incomplete scanline fails instead of comparing a partial view', () => {
  const rec = new SmokeRecorder(density);
  expect(() => checkBorder(rec, 'missing', { ...sample(), pixels: [] }, expected, density)).toThrow('incomplete');
});

test('capture ignores stale scenes but returns a wrong border from the current one immediately', async () => {
  let count = 0;
  const wrong = sample(0, 11);
  const module = {
    async capture() {
      count++;
      return count === 1 ? { stamp: 1, samples: [sample()] } : { stamp: 2, samples: [wrong] };
    },
    async saveFailure() { return ''; },
  };
  const result = await captureScene(module, 1, [2, 3], 2, async () => {});
  expect(result).toEqual([wrong]);
  expect(count).toBe(2);
  await expect(captureScene(module, 1, [2, 3, 4, 5], 2, async () => {})).rejects.toThrow('Missing border samples');
});

test('the inner pixel may blend edge and fill but cannot introduce a different color', () => {
  for (const [color, valid] of [[FILL, true], [0x687cf4, true], [0x687cf5, true], [0xff0000, false]] as const) {
    const row = sample(11);
    row.pixels[11] = color;
    const rec = new SmokeRecorder(density);
    checkBorder(rec, 'inner', row, expected, density);
    expect(!rec.failed).toBe(valid);
  }
});

test('a single blended pixel can paint a hairline, an unrelated color cannot', () => {
  for (const [color, valid] of [[0x687cf5, true], [FILL, false], [0xff0000, false]] as const) {
    const row = sample(1);
    row.pixels[0] = color;
    row.leftInset = 1;
    const rec = new SmokeRecorder(density);
    checkBorder(rec, 'hairline', row, { left: { width: 0.5, color: blue }, right: emptyEdge }, density);
    expect(!rec.failed).toBe(valid);
  }
});
