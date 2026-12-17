import React, { createRef, memo } from 'react';
import { NativeModules, PixelRatio, View, type ViewStyle } from 'react-native';
import { nextFrame, type SmokeCase, type SmokeRecorder } from '../../../rn-bench-shared/smokeRunner';
import {
  BOX_HEIGHT,
  BOX_WIDTH,
  captureScene,
  checkBorder,
  comparePair,
  emptyEdge,
  FILL,
  type Border,
  type SmokePixels,
} from '../../../rn-bench-shared/smokePixels';
import type { SmokeContext } from './SmokeStage';

const density = PixelRatio.get();
const hairline = density >= 3 ? 1 / 3 : density >= 2 ? 0.5 : 1;
const inherit: ViewStyle = { direction: 'inherit' };
const blue: ViewStyle = { borderColor: 'blue' };
const red = { width: 4, color: 0xff0000 };
const green = { width: 6, color: 0x008000 };
const yellow = { width: 10, color: 0xffcc00 };

type HostView = React.ComponentRef<typeof View>;

function refs() {
  return { box: createRef<HostView>(), marker: createRef<HostView>() };
}

type Refs = ReturnType<typeof refs>;

// Keep the updated child untouched when only its parent's direction changes.
const Box = memo(function Box({ target, css, inline }: { target: Refs; css?: string; inline?: ViewStyle }) {
  return (
    <View
      ref={target.box}
      collapsable={false}
      className={css}
      style={[{ width: BOX_WIDTH, height: BOX_HEIGHT, backgroundColor: '#d0f8ea' }, inline]}
    >
      <View
        ref={target.marker}
        collapsable={false}
        style={{ height: 6, alignSelf: 'stretch', backgroundColor: '#f59e0b' }}
      />
    </View>
  );
});

interface Row {
  name: string;
  css?: string;
  inline?: ViewStyle;
  expected: Border;
}

function oneSide(width: number, right = false): Border {
  const edge = { width, color: 0x0000ff };
  return right ? { left: emptyEdge, right: edge } : { left: edge, right: emptyEdge };
}

function pixels() {
  const module = NativeModules.SmokePixels as SmokePixels | undefined;
  if (!module) throw new Error('SmokePixels is missing from the Android smoke build');
  return module;
}

async function capture(ctx: SmokeContext, stamp: React.RefObject<HostView | null>, color: number, boxes: Refs[]) {
  const tags = boxes.flatMap(({ box, marker }) => [ctx.tag(box), ctx.tag(marker)]);
  return captureScene(pixels(), ctx.tag(stamp), tags, color, nextFrame);
}

async function saveFailures(ctx: SmokeContext, rec: SmokeRecorder, start: number, scene: string) {
  if (rec.checks.slice(start).some((c) => !c.ok)) {
    const path = await pixels().saveFailure(scene);
    ctx.native.logLine(`[NucSmoke] ${scene} failed frame: ${path}`);
  }
}

