// Scenario data model shared by the runner, the comparer and the scenario files.
// `layout` is NitroUI's own layout prop type, so scenarios are written exactly as an app author writes them.
import type { LayoutStyleProps } from '../../third_party/nitro-ui/packages/nitro-ui-renderer/src/types/LayoutStyleProps'

export type { LayoutStyleProps }

/** Fake text for a measured leaf (a NitroUI `Text`): `words` words of `wordWidth` points, lines of `lineHeight`. */
export interface TextSpec {
  words: number
  wordWidth?: number
  lineHeight?: number
}

export interface SNode {
  /** Stable name used in reports. Unique within a scenario. */
  id: string
  layout?: LayoutStyleProps
  /** Present on measured text leaves only. */
  text?: TextSpec
  children?: SNode[]
}

/** One React commit after the initial mount; the runner re-solves after each step like resetAfterCommit does. */
export type Step =
  | { op: 'setLayout'; id: string; layout: LayoutStyleProps | undefined }
  | { op: 'append'; parent: string; node: SNode }
  | { op: 'insertBefore'; parent: string; node: SNode; before: string }
  /** Moves an already mounted node before a sibling (React reorders keyed children this way). */
  | { op: 'move'; parent: string; id: string; before: string }
  | { op: 'remove'; parent: string; id: string }
  /** A Label's text changed: HybridLabel calls NLMarkDirty in the text setter and again in afterUpdate. */
  | { op: 'setText'; id: string; text: TextSpec }
  /** React's hideInstance / unhideInstance (Suspense): NLSetHidden. */
  | { op: 'setHidden'; id: string; hidden: boolean }
  /** The root view's frame changed (rotation, window resize). */
  | { op: 'resize'; width: number; height: number }

export interface Probe {
  /** Print the vertical distance between consecutive nodes' visible frames (row pitch). */
  kind: 'pitch'
  ids: string[]
}

export interface Scenario {
  name: string
  group: string
  /** Viewport passed to NLSolve for the root view. NaN = intrinsic (a portal root: performPortalLayout). */
  viewport: { width: number; height: number }
  /** The root view's single child, appended with appendChildToContainer. The root view itself has no layout props. */
  root: SNode
  steps?: { label: string; step: Step | Step[] }[]
  /** Default text metrics for this scenario's text leaves. */
  text?: { wordWidth?: number; lineHeight?: number }
  notes?: string
  probes?: Probe[]
}

export type Frame = [number, number, number, number]
export type Insets = [number, number, number, number]

export interface Delivery {
  id: string
  frame: Frame
  /** NLGetInsets read inside the frame callback, as HybridLabel.setFrame does. */
  insets: Insets
}

export interface NodeState {
  /** The last frame delivered through the frame callback: what the UIView shows. null = never delivered. */
  visible: Frame | null
  /** NLGetFrame after the pass (the provider's raw result, parent-relative). */
  frame: Frame
  /** NLGetInsets after the pass. */
  insets: Insets
}

export interface PassResult {
  label: string
  deliveries: Delivery[]
  /** Deliveries whose frame and insets equal what the view already had. */
  redundantDeliveries: number
  measureCalls: number
  nodes: Record<string, NodeState>
}

export interface ScenarioResult {
  name: string
  group: string
  passes: PassResult[]
  error?: string
}

export interface ProviderRun {
  provider: string
  dylib: string
  scale: number
  nitroCommit: string
  scenarios: ScenarioResult[]
}
