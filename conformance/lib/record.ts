// Records what a harness does to a layout provider, for nuc-bench (crates/nuc-bench, docs/internals/BENCH.md): every call of
// the C contract and of nucss's `nuc_*` functions, in order, with node addresses replaced by small ids, plus
// what the harness says about its nodes (a name, a text's measure model). nuc-bench replays the recording in-process
// in Rust, so the scenarios stay defined once, here, and are built by the harnesses' own code.
//
// Off unless the process starts with NUC_RECORD set: then `recorded()` returns the symbols unchanged and the
// harnesses behave and time exactly as before. With it set, `recorded()` wraps them, and a recording is taken
// between `beginRecording()` and `endRecording()` (calls outside are passed through unrecorded).

/** A measure model nuc-bench reproduces natively (each is one of the harnesses' JS measure functions). */
export type MeasureModel =
  /** css/measure.ts `measureWords`: a block of inline-block words, as Chrome lays it out. */
  | { model: 'words'; words: number; wordWidth: number; lineHeight: number }
  /** lib/text.ts `measureText`: NitroUI's UILabel (width of the longest wrapped line). */
  | { model: 'label'; words: number; wordWidth: number; lineHeight: number }

/**
 * One call: `[name, ...args]`. A node argument is its id (the index of its NLCreate in the recording; -1 for the
 * null node); a context (a view's number) stays as is; a callback pointer is dropped; a class name is a string; a
 * stylesheet is base64. Reads record what came back: `["NLGetFrame", id, x, y, w, h]`.
 */
export type Op = [string, ...(number | string | boolean)[]]

export interface Recording {
  ops: Op[]
  /** Node id → the harness's name for it. */
  labels: Record<number, string>
  /** Context → the measure model of its text (the latest one; `measure` ops in `ops` say when it changed). */
  measures: Record<number, MeasureModel>
}

type Signature = { args: readonly string[]; returns: string }

export const RECORDING_ENABLED = process.env.NUC_RECORD !== undefined && process.env.NUC_RECORD !== ''

class Recorder {
  ops: Op[] = []
  labels: Record<number, string> = {}
  measures: Record<number, MeasureModel> = {}
  ids = new Map<number, number>()
  next = 0
}

let active: Recorder | null = null

export function beginRecording(): void {
  if (!RECORDING_ENABLED) throw new Error('set NUC_RECORD before the provider is loaded to record')
  active = new Recorder()
}

export function endRecording(): Recording {
  const r = active
  if (r === null) throw new Error('no recording')
  active = null
  return { ops: r.ops, labels: r.labels, measures: r.measures }
}

/** The harness's name for a node, used to find it in the expectations. */
export function recordLabel(node: number, name: string): void {
  const r = active
  if (r === null) return
  const id = r.ids.get(node)
  if (id !== undefined) r.labels[id] = name
}

/** A text's measure model, from now on (a text that changes records a new one). */
export function recordMeasure(context: number, model: MeasureModel): void {
  const r = active
  if (r === null) return
  r.measures[context] = model
  r.ops.push(['measure', context, model.model, model.words, model.wordWidth, model.lineHeight])
}

/** A frame the provider delivered to a view (its frame callback). */
export function recordDelivery(context: number, x: number, y: number, w: number, h: number): void {
  active?.ops.push(['delivered', context, x, y, w, h])
}

/** Calls that read and change nothing (the replay has no use for them), and the shim's loader. */
const UNRECORDED = new Set([
  'NLShimLoad',
  'NLNullNode',
  'NLNodeFromHandle',
  'NLParent',
  'NLFirstChild',
  'NLNextSibling',
  'NLChildCount',
  'NLIsDirty',
])
const FUNCTIONS_WITH_STRING = new Set(['nuc_node_set_class_name'])
const FUNCTIONS_WITH_BYTES = new Set(['nuc_set_stylesheet'])
/** Arguments that are a context, not a node, by function and position. */
const CONTEXT_ARGS: Record<string, number> = {
  NLSetFrameCallback: 1,
  NLShimSetMeasure: 1,
  nuc_node_set_min_content: 1,
}
const RENAMED: Record<string, string> = {
  NLShimSetMeasure: 'NLSetMeasureCallback',
  NLShimGetFrame: 'NLGetFrame',
  NLShimGetInsets: 'NLGetInsets',
}

function encode(r: Recorder, name: string, signature: Signature, args: unknown[]): Op {
  const op: Op = [RENAMED[name] ?? name]
  // `["nuc_node_set_attribute", node, name, value]` (the harness never removes one: no NULL value).
  if (name === 'nuc_node_set_attribute') {
    const text = (a: unknown, length: unknown) => Buffer.from(a as Uint8Array).subarray(0, Number(length)).toString('utf8')
    op.push(r.ids.get(Number(args[0])) ?? -1, text(args[1], args[2]), text(args[3], args[4]))
    return op
  }
  for (let i = 0; i < args.length; i++) {
    const kind = signature.args[i]
    const a = args[i]
    if (FUNCTIONS_WITH_STRING.has(name) && i === 1) {
      op.push(Buffer.from(a as Uint8Array).toString('utf8'))
      i++ // the length
    } else if (FUNCTIONS_WITH_BYTES.has(name) && i === 0) {
      op.push(Buffer.from(a as Uint8Array).toString('base64'))
      i++
    } else if (kind === 'ptr' && CONTEXT_ARGS[name] === i) {
      op.push(Number(a))
    } else if (kind === 'ptr') {
      if (a === null || a === 0) op.push(-1)
      else if (typeof a === 'number' || typeof a === 'bigint') {
        const id = r.ids.get(Number(a))
        // Not a node: a callback or an out-buffer, which the replay supplies itself.
        if (id !== undefined) op.push(id)
      }
    } else if (typeof a === 'number' || typeof a === 'boolean') {
      op.push(a)
    } else if (typeof a === 'bigint') {
      op.push(Number(a))
    }
  }
  return op
}

/**
 * The symbols of a dlopen'd provider, recorded when NUC_RECORD is set (else the same object). `signatures` are the
 * ones the symbols were opened with.
 */
export function recorded<T extends Record<string, (...args: never[]) => unknown>>(
  symbols: T,
  signatures: Record<string, Signature>,
): T {
  if (!RECORDING_ENABLED) return symbols
  const out: Record<string, unknown> = {}
  for (const [name, fn] of Object.entries(symbols)) {
    const signature = signatures[name]
    if (signature === undefined || UNRECORDED.has(name)) {
      out[name] = fn
      continue
    }
    out[name] = (...args: unknown[]) => {
      const r = active
      const result = (fn as (...a: unknown[]) => unknown)(...args)
      if (r === null) return result
      if (name === 'NLCreate') {
        const id = r.next++
        r.ids.set(Number(result), id)
        r.ops.push(['NLCreate', id, args[0] as number])
      } else if (name === 'nuc_document_root') {
        // The engine's own node: an id like a created one, the first time it comes back.
        let id = r.ids.get(Number(result))
        if (id === undefined) {
          id = r.next++
          r.ids.set(Number(result), id)
        }
        r.ops.push(['nuc_document_root', id])
      } else if (name === 'NLShimGetFrame' || name === 'NLShimGetInsets') {
        const node = r.ids.get(Number(args[0])) ?? -1
        const q = args[1] as Float32Array
        r.ops.push([RENAMED[name], node, q[0], q[1], q[2], q[3]])
      } else {
        r.ops.push(encode(r, name, signature, args))
        if (name === 'NLDestroy') r.ids.delete(Number(args[0]))
      }
      return result
    }
  }
  return out as T
}
