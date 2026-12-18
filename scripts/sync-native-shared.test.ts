import { afterAll, expect, test } from 'bun:test'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { BOUNDARY_RULES, parseCliArgs, runSync, stripComments, SYNC_PAIRS } from './sync-native-shared'

const made: string[] = []
afterAll(() => made.forEach((dir) => rmSync(dir, { recursive: true, force: true })))

function makeWorkspace(files: Record<string, string>): string {
  const root = mkdtempSync(join(tmpdir(), 'sync-native-shared-'))
  made.push(root)
  for (const [rel, content] of Object.entries(files)) {
    const full = join(root, rel)
    mkdirSync(dirname(full), { recursive: true })
    writeFileSync(full, content)
  }
  return root
}

const baselineFiles: Record<string, string> = {
  'native/paint/ios/Paint/CssPaint.swift': 'internal import UIKit\nenum CssPaint {}\n',
  'native/paint/ios/Motion/MotionCurves.swift': 'internal import Foundation\nstruct Curve {}\n',
  'native/paint/android/src/main/java/com/nucss/paint/CssPaint.kt': 'package com.nucss.paint\nobject CssPaint\n',
  'native/paint/android/src/main/java/com/nucss/motion/MotionClock.kt': 'package com.nucss.motion\nobject MotionClock\n',
  'native/paint/android/src/main/java/com/nucss/util/WeakRegistry.kt': 'package com.nucss.util\nclass WeakRegistry\n',
  'native/rn-android/fonts/NucRnFonts.kt': 'package com.nucss.rnfonts\nobject NucRnFonts\n',
  'native/rn-cpp/NucRnRuntime.h': '#pragma once\nnamespace nucss::rnlite {}\n',
  'packages/nitro-ui/ios/Paint/Tests/WireValuesTests.swift': '// target-only test\n',
  'packages/rn/cpp/CssViewState.h': '// full-only preserved file\n',
  'packages/rn/android/src/main/java/com/nucss/rn/CssViewManager.kt': 'package com.nucss.rn\nclass CssViewManager\n',
}

test('sync copies canonical files, preserves target-only preserveDirs and preserveFiles, and passes --check', () => {
  const root = makeWorkspace({
    ...baselineFiles,
    'packages/nitro-ui/ios/Paint/Stale.swift': '// stale file\n',
    'packages/nitro-ui/android/src/main/java/com/nucss/old/Obsolete.kt': 'package com.nucss.old\n',
    'packages/rn/android/src/main/java/com/nucss/old/Stale.kt': 'package com.nucss.old\n',
    'packages/rn/cpp/Stale.cpp': '// stale cpp file\n',
  })

  const synced = runSync({ root, check: false })
  expect(synced.ok).toBe(true)
  // 5 files to nitro-ui + 2 files to rn/ios + 3 files to rn/android + 1 file to rn-lite/cpp + 1 file to rn/cpp + 2 font copies = 14 copies
  expect(synced.copied).toBe(14)
  expect(synced.removed).toBe(4)
  expect(existsSync(join(root, 'packages/nitro-ui/ios/Paint/Stale.swift'))).toBe(false)
  expect(existsSync(join(root, 'packages/nitro-ui/android/src/main/java/com/nucss/old'))).toBe(false)
  expect(existsSync(join(root, 'packages/rn/android/src/main/java/com/nucss/old'))).toBe(false)
  expect(existsSync(join(root, 'packages/rn/cpp/Stale.cpp'))).toBe(false)
  expect(readFileSync(join(root, 'packages/nitro-ui/ios/Paint/Tests/WireValuesTests.swift'), 'utf8')).toBe('// target-only test\n')
  expect(readFileSync(join(root, 'packages/rn/cpp/CssViewState.h'), 'utf8')).toBe('// full-only preserved file\n')
  expect(readFileSync(join(root, 'packages/rn/android/src/main/java/com/nucss/rn/CssViewManager.kt'), 'utf8')).toBe(
    'package com.nucss.rn\nclass CssViewManager\n',
  )

  const checked = runSync({ root, check: true })
  expect(checked.ok).toBe(true)
  expect(checked.checkedFiles).toBe(14)
  expect(checked.errors).toEqual([])
})

