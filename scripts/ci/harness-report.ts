#!/usr/bin/env bun
// Validates harness quarantine lists and evaluates `nitro-ui test` logs against them, writing a Markdown summary
// suitable for `$GITHUB_STEP_SUMMARY`.
//
//   bun scripts/ci/harness-report.ts --validate bench/harness/quarantine.json
//   bun scripts/ci/harness-report.ts --log <file> --suite <label> --platform <ios|android> \
//     [--quarantine bench/harness/quarantine.json] [--allow-skipped <file>] [--exit-code <n>] [--summary <md-file>]
//
// Rules:
//   - No test retries. Every failing test not covered by a valid quarantine entry fails the run (exit 1).
//   - File-level crashes (`Test file failed`), truncated/mismatched logs, zero-test runs, non-zero runner exits
//     without quarantined failures, and unallowed `bench-test: SKIPPED <file>` lines always fail the run.
//   - Every quarantine entry must link to a GitHub issue URL and state a reason.
import { appendFileSync, readFileSync } from 'node:fs'
import { parseArgs } from 'node:util'

export type Platform = 'ios' | 'android'

export interface QuarantineEntry {
  issue: string
  reason: string
  platforms?: Platform[]
}

export type QuarantineMap = Record<string, QuarantineEntry>

export interface ParsedTest {
  file: string
  name: string
  fullName: string
  status: 'passed' | 'failed' | 'skipped' | 'todo'
}

export interface ParsedHarnessLog {
  filesCount: number
  tests: ParsedTest[]
  fileErrors: string[]
  skippedFiles: string[]
  hasSummary: boolean
  reportedFilesTotal: number
  reportedFilesFailed: number
  reportedTestsTotal: number
  reportedTestsFailed: number
  duration?: string
}

export interface QuarantineHit {
  test: ParsedTest
  key: string
  entry: QuarantineEntry
}

export interface EvaluateOptions {
  allowedSkippedFiles?: readonly string[]
  runnerExitCode?: number
}

export interface EvaluationResult {
  filesCount: number
  passed: number
  failed: number
  skipped: number
  todo: number
  fileErrors: string[]
  skippedFiles: string[]
  unexpectedSkippedFiles: string[]
  unquarantinedFailures: ParsedTest[]
  quarantinedFailures: QuarantineHit[]
  quarantinedPasses: QuarantineHit[]
  integrityErrors: string[]
  hasSummary: boolean
  ok: boolean
  duration?: string
}

const ISSUE_URL_RE = /^https:\/\/github\.com\/[^/\s]+\/[^/\s]+\/issues\/[0-9]+$/
const ANSI_RE = /\x1b\[[0-9;]*m/g
const ALLOWED_KEYS = new Set(['issue', 'reason', 'platforms'])
const VALID_PLATFORMS = new Set<string>(['ios', 'android'])

export function stripAnsi(text: string): string {
  return text.replace(ANSI_RE, '')
}

export function validateQuarantineData(raw: unknown): { ok: true; data: QuarantineMap } | { ok: false; errors: string[] } {
  const errors: string[] = []
  if (raw === null || typeof raw !== 'object' || Array.isArray(raw)) {
    return { ok: false, errors: ['quarantine file must be a JSON object mapping test names to entries'] }
  }
  const result: QuarantineMap = {}
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (key.trim() === '') {
      errors.push('quarantine entry has an empty test name key')
      continue
    }
    if (value === null || typeof value !== 'object' || Array.isArray(value)) {
      errors.push(`"${key}": entry must be an object with "issue" and "reason"`)
      continue
    }
    const obj = value as Record<string, unknown>
    for (const field of Object.keys(obj)) {
      if (!ALLOWED_KEYS.has(field)) errors.push(`"${key}": unknown field "${field}"`)
    }
    if (typeof obj.issue !== 'string' || !ISSUE_URL_RE.test(obj.issue)) {
      errors.push(`"${key}": "issue" must be a GitHub issue URL (https://github.com/<owner>/<repo>/issues/<number>)`)
    }
    if (typeof obj.reason !== 'string' || obj.reason.trim() === '') {
      errors.push(`"${key}": "reason" must be a non-empty string`)
    }
    let platforms: Platform[] | undefined
    if (obj.platforms !== undefined) {
      if (!Array.isArray(obj.platforms) || obj.platforms.length === 0) {
        errors.push(`"${key}": "platforms" must be a non-empty array of "ios" and/or "android"`)
      } else {
        const seen = new Set<string>()
        platforms = []
        for (const p of obj.platforms) {
          if (typeof p !== 'string' || !VALID_PLATFORMS.has(p)) {
            errors.push(`"${key}": invalid platform "${String(p)}" (expected "ios" or "android")`)
          } else if (seen.has(p)) {
            errors.push(`"${key}": duplicate platform "${p}"`)
          } else {
            seen.add(p)
            platforms.push(p as Platform)
          }
        }
      }
    }
    if (errors.length === 0) {
      result[key] = {
        issue: obj.issue as string,
        reason: (obj.reason as string).trim(),
        ...(platforms ? { platforms } : {}),
      }
    }
  }
  return errors.length === 0 ? { ok: true, data: result } : { ok: false, errors }
}

