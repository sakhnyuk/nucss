// The runtime smoke of @nucss/rn-lite on React Native Fabric: Tailwind on stock components, the
// color scheme, custom properties, states that come from props or from a touch, and a transition.
// Layout is Yoga's alone, so the Taffy counters stay at zero.
import React, { createRef, useEffect, type RefObject } from 'react';
import { Platform, Pressable, View } from 'react-native';
import { getCSSVariable, setColorScheme, useCSSVariable, type TransitionEvent } from '@nucss/rn-lite';
import { waitUntil, type SmokeCase, type SmokeRecorder } from '../../../rn-bench-shared/smokeRunner';
import type { SmokeMetricsSums } from '../../../rn-bench-shared/smokeTypes';
import { S7f, S7g } from './borders';
import type { SmokeContext } from './SmokeStage';

type Case = SmokeCase<SmokeContext>;
type AnyRef = RefObject<any>;

function yogaOnly(rec: SmokeRecorder, label: string, sums: SmokeMetricsSums): void {
  rec.equal(`${label}: metrics ring kept every commit`, sums.ringOverflow, 0);
  rec.equal(`${label}: Taffy measure calls`, sums.measureCalls, 0);
  rec.equal(`${label}: Taffy layout calls`, sums.layoutCalls, 0);
  rec.equal(`${label}: foreign leaf probes`, sums.foreignLeafProbes, 0);
  rec.equal(`${label}: props clones on the fast path`, sums.fastPathCloned, sums.propsCloned);
}

// ---------------------------------------------------------------------------------------------
// S7a: Tailwind utilities lay out stock views, and a batch of styled views is styled in its first commit.

function S7aTree(props: { ctx: SmokeContext; padded: AnyRef; n: number; dots: Map<number, any> }) {
  const { ctx } = props;
  const dots = [];
  for (let i = 0; i < props.n; i++) {
    dots.push(
      <View
        key={i}
        className="w-1 h-1 bg-sky-500"
        ref={(r) => {
          if (r) props.dots.set(i, r);
          else props.dots.delete(i);
        }}
      />,
    );
  }
  return (
    <View>
      <View className="flex flex-row gap-2 w-[300px]" onLayout={ctx.onLayout('row')}>
        <View className="flex-1 h-5 bg-red-500" onLayout={ctx.onLayout('a')} />
        <View className="w-[60px] h-5 bg-green-500" onLayout={ctx.onLayout('b')} />
        <View className="flex-1 h-5 bg-blue-500" onLayout={ctx.onLayout('c')} />
      </View>
      <View ref={props.padded} className="p-2 w-[300px] bg-slate-200">
        <View className="h-5 bg-amber-500" onLayout={ctx.onLayout('inner')} />
      </View>
      <View className="flex-row flex-wrap w-[300px]">{dots}</View>
    </View>
  );
}

const S7a: Case = {
  id: 'S7a',
  title: 'Tailwind utilities on stock views, styled in their first commit',
  async run(ctx, rec) {
    const padded = createRef<any>();
    const dots = new Map<number, any>();
    const n = 100;
    const mount = await ctx.window(async () => {
      await ctx.render(<S7aTree ctx={ctx} padded={padded} n={n} dots={dots} />);
      const row = await ctx.frame('row');
      rec.px('row width', row.width, 300);
      rec.px('row height (h-5)', row.height, 20);
      const a = await ctx.frame('a');
      const b = await ctx.frame('b');
      const c = await ctx.frame('c');
      rec.px('flex-1 width: (300 - 60 - 2 * 8) / 2', a.width, 112);
      rec.px('fixed child x (gap-2)', b.x, 120);
      rec.px('fixed child width', b.width, 60);
      rec.px('last child x', c.x, 188);
      rec.px('last child width', c.width, 112);
      const inner = await ctx.frame('inner');
      rec.px('p-2: inner x', inner.x, 8);
      rec.px('p-2: inner y', inner.y, 8);
      rec.px('p-2: inner width', inner.width, 284);
    });
    yogaOnly(rec, 'mount', mount);
    rec.atMost('mount: pending-metadata sweep iterations', mount.pendingMetaSweepIterations, 2 * (n + 10));
    rec.recordSums('mount', mount);

    rec.equal('lite has no CssView', ctx.inspect(padded).cssView, null);
    rec.equal('p-2 background on screen', (await ctx.probe(padded)).backgroundColor, '#e2e8f0ff');
    rec.equal('views with a ref', dots.size, n);
    let lateStyled = 0;
    for (const ref of dots.values()) {
      const info = ctx.inspect(ref);
      if (!(info.firstStyledCommit > 0 && info.firstStyledCommit === info.firstSeenCommit)) lateStyled++;
    }
    rec.equal(`views styled in their first commit (of ${n})`, n - lateStyled, n);
  },
};

// ---------------------------------------------------------------------------------------------
// S7b: the color scheme reaches dark: utilities, prefers-color-scheme, and useCSSVariable.

function ToneReader(props: { onValue: (v: unknown) => void }) {
  const value = useCSSVariable('--smk-tone');
  useEffect(() => props.onValue(value), [props, value]);
  return null;
}

