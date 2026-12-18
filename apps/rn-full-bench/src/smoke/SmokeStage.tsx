// The stage the runtime smoke renders its cases on, and the context the cases use.
import React, { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import {
  Dimensions,
  findNodeHandle,
  NativeModules,
  PixelRatio,
  Platform,
  Text,
  View,
  type LayoutChangeEvent,
} from 'react-native';
import {
  fatalOutput,
  getSmokeRuntime,
  parseSmokeLaunchConfig,
  runSmokeSuite,
  settle,
  smokeLog,
  sumCommits,
  waitUntil,
  writeSmokeOutput,
  type SmokeCase,
  type SmokeEnvironment,
  type SmokeFatalSlot,
  type SmokeRuntime,
} from '../../../rn-bench-shared/smokeRunner';
import type {
  SmokeInspection,
  SmokeMetricsSums,
  SmokeNativeModule,
  SmokeTarget,
  SmokeViewProbe,
} from '../../../rn-bench-shared/smokeTypes';

export interface Frame {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface SmokeContext {
  platform: 'ios' | 'android';
  rt: SmokeRuntime;
  native: SmokeNativeModule;
  /** Renders `node` on the stage (an update when the element types match) and waits for it to be on screen. */
  render(node: ReactNode): Promise<void>;
  /** Mount at the app root, outside the fixed-width stage, for window layout tests. */
  renderScreen(node: ReactNode): Promise<void>;
  /** A commit with no work, so the counters of the commits before it reach the metrics ring. */
  flush(): Promise<void>;
  /** A stable `onLayout` handler that records the frame under `key`. */
  onLayout(key: string): (e: LayoutChangeEvent) => void;
  /** Waits for the frame recorded under `key` to satisfy `predicate` (default: any frame). */
  frame(key: string, predicate?: (f: Frame) => boolean): Promise<Frame>;
  tag(ref: unknown): number;
  inspect(refOrTag: unknown): SmokeInspection;
  probe(refOrTag: unknown): Promise<SmokeViewProbe>;
  /** Resets the commit metrics, runs `action`, flushes, and sums the commits since. */
  window(action: () => Promise<void>): Promise<SmokeMetricsSums>;
}

function extractTag(ref: unknown): number {
  if (typeof ref === 'number') return ref;
  const current = (ref as { current?: unknown } | null)?.current ?? ref;
  if (current == null) return 0;
  try {
    const handle = findNodeHandle(current as Parameters<typeof findNodeHandle>[0]);
    if (typeof handle === 'number' && handle > 0) return handle;
  } catch {
    // Not a host instance.
  }
  return 0;
}

function environment(): SmokeEnvironment {
  const v = (Platform.constants as { reactNativeVersion?: { major: number; minor: number; patch: number } })
    .reactNativeVersion;
  const win = Dimensions.get('window');
  return {
    platform: Platform.OS,
    rnVersion: v ? `${v.major}.${v.minor}.${v.patch}` : 'unknown',
    pixelRatio: PixelRatio.get(),
    window: { width: win.width, height: win.height },
  };
}

interface StageState {
  key: string;
  node: ReactNode;
  rev: number;
  screen?: boolean;
}

export function SmokeStage(props: {
  target: SmokeTarget;
  cases: readonly SmokeCase<SmokeContext>[];
  launchProps: Record<string, unknown>;
  /** Runs once before the cases (e.g. a color scheme), on the runtime that is installed. */
  prepare?: (rt: SmokeRuntime) => void;
}) {
  const [stage, setStage] = useState<StageState>({ key: 'idle', node: null, rev: 0 });
  const [sentinel, setSentinel] = useState(0);
  const waiters = useRef<Array<() => void>>([]);
  const started = useRef(false);
  const rootRef = useRef<any>(null);
  const holderRef = useRef<any>(null);

  // Runs after every commit of the stage: the trees a case asked for are laid out and mounting.
  useLayoutEffect(() => {
    const pending = waiters.current;
    waiters.current = [];
    for (const resolve of pending) resolve();
  });

  useEffect(() => {
    if (started.current) return;
    started.current = true;
    const config = parseSmokeLaunchConfig(props.launchProps);
    const env = environment();
    const native = NativeModules.NucBench1000 as SmokeNativeModule | undefined;
    const rt = getSmokeRuntime();

    // `finished`: the result is written, or the run stopped before the cases. An error that no case
    // caught goes in `fatal`. While the suite runs, the suite's result carries it (the scripts take
    // the first result file the app writes, so nothing else writes one then: a suite that never ends
    // fails on the scripts' timeout, with the FATAL line in its log); before the suite, it is the result.
    let finished = false;
    let suiteRunning = false;
    const fatal: SmokeFatalSlot = {};
    const errorUtils = (globalThis as {
      ErrorUtils?: {
        setGlobalHandler(handler: (error: unknown, isFatal?: boolean) => void): void;
      };
    }).ErrorUtils;
    errorUtils?.setGlobalHandler((error: unknown) => {
      if (finished || fatal.text !== undefined) return;
      const text = error instanceof Error ? `${error.message}\n${error.stack ?? ''}` : String(error);
      fatal.text = text;
      smokeLog(native, `[NucSmoke] FATAL ${text.split('\n')[0]}`);
      if (suiteRunning) return;
      finished = true;
      void writeSmokeOutput(native, config.resultFile, fatalOutput(props.target, env, text));
    });

    if (rt === undefined || native === undefined) {
      finished = true;
      void writeSmokeOutput(
        native,
        config.resultFile,
        fatalOutput(
          props.target,
          env,
          rt === undefined ? 'global.__nucRn is not installed' : 'NativeModules.NucBench1000 is missing',
        ),
      );
      return;
    }
    if (rt.setPhaseMetrics?.(true) !== true) {
      finished = true;
      void writeSmokeOutput(native, config.resultFile, fatalOutput(props.target, env, 'setPhaseMetrics(true) failed'));
      return;
    }
    props.prepare?.(rt);

    const committed = (update: (s: StageState) => StageState) =>
      new Promise<void>((resolve) => {
        waiters.current.push(resolve);
        setStage(update);
      });

    let layouts = new Map<string, Frame>();
    let handlers = new Map<string, (e: LayoutChangeEvent) => void>();

    const ctx: SmokeContext = {
      platform: Platform.OS === 'ios' ? 'ios' : 'android',
      rt,
      native,
      async render(node) {
        await committed((s) => ({ ...s, node, rev: s.rev + 1 }));
        await settle(2);
      },
      async renderScreen(node) {
        await committed((s) => ({ ...s, node, screen: true, rev: s.rev + 1 }));
        await settle(2);
      },
      async flush() {
        await new Promise<void>((resolve) => {
          waiters.current.push(resolve);
          setSentinel((n) => n + 1);
        });
        await settle(1);
      },
      onLayout(key) {
        let handler = handlers.get(key);
        if (handler === undefined) {
          handler = (e: LayoutChangeEvent) => {
            const { x, y, width, height } = e.nativeEvent.layout;
            layouts.set(key, { x, y, width, height });
          };
          handlers.set(key, handler);
        }
        return handler;
      },
      async frame(key, predicate) {
        await waitUntil(`the layout of ${key}`, () => {
          const f = layouts.get(key);
          return f !== undefined && (predicate === undefined || predicate(f));
        });
        return layouts.get(key)!;
      },
      tag: extractTag,
      inspect(refOrTag) {
        const tag = extractTag(refOrTag);
        const info = tag > 0 ? rt.inspectNode?.(tag) : null;
        if (info == null) throw new Error(`inspectNode(${tag}) returned nothing`);
        return info;
      },
      probe(refOrTag) {
        return native.probeView(extractTag(refOrTag));
      },
      async window(action) {
        rt.resetMetrics?.();
        await action();
        await ctx.flush();
        return sumCommits(rt.getMetrics().lastCommits);
      },
    };

    // The stage's own views are plain Yoga containers; were they a Taffy island, every case's tree
    // would be laid out inside it, and no case would see the layout an app gives it. In @nucss/rn
    // they are CssViews in Yoga passthrough; @nucss/rn-lite has no CssView.
    const stageError = (['root', 'holder'] as const)
      .map((name) => {
        const info = rt.inspectNode?.(extractTag(name === 'root' ? rootRef : holderRef));
        smokeLog(native, `[NucSmoke] stage ${name} ${JSON.stringify(info?.cssView ?? null)}`);
        if (info == null) return `inspectNode gave nothing for the stage's ${name} view`;
        if (props.target === 'rn-lite') {
          return info.cssView === null ? '' : `the stage's ${name} view is a CssView in @nucss/rn-lite`;
        }
        if (info.cssView == null) return `the stage's ${name} view is not a CssView`;
        return info.cssView.yogaPassthrough ? '' : `the stage's ${name} view is not Yoga passthrough`;
      })
      .filter((e) => e !== '')
      .join('; ');
    if (stageError !== '') {
      finished = true;
      void writeSmokeOutput(native, config.resultFile, fatalOutput(props.target, env, stageError));
      return;
    }

    suiteRunning = true;
    void runSmokeSuite<SmokeContext>({
      target: props.target,
      cases: props.cases,
      config,
      environment: env,
      native,
      fatal,
      async beginCase(caseId) {
        layouts = new Map();
        handlers = new Map();
        await committed((s) => ({ key: caseId, node: null, rev: s.rev + 1 }));
        await settle(1);
        return ctx;
      },
      async endCase() {
        await committed((s) => ({ key: 'idle', node: null, rev: s.rev + 1 }));
        await settle(1);
      },
    }).finally(() => {
      finished = true;
    });
  }, [props]);

  if (stage.screen) return <>{stage.node}</>;

  // The stage is two plain blocks, as an app's screen is: it must not make the cases' trees part of
  // a Taffy island. The sentinel text sits outside them, under React Native's own root view.
  return (
    <>
      <View ref={rootRef} style={{ flex: 1, backgroundColor: '#ffffff', paddingTop: 64, paddingLeft: 8 }}>
        <View ref={holderRef} key={stage.key} style={{ width: 320 }}>
          {stage.node}
        </View>
      </View>
      <Text style={{ position: 'absolute', left: 8, top: 32, fontSize: 10, color: '#64748b' }}>
        {`smoke ${stage.key} ${sentinel}`}
      </Text>
    </>
  );
}