export function loadQuarantine(path: string): QuarantineMap {
  let raw: unknown
  try {
    raw = JSON.parse(readFileSync(path, 'utf8'))
  } catch (error) {
    throw new Error(`failed to read/parse quarantine file ${path}: ${error instanceof Error ? error.message : String(error)}`)
  }
  const checked = validateQuarantineData(raw)
  if (!checked.ok) {
    throw new Error(`invalid quarantine file ${path}:\n  - ${checked.errors.join('\n  - ')}`)
  }
  return checked.data
}

export function parseHarnessLog(rawLog: string): ParsedHarnessLog {
  const lines = stripAnsi(rawLog).split(/\r?\n/)
  const tests: ParsedTest[] = []
  const fileErrors: string[] = []
  const skippedFiles: string[] = []
  let filesCount = 0
  let currentFile = ''
  let hasFilesSummary = false
  let hasTestsSummary = false
  let reportedFilesTotal = 0
  let reportedFilesFailed = 0
  let reportedTestsTotal = 0
  let reportedTestsFailed = 0
  let duration: string | undefined

  for (const line of lines) {
    const skippedMatch = /^bench-test:\s+SKIPPED\s+(\S+?)(?::|\s|$)/.exec(line)
    if (skippedMatch) {
      skippedFiles.push(skippedMatch[1]!)
      continue
    }
    const fileMatch = /^\s*(?:PASS|FAIL)\s+(\S+)\s+\([^)]+\)\s*$/.exec(line)
    if (fileMatch) {
      currentFile = fileMatch[1]!
      filesCount++
      continue
    }
    const testMatch = /^\s+([✓✕○✎])\s+(.+?)\s*$/.exec(line)
    if (testMatch && currentFile !== '') {
      const icon = testMatch[1]!
      let name = testMatch[2]!
      if (icon === '✓' || icon === '✕') {
        name = name.replace(/\s+\(\d+\s+ms\)$/, '')
      }
      const status =
        icon === '✓' ? 'passed' : icon === '✕' ? 'failed' : icon === '○' ? 'skipped' : 'todo'
      tests.push({ file: currentFile, name, fullName: `${currentFile} › ${name}`, status })
      continue
    }
    if (/^\s+●\s+Test file failed\s*$/.test(line)) {
      fileErrors.push(currentFile || '(unknown file)')
      continue
    }
    if (/^Test Files\s+/.test(line)) {
      hasFilesSummary = true
      const total = /\((\d+)\)\s*$/.exec(line)
      if (total) reportedFilesTotal = Number(total[1])
      const m = /(\d+)\s+failed/.exec(line)
      if (m) reportedFilesFailed = Number(m[1])
      continue
    }
    if (/^Tests\s+/.test(line)) {
      hasTestsSummary = true
      const total = /\((\d+)\)\s*$/.exec(line)
      if (total) reportedTestsTotal = Number(total[1])
      const m = /(\d+)\s+failed/.exec(line)
      if (m) reportedTestsFailed = Number(m[1])
      continue
    }
    const timeMatch = /^Time\s+(.+?)\s*$/.exec(line)
    if (timeMatch) {
      duration = timeMatch[1]!
    }
  }

  return {
    filesCount,
    tests,
    fileErrors,
    skippedFiles,
    hasSummary: hasFilesSummary && hasTestsSummary,
    reportedFilesTotal,
    reportedFilesFailed,
    reportedTestsTotal,
    reportedTestsFailed,
    duration,
  }
}

