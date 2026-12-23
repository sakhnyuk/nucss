// The runtime smoke of @nucss/rn on React Native Fabric: what the Fabric layer does (layout modes,
// lazy state, flattening, paint modes, batching, recycling) and the structural counters that show
// it took its fast paths. No pixels are compared here: the painters are checked by the NitroUI app
// tests that share native/paint.
import React, { createRef, useEffect, useState, type RefObject } from 'react';
import { FlatList, Image, ScrollView, Switch, Text, View } from 'react-native';
import { CSSScope, documentElement, getCSSVariable, setColorScheme, useCSSVariable } from '@nucss/rn';
import { nextFrame, waitUntil, type SmokeCase, type SmokeRecorder } from '../../../rn-bench-shared/smokeRunner';
import type { SmokeMetricsSums } from '../../../rn-bench-shared/smokeTypes';
import { S8 } from './autoWidth';
import { S9 } from './modal';
import type { SmokeContext } from './SmokeStage';

type Case = SmokeCase<SmokeContext>;
type AnyRef = RefObject<any>;

/** Counters every window must keep: nothing lost to the ring. */
function ringKept(rec: SmokeRecorder, label: string, sums: SmokeMetricsSums): void {
  rec.equal(`${label}: metrics ring kept every commit`, sums.ringOverflow, 0);
}

/** Yoga passthrough: no island was measured or laid out, no foreign leaf probed, no island child cloned. */
function noTaffy(rec: SmokeRecorder, label: string, sums: SmokeMetricsSums): void {
  ringKept(rec, label, sums);
  rec.equal(`${label}: Taffy measure calls`, sums.measureCalls, 0);
  rec.equal(`${label}: Taffy layout calls`, sums.layoutCalls, 0);
  rec.equal(`${label}: foreign leaf probes`, sums.foreignLeafProbes, 0);
  rec.equal(`${label}: island child clones`, sums.cssChildClones, 0);
}

/** Every props clone of the window took the fast path. */
function allFastPath(rec: SmokeRecorder, label: string, sums: SmokeMetricsSums): void {
  rec.equal(`${label}: props clones on the fast path`, sums.fastPathCloned, sums.propsCloned);
}

// ---------------------------------------------------------------------------------------------
// S1: a view with no display is a block container laid out by Yoga (YogaBlock): its children's
// flex-item properties are suppressed. As a flex row of three it becomes a Taffy island (Yoga's
// flexbox differs from CSS's for several items) and the properties come back; as a block again it
// leaves Taffy. A flex container with no children stays in Yoga.

type S1Refs = { box: AnyRef; a: AnyRef; c: AnyRef; empty: AnyRef };

function S1Tree(props: { flex: boolean; refs: S1Refs; ctx: SmokeContext }) {
  const { refs, ctx } = props;
  return (
    <View>
      <View ref={refs.box} className={props.flex ? 'smk-flexrow' : 'smk-w300'} onLayout={ctx.onLayout('box')}>
        <View ref={refs.a} className="smk-grow" onLayout={ctx.onLayout('a')} />
        <View className="smk-fixed" onLayout={ctx.onLayout('b')} />
        <View ref={refs.c} style={{ flexGrow: 1, height: 20, backgroundColor: '#f97316' }} onLayout={ctx.onLayout('c')} />
      </View>
      <View ref={refs.empty} className="smk-flexrow smk-h20" />
    </View>
  );
}

