#!/usr/bin/env bun
// Runs every conformance scenario through one NitroUI layout provider dylib and writes frames and insets as JSON.
//
//   bun run.ts --provider build/libprovider-yoga.dylib [--name yoga] [--scale 1] [--out build/results/yoga.json]
//              [--filter <substring>]
//
// The tree is built the way NitroUI's renderer builds it: NitroUI's real applyLayoutProps (LayoutPropSetters.ts)
// translates each `layout` prop into globalThis.nitroLayout.NLSet* calls, tree edits follow the host config
// (NitroRendererHostConfig.ts appendChild / insertBefore / removeChild), and each commit ends with
// performLayout: NLSolve(root, width, height) then NLApplyLayout(root) (NaN, NaN for a portal root).
// Native-side calls follow the iOS views: every node is created with NLCreate(scale) (LayoutNode.swift uses 1),
// the frame callback is bound whenever layoutNodePtr is read (View.swift), text leaves get a measure callback at
// creation and NLMarkDirty when their text changes (HybridLabel.swift).
import { mkdirSync } from 'node:fs'
import { basename, dirname, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { loadProvider, NITRO, type LoadedProvider } from './lib/provider'
import { recordLabel, recordMeasure } from './lib/record'
import { DEFAULT_LINE_HEIGHT, DEFAULT_WORD_WIDTH, measureText } from './lib/text'
import type {
  Frame,
  Insets,
  LayoutStyleProps,
  PassResult,
  ProviderRun,
  Scenario,
  ScenarioResult,
  SNode,
  Step,
  TextSpec,
} from './lib/types'
import { allScenarios } from './scenarios'

const RENDERER = resolve(NITRO, 'packages/nitro-ui-renderer/src')

type ApplyLayoutProps = (view: FakeView, props?: LayoutStyleProps, previous?: LayoutStyleProps) => void
type GetViewLayoutNode = (view: FakeView) => number

/** The parts of NitroUI's `View` HybridObject that the layout code touches. */
class FakeView {
  visible: Frame | null = null
  visibleInsets: Insets | null = null
  layout: LayoutStyleProps | undefined
  text: TextSpec | undefined
  children: FakeView[] = []
  parent: FakeView | undefined
  // Written by applyLayoutProps; kept so the object has the same shape as the real view.
  clipsToBounds = false
  borderWidth: number | undefined
  hidden = false

  constructor(
    readonly id: string,
    readonly node: number,
    readonly context: number,
    private readonly provider: LoadedProvider,
  ) {}

  /** View.swift: reading layoutNodePtr binds the frame callback, then returns the address bits as a Double. */
  get layoutNodePtr(): number {
    this.provider.native.bindFrame(this.node, this.context)
    const bits = new ArrayBuffer(8)
    new BigUint64Array(bits)[0] = BigInt(this.node)
    return new Float64Array(bits)[0]
  }

  // Native child management (UIKit subviews); layout-wise these are no-ops, the host config calls the provider.
  appendChild(child: FakeView) {
    this.detach(child)
    this.children.push(child)
    child.parent = this
  }
  insertBefore(child: FakeView, before: FakeView) {
    this.detach(child)
    this.children.splice(this.children.indexOf(before), 0, child)
    child.parent = this
  }
  removeChild(child: FakeView) {
    this.detach(child)
  }
  private detach(child: FakeView) {
    const parent = child.parent
    if (!parent) return
    parent.children.splice(parent.children.indexOf(child), 1)
    child.parent = undefined
  }
}

/** A text's measure model for nuc-bench's recordings (lib/record.ts): `measureText`'s inputs. */
function recordText(view: FakeView) {
  const t = view.text!
  recordMeasure(view.context, {
    model: 'label',
    words: Math.max(0, Math.floor(t.words)),
    wordWidth: t.wordWidth ?? DEFAULT_WORD_WIDTH,
    lineHeight: t.lineHeight ?? DEFAULT_LINE_HEIGHT,
  })
}

function sameQuad(a: readonly number[] | null, b: readonly number[] | null): boolean {
  if (a === null || b === null) return a === b
  return a.every((v, i) => Object.is(v, b[i]))
}

export async function runProvider(opts: {
  dylib: string
  name: string
  scale: number
  scenarios: Scenario[]
}): Promise<ProviderRun> {
  const contexts = new Map<number, FakeView>()
  let pass: PassResult | null = null
  let nextContext = 1

  const provider = await loadProvider(
    opts.dylib,
    (context, x, y, w, h) => {
      const view = contexts.get(context)
      if (!view) throw new Error(`Frame callback for unknown context ${context}`)
      // HybridLabel.setFrame reads the content insets while applying the frame.
      const insets = provider.native.getInsets(view.node)
      const frame: Frame = [x, y, w, h]
      if (pass) {
        pass.deliveries.push({ id: view.id, frame, insets })
        if (sameQuad(view.visible, frame) && sameQuad(view.visibleInsets, insets)) pass.redundantDeliveries++
      }
      view.visible = frame
      view.visibleInsets = insets
    },
    (context, w, wm, h, hm) => {
      const view = contexts.get(context)
      if (!view?.text) throw new Error(`Measure callback for a node without text (context ${context})`)
      if (pass) pass.measureCalls++
      return measureText(view.text, w, wm, h, hm)
    },
  )
  provider.installNitroLayout()
  // LayoutPropSetters.ts reads nitroLayout constants at module evaluation, so import it after installing.
  const { applyLayoutProps } = (await import(resolve(RENDERER, 'LayoutPropSetters.ts'))) as {
    applyLayoutProps: ApplyLayoutProps
  }
  const { getViewLayoutNode } = (await import(resolve(RENDERER, 'getViewLayoutNode.ts'))) as {
    getViewLayoutNode: GetViewLayoutNode
  }
  const nitroLayout = (globalThis as unknown as { nitroLayout: Record<string, (...a: unknown[]) => unknown> })
    .nitroLayout
  const { native } = provider

  function runScenario(scenario: Scenario): ScenarioResult {
    const result: ScenarioResult = { name: scenario.name, group: scenario.group, passes: [] }
    const views = new Map<string, FakeView>()
    const textDefaults = scenario.text ?? {}

    const makeView = (id: string): FakeView => {
      if (views.has(id)) throw new Error(`Duplicate node id ${id}`)
      const context = nextContext++
      // LayoutNode.swift: NLCreate(1) on iOS; Android passes the display density. Configurable here.
      const view = new FakeView(id, native.NLCreate(opts.scale), context, provider)
      contexts.set(context, view)
      views.set(id, view)
      recordLabel(view.node, id)
      return view
    }

    // createInstance: the view's constructor, then updatePropsOnView for every prop.
    const createInstance = (s: SNode): FakeView => {
      const view = makeView(s.id)
      if (s.text) {
        view.text = { ...textDefaults, ...s.text }
        recordText(view)
        native.bindMeasure(view.node, view.context) // HybridLabel.init → LayoutNode(measure:)
      }
      if (s.layout !== undefined) {
        applyLayoutProps(view, s.layout, undefined)
        view.layout = s.layout
      }
      if (s.text) {
        native.NLMarkDirty(view.node) // text setter
        native.NLMarkDirty(view.node) // afterUpdate
      }
      return view
    }

    // React completes children before their parent, then appends them with appendInitialChild.
    const mount = (s: SNode): FakeView => {
      const children = (s.children ?? []).map(mount)
      const view = createInstance(s)
      for (const child of children) appendChild(view, child)
      return view
    }

    const appendChild = (parent: FakeView, child: FakeView) => {
      const parentNode = getViewLayoutNode(parent)
      const childNode = getViewLayoutNode(child)
      parent.appendChild(child)
      nitroLayout.NLAppendChild(parentNode, childNode)
    }
    const insertBefore = (parent: FakeView, child: FakeView, before: FakeView) => {
      if (child === before) return
      const parentNode = getViewLayoutNode(parent)
      const childNode = getViewLayoutNode(child)
      const beforeNode = getViewLayoutNode(before)
      parent.insertBefore(child, before)
      nitroLayout.NLInsertBefore(parentNode, childNode, beforeNode)
    }
    const removeChild = (parent: FakeView, child: FakeView) => {
      parent.removeChild(child)
      nitroLayout.NLRemoveChild(getViewLayoutNode(parent), getViewLayoutNode(child))
      // detachDeletedInstance: the subtree is no longer mounted. Nodes are leaked, not destroyed (see README).
      const forget = (v: FakeView) => {
        views.delete(v.id)
        v.children.forEach(forget)
      }
      forget(child)
    }

    const get = (id: string) => {
      const view = views.get(id)
      if (!view) throw new Error(`No mounted node ${id}`)
      return view
    }

    // The root view is created natively and has no layout props; createNitroRenderer reads its node.
    const rootView = makeView('<root>')
    getViewLayoutNode(rootView)
    let viewport = { ...scenario.viewport }

    const performLayout = (label: string) => {
      pass = { label, deliveries: [], redundantDeliveries: 0, measureCalls: 0, nodes: {} }
      const node = getViewLayoutNode(rootView)
      // performLayout passes the root view's frame; performPortalLayout passes NaN, NaN.
      nitroLayout.NLSolve(node, viewport.width, viewport.height)
      nitroLayout.NLApplyLayout(node)
      const visit = (view: FakeView) => {
        pass!.nodes[view.id] = {
          visible: view.visible,
          frame: native.getFrame(view.node),
          insets: native.getInsets(view.node),
        }
        view.children.forEach(visit)
      }
      visit(rootView)
      result.passes.push(pass)
      pass = null
    }

    const apply = (step: Step) => {
      switch (step.op) {
        case 'setLayout': {
          const view = get(step.id)
          // updatePropsOnView: a removed prop calls the setter with undefined; an unchanged object is skipped.
          if (step.layout !== view.layout) applyLayoutProps(view, step.layout, view.layout)
          view.layout = step.layout
          break
        }
        case 'append':
          appendChild(get(step.parent), mount(step.node))
          break
        case 'insertBefore':
          insertBefore(get(step.parent), mount(step.node), get(step.before))
          break
        case 'move':
          insertBefore(get(step.parent), get(step.id), get(step.before))
          break
        case 'remove':
          removeChild(get(step.parent), get(step.id))
          break
        case 'setText': {
          const view = get(step.id)
          view.text = { ...textDefaults, ...step.text }
          recordText(view)
          native.NLMarkDirty(view.node) // HybridLabel.text setter
          native.NLMarkDirty(view.node) // HybridLabel.afterUpdate
          break
        }
        case 'setHidden': {
          const view = get(step.id)
          view.hidden = step.hidden
          nitroLayout.NLSetHidden(getViewLayoutNode(view), step.hidden)
          break
        }
        case 'resize':
          viewport = { width: step.width, height: step.height }
          break
      }
    }

    try {
      // appendChildToContainer, then resetAfterCommit → performLayout.
      appendChild(rootView, mount(scenario.root))
      performLayout('mount')
      for (const { label, step } of scenario.steps ?? []) {
        for (const s of Array.isArray(step) ? step : [step]) apply(s)
        performLayout(label)
      }
    } catch (error) {
      result.error = error instanceof Error ? error.message : String(error)
    }
    return result
  }

  const nitroCommit = (await Bun.$`git -C ${NITRO} rev-parse HEAD`.quiet().text()).trim()
  return {
    provider: opts.name,
    dylib: opts.dylib,
    scale: opts.scale,
    nitroCommit,
    scenarios: opts.scenarios.map(runScenario),
  }
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: {
      provider: { type: 'string' },
      name: { type: 'string' },
      scale: { type: 'string', default: '1' },
      out: { type: 'string' },
      filter: { type: 'string' },
    },
  })
  if (!values.provider) {
    console.error('usage: bun run.ts --provider <dylib> [--name <name>] [--scale 1] [--out <json>] [--filter <substring>]')
    process.exit(2)
  }
  const dylib = resolve(values.provider)
  const name = values.name ?? basename(dylib).replace(/^libprovider-/, '').replace(/\.dylib$/, '')
  const scale = Number(values.scale)
  const scenarios = allScenarios.filter((s) => !values.filter || s.name.includes(values.filter))
  const run = await runProvider({ dylib, name, scale, scenarios })
  const out = resolve(values.out ?? resolve(import.meta.dir, `build/results/${name}@${scale}.json`))
  mkdirSync(dirname(out), { recursive: true })
  await Bun.write(out, JSON.stringify(run, null, 1))
  const errors = run.scenarios.filter((s) => s.error)
  console.error(`${name} (scale ${scale}): ${run.scenarios.length} scenarios, ${errors.length} errors → ${out}`)
  for (const e of errors) console.error(`  ${e.name}: ${e.error}`)
}