test('--check detects byte drift, missing target file, and extra target file', () => {
  const root = makeWorkspace(baselineFiles)
  expect(runSync({ root, check: false }).ok).toBe(true)

  writeFileSync(join(root, 'packages/nitro-ui/ios/Paint/CssPaint.swift'), 'internal import UIKit\nenum CssPaint { /* drifted */ }\n')
  rmSync(join(root, 'packages/nitro-ui/ios/Motion/MotionCurves.swift'))
  writeFileSync(join(root, 'packages/nitro-ui/android/src/main/java/com/nucss/paint/Extra.kt'), 'package com.nucss.paint\n')

  const checked = runSync({ root, check: true })
  expect(checked.ok).toBe(false)
  expect(checked.errors.some((e) => e.includes('drifted file') && e.includes('CssPaint.swift'))).toBe(true)
  expect(checked.errors.some((e) => e.includes('missing in target') && e.includes('MotionCurves.swift'))).toBe(true)
  expect(checked.errors.some((e) => e.includes('extra file in target') && e.includes('Extra.kt'))).toBe(true)
})

test('boundary check rejects NitroUI imports, internal host types, engine C symbols, and androidx.lifecycle', () => {
  const root = makeWorkspace({
    ...baselineFiles,
    'native/paint/ios/Paint/Leak.swift': [
      'internal import NitroModules',
      '@_silgen_name("nuc_fonts_changed")',
      'private func nuc_fonts_changed()',
      'func bad(_ v: CssUIView, _ l: CssLabel) { _ = PaintBridge.self; _ = InteractionLock.self; _ = NitroCssHost.self }',
      'func badSpec(_ s: HybridFooSpec) {}',
    ].join('\n'),
    'native/paint/android/src/main/java/com/nucss/paint/Leak.kt': [
      'package com.nucss.paint',
      'import com.margelo.nitro.renderer.ViewState',
      'import androidx.lifecycle.Lifecycle',
      'fun bad(v: AndroidHost, g: CssViewGroup, t: CssTextView) { PaintBridge.sync(v) }',
    ].join('\n'),
  })

  const synced = runSync({ root, check: false })
  expect(synced.ok).toBe(false)
  expect(synced.copied).toBe(0)
  expect(synced.errors.some((e) => e.includes('NitroUI Swift import') && e.includes('Leak.swift:1'))).toBe(true)
  expect(synced.errors.some((e) => e.includes('nucss-engine C symbol') && e.includes('Leak.swift:2'))).toBe(true)
  expect(synced.errors.some((e) => e.includes('NitroUI internal Swift type') && e.includes('Leak.swift:4'))).toBe(true)
  expect(synced.errors.some((e) => e.includes('NitroUI Swift image type') && e.includes('Leak.swift:5'))).toBe(true)
  expect(synced.errors.some((e) => e.includes('NitroUI Kotlin import') && e.includes('Leak.kt:2'))).toBe(true)
  expect(synced.errors.some((e) => e.includes('androidx.lifecycle Kotlin import') && e.includes('Leak.kt:3'))).toBe(true)
  expect(synced.errors.some((e) => e.includes('NitroUI/engine Kotlin type') && e.includes('Leak.kt:4'))).toBe(true)
  expect(synced.errors.some((e) => e.includes('NitroUI internal Kotlin type') && e.includes('Leak.kt:4'))).toBe(true)
})

test('stripComments handles char literals and triple-quoted strings so leaks after them are still caught', () => {
  const root = makeWorkspace({
    ...baselineFiles,
    'native/paint/android/src/main/java/com/nucss/paint/Tricky.kt': [
      'package com.nucss.paint',
      'val q = \'"\'; val c = "a//b"; val x = AndroidHost.context',
      'val raw = """contains // and /* not a comment */ and "quote" """',
      'val y = ViewState',
    ].join('\n'),
  })

  const checked = runSync({ root, check: true })
  expect(checked.ok).toBe(false)
  expect(checked.errors.some((e) => e.includes('Tricky.kt:2') && e.includes('AndroidHost'))).toBe(false) // label is type category
  expect(checked.errors.some((e) => e.includes('NitroUI/engine Kotlin type') && e.includes('Tricky.kt:2'))).toBe(true)
  expect(checked.errors.some((e) => e.includes('NitroUI/engine Kotlin type') && e.includes('Tricky.kt:4'))).toBe(true)
})

