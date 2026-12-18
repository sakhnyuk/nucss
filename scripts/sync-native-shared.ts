#!/usr/bin/env bun
// Deterministic synchronizer and drift/boundary checker for shared native sources.
// Canonical sources live under `native/paint/` and `native/rn-cpp/`; each consuming package receives
// byte-identical copies so standalone builds, SwiftPM, Gradle, and npm tarballs stay self-contained.
//
//   bun scripts/sync-native-shared.ts                    copy canonical sources into git-ignored targets and prune stale files
//   bun scripts/sync-native-shared.ts --check            verify byte-for-byte sync and NitroUI-free boundary (exit 1 on drift)
//   bun scripts/sync-native-shared.ts --check-boundaries verify canonical sources and NitroUI-free boundaries without requiring targets
//   bun scripts/sync-native-shared.ts --root <dir>       operate on an alternate repository root (used by tests)

import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, extname, join, relative, resolve } from 'node:path'

export interface SyncPair {
  name: string
  source: string
  target: string
  /** Top-level subdirectories inside `target` owned by the target package (untouched by sync and --check). */
  preserveDirs?: readonly string[]
  /** Top-level files inside `target` owned by the target package (untouched by sync and --check). */
  preserveFiles?: readonly string[]
}

export interface ForbiddenPattern {
  label: string
  pattern: RegExp
  extensions: readonly string[]
  /** When true, match against raw file text (including comments); otherwise match stripped code lines. */
  raw?: boolean
}

export interface BoundaryRule {
  root: string
  forbidden: readonly ForbiddenPattern[]
}

export const SYNC_PAIRS: readonly SyncPair[] = [
  {
    name: 'ios-paint-nitro-ui',
    source: 'native/paint/ios/Paint',
    target: 'packages/nitro-ui/ios/Paint',
    preserveDirs: ['Tests'],
  },
  {
    name: 'ios-motion-nitro-ui',
    source: 'native/paint/ios/Motion',
    target: 'packages/nitro-ui/ios/Motion',
  },
  {
    name: 'android-paint-nitro-ui',
    source: 'native/paint/android/src/main/java/com/nucss',
    target: 'packages/nitro-ui/android/src/main/java/com/nucss',
  },
  {
    name: 'ios-paint-rn',
    source: 'native/paint/ios/Paint',
    target: 'packages/rn/ios/Paint',
  },
  {
    name: 'ios-motion-rn',
    source: 'native/paint/ios/Motion',
    target: 'packages/rn/ios/Motion',
  },
  {
    name: 'android-paint-rn',
    source: 'native/paint/android/src/main/java/com/nucss',
    target: 'packages/rn/android/src/main/java/com/nucss',
    preserveDirs: ['rn', 'rnfonts'],
  },
  {
    name: 'rn-fonts-lite',
    source: 'native/rn-android/fonts',
    target: 'packages/rn-lite/android/src/main/java/com/nucss/rnfonts',
  },
  {
    name: 'rn-fonts-full',
    source: 'native/rn-android/fonts',
    target: 'packages/rn/android/src/main/java/com/nucss/rnfonts',
  },
  {
    name: 'rn-cpp-lite',
    source: 'native/rn-cpp',
    target: 'packages/rn-lite/cpp',
  },
  {
    name: 'rn-cpp-full',
    source: 'native/rn-cpp',
    target: 'packages/rn/cpp',
    preserveDirs: ['test'],
    preserveFiles: [
      'CssViewComponentDescriptor.h',
      'CssViewProps.h',
      'CssViewShadowNode.cpp',
      'CssViewShadowNode.h',
      'CssViewState.h',
    ],
  },
]