async function checkInlineGaps(ctx: SmokeContext, rec: SmokeRecorder) {
  // Keep both parents mounted. Removing style enters block layout, where Yoga
  // gets explicit zero gaps. Those zeros must not override a later shorthand.
  const check = async (
    label: string,
    style: { gap: number; rowGap?: number; columnGap?: number } | undefined,
  ) => {
    await ctx.render(
      <View>
        <View style={style}>
          <View className="smk-fixed" />
          <View className="smk-fixed" onLayout={ctx.onLayout('gap-column')} />
        </View>
        <View className="smk-gap-row" style={style}>
          <View className="smk-fixed" />
          <View className="smk-fixed" onLayout={ctx.onLayout('gap-row')} />
        </View>
      </View>,
    );
    const column = await ctx.frame('gap-column');
    const row = await ctx.frame('gap-row');
    rec.px(`${label}: row gap`, column.y, 20 + (style?.rowGap ?? style?.gap ?? 0));
    rec.px(`${label}: column gap`, row.x, style ? 60 + (style.columnGap ?? style.gap) : 0);
  };
  await check('initial gap', { gap: 9 });
  await check('zero gap', { gap: 0 });
  await check('remove style', undefined);
  await check('restore gap', { gap: 9 });
  await check('remove before mixed gap', undefined);
  await check('restore with rowGap', { gap: 6, rowGap: 0 });
  await check('explicit axes', { gap: 5, rowGap: 0, columnGap: 7 });
  await check('remove columnGap', { gap: 11, rowGap: 0 });
  await check('remove rowGap', { gap: 11 });
}

function S1Many(props: { n: number }) {
  const cells = [];
  for (let i = 0; i < props.n; i++) cells.push(<View key={i} className="smk-cell" />);
  return <View className="smk-w300">{cells}</View>;
}

const S1: Case = {
  id: 'S1',
  title: 'YogaBlock and YogaPassthrough, and a block that turns into a flex row and back',
  async run(ctx, rec) {
    const refs: S1Refs = { box: createRef<any>(), a: createRef<any>(), c: createRef<any>(), empty: createRef<any>() };
    const checkBlock = async (label: string, fresh: boolean) => {
      const box = await ctx.frame('box', (f) => Math.abs(f.height - 60) < 1);
      rec.px(`${label}: block height (three stacked rows)`, box.height, 60);
      const a = await ctx.frame('a', (f) => f.width > 200);
      rec.px(`${label}: flex-grow child fills the block width`, a.width, 300);
      rec.px(`${label}: flex-grow child keeps its height`, a.height, 20);
      const b = await ctx.frame('b');
      rec.px(`${label}: fixed child y`, b.y, 20);
      rec.px(`${label}: fixed child width`, b.width, 60);
      const c = await ctx.frame('c', (f) => f.y > 30);
      rec.px(`${label}: inline flexGrow suppressed, y`, c.y, 40);
      rec.px(`${label}: inline flexGrow suppressed, width`, c.width, 300);
      const cv = ctx.inspect(refs.box).cssView;
      rec.equal(`${label}: container is Yoga passthrough`, cv?.yogaPassthrough, true);
      rec.equal(`${label}: container is YogaBlock`, cv?.yogaBlock, true);
      // A state, once made, stays with the node (Fabric clones it); only a fresh node has none.
      if (fresh) {
        rec.equal(`${label}: container has no CssViewState`, cv?.hasState, false);
        rec.equal(`${label}: child has no CssViewState`, ctx.inspect(refs.a).cssView?.hasState, false);
      }
    };

    const mount = await ctx.window(async () => {
      await ctx.render(<S1Tree flex={false} refs={refs} ctx={ctx} />);
      await checkBlock('block', true);
    });
    noTaffy(rec, 'mount', mount);
    rec.recordSums('mount', mount);
    const empty = ctx.inspect(refs.empty).cssView;
    rec.equal('empty flex container is Yoga passthrough', empty?.yogaPassthrough, true);
    rec.equal('empty flex container is not YogaBlock', empty?.yogaBlock, false);
    rec.equal('empty flex container has no CssViewState', empty?.hasState, false);

    const toFlex = await ctx.window(async () => {
      await ctx.render(<S1Tree flex refs={refs} ctx={ctx} />);
      const box = await ctx.frame('box', (f) => Math.abs(f.height - 20) < 1);
      rec.px('flex: row height', box.height, 20);
      const a = await ctx.frame('a', (f) => f.width < 200);
      rec.px('flex: grow child width', a.width, 120);
      const b = await ctx.frame('b', (f) => f.y < 10);
      rec.px('flex: fixed child x', b.x, 120);
      const c = await ctx.frame('c', (f) => f.y < 10);
      rec.px('flex: inline flexGrow restored, x', c.x, 180);
      rec.px('flex: inline flexGrow restored, width', c.width, 120);
      const cv = ctx.inspect(refs.box).cssView;
      rec.equal('flex: container is a Taffy island root', cv?.islandRoot, true);
      rec.equal('flex: container is not Yoga passthrough', cv?.yogaPassthrough, false);
      rec.equal('flex: container has a CssViewState', cv?.hasState, true);
    });
    ringKept(rec, 'block to flex', toFlex);
    rec.atLeast('block to flex: Taffy layout calls', toFlex.layoutCalls, 1);
    rec.recordSums('toFlex', toFlex);

    const toBlock = await ctx.window(async () => {
      await ctx.render(<S1Tree flex={false} refs={refs} ctx={ctx} />);
      await checkBlock('block again', false);
    });
    noTaffy(rec, 'flex to block', toBlock);
    rec.recordSums('toBlock', toBlock);

    await checkInlineGaps(ctx, rec);

    // 200 styled views in one commit: the pending-metadata sweep stays linear in the views.
    const n = 200;
    await ctx.render(null);
    const many = await ctx.window(async () => {
      await ctx.render(<S1Many n={n} />);
    });
    noTaffy(rec, `${n} views`, many);
    allFastPath(rec, `${n} views`, many);
    rec.atMost(`${n} views: pending-metadata sweep iterations`, many.pendingMetaSweepIterations, 2 * n);
    rec.recordSums('many', many);
  },
};