test('boundary check ignores explanatory comments mentioning ViewState or NativeImage while catching code', () => {
  const root = makeWorkspace({
    ...baselineFiles,
    'native/paint/android/src/main/java/com/nucss/paint/DropShadowPlan.kt': [
      'package com.nucss.paint',
      '/* Comment mentioning ViewState and /* nested NativeImage */ safely. */',
      '// Another comment about AndroidHost and HybridImageLoaderSpec',
      'object DropShadowPlan',
    ].join('\n'),
  })

  const synced = runSync({ root, check: false, pairs: SYNC_PAIRS, boundaries: BOUNDARY_RULES })
  expect(synced.ok).toBe(true)
  expect(stripComments('a /* b /* c */ d */ e\n// f\ng')).toBe('a                   e\n    \ng')
})

test('rejects symlinks in source or target and forbids preserveDirs and preserveFiles inside source', () => {
  const root = makeWorkspace({
    ...baselineFiles,
    'native/paint/ios/Paint/Tests/BadTest.swift': '// should not be in source\n',
    'native/rn-cpp/CssViewState.h': '// should not be in canonical shared source\n',
  })
  symlinkSync(
    join(root, 'native/paint/ios/Paint/CssPaint.swift'),
    join(root, 'native/paint/ios/Paint/Linked.swift'),
  )

  const res = runSync({ root, check: false })
  expect(res.ok).toBe(false)
  expect(res.copied).toBe(0)
  expect(res.errors.some((e) => e.includes('preserved directory must not exist in source'))).toBe(true)
  expect(res.errors.some((e) => e.includes('preserved file must not exist in source'))).toBe(true)
  expect(res.errors.some((e) => e.includes('symlink not allowed'))).toBe(true)
})

test('boundary check rejects NitroUI references and cross-package includes in native/rn-cpp', () => {
  const root = makeWorkspace({
    ...baselineFiles,
    'native/rn-cpp/Leak.cpp': [
      '#include "../../packages/rn/cpp/CssViewState.h"',
      'void bad() { HybridCssEngine *e = nullptr; (void)e; }',
    ].join('\n'),
  })

  const res = runSync({ root, check: false })
  expect(res.ok).toBe(false)
  expect(res.copied).toBe(0)
  expect(res.errors.some((e) => e.includes('cross-package relative C++ include') && e.includes('Leak.cpp:1'))).toBe(true)
  expect(res.errors.some((e) => e.includes('NitroUI C++ reference') && e.includes('Leak.cpp:2'))).toBe(true)
})

test('CLI rejects unknown flags without writing and prints canonical edit guidance on --check failure', () => {
  expect(parseCliArgs(['--chek'], '/tmp').ok).toBe(false)
  expect(parseCliArgs(['--root'], '/tmp').ok).toBe(false)
  expect(parseCliArgs(['--check', '--root', '/tmp/x'], '/tmp')).toEqual({
    ok: true,
    check: true,
    boundariesOnly: false,
    root: '/tmp/x',
  })
  expect(parseCliArgs(['--check-boundaries', '--root', '/tmp/x'], '/tmp')).toEqual({
    ok: true,
    check: false,
    boundariesOnly: true,
    root: '/tmp/x',
  })

  const root = makeWorkspace(baselineFiles)
  const checkBounds = Bun.spawnSync(['bun', join(import.meta.dir, 'sync-native-shared.ts'), '--check-boundaries', '--root', root], {
    stdout: 'pipe',
    stderr: 'pipe',
  })
  expect(checkBounds.exitCode).toBe(0)
  expect(checkBounds.stdout.toString()).toContain('boundaries ok')
  // Must not have written target files during --check-boundaries.
  expect(existsSync(join(root, 'packages/nitro-ui/ios/Paint/CssPaint.swift'))).toBe(false)
  const badFlag = Bun.spawnSync(['bun', join(import.meta.dir, 'sync-native-shared.ts'), '--chek', '--root', root], {
    stderr: 'pipe',
  })
  expect(badFlag.exitCode).toBe(1)
  expect(badFlag.stderr.toString()).toContain('unknown argument: --chek')
  // Must not have written target files when rejecting an unknown flag.
  expect(existsSync(join(root, 'packages/nitro-ui/ios/Paint/CssPaint.swift'))).toBe(false)

  const checkDrift = Bun.spawnSync(['bun', join(import.meta.dir, 'sync-native-shared.ts'), '--check', '--root', root], {
    stderr: 'pipe',
  })
  expect(checkDrift.exitCode).toBe(1)
  expect(checkDrift.stderr.toString()).toContain('Edit canonical files under native/paint/')
  expect(checkDrift.stderr.toString()).toContain('overwrites edits made directly in target packages')
})
