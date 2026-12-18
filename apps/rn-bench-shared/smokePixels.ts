// Android Lite: native view bounds and the middle scanline of each border box,
// all from one window capture. Layout insets come from a separate child view.
import type { SmokeRecorder } from './smokeRunner';

export interface BorderSample {
  x: number;
  y: number;
  width: number;
  height: number;
  leftInset: number;
  rightInset: number;
  pixels: number[];
}

export interface SmokePixels {
  capture(stamp: number, tags: number[]): Promise<{ stamp: number; samples: BorderSample[] }>;
  saveFailure(name: string): Promise<string>;
}

export async function captureScene(
  module: SmokePixels,
  stampTag: number,
  tags: number[],
  color: number,
  nextFrame: () => Promise<void>,
): Promise<BorderSample[]> {
  const start = Date.now();
  while (true) {
    const frame = await module.capture(stampTag, tags);
    // Retry only a stale frame, never an unexpected border.
    if (frame.stamp === color) {
      if (frame.samples.length * 2 !== tags.length) throw new Error('Missing border samples');
      return frame.samples;
    }
    if (Date.now() - start > 2000) throw new Error(`Stale window stamp ${frame.stamp}, expected ${color}`);
    await nextFrame();
  }
}

export const BOX_WIDTH = 120;
export const BOX_HEIGHT = 40;
export const FILL = 0xd0f8ea;

interface Edge {
  width: number;
  color: number;
}

export interface Border {
  left: Edge;
  right: Edge;
}

export const emptyEdge: Edge = { width: 0, color: FILL };

function rgb(color: number): string {
  return '#' + color.toString(16).padStart(6, '0');
}

// A partially covered pixel must be a mixture of the edge and the fill.
// Project onto their RGB segment and allow one channel unit for rounding.
function coverage(pixel: number, edge: number): number {
  if (pixel === FILL) return 0;
  if (pixel === edge) return 1;
  const delta = (color: number) => [16, 8, 0].map((shift) => ((color >> shift) & 255) - ((FILL >> shift) & 255));
  const direction = delta(edge);
  const offset = delta(pixel);
  const dot = (v: number[]) => v.reduce((sum, c, i) => sum + c * direction[i]!, 0);
  const fraction = dot(offset) / dot(direction);
  return fraction > 0 && fraction < 1 && offset.every((c, i) => Math.abs(c - fraction * direction[i]!) <= 1)
    ? fraction : 0;
}

export function checkBorder(
  rec: SmokeRecorder,
  name: string,
  sample: BorderSample,
  expected: Border,
  density: number,
  // Only the uniform-to-multicolor transition uses a stock RN paint reference.
  reference?: BorderSample,
): void {
  const { width, height, pixels } = sample;
  if (width <= 0 || height <= 0 || pixels.length !== width) throw new Error(name + ': incomplete scanline');
  rec.metrics[name + '.xPx'] = sample.x;
  rec.metrics[name + '.yPx'] = sample.y;
  rec.px(name + ' layout width', width / density, BOX_WIDTH);
  rec.px(name + ' layout height', height / density, BOX_HEIGHT);
  rec.equal(name + ' paint fill', rgb(pixels[Math.floor(width / 2)]!), rgb(FILL));
  for (const side of ['left', 'right'] as const) {
    const edge = expected[side];
    const left = side === 'left';
    const inset = left ? sample.leftInset : sample.rightInset;
    rec.px(name + ' layout ' + side, inset / density, edge.width);
    const fromEdge = (row: number[], i: number) => row[left ? i : row.length - 1 - i]!;
    const outer = fromEdge(pixels, 0);
    // A hairline may consist solely of the antialiased pixel. It must still
    // be visible on exactly the expected side, even with a one-pixel tolerance.
    const thin = edge.width > 0 && edge.width * density < 2;
    rec.check(name + ' paint ' + side, thin ? coverage(outer, edge.color) >= 0.25 : outer === edge.color,
      rgb(edge.color), rgb(outer));

    const thickness = (row: number[]) => {
      let n = 0;
      while (n < row.length / 2 && fromEdge(row, n) === edge.color) n++;
      return n + coverage(fromEdge(row, n), edge.color);
    };
    const count = edge.width === 0 ? 0 : thickness(pixels);
    const target = reference && edge.width > 0 ? thickness(reference.pixels) / density : edge.width;
    rec.px(name + ' paint width ' + side, count / density, target);
    let i = Math.ceil(count);
    while (i < Math.floor(width / 2) && fromEdge(pixels, i) === FILL) i++;
    rec.check(
      name + ' paint interior ' + side,
      i === Math.floor(width / 2),
      'fill',
      i < Math.floor(width / 2) ? `${rgb(fromEdge(pixels, i))} at ${i}` : 'fill',
    );
  }
}

export function comparePair(
  rec: SmokeRecorder,
  name: string,
  updated: BorderSample,
  fresh: BorderSample,
  density: number,
): void {
  for (const side of ['left', 'right'] as const) {
    const inset = side === 'left' ? 'leftInset' : 'rightInset';
    rec.px(name + ' layout matches fresh ' + side, updated[inset] / density, fresh[inset] / density);
    const color = (s: BorderSample) => rgb(s.pixels[side === 'left' ? 0 : s.width - 1]!);
    rec.equal(name + ' paint matches fresh ' + side, color(updated), color(fresh));
  }
}