// ---------------------------------------------------------------------------------------------
// S2: Taffy islands (grid, calc() with a percentage, @container) and switching one view between
// grid and flex.

function S2Tree(props: { narrow: boolean; grid: boolean; refs: { grid: AnyRef; sw: AnyRef }; ctx: SmokeContext }) {
  const { ctx, refs } = props;
  return (
    <View>
      <View ref={refs.grid} className="smk-grid">
        <View className="smk-h40" onLayout={ctx.onLayout('g0')} />
        <View className="smk-h40" onLayout={ctx.onLayout('g1')} />
        <View className="smk-h40" onLayout={ctx.onLayout('g2')} />
        <View className="smk-h40" onLayout={ctx.onLayout('g3')} />
      </View>
      <View className="smk-w300">
        <View className="smk-calc" onLayout={ctx.onLayout('calc')} />
      </View>
      <View className={props.narrow ? 'smk-cq smk-cq-narrow' : 'smk-cq smk-cq-wide'}>
        <View className="smk-cq-item" onLayout={ctx.onLayout('cq')} />
      </View>
      <View ref={refs.sw} className={props.grid ? 'smk-switch-grid' : 'smk-switch-flex'}>
        <View className="smk-switch-child" onLayout={ctx.onLayout('s0')} />
        <View className="smk-switch-child" onLayout={ctx.onLayout('s1')} />
      </View>
    </View>
  );
}