function matchQuarantine(test: ParsedTest, platform: Platform, quarantine: QuarantineMap): { key: string; entry: QuarantineEntry } | undefined {
  for (const candidate of [test.fullName, test.name]) {
    const entry = quarantine[candidate]
    if (!entry) continue
    if (entry.platforms && !entry.platforms.includes(platform)) continue
    return { key: candidate, entry }
  }
  return undefined
}

export function evaluateRun(
  parsed: ParsedHarnessLog,
  platform: Platform,
  quarantine: QuarantineMap,
  options: EvaluateOptions = {},
): EvaluationResult {
  let passed = 0
  let failed = 0
  let skipped = 0
  let todo = 0
  const unquarantinedFailures: ParsedTest[] = []
  const quarantinedFailures: QuarantineHit[] = []
  const quarantinedPasses: QuarantineHit[] = []
  const integrityErrors: string[] = []

  for (const test of parsed.tests) {
    const q = matchQuarantine(test, platform, quarantine)
    if (test.status === 'passed') {
      passed++
      if (q) quarantinedPasses.push({ test, ...q })
    } else if (test.status === 'failed') {
      failed++
      if (q) quarantinedFailures.push({ test, ...q })
      else unquarantinedFailures.push(test)
    } else if (test.status === 'skipped') {
      skipped++
    } else {
      todo++
    }
  }

  const allowedSkipped = new Set(options.allowedSkippedFiles ?? [])
  const unexpectedSkippedFiles = parsed.skippedFiles.filter((f) => !allowedSkipped.has(f))

  if (!parsed.hasSummary) {
    integrityErrors.push('missing `Test Files` / `Tests` summary line (run crashed or aborted before completion)')
  } else {
    if (parsed.reportedFilesTotal <= 0 || parsed.filesCount !== parsed.reportedFilesTotal) {
      integrityErrors.push(`parsed ${parsed.filesCount} test file(s), but summary reported (${parsed.reportedFilesTotal})`)
    }
    if (parsed.reportedTestsTotal <= 0 || parsed.tests.length !== parsed.reportedTestsTotal) {
      integrityErrors.push(`parsed ${parsed.tests.length} test(s), but summary reported (${parsed.reportedTestsTotal})`)
    }
    if (parsed.reportedTestsFailed !== failed) {
      integrityErrors.push(`parsed ${failed} failed test(s), but summary reported ${parsed.reportedTestsFailed} failed`)
    }
    if (parsed.reportedFilesFailed > 0 && failed === 0 && parsed.fileErrors.length === 0) {
      integrityErrors.push(`summary reported ${parsed.reportedFilesFailed} failed file(s) with no parsed test or file failures`)
    }
  }
  if (
    options.runnerExitCode !== undefined &&
    options.runnerExitCode !== 0 &&
    quarantinedFailures.length === 0 &&
    unquarantinedFailures.length === 0 &&
    parsed.fileErrors.length === 0
  ) {
    integrityErrors.push(`test runner exited with status ${options.runnerExitCode} without any quarantined failure`)
  }

  const ok =
    integrityErrors.length === 0 &&
    parsed.fileErrors.length === 0 &&
    unexpectedSkippedFiles.length === 0 &&
    unquarantinedFailures.length === 0

  return {
    filesCount: parsed.filesCount,
    passed,
    failed,
    skipped,
    todo,
    fileErrors: parsed.fileErrors,
    skippedFiles: parsed.skippedFiles,
    unexpectedSkippedFiles,
    unquarantinedFailures,
    quarantinedFailures,
    quarantinedPasses,
    integrityErrors,
    hasSummary: parsed.hasSummary,
    ok,
    duration: parsed.duration,
  }
}

