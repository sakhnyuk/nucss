// The paint records the engine sent, as each node's styles after them all (crates/nuc-paint-dump's JSON): what
// values.ts's `fromEngine` reads. Used by tailwind.ts and nuc-bench's value check (../bench/check-values.ts).
import { resolve } from 'node:path'

// The repository's root, as engine.ts has it (not imported: engine.ts imports this module).
export const PAINT_DUMP = resolve(import.meta.dir, '../..', 'target/debug/nuc-paint-dump')

export function enginePaint(buffers: { id: string; bytes: Uint8Array }[]): Record<string, Record<string, number | Record<string, unknown>>> {
  const parts: Buffer[] = []
  const u32 = (n: number): Buffer => {
    const b = Buffer.alloc(4)
    b.writeUInt32LE(n)
    return b
  }
  for (const { id, bytes } of buffers) {
    const name = Buffer.from(id)
    parts.push(u32(name.length), name, u32(bytes.length), Buffer.from(bytes))
  }
  const run = Bun.spawnSync([PAINT_DUMP], { stdin: Buffer.concat(parts), stdout: 'pipe', stderr: 'pipe' })
  if (run.exitCode !== 0) throw new Error(`nuc-paint-dump: ${run.stderr.toString().trim()}`)
  return JSON.parse(run.stdout.toString()) as Record<string, Record<string, number | Record<string, unknown>>>
}