const S2: Case = {
  id: 'S2',
  title: 'Taffy islands: grid, calc(), @container, and grid/flex switching',
  async run(ctx, rec) {
    const refs = { grid: createRef<any>(), sw: createRef<any>() };
    const mount = await ctx.window(async () => {
      await ctx.render(<S2Tree narrow={false} grid refs={refs} ctx={ctx} />);
      const g0 = await ctx.frame('g0');
      const g1 = await ctx.frame('g1');
      const g2 = await ctx.frame('g2');
      const g3 = await ctx.frame('g3');
      rec.px('grid: cell width (300 - 8) / 2', g0.width, 146);
      rec.px('grid: second column x', g1.x, 154);
      rec.px('grid: second row y', g2.y, 48);
      rec.px('grid: last cell x', g3.x, 154);
      rec.px('grid: last cell y', g3.y, 48);
      const calc = await ctx.frame('calc');
      rec.px('calc(50% - 10px) of 300', calc.width, 140);
      const cq = await ctx.frame('cq');
      rec.px('@container (min-width: 250px) at 300', cq.width, 100);
      const s1 = await ctx.frame('s1');
      rec.px('switch as grid: second child x', s1.x, 154);
      const cv = ctx.inspect(refs.grid).cssView;
      rec.equal('grid: island root', cv?.islandRoot, true);
      rec.equal('grid: not Yoga passthrough', cv?.yogaPassthrough, false);
      rec.equal('grid: has CssViewState', cv?.hasState, true);
    });
    ringKept(rec, 'mount', mount);
    rec.atLeast('mount: Taffy layout calls', mount.layoutCalls, 1);
    rec.recordSums('mount', mount);

    const narrow = await ctx.window(async () => {
      await ctx.render(<S2Tree narrow grid refs={refs} ctx={ctx} />);
      const cq = await ctx.frame('cq', (f) => f.width < 75);
      rec.px('@container at 200', cq.width, 50);
    });
    ringKept(rec, 'narrow', narrow);
    rec.recordSums('narrow', narrow);

    for (let i = 0; i < 3; i++) {
      await ctx.render(<S2Tree narrow grid={false} refs={refs} ctx={ctx} />);
      const f = await ctx.frame('s1', (fr) => fr.x < 100);
      rec.px(`switch ${i} to flex: second child x`, f.x, 50);
      rec.equal(`switch ${i} to flex: island root`, ctx.inspect(refs.sw).cssView?.islandRoot, true);
      await ctx.render(<S2Tree narrow grid refs={refs} ctx={ctx} />);
      const g = await ctx.frame('s1', (fr) => fr.x > 100);
      rec.px(`switch ${i} to grid: second child x`, g.x, 154);
      rec.equal(`switch ${i} to grid: island root`, ctx.inspect(refs.sw).cssView?.islandRoot, true);
    }
  },
};

// ---------------------------------------------------------------------------------------------
// S3: foreign Fabric leaves inside a Taffy island get their own sizes and follow content changes.

const PNG_1X1 =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';

function S3Tree(props: { text: string; tick: number; ctx: SmokeContext }) {
  const { ctx } = props;
  return (
    <View className="smk-grid">
      <Text className="smk-text" onLayout={ctx.onLayout('text')}>
        {props.text}
      </Text>
      <ScrollView style={{ height: 80 }} onLayout={ctx.onLayout('scroll')}>
        <View style={{ height: 200 }} />
      </ScrollView>
      <Image source={{ uri: PNG_1X1 }} style={{ width: 40, height: 40 }} onLayout={ctx.onLayout('image')} />
      <View onLayout={ctx.onLayout('switchBox')}>
        <Switch value={false} onLayout={ctx.onLayout('switch')} />
      </View>
      <View className={props.tick % 2 === 0 ? 'smk-h40' : 'smk-h40 smk-bg-red'} />
    </View>
  );
}

const S3: Case = {
  id: 'S3',
  title: 'Foreign leaves (Text, ScrollView, Image, Switch) inside a Taffy island',
  async run(ctx, rec) {
    const short = 'Smoke';
    const long = Array.from({ length: 40 }, () => 'word').join(' ');
    const mount = await ctx.window(async () => {
      await ctx.render(<S3Tree text={short} tick={0} ctx={ctx} />);
      const text = await ctx.frame('text');
      rec.px('Text fills its grid cell', text.width, 146);
      rec.check('Text has a line height', text.height >= 19 && text.height <= 30, '20 (one line)', text.height);
      const scroll = await ctx.frame('scroll');
      rec.px('ScrollView width', scroll.width, 146);
      rec.px('ScrollView height', scroll.height, 80);
      const image = await ctx.frame('image');
      rec.px('Image width', image.width, 40);
      rec.px('Image height', image.height, 40);
      const sw = await ctx.frame('switch');
      rec.check('Switch has a size', sw.width > 0 && sw.height > 0, '> 0', sw);
    });
    ringKept(rec, 'mount', mount);
    rec.atLeast('mount: foreign leaves probed', mount.foreignLeafProbes, 1);
    rec.recordSums('mount', mount);

    // Leaves may update their own state after they mount (a ScrollView's offset, an image that
    // loaded), and a state change makes nucss measure the leaf again. Wait until a commit with no
    // work probes nothing, so the next window sees only the paint change.
    let settleWindows = 0;
    for (; settleWindows < 10; settleWindows++) {
      const quiet = await ctx.window(async () => {});
      if (quiet.foreignLeafProbes === 0) break;
    }
    rec.metrics['settle.windows'] = settleWindows;
    rec.atMost('foreign leaves settle after the mount (windows)', settleWindows, 9);

    // A paint-only change next to the leaves: they are not probed again.
    const repaint = await ctx.window(async () => {
      await ctx.render(<S3Tree text={short} tick={1} ctx={ctx} />);
    });
    ringKept(rec, 'repaint', repaint);
    rec.equal('repaint: foreign leaves probed again', repaint.foreignLeafProbes, 0);
    rec.recordSums('repaint', repaint);

    const grow = await ctx.window(async () => {
      await ctx.render(<S3Tree text={long} tick={1} ctx={ctx} />);
      const text = await ctx.frame('text', (f) => f.height > 30);
      rec.check('Text grows with its content', text.height > 30, '> 30 (wrapped)', text.height);
      rec.px('Text keeps its cell width', text.width, 146);
    });
    ringKept(rec, 'grow', grow);
    rec.atLeast('grow: the changed leaf is measured', grow.foreignLeafProbes + grow.foreignLeafReLayouts, 1);
    rec.recordSums('grow', grow);
  },
};