export function formatMarkdownSummary(suite: string, platform: Platform, result: EvaluationResult): string {
  const status = result.ok
    ? result.quarantinedFailures.length > 0
      ? 'PASS (with quarantined failures)'
      : 'PASS'
    : 'FAIL'
  const lines: string[] = [
    `### ${suite} (${platform}) — ${status}`,
    '',
    '| Passed | Failed | Quarantined | Skipped | File errors | Duration |',
    '|---:|---:|---:|---:|---:|---|',
    `| ${result.passed} | ${result.unquarantinedFailures.length} | ${result.quarantinedFailures.length} | ${result.skipped + result.todo} | ${result.fileErrors.length} | ${result.duration ?? '—'} |`,
  ]
  if (result.skippedFiles.length > 0) {
    const unexpected = new Set(result.unexpectedSkippedFiles)
    lines.push('', '**Skipped files:**')
    for (const f of result.skippedFiles) {
      lines.push(`- \`${f}\` (${unexpected.has(f) ? 'UNEXPECTED — failing run' : 'allowed'})`)
    }
  }
  if (result.integrityErrors.length > 0) {
    lines.push('', '**Log integrity errors:**')
    for (const err of result.integrityErrors) lines.push(`- ${err}`)
  }
  if (result.fileErrors.length > 0) {
    lines.push('', '**File-level failures:**')
    for (const f of result.fileErrors) lines.push(`- \`${f}\``)
  }
  if (result.unquarantinedFailures.length > 0) {
    lines.push('', '**Failed tests:**')
    for (const t of result.unquarantinedFailures) lines.push(`- \`${t.fullName}\``)
  }
  if (result.quarantinedFailures.length > 0) {
    lines.push('', '**QUARANTINED (failed, non-blocking):**')
    for (const q of result.quarantinedFailures) {
      lines.push(`- \`${q.test.fullName}\` — ${q.entry.reason} (${q.entry.issue})`)
    }
  }
  if (result.quarantinedPasses.length > 0) {
    lines.push('', '**Quarantined tests that passed:**')
    for (const q of result.quarantinedPasses) {
      lines.push(`- \`${q.test.fullName}\` (${q.entry.issue})`)
    }
  }
  lines.push('')
  return lines.join('\n')
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: {
      validate: { type: 'string' },
      log: { type: 'string' },
      suite: { type: 'string' },
      platform: { type: 'string' },
      quarantine: { type: 'string' },
      'allow-skipped': { type: 'string', multiple: true },
      'exit-code': { type: 'string' },
      summary: { type: 'string' },
    },
  })

  if (values.validate !== undefined) {
    try {
      const data = loadQuarantine(values.validate)
      console.log(`quarantine: valid (${Object.keys(data).length} entries) — ${values.validate}`)
      process.exit(0)
    } catch (error) {
      console.error(error instanceof Error ? error.message : String(error))
      process.exit(1)
    }
  }

  if (!values.log || !values.suite || (values.platform !== 'ios' && values.platform !== 'android')) {
    console.error(
      'usage: bun scripts/ci/harness-report.ts --log <file> --suite <label> --platform <ios|android> [--quarantine <file>] [--allow-skipped <file>] [--exit-code <n>] [--summary <md>]',
    )
    process.exit(2)
  }

  const quarantine = values.quarantine ? loadQuarantine(values.quarantine) : {}
  const rawLog = readFileSync(values.log, 'utf8')
  const parsed = parseHarnessLog(rawLog)
  const runnerExitCode = values['exit-code'] !== undefined ? Number(values['exit-code']) : undefined
  const result = evaluateRun(parsed, values.platform, quarantine, {
    allowedSkippedFiles: values['allow-skipped'] ?? [],
    runnerExitCode,
  })

  console.log(
    `harness-report [${values.suite}/${values.platform}]: ` +
      `${result.passed} passed, ${result.unquarantinedFailures.length} failed, ` +
      `${result.quarantinedFailures.length} quarantined, ${result.skipped + result.todo} skipped` +
      `${result.skippedFiles.length > 0 ? `, ${result.skippedFiles.length} skipped file(s) (${result.skippedFiles.join(', ')})` : ''}` +
      `${result.fileErrors.length > 0 ? `, ${result.fileErrors.length} file error(s)` : ''}` +
      `${result.duration ? ` (${result.duration})` : ''}`,
  )
  if (result.quarantinedFailures.length > 0) {
    console.log('QUARANTINED:')
    for (const q of result.quarantinedFailures) {
      console.log(`  - ${q.test.fullName}: ${q.entry.reason} (${q.entry.issue})`)
    }
  }
  for (const f of result.unexpectedSkippedFiles) {
    console.error(`harness-report: unexpected skipped file ${f} (pass --allow-skipped ${f} only if intentional)`)
  }
  for (const err of result.integrityErrors) {
    console.error(`harness-report: ${err}`)
  }
  for (const f of result.fileErrors) {
    console.error(`harness-report: file-level failure in ${f}`)
  }
  for (const t of result.unquarantinedFailures) {
    console.error(`harness-report: FAIL ${t.fullName}`)
  }

  const summaryPath = values.summary ?? process.env.GITHUB_STEP_SUMMARY
  if (summaryPath) {
    appendFileSync(summaryPath, formatMarkdownSummary(values.suite, values.platform, result))
  }

  process.exit(result.ok ? 0 : 1)
}