const S7b: Case = {
  id: 'S7b',
  title: 'Color scheme: dark: utilities, prefers-color-scheme, useCSSVariable',
  async run(ctx, rec) {
    const box = createRef<any>();
    let tone: unknown;
    const onTone = (v: unknown) => {
      tone = v;
    };
    setColorScheme('light');
    await ctx.render(
      <View>
        <View ref={box} className="w-10 h-5 bg-white dark:bg-black" />
        <ToneReader onValue={onTone} />
      </View>,
    );
    await waitUntil('the light tone', () => tone !== undefined);
    rec.equal('light: --smk-tone', tone, '#ffffffff');
    rec.equal('light: getCSSVariable', getCSSVariable('--smk-tone'), '#ffffffff');
    rec.equal('light: background on screen', (await ctx.probe(box)).backgroundColor, '#ffffffff');

    const scheme = await ctx.window(async () => {
      setColorScheme('dark');
      await waitUntil('the dark tone', () => tone === '#000000ff').catch(() => undefined);
      await ctx.flush();
    });
    rec.equal('dark: --smk-tone', tone, '#000000ff');
    rec.equal('dark: background on screen', (await ctx.probe(box)).backgroundColor, '#000000ff');
    rec.equal('dark: scheme switch kept the metrics ring', scheme.ringOverflow, 0);
    rec.recordSums('scheme', scheme);

    setColorScheme('light');
    await waitUntil('the light tone again', () => tone === '#ffffffff').catch(() => undefined);
    await ctx.flush();
    rec.equal('light again: --smk-tone', tone, '#ffffffff');
    rec.equal('light again: background on screen', (await ctx.probe(box)).backgroundColor, '#ffffffff');
  },
};

// ---------------------------------------------------------------------------------------------
// S7c: :disabled and [data-*] follow props.

function S7cTree(props: { disabled: boolean; on: boolean; refs: { ctrl: AnyRef; toggle: AnyRef } }) {
  return (
    <View>
      <Pressable ref={props.refs.ctrl} className="smk-ctrl" disabled={props.disabled} />
      <View ref={props.refs.toggle} className="smk-toggle" data-state={props.on ? 'on' : 'off'} />
    </View>
  );
}

const S7c: Case = {
  id: 'S7c',
  title: 'States from props: :disabled and [data-*]',
  async run(ctx, rec) {
    const refs = { ctrl: createRef<any>(), toggle: createRef<any>() };
    await ctx.render(<S7cTree disabled={false} on={false} refs={refs} />);
    rec.equal('enabled background', (await ctx.probe(refs.ctrl)).backgroundColor, '#3b82f6ff');
    rec.equal('data-state=off background', (await ctx.probe(refs.toggle)).backgroundColor, '#e2e8f0ff');

    await ctx.render(<S7cTree disabled on refs={refs} />);
    await ctx.flush();
    rec.equal(':disabled background', (await ctx.probe(refs.ctrl)).backgroundColor, '#94a3b8ff');
    rec.equal('[data-state="on"] background', (await ctx.probe(refs.toggle)).backgroundColor, '#22c55eff');

    await ctx.render(<S7cTree disabled={false} on={false} refs={refs} />);
    await ctx.flush();
    rec.equal('enabled again', (await ctx.probe(refs.ctrl)).backgroundColor, '#3b82f6ff');
    rec.equal('data-state=off again', (await ctx.probe(refs.toggle)).backgroundColor, '#e2e8f0ff');
  },
};

// ---------------------------------------------------------------------------------------------
// S7d: a class change starts a transition that ends with transitionend and the end value on screen.

const S7d: Case = {
  id: 'S7d',
  title: 'A class change starts a transition: transitionend and the end value',
  async run(ctx, rec) {
    const box = createRef<any>();
    const ended: string[] = [];
    const onEnd = (e: TransitionEvent) => {
      ended.push(e.propertyName);
    };
    const tree = (out: boolean) => (
      <View ref={box} className={out ? 'smk-fade smk-fade-out' : 'smk-fade'} onTransitionEnd={onEnd} />
    );
    await ctx.render(tree(false));
    const start = (await ctx.probe(box)).alpha ?? -1;
    rec.check('starts opaque', Math.abs(start - 1) < 0.01, 1, start);

    await ctx.render(tree(true));
    await waitUntil('transitionend', () => ended.length > 0, 3000);
    rec.equal('transitionend property', ended[0], 'opacity');
    await ctx.flush();
    const alpha = (await ctx.probe(box)).alpha ?? -1;
    rec.check('ends transparent', Math.abs(alpha) < 0.01, 0, alpha);
    rec.equal('one transitionend', ended.length, 1);
  },
};

// ---------------------------------------------------------------------------------------------
// S7e (Android): :active from a native touch, with no React render.

let pressRenders = 0;
function PressTarget(props: { box: AnyRef }) {
  pressRenders++;
  return <View ref={props.box} className="smk-press" />;
}

const S7e: Case = {
  id: 'S7e',
  title: ':active from a native touch, without a React render',
  async run(ctx, rec) {
    const touch = ctx.native.touchView;
    if (touch === undefined) throw new Error('NucBench1000.touchView is missing');
    const box = createRef<any>();
    await ctx.render(<PressTarget box={box} />);
    rec.equal('idle background', (await ctx.probe(box)).backgroundColor, '#2563ebff');
    const renders = pressRenders;
    const tag = ctx.tag(box);

    rec.equal('touch down delivered', await touch(tag, 'down'), true);
    let pressed = '';
    for (let i = 0; i < 30 && pressed !== '#1d4ed8ff'; i++) {
      await ctx.flush();
      pressed = (await ctx.probe(box)).backgroundColor ?? '';
    }
    rec.equal(':active background', pressed, '#1d4ed8ff');

    rec.equal('touch up delivered', await touch(tag, 'up'), true);
    let released = '';
    for (let i = 0; i < 30 && released !== '#2563ebff'; i++) {
      await ctx.flush();
      released = (await ctx.probe(box)).backgroundColor ?? '';
    }
    rec.equal('background after release', released, '#2563ebff');
    rec.equal('React renders of the pressed view', pressRenders - renders, 0);
  },
};

export const LITE_CASES: readonly Case[] =
  Platform.OS === 'android' ? [S7a, S7b, S7c, S7d, S7e, S7f, S7g] : [S7a, S7b, S7c, S7d];