// ---------------------------------------------------------------------------------------------
// S4: flattening, lazy CssViewState, NativePaint <-> CssPaint, inline style and !important.

function S4Tree(props: {
  bg: boolean;
  gradient: boolean;
  important: boolean;
  refs: { flat: AnyRef; paint: AnyRef; imp: AnyRef };
}) {
  const { refs } = props;
  return (
    <View>
      <View ref={refs.flat} className={props.bg ? 'smk-w300 smk-bg-red' : 'smk-w300'}>
        <View className="smk-h20" />
      </View>
      <View
        ref={refs.paint}
        className={props.gradient ? 'smk-paint smk-gradient' : 'smk-paint'}
        style={{ opacity: 0.5 }}
      />
      <View
        ref={refs.imp}
        className={props.important ? 'smk-imp smk-imp-on' : 'smk-imp'}
        style={{ backgroundColor: '#ff0000' }}
      />
    </View>
  );
}

// Fabric indexes children by UIView, even when a shadow adds layers below the first child.
// Check actual sibling order in Release too, where RN disables its unmount assertions.
async function checkPaintedChildOrder(ctx: SmokeContext, rec: SmokeRecorder) {
  const parent = createRef<any>();
  const children = Array.from({ length: 4 }, () => createRef<any>());
  async function check(label: string, order: number[]) {
    await ctx.render(
      <View ref={parent} className="smk-w300 smk-shadow">
        {order.map(i => <View key={i} ref={children[i]} className="smk-bg-red smk-h20" />)}
      </View>,
    );
    const probe = await ctx.probe(parent);
    rec.atLeast(`${label}: shadow layer present`, probe.sublayers?.length ?? 0, order.length + 1);
    rec.equal(`${label}: child order`, probe.childTags?.join(','), order.map(i => ctx.tag(children[i])).join(','));
  }

  await check('initial', [0, 2]);
  await check('append', [0, 2, 3]);
  await check('insert between siblings', [0, 1, 2, 3]);
  await check('remove', [0, 2]);
  await check('insert first', [1, 0, 2]);
  await check('remove first', [0, 2]);
}