export const BOUNDARY_RULES: readonly BoundaryRule[] = [
  {
    root: 'native/paint',
    forbidden: [
      {
        label: 'NitroUI Swift import',
        pattern: /\bimport\s+(?:NitroModules|NitroUIRenderer)\b/,
        extensions: ['.swift'],
      },
      {
        label: 'NitroUI Swift image type',
        pattern: /\b(?:Hybrid\w+Spec|NativeImage)\b/,
        extensions: ['.swift'],
      },
      {
        label: 'NitroUI internal Swift type',
        pattern: /\b(?:CssUIView|CssLabel|PaintBridge|MotionBridge|InteractionLock|NitroCssHost)\b/,
        extensions: ['.swift'],
      },
      {
        label: 'nucss-engine C symbol',
        pattern: /@_silgen_name\s*\(\s*"nuc_/,
        extensions: ['.swift'],
      },
      {
        label: 'NitroUI Kotlin import',
        pattern: /^\s*import\s+com\.margelo\.nitro\b/,
        extensions: ['.kt'],
        raw: true,
      },
      {
        label: 'androidx.lifecycle Kotlin import',
        pattern: /^\s*import\s+androidx\.lifecycle\b/,
        extensions: ['.kt'],
        raw: true,
      },
      {
        label: 'NitroUI Kotlin reference',
        pattern: /\bcom\.margelo\.nitro\b/,
        extensions: ['.kt'],
      },
      {
        label: 'NitroUI/engine Kotlin type',
        pattern: /\b(?:HybridImageLoaderSpec|NativeImage|AndroidHost|ViewState|NucNative)\b/,
        extensions: ['.kt'],
      },
      {
        label: 'NitroUI internal Kotlin type',
        pattern: /\b(?:CssViewGroup|CssTextView|PaintBridge|MotionBridge|InteractionLock)\b/,
        extensions: ['.kt'],
      },
    ],
  },
  {
    root: 'native/rn-cpp',
    forbidden: [
      {
        label: 'NitroUI C++ reference',
        pattern: /\b(?:NitroModules|NitroUIRenderer|HybridCssEngine)\b/,
        extensions: ['.h', '.cpp'],
      },
      {
        label: 'cross-package relative C++ include',
        pattern: /^\s*#\s*include\s*"\.\.\/.*packages\//,
        extensions: ['.h', '.cpp'],
        raw: true,
      },
    ],
  },
]

function compareAscii(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0
}

/**
 * Replaces line and nested block comments with spaces while preserving line numbers, string literals
 * (single-line `"..."` and triple-quoted `"""..."""`), and Kotlin character literals (`'x'`, `'"'`, `'\''`, `'\u0022'`).
 */
export function stripComments(source: string, ext = '.kt'): string {
  const out: string[] = []
  const rawTripleQuotes = ext === '.kt'
  let i = 0
  let inString = false
  let inTriple = false
  let blockDepth = 0

  while (i < source.length) {
    const c = source[i]!
    const next = source[i + 1]

    if (blockDepth > 0) {
      if (c === '/' && next === '*') {
        blockDepth++
        out.push('  ')
        i += 2
      } else if (c === '*' && next === '/') {
        blockDepth--
        out.push('  ')
        i += 2
      } else {
        out.push(c === '\n' ? '\n' : ' ')
        i++
      }
      continue
    }

    if (inTriple) {
      if (!rawTripleQuotes && c === '\\' && next !== undefined) {
        out.push(c, next)
        i += 2
        continue
      }
      if (c === '"' && next === '"' && source[i + 2] === '"') {
        out.push('"""')
        i += 3
        inTriple = false
        continue
      }
      out.push(c)
      i++
      continue
    }

    if (inString) {
      out.push(c)
      if (c === '\\' && next !== undefined) {
        out.push(next)
        i += 2
        continue
      }
      if (c === '"' || c === '\n') inString = false
      i++
      continue
    }

    // Triple-quoted strings (`"""..."""`) in Kotlin and Swift.
    if (c === '"' && next === '"' && source[i + 2] === '"') {
      out.push('"""')
      i += 3
      inTriple = true
      continue
    }

    if (c === '"') {
      inString = true
      out.push(c)
      i++
      continue
    }

    // Character literals (`'a'`, `'"'`, `'\''`, `'\u0022'`) so `'"'` does not open a double-quoted string.
    if (c === "'") {
      if (next === '\\') {
        if (source[i + 2] === 'u' && /^[0-9a-fA-F]{4}'/.test(source.slice(i + 3, i + 8))) {
          out.push(source.slice(i, i + 8))
          i += 8
          continue
        }
        if (source[i + 2] !== undefined && source[i + 3] === "'") {
          out.push(source.slice(i, i + 4))
          i += 4
          continue
        }
      } else if (next !== undefined && next !== "'" && next !== '\n' && source[i + 2] === "'") {
        out.push(source.slice(i, i + 3))
        i += 3
        continue
      }
    }

    if (c === '/' && next === '/') {
      while (i < source.length && source[i] !== '\n') {
        out.push(' ')
        i++
      }
      continue
    }

    if (c === '/' && next === '*') {
      blockDepth = 1
      out.push('  ')
      i += 2
      continue
    }

    out.push(c)
    i++
  }
  return out.join('')
}

interface CollectResult {
  files: string[]
  symlinks: string[]
}

function collectFiles(
  dir: string,
  preserveDirs: readonly string[] = [],
  preserveFiles: readonly string[] = [],
): CollectResult {
  if (!existsSync(dir)) return { files: [], symlinks: [] }
  const preservedDirs = new Set(preserveDirs)
  const preservedFiles = new Set(preserveFiles)
  const files: string[] = []
  const symlinks: string[] = []
  const walk = (current: string, depth: number) => {
    const entries = readdirSync(current, { withFileTypes: true }).sort((a, b) => compareAscii(a.name, b.name))
    for (const entry of entries) {
      if (entry.name === '.DS_Store') continue
      if (depth === 0 && entry.isDirectory() && preservedDirs.has(entry.name)) continue
      if (depth === 0 && entry.isFile() && preservedFiles.has(entry.name)) continue
      const full = join(current, entry.name)
      const rel = relative(dir, full).split('\\').join('/')
      if (entry.isSymbolicLink()) {
        symlinks.push(rel)
      } else if (entry.isDirectory()) {
        walk(full, depth + 1)
      } else if (entry.isFile()) {
        files.push(rel)
      }
    }
  }
  walk(dir, 0)
  return { files, symlinks }
}

function pruneEmptyDirs(dir: string, preserveDirs: readonly string[] = []): void {
  if (!existsSync(dir)) return
  const preserved = new Set(preserveDirs)
  const walk = (current: string, depth: number): boolean => {
    const entries = readdirSync(current, { withFileTypes: true })
    let remaining = 0
    for (const entry of entries) {
      if (depth === 0 && entry.isDirectory() && preserved.has(entry.name)) {
        remaining++
        continue
      }
      const full = join(current, entry.name)
      if (entry.isDirectory() && !entry.isSymbolicLink()) {
        if (!walk(full, depth + 1)) remaining++
      } else {
        remaining++
      }
    }
    if (depth > 0 && remaining === 0) {
      rmSync(current, { recursive: true, force: true })
      return true
    }
    return false
  }
  walk(dir, 0)
}

export interface RunOptions {
  root: string
  check: boolean
  boundariesOnly?: boolean
  pairs?: readonly SyncPair[]
  boundaries?: readonly BoundaryRule[]
}

export interface RunResult {
  ok: boolean
  copied: number
  removed: number
  checkedFiles: number
  errors: string[]
}

export function checkBoundaries(root: string, rules: readonly BoundaryRule[] = BOUNDARY_RULES): string[] {
  const errors: string[] = []
  for (const rule of rules) {
    const dir = join(root, rule.root)
    if (!existsSync(dir)) continue
    const { files, symlinks } = collectFiles(dir)
    for (const sym of symlinks) {
      errors.push(`symlink not allowed: ${rule.root}/${sym}`)
    }
    for (const rel of files) {
      const ext = extname(rel)
      const applicable = rule.forbidden.filter((item) => item.extensions.includes(ext))
      if (applicable.length === 0) continue
      const raw = readFileSync(join(dir, rel), 'utf8')
      const rawLines = raw.split('\n')
      let codeLines: string[] | null = null
      for (const item of applicable) {
        const lines = item.raw ? rawLines : (codeLines ??= stripComments(raw, ext).split('\n'))
        for (let idx = 0; idx < lines.length; idx++) {
          if (item.pattern.test(lines[idx]!)) {
            errors.push(`boundary violation (${item.label}): ${rule.root}/${rel}:${idx + 1}`)
          }
        }
      }
    }
  }
  return errors
}

export function runSync(options: RunOptions): RunResult {
  const pairs = options.pairs ?? SYNC_PAIRS
  const boundaries = options.boundaries ?? BOUNDARY_RULES
  const errors = checkBoundaries(options.root, boundaries)
  let copied = 0
  let removed = 0
  let checkedFiles = 0

  // Pre-validate all pairs (missing sources, forbidden preserveDirs in source, symlinks) before writing anything.
  const collected: Array<{ pair: SyncPair; srcDir: string; dstDir: string; srcFiles: string[]; dstFiles: string[] }> = []
  for (const pair of pairs) {
    const srcDir = join(options.root, pair.source)
    const dstDir = join(options.root, pair.target)
    if (!existsSync(srcDir)) {
      errors.push(`[${pair.name}] missing source directory: ${pair.source}`)
      continue
    }
    const preserve = pair.preserveDirs ?? []
    const preserveFiles = pair.preserveFiles ?? []
    for (const dirName of preserve) {
      if (existsSync(join(srcDir, dirName))) {
        errors.push(`[${pair.name}] preserved directory must not exist in source: ${pair.source}/${dirName}`)
      }
    }
    for (const fileName of preserveFiles) {
      if (existsSync(join(srcDir, fileName))) {
        errors.push(`[${pair.name}] preserved file must not exist in source: ${pair.source}/${fileName}`)
      }
    }
    const src = collectFiles(srcDir)
    const dst = collectFiles(dstDir, preserve, preserveFiles)
    for (const sym of src.symlinks) {
      errors.push(`[${pair.name}] symlink not allowed in source: ${pair.source}/${sym}`)
    }
    for (const sym of dst.symlinks) {
      errors.push(`[${pair.name}] symlink not allowed in target: ${pair.target}/${sym}`)
    }
    collected.push({ pair, srcDir, dstDir, srcFiles: src.files, dstFiles: dst.files })
  }

  if (options.boundariesOnly) {
    for (const { srcFiles } of collected) {
      checkedFiles += srcFiles.length
    }
    return { ok: errors.length === 0, copied, removed, checkedFiles, errors }
  }

  if (errors.length > 0 && !options.check) {
    return { ok: false, copied, removed, checkedFiles, errors }
  }

  for (const { pair, srcDir, dstDir, srcFiles, dstFiles } of collected) {
    const preserve = pair.preserveDirs ?? []
    const srcSet = new Set(srcFiles)
    const dstSet = new Set(dstFiles)

    if (options.check) {
      if (!existsSync(dstDir)) {
        errors.push(`[${pair.name}] missing target directory: ${pair.target}`)
        continue
      }
      for (const rel of srcFiles) {
        checkedFiles++
        if (!dstSet.has(rel)) {
          errors.push(`[${pair.name}] missing in target: ${pair.target}/${rel}`)
          continue
        }
        const a = readFileSync(join(srcDir, rel))
        const b = readFileSync(join(dstDir, rel))
        if (Buffer.compare(a, b) !== 0) {
          errors.push(`[${pair.name}] drifted file: ${pair.target}/${rel} != ${pair.source}/${rel}`)
        }
      }
      for (const rel of dstFiles) {
        if (!srcSet.has(rel)) {
          errors.push(`[${pair.name}] extra file in target: ${pair.target}/${rel}`)
        }
      }
    } else {
      mkdirSync(dstDir, { recursive: true })
      for (const rel of srcFiles) {
        checkedFiles++
        const srcPath = join(srcDir, rel)
        const dstPath = join(dstDir, rel)
        const bytes = readFileSync(srcPath)
        const same = existsSync(dstPath) && Buffer.compare(bytes, readFileSync(dstPath)) === 0
        if (!same) {
          mkdirSync(dirname(dstPath), { recursive: true })
          writeFileSync(dstPath, bytes)
          copied++
        }
      }
      for (const rel of dstFiles) {
        if (!srcSet.has(rel)) {
          rmSync(join(dstDir, rel), { force: true })
          removed++
        }
      }
      pruneEmptyDirs(dstDir, preserve)
    }
  }

  return { ok: errors.length === 0, copied, removed, checkedFiles, errors }
}

export function parseCliArgs(
  args: readonly string[],
  defaultRoot: string,
): { ok: true; check: boolean; boundariesOnly: boolean; root: string } | { ok: false; error: string } {
  let check = false
  let boundariesOnly = false
  let root = defaultRoot
  for (let i = 0; i < args.length; i++) {
    const arg = args[i]!
    if (arg === '--check') {
      check = true
    } else if (arg === '--check-boundaries') {
      boundariesOnly = true
    } else if (arg === '--root') {
      const value = args[i + 1]
      if (!value || value.startsWith('-')) {
        return { ok: false, error: 'missing value for --root' }
      }
      root = resolve(value)
      i++
    } else {
      return { ok: false, error: `unknown argument: ${arg}` }
    }
  }
  return { ok: true, check, boundariesOnly, root }
}

if (import.meta.main) {
  const parsed = parseCliArgs(process.argv.slice(2), resolve(import.meta.dir, '..'))
  if (!parsed.ok) {
    console.error(`FAIL ${parsed.error}`)
    console.error('Usage: bun scripts/sync-native-shared.ts [--check | --check-boundaries] [--root <dir>]')
    process.exit(1)
  }

  const result = runSync({ root: parsed.root, check: parsed.check, boundariesOnly: parsed.boundariesOnly })
  if (!result.ok) {
    for (const err of result.errors) console.error(`FAIL ${err}`)
    if (parsed.check) {
      console.error(
        'Edit canonical files under native/paint/ or native/rn-cpp/ and run `bun scripts/sync-native-shared.ts` (running sync overwrites edits made directly in target packages).',
      )
    }
    process.exit(1)
  }
  if (parsed.boundariesOnly) {
    console.log(`sync-native-shared: boundaries ok (${SYNC_PAIRS.length} pairs, ${result.checkedFiles} files)`)
  } else if (parsed.check) {
    console.log(`sync-native-shared: ok (${SYNC_PAIRS.length} pairs, ${result.checkedFiles} files)`)
  } else {
    console.log(
      `sync-native-shared: synced ${SYNC_PAIRS.length} pairs (${result.checkedFiles} files, ${result.copied} updated, ${result.removed} removed)`,
    )
  }
}
