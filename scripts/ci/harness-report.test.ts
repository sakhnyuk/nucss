import { describe, expect, test } from 'bun:test'
import { evaluateRun, formatMarkdownSummary, parseHarnessLog, validateQuarantineData, type QuarantineMap } from './harness-report'

const SAMPLE_PASS = `Bundling 2 test files for ios…
Launching the app with http://127.0.0.1:8081…

 PASS  harness/base.harness.tsx (0.42 s)
  ✓ renders a box (12 ms)
  ✓ updates classes (8 ms)

 PASS  harness/paint.harness.tsx (1.15 s)
  ✓ paints background (20 ms)
  ○ skipped case

Test Files  2 passed (2)
Tests       3 passed | 1 skipped (4)
Time        1.60 s
`

const SAMPLE_FAIL = `
 FAIL  harness/paint.harness.tsx (1.20 s)
  ✓ paints background (18 ms)
  ✕ draws shadow (41 ms)

  ● draws shadow

    Expected 1 to equal 2

Test Files  1 failed (1)
Tests       1 failed | 1 passed (2)
Time        1.20 s
`

const SAMPLE_FILE_CRASH = `
 FAIL  harness/paint.harness.tsx (15.0 s)
  ✓ paints background (18 ms)

  ● Test file failed

    The app disconnected.

Test Files  1 failed (1)
Tests       1 passed (1)
Time        15.0 s
`

const SAMPLE_WITH_SKIPPED_FILE = `bench-test: SKIPPED tailwind.harness.tsx: no bench/harness/gen (conformance/bench/build/tailwind-record.json is written by scripts/nuc-bench export)
${SAMPLE_PASS}`

describe('validateQuarantineData', () => {
  test('accepts an empty map and valid entries', () => {
    expect(validateQuarantineData({})).toEqual({ ok: true, data: {} })
    const valid = validateQuarantineData({
      'harness/paint.harness.tsx › draws shadow': {
        issue: 'https://github.com/sakhnyuk/nucss/issues/42',
        reason: 'Transient blur rounding on Android API 36',
        platforms: ['android'],
      },
    })
    expect(valid.ok).toBe(true)
  })

  test('rejects entries without a GitHub issue URL or reason', () => {
    const missingIssue = validateQuarantineData({
      'harness/paint.harness.tsx › draws shadow': {
        reason: 'flaky',
      },
    })
    expect(missingIssue.ok).toBe(false)

    const badIssue = validateQuarantineData({
      'harness/paint.harness.tsx › draws shadow': {
        issue: '#42',
        reason: 'must be full URL',
      },
    })
    expect(badIssue.ok).toBe(false)

    const emptyReason = validateQuarantineData({
      'harness/paint.harness.tsx › draws shadow': {
        issue: 'https://github.com/sakhnyuk/nucss/issues/42',
        reason: '   ',
      },
    })
    expect(emptyReason.ok).toBe(false)

    const badPlatform = validateQuarantineData({
      'harness/paint.harness.tsx › draws shadow': {
        issue: 'https://github.com/sakhnyuk/nucss/issues/42',
        reason: 'bad platform',
        platforms: ['web'],
      },
    })
    expect(badPlatform.ok).toBe(false)

    const unknownField = validateQuarantineData({
      'harness/paint.harness.tsx › draws shadow': {
        issue: 'https://github.com/sakhnyuk/nucss/issues/42',
        reason: 'typo',
        platform: 'ios',
      },
    })
    expect(unknownField.ok).toBe(false)
  })
})