const S4: Case = {
  id: 'S4',
  title: 'Flattening, lazy CssViewState, paint modes, inline style and !important',
  async run(ctx, rec) {
    const refs = { flat: createRef<any>(), paint: createRef<any>(), imp: createRef<any>() };
    await ctx.render(<S4Tree bg={false} gradient={false} important={false} refs={refs} />);

    let flat = ctx.inspect(refs.flat).cssView;
    rec.equal('layout-only: no host view (FormsView unset)', flat?.formsView, false);
    rec.equal('layout-only: no CssViewState', flat?.hasState, false);
    rec.equal('layout-only: flattened on screen', (await ctx.probe(refs.flat)).mounted, false);

    let paint = ctx.inspect(refs.paint).cssView;
    rec.equal('native paint: NativePaint', paint?.nativePaint, true);
    rec.equal('native paint: no CssViewState', paint?.hasState, false);
    let probe = await ctx.probe(refs.paint);
    rec.equal('native paint: mounted', probe.mounted, true);
    rec.check('native paint: inline opacity', Math.abs((probe.alpha ?? 0) - 0.5) < 0.01, 0.5, probe.alpha);
    rec.equal('native paint: background on screen', probe.backgroundColor, '#3b82f6ff');
    rec.metrics['nativePaint.sublayers'] = probe.sublayers?.length ?? -1;

    const imp = await ctx.probe(refs.imp);
    rec.equal('inline background without !important', imp.backgroundColor, '#ff0000ff');

    await ctx.render(<S4Tree bg gradient important refs={refs} />);
    flat = ctx.inspect(refs.flat).cssView;
    rec.equal('with background: FormsView', flat?.formsView, true);
    rec.equal('with background: on screen', (await ctx.probe(refs.flat)).mounted, true);
    rec.equal('with background: still no CssViewState', flat?.hasState, false);

    paint = ctx.inspect(refs.paint).cssView;
    rec.equal('gradient: CssPaint', paint?.nativePaint, false);
    rec.equal('gradient: has CssViewState', paint?.hasState, true);
    probe = await ctx.probe(refs.paint);
    rec.check('gradient: inline opacity kept', Math.abs((probe.alpha ?? 0) - 0.5) < 0.01, 0.5, probe.alpha);
    rec.metrics['cssPaint.sublayers'] = probe.sublayers?.length ?? -1;
    if (ctx.platform === 'ios') {
      rec.check('gradient: CssPaint layers on the view', (probe.sublayers?.length ?? 0) > 0, '> 0', probe.sublayers);
    }

    const impOn = await ctx.probe(refs.imp);
    rec.equal('!important beats the inline background', impOn.backgroundColor, '#00ff00ff');

    await ctx.render(<S4Tree bg={false} gradient={false} important={false} refs={refs} />);
    paint = ctx.inspect(refs.paint).cssView;
    rec.equal('back to native paint: NativePaint', paint?.nativePaint, true);
    probe = await ctx.probe(refs.paint);
    rec.check('back to native paint: inline opacity kept', Math.abs((probe.alpha ?? 0) - 0.5) < 0.01, 0.5, probe.alpha);
    rec.equal('back to native paint: background on screen', probe.backgroundColor, '#3b82f6ff');
    if (ctx.platform === 'ios') {
      rec.equal(
        'back to native paint: CssPaint layers removed',
        probe.sublayers?.length ?? -1,
        rec.metrics['nativePaint.sublayers'],
      );
    }
    const impOff = await ctx.probe(refs.imp);
    rec.equal('inline background restored after !important goes', impOff.backgroundColor, '#ff0000ff');
    if (ctx.platform === 'ios') await checkPaintedChildOrder(ctx, rec);
  },
};

// ---------------------------------------------------------------------------------------------
// S5: metadata batching, inline custom properties in <CSSScope>, useCSSVariable, color scheme.

function ScopeReader(props: { onValue: (v: unknown) => void }) {
  const value = useCSSVariable('--smk-accent');
  useEffect(() => props.onValue(value), [props, value]);
  return <View className="smk-scope-child" />;
}

function ToneReader(props: { onValue: (v: unknown) => void }) {
  const value = useCSSVariable('--smk-tone');
  useEffect(() => props.onValue(value), [props, value]);
  return null;
}

function S5Tree(props: {
  n: number;
  dots: Map<number, any>;
  theme: AnyRef;
  onAccent: (v: unknown) => void;
  onTone: (v: unknown) => void;
}) {
  const dots = [];
  for (let i = 0; i < props.n; i++) {
    dots.push(
      <View
        key={i}
        className="smk-dot"
        ref={(r) => {
          if (r) props.dots.set(i, r);
          else props.dots.delete(i);
        }}
      />,
    );
  }
  return (
    <View>
      <View className="smk-w300">{dots}</View>
      <CSSScope style={{ '--smk-accent': '#112233' } as any}>
        <ScopeReader onValue={props.onAccent} />
      </CSSScope>
      <View ref={props.theme} className="smk-theme" />
      <ToneReader onValue={props.onTone} />
    </View>
  );
}