export const S7f: SmokeCase<SmokeContext> = {
  id: 'S7f',
  title: 'Android border layout and pixels across inherited direction changes and CSS removal',
  async run(ctx, rec) {
    const stamp = createRef<HostView>();
    const targets = new Map<string, Refs>();
    const previous = new Map<string, number>();
    // Change the inline fallback while the important left side still owns its
    // width and color. Remove it in RTL, then return the same views to LTR.
    for (const [step, rtl] of [false, true, true, true, false].entries()) {
      const scene = `S7f-${step}-${rtl ? 'rtl' : 'ltr'}`;
      const color = 0x224400 + step * 32;
      const fallback = step < 2 ? green : yellow;
      const rows: Row[] = [
        { name: 'left', css: 'smk-left', inline: inherit, expected: oneSide(4) },
        { name: 'start', css: 'smk-start', expected: oneSide(4, rtl) },
        { name: 'left hairline', css: 'border-l-hairline', inline: blue, expected: oneSide(hairline) },
        { name: 'start hairline', css: 'border-s-hairline', inline: blue, expected: oneSide(hairline, rtl) },
        {
          name: 'restore',
          css: step < 3 ? 'smk-force' : undefined,
          inline: { borderWidth: fallback.width, borderColor: step < 2 ? '#008000' : '#ffcc00' },
          expected: { left: step < 3 ? red : fallback, right: fallback },
        },
      ];
      const boxes = rows.flatMap(({ name }) => {
        if (!targets.has(name)) targets.set(name, refs());
        return [targets.get(name)!, refs()];
      });
      await ctx.render(
        <View>
          <View ref={stamp} style={{ width: 12, height: 12, backgroundColor: '#' + color.toString(16) }} />
          {rows.map(({ name, css, inline }, i) => (
            <View key={name} className={rtl ? 'smk-rtl' : 'smk-ltr'} style={{ width: 2 * BOX_WIDTH + 8, flexDirection: 'row', gap: 8 }}>
              <Box target={boxes[2 * i]!} css={css} inline={inline} />
              <Box key={step} target={boxes[2 * i + 1]!} css={css} inline={inline} />
            </View>
          ))}
        </View>,
      );
      const samples = await capture(ctx, stamp, color, boxes);
      const start = rec.checks.length;
      rows.forEach(({ name, expected }, i) => {
        const label = scene + ' ' + name;
        const updated = samples[2 * i]!;
        const fresh = samples[2 * i + 1]!;
        const tag = ctx.tag(boxes[2 * i]!.box);
        if (step > 0) {
          rec.equal(label + ' retained tag', tag, previous.get(name));
          rec.check(label + ' remounted peer', ctx.tag(boxes[2 * i + 1]!.box) !== previous.get(name + ' fresh'));
        }
        previous.set(name, tag);
        previous.set(name + ' fresh', ctx.tag(boxes[2 * i + 1]!.box));
        checkBorder(rec, label + ' updated', updated, expected, density);
        checkBorder(rec, label + ' fresh', fresh, expected, density);
        comparePair(rec, label, updated, fresh, density);
      });
      await saveFailures(ctx, rec, start, scene);
    }
  },
};

// Android RN's rectangular border can paint thicker after changing from one
// color to different side colors. Measure the equivalent inline transition in
// the same frame, independently of the strict CSS layout and direction checks.
export const S7g: SmokeCase<SmokeContext> = {
  id: 'S7g',
  title: 'Android multicolor border thickness compared with an inline RN transition',
  async run(ctx, rec) {
    const stamp = createRef<HostView>();
    const updated = refs();
    const stock = refs();
    let previous: number[] | undefined;
    for (const split of [false, true]) {
      const fresh = refs();
      const scene = split ? 'S7g-split' : 'S7g-uniform';
      const color = split ? 0x773300 : 0x7733ff;
      const inline = split ? { borderWidth: 6, borderColor: '#008000' } : { borderWidth: 10, borderColor: '#ffcc00' };
      const css = split ? 'smk-force' : undefined;
      await ctx.render(
        <View style={{ direction: 'ltr' }}>
          <View ref={stamp} style={{ width: 12, height: 12, backgroundColor: '#' + color.toString(16) }} />
          <View className="smk-rtl" style={{ width: BOX_WIDTH }}>
            <Box target={updated} css={css} inline={inline} />
            <Box key={scene} target={fresh} css={css} inline={inline} />
          </View>
          <Box target={stock} inline={split ? { ...inline, borderLeftWidth: 4, borderLeftColor: 'red' } : inline} />
        </View>,
      );
      const boxes = [updated, fresh, stock];
      const samples = await capture(ctx, stamp, color, boxes);
      const start = rec.checks.length;
      const tags = boxes.map(({ box }) => ctx.tag(box));
      if (previous) {
        rec.equal(scene + ' retained CSS tag', tags[0], previous[0]);
        rec.check(scene + ' remounted peer', tags[1] !== previous[1], 'new tag', tags[1]);
        rec.equal(scene + ' retained RN tag', tags[2], previous[2]);
      }
      previous = tags;
      const expected = split ? { left: red, right: green } : { left: yellow, right: yellow };
      const rn = samples[2]!;
      rec.equal(scene + ' RN left', rn.pixels[0], expected.left.color);
      rec.equal(scene + ' RN right', rn.pixels[rn.width - 1], expected.right.color);
      rec.equal(scene + ' RN fill', rn.pixels[Math.floor(rn.width / 2)], FILL);
      checkBorder(rec, scene + ' updated', samples[0]!, expected, density, split ? rn : undefined);
      checkBorder(rec, scene + ' fresh', samples[1]!, expected, density);
      comparePair(rec, scene, samples[0]!, samples[1]!, density);
      await saveFailures(ctx, rec, start, scene);
    }
  },
};