describe('parseHarnessLog & evaluateRun', () => {
  test('passes a clean run and formats Markdown summary', () => {
    const parsed = parseHarnessLog(SAMPLE_PASS)
    const result = evaluateRun(parsed, 'ios', {})
    expect(result.ok).toBe(true)
    expect(result.passed).toBe(3)
    expect(result.skipped).toBe(1)
    expect(result.unquarantinedFailures).toEqual([])
    const md = formatMarkdownSummary('bench main', 'ios', result)
    expect(md).toContain('### bench main (ios) — PASS')
    expect(md).toContain('| 3 | 0 | 0 | 1 | 0 | 1.60 s |')
  })

  test('fails on unquarantined test failure', () => {
    const parsed = parseHarnessLog(SAMPLE_FAIL)
    const result = evaluateRun(parsed, 'android', {})
    expect(result.ok).toBe(false)
    expect(result.unquarantinedFailures.map((t) => t.fullName)).toEqual(['harness/paint.harness.tsx › draws shadow'])
  })

  test('allows quarantined failure on matching platform only and marks it in summary', () => {
    const quarantine: QuarantineMap = {
      'harness/paint.harness.tsx › draws shadow': {
        issue: 'https://github.com/sakhnyuk/nucss/issues/99',
        reason: 'Tracked shadow issue',
        platforms: ['android'],
      },
    }
    const parsed = parseHarnessLog(SAMPLE_FAIL)
    const onAndroid = evaluateRun(parsed, 'android', quarantine, { runnerExitCode: 1 })
    expect(onAndroid.ok).toBe(true)
    expect(onAndroid.quarantinedFailures).toHaveLength(1)
    expect(formatMarkdownSummary('bench main', 'android', onAndroid)).toContain('QUARANTINED')

    const onIos = evaluateRun(parsed, 'ios', quarantine, { runnerExitCode: 1 })
    expect(onIos.ok).toBe(false)
    expect(onIos.unquarantinedFailures).toHaveLength(1)
  })

  test('reports quarantined tests that pass', () => {
    const quarantine: QuarantineMap = {
      'harness/paint.harness.tsx › paints background': {
        issue: 'https://github.com/sakhnyuk/nucss/issues/100',
        reason: 'Should be removed once stable',
      },
    }
    const parsed = parseHarnessLog(SAMPLE_PASS)
    const result = evaluateRun(parsed, 'ios', quarantine)
    expect(result.ok).toBe(true)
    expect(result.quarantinedPasses).toHaveLength(1)
    expect(formatMarkdownSummary('bench main', 'ios', result)).toContain('Quarantined tests that passed')
  })

  test('fails on unexpected skipped file and surfaces allowed skipped files in summary', () => {
    const parsed = parseHarnessLog(SAMPLE_WITH_SKIPPED_FILE)
    expect(parsed.skippedFiles).toEqual(['tailwind.harness.tsx'])

    const disallowed = evaluateRun(parsed, 'ios', {})
    expect(disallowed.ok).toBe(false)
    expect(disallowed.unexpectedSkippedFiles).toEqual(['tailwind.harness.tsx'])
    expect(formatMarkdownSummary('bench main', 'ios', disallowed)).toContain('UNEXPECTED')

    const allowed = evaluateRun(parsed, 'ios', {}, { allowedSkippedFiles: ['tailwind.harness.tsx'] })
    expect(allowed.ok).toBe(true)
    expect(allowed.skippedFiles).toEqual(['tailwind.harness.tsx'])
    const md = formatMarkdownSummary('bench main', 'ios', allowed)
    expect(md).toContain('**Skipped files:**')
    expect(md).toContain('`tailwind.harness.tsx` (allowed)')
  })

  test('fails on file-level crash, truncated log, summary-only log, partial parse, zero tests, or unexpected non-zero exit', () => {
    const crashed = evaluateRun(parseHarnessLog(SAMPLE_FILE_CRASH), 'ios', {})
    expect(crashed.ok).toBe(false)
    expect(crashed.fileErrors).toEqual(['harness/paint.harness.tsx'])

    const truncated = evaluateRun(parseHarnessLog(' PASS  harness/base.harness.tsx (0.10 s)\n  ✓ ok (1 ms)\n'), 'ios', {})
    expect(truncated.ok).toBe(false)
    expect(truncated.hasSummary).toBe(false)

    const summaryOnly = evaluateRun(parseHarnessLog('Test Files  2 passed (2)\nTests       3 passed (3)\n'), 'ios', {})
    expect(summaryOnly.ok).toBe(false)
    expect(summaryOnly.integrityErrors.length).toBeGreaterThan(0)

    const partialParse = evaluateRun(
      parseHarnessLog(' PASS  harness/base.harness.tsx (0.10 s)\n  ✓ ok (1 ms)\nTest Files  1 passed (1)\nTests       2 passed (2)\n'),
      'ios',
      {},
    )
    expect(partialParse.ok).toBe(false)
    expect(partialParse.integrityErrors.some((e) => e.includes('parsed 1 test(s)'))).toBe(true)

    const zeroTests = evaluateRun(parseHarnessLog('Test Files  (0)\nTests       (0)\n'), 'ios', {})
    expect(zeroTests.ok).toBe(false)

    const badExit = evaluateRun(parseHarnessLog(SAMPLE_PASS), 'ios', {}, { runnerExitCode: 1 })
    expect(badExit.ok).toBe(false)
    expect(badExit.integrityErrors.some((e) => e.includes('exited with status 1'))).toBe(true)
  })
})