const S5: Case = {
  id: 'S5',
  title: 'Batched metadata, <CSSScope> variables, useCSSVariable, and the color scheme',
  async run(ctx, rec) {
    const n = 100;
    const dots = new Map<number, any>();
    const theme = createRef<any>();
    let accent: unknown;
    let tone: unknown;
    const onAccent = (v: unknown) => {
      accent = v;
    };
    const onTone = (v: unknown) => {
      tone = v;
    };
    // The checks below start from the light scheme, whatever the device's is.
    setColorScheme('light');
    const metaBefore = ctx.rt.getMetrics().metaCount;
    const mount = await ctx.window(async () => {
      await ctx.render(<S5Tree n={n} dots={dots} theme={theme} onAccent={onAccent} onTone={onTone} />);
    });
    ringKept(rec, 'mount', mount);
    allFastPath(rec, 'mount', mount);
    rec.recordSums('mount', mount);
    rec.atLeast('metadata entries for the new views', ctx.rt.getMetrics().metaCount - metaBefore, n);

    rec.equal('views with a ref', dots.size, n);
    let lateStyled = 0;
    for (const ref of dots.values()) {
      const info = ctx.inspect(ref);
      if (!(info.firstStyledCommit > 0 && info.firstStyledCommit === info.firstSeenCommit)) lateStyled++;
    }
    rec.equal(`views styled in their first commit (of ${n})`, n - lateStyled, n);

    await waitUntil('the scope variable', () => accent !== undefined);
    rec.equal('useCSSVariable inside <CSSScope>', accent, '#112233ff');

    await waitUntil('the light tone', () => tone !== undefined);
    rec.equal('light scheme: --smk-tone', tone, '#ffffffff');
    const lightBg = ctx.inspect(theme).backgroundColor;

    setColorScheme('dark');
    await waitUntil('the dark tone', () => tone === '#000000ff').catch(() => undefined);
    rec.equal('dark scheme: --smk-tone', tone, '#000000ff');
    await ctx.flush();
    rec.check('dark scheme: background follows', ctx.inspect(theme).backgroundColor !== lightBg, 'changed', lightBg);

    setColorScheme('light');
    await waitUntil('the light tone again', () => tone === '#ffffffff').catch(() => undefined);
    rec.equal('light scheme again: --smk-tone', tone, '#ffffffff');

    // A synchronous read right after a write sees the write.
    documentElement.style.setProperty('--smk-sync', '7px');
    rec.equal('root variable read right after it is set', getCSSVariable('--smk-sync'), 7);
    documentElement.style.removeProperty('--smk-sync');
  },
};

// ---------------------------------------------------------------------------------------------
// S6: FlatList rows recycled while they switch between NativePaint and CssPaint.

const ROWS = Array.from({ length: 300 }, (_, i) => i);

function S6List(props: { swapped: boolean; rows: Map<number, any>; list: AnyRef }) {
  return (
    <FlatList
      ref={props.list}
      style={{ width: 300, height: 200 }}
      removeClippedSubviews={false}
      data={ROWS}
      keyExtractor={(i) => String(i)}
      initialNumToRender={6}
      maxToRenderPerBatch={6}
      windowSize={3}
      getItemLayout={(_, index) => ({ length: 40, offset: 40 * index, index })}
      renderItem={({ item }) => (
        <View
          ref={(r) => {
            if (r) props.rows.set(item, r);
            else props.rows.delete(item);
          }}
          className={(item % 2 === 0) !== props.swapped ? 'smk-row-native' : 'smk-row-paint'}
        />
      )}
    />
  );
}

/** What S6 learns across its passes over the rows. */
interface RowsSeen {
  /** The rows seen with CssPaint: they keep their CssViewState. */
  paintTags: Set<number>;
  /** iOS: the sublayers of a row that never had CssPaint, which a row back from CssPaint must match. */
  nativeSublayers?: number;
}

function checkRows(
  ctx: SmokeContext,
  rec: SmokeRecorder,
  label: string,
  rows: Map<number, any>,
  swapped: boolean,
  seen: RowsSeen,
): Promise<void> {
  return (async () => {
    const wrong: string[] = [];
    let checked = 0;
    for (const [index, ref] of rows) {
      const tag = ctx.tag(ref);
      if (tag <= 0) continue;
      const info = ctx.inspect(tag);
      const native = (index % 2 === 0) !== swapped;
      checked++;
      if (info.cssView == null) {
        wrong.push(`${index}: not a CssView`);
        continue;
      }
      if (info.cssView.nativePaint !== native) wrong.push(`${index}: nativePaint=${info.cssView.nativePaint}`);
      const wasPaint = seen.paintTags.has(tag);
      if (!native) seen.paintTags.add(tag);
      const stateExpected = !native || wasPaint;
      if (info.cssView.hasState !== stateExpected) wrong.push(`${index}: hasState=${info.cssView.hasState}`);
      if (!(info.firstStyledCommit > 0 && info.firstStyledCommit === info.firstSeenCommit)) {
        wrong.push(`${index}: styled at ${info.firstStyledCommit}, seen at ${info.firstSeenCommit}`);
      }
      // A row's ref arrives with its commit; its view is mounted on the UI thread a frame or more later.
      let probe = await ctx.probe(tag);
      for (let i = 0; i < 30 && !probe.mounted; i++) {
        await nextFrame();
        probe = await ctx.probe(tag);
      }
      if (!probe.mounted) {
        wrong.push(`${index}: not on screen`);
      } else if (native && probe.backgroundColor !== '#ef4444ff') {
        wrong.push(`${index}: background '${probe.backgroundColor}' (${probe.className}, ${probe.background ?? ''})`);
      } else if (!native && ctx.platform === 'ios' && (probe.sublayers?.length ?? 0) === 0) {
        wrong.push(`${index}: no CssPaint layers`);
      } else if (native && ctx.platform === 'ios') {
        const sublayers = probe.sublayers?.length ?? 0;
        if (!wasPaint) seen.nativeSublayers ??= sublayers;
        else if (sublayers !== seen.nativeSublayers) {
          wrong.push(`${index}: back to native paint with ${sublayers} sublayers, not ${seen.nativeSublayers}`);
        }
      }
    }
    rec.atLeast(`${label}: rows checked`, checked, 5);
    rec.check(`${label}: every row matches its class`, wrong.length === 0, [], wrong.slice(0, 8));
  })();
}

const S6: Case = {
  id: 'S6',
  title: 'FlatList recycling across NativePaint and CssPaint rows',
  async run(ctx, rec) {
    const rows = new Map<number, any>();
    const seen: RowsSeen = { paintTags: new Set() };
    const list = createRef<any>();
    await ctx.render(<S6List swapped={false} rows={rows} list={list} />);
    await waitUntil('the first rows', () => rows.size >= 5);
    await checkRows(ctx, rec, 'top', rows, false, seen);

    for (const offset of [800, 1600, 2400, 3200, 1200, 0]) {
      list.current?.scrollToOffset({ offset, animated: false });
      const first = Math.floor(offset / 40);
      await waitUntil(`row ${first} after scrolling to ${offset}`, () => rows.has(first), 5000);
      await ctx.flush();
      await checkRows(ctx, rec, `offset ${offset}`, rows, false, seen);
    }

    await ctx.render(<S6List swapped rows={rows} list={list} />);
    await ctx.flush();
    await checkRows(ctx, rec, 'swapped', rows, true, seen);

    list.current?.scrollToOffset({ offset: 2000, animated: false });
    await waitUntil('row 50 after the swap', () => rows.has(50), 5000);
    await ctx.flush();
    await checkRows(ctx, rec, 'swapped, scrolled', rows, true, seen);
  },
};

export const FULL_CASES: readonly Case[] = [S1, S2, S3, S4, S5, S6, S8, S9];
