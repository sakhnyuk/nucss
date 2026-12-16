#!/usr/bin/env bun
// Checks the repository's pages:
//   1. every relative Markdown link, and every link to this repository's files on GitHub, has its file and anchor;
//   2. every `docs/….md` named anywhere in a tracked file (code comments too) exists;
//   3. the public pages hold no placeholder and no path of one machine;
//   4. a version written beside a package's name in a public page (`bun add tailwindcss@4.3.5`,
//      `create-nitro-ui@0.4.0`) is the one the packages declare, and no public page speaks of a pre-release (an
//      "alpha" stage, a `@beta` tag, a `1.0.0-rc.1`) while the packages' version is a release.
//   5. the release guide lists every CI job, and script paths in contributor instructions exist.
//
// A placeholder still waiting for its numbers, pictures or a release's version (`TODO(docs)`, `<nitro-ui-version>`) is
// listed and fails only with `--release`.
//
//   bun scripts/check-docs.ts [--release] [repository folder]
import { existsSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'

const REPOSITORY = 'https://github.com/sakhnyuk/nucss'
const args = process.argv.slice(2)
const release = args.includes('--release')
const root = resolve(args.find((a) => a !== '--release') ?? join(import.meta.dir, '..'))

const git = Bun.spawnSync(['git', '-C', root, 'ls-files', '--cached', '--others', '--exclude-standard'])
if (git.exitCode !== 0) {
  console.error(`check-docs: ${root} is not a git checkout`)
  process.exit(2)
}
const files = git.stdout
  .toString()
  .split('\n')
  .filter((f) => f !== '' && existsSync(join(root, f)) && statSync(join(root, f)).isFile())

/** Not ours to check: other projects' files. */
const foreign = (f: string) => /^(third_party|vendor\/taffy\/src|patches)\/|^vendor\/taffy\/README\.md$/.test(f)
const publicPage = (f: string) =>
  /^(README|ROADMAP|CONTRIBUTING|CLAUDE)\.md$/.test(f) || /^(docs|\.github)\//.test(f) || /^(packages\/[^/]+|apps\/[^/]+|showcase)\/README\.md$/.test(f)

/** The versions the packages declare (scripts/release/set-version.ts keeps them in agreement). */
function declared(): { ours: string; names: string[]; nitro: string | undefined; tailwind: string | undefined } {
  const manifest = (folder: string) =>
    JSON.parse(readFileSync(join(root, folder, 'package.json'), 'utf8')) as { name: string; version: string; peerDependencies?: Record<string, string> }
  const roles = JSON.parse(readFileSync(join(root, 'scripts/release/packages.json'), 'utf8')) as Record<string, string>
  const main = manifest(roles.main!)
  const tailwind = manifest(roles.tailwind!)
  return {
    ours: main.version,
    names: Object.values(roles).map((folder) => manifest(folder).name),
    nitro: main.peerDependencies?.['nitro-ui-renderer']?.replace(/^~/, ''),
    tailwind: tailwind.peerDependencies?.tailwindcss,
  }
}
const versions = existsSync(join(root, 'scripts/release/packages.json')) ? declared() : undefined

/**
 * How a page speaks of a pre-release: a stage ("during the alpha", "Alpha: …" as a status), a dist-tag (`@beta`), a
 * version (`1.0.0-rc.1`). "alpha" as a color's channel is not one of these shapes. NitroUI's `nitro-core` nightlies
 * carry "alpha" in their own version and are theirs.
 */
const PRE_RELEASE: RegExp[] = [
  /(?:^|[|>(]\s*)(?:Alpha|Beta)[.:]/,
  /\b(?:during|part of|in|of|for|after|before|until) the (?:alpha|beta)\b/i,
  /\b(?:alpha|beta|canary|preview) (?:release|version|stage|phase|build|tag|channel)s?\b/i,
  /\bpre-?release\b/i,
  /@(?:alpha|beta|next|canary|rc)\b/,
  /\b\d+\.\d+\.\d+-(?:alpha|beta|rc|canary|next)\b(?!\.nightly)/,
]

const LEFTOVERS: [RegExp, string][] = [
  [/\/Users\//, 'a path of one machine'],
  [/\bthe user\b/i, '"the user" (say who: the app, the author, the person holding the device)'],
]

const read = new Map<string, string>()
const text = (path: string) => {
  let t = read.get(path)
  if (t === undefined) read.set(path, (t = readFileSync(path, 'utf8')))
  return t
}

/** GitHub's anchor of a heading. */
const slug = (heading: string) =>
  heading
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, '')
    .trim()
    .replace(/\s/g, '-')

const anchors = (path: string) => {
  const seen = new Map<string, number>()
  const out = new Set<string>()
  for (const line of withoutFences(text(path)).split('\n')) {
    const heading = /^#{1,6}\s+(.*?)\s*#*$/.exec(line)?.[1]
    if (heading === undefined) continue
    const base = slug(heading)
    const n = seen.get(base) ?? 0
    seen.set(base, n + 1)
    out.add(n === 0 ? base : `${base}-${n}`)
  }
  return out
}

/** The page with its code blocks blanked, line numbers kept. */
function withoutFences(markdown: string): string {
  let fence: string | undefined
  return markdown
    .split('\n')
    .map((line) => {
      const mark = /^\s*(`{3,}|~{3,})/.exec(line)?.[1]
      if (fence !== undefined) {
        if (mark?.startsWith(fence)) fence = undefined
        return ''
      }
      if (mark !== undefined) {
        fence = mark
        return ''
      }
      return line
    })
    .join('\n')
}

const problems: string[] = []
const pending: string[] = []
const lineOf = (t: string, index: number) => t.slice(0, index).split('\n').length

function checkTarget(from: string, line: number, target: string): void {
  let base = join(root, dirname(from))
  let rest = target
  const onGitHub = new RegExp(`^${REPOSITORY}/(?:blob|tree|raw)/main/`).exec(target)
  if (onGitHub !== null) {
    base = root
    rest = target.slice(onGitHub[0].length)
  } else if (/^[a-z][a-z0-9+.-]*:/i.test(target)) {
    return
  } else if (from.startsWith('.github/') && target.startsWith('../')) {
    // An issue template's links are read from the new-issue page: `../blob/main/<file>`.
    const file = /^\.\.\/blob\/main\/(.*)$/.exec(target)?.[1]
    if (file !== undefined) {
      base = root
      rest = file
    }
  }
  const [path, anchor] = rest.split('#', 2)
  const resolved = path === '' ? join(root, from) : resolve(base, decodeURI(path))
  if (!existsSync(resolved)) {
    problems.push(`${from}:${line}: no file for the link ${target}`)
  } else if (anchor !== undefined && anchor !== '' && resolved.endsWith('.md') && !anchors(resolved).has(anchor)) {
    problems.push(`${from}:${line}: no heading for the anchor ${target}`)
  }
}

const workflow = '.github/workflows/ci.yml'
const guide = 'docs/internals/RELEASE.md'
if (files.includes(workflow)) {
  const { jobs } = Bun.YAML.parse(text(join(root, workflow))) as { jobs: Record<string, unknown> }
  const body = files.includes(guide) ? withoutFences(text(join(root, guide))) : ''
  const rows = body.match(/^\| Job ID \|[^\n]*\n(?:\|[^\n]*\n?)*/m)?.[0] ?? ''
  const documented = new Set<string>()
  for (const [, id] of rows.matchAll(/^\| `([\w-]+)` \|/gm)) {
    if (documented.has(id)) problems.push(`${guide}: duplicate CI job ${id}`)
    documented.add(id)
  }
  for (const id of Object.keys(jobs)) {
    if (!documented.has(id)) problems.push(`${guide}: missing CI job ${id}`)
  }
  for (const id of documented) {
    if (!Object.hasOwn(jobs, id)) problems.push(`${guide}: unknown CI job ${id}`)
  }
}

for (const file of files) {
  if (foreign(file) || file === relative(root, import.meta.path) || /check-docs\.test\.ts$/.test(file)) continue
  // Every text file, whatever its name (a script without an extension, a manifest, an ignore file).
  if (/\.(png|jpe?g|webp|gif|ttf|otf|bin|jar|keystore|wasm|a|dylib)$/.test(file) || /(^|\/)conformance\/bench\/fixtures\//.test(file)) continue
  const content = text(join(root, file))
  if (content.slice(0, 8192).includes('\0')) continue
  const page = /\.(md|yml|yaml)$/.test(file)

  if (page) {
    const body = file.endsWith('.md') ? withoutFences(content) : content
    for (const match of body.matchAll(/\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\)|(?:src|href)="([^"]+)"/g)) {
      checkTarget(file, lineOf(body, match.index), match[1] ?? match[2])
    }
  }

  // A page named in prose or in a comment, not as a link: in a page `](docs/…)` is a link, checked above; anywhere
  // else a name in parentheses is a name.
  const named = page ? /(?<![\w./(-])docs\/[A-Za-z0-9_/-]+\.md/g : /(?<![\w./-])docs\/[A-Za-z0-9_/-]+\.md/g
  for (const match of content.matchAll(named)) {
    // `docs/content/…` are NitroUI's own pages.
    if (match[0].startsWith('docs/content/')) continue
    if (!existsSync(join(root, match[0]))) problems.push(`${file}:${lineOf(content, match.index)}: ${match[0]} does not exist`)
  }

  if (publicPage(file)) {
    content.split('\n').forEach((line, i) => {
      for (const [script] of line.matchAll(/(?<![\w./-])scripts\/[\w/-]+\.(?:sh|ts|py)\b/g)) {
        if (!existsSync(join(root, script))) problems.push(`${file}:${i + 1}: missing script ${script}`)
      }
      if (line.includes('TODO(docs)') || /<[a-z-]*-version>/.test(line)) (release ? problems : pending).push(`${file}:${i + 1}: a placeholder: ${line.trim().slice(0, 120)}`)
      for (const [pattern, what] of LEFTOVERS) if (pattern.test(line)) problems.push(`${file}:${i + 1}: ${what}: ${line.trim().slice(0, 120)}`)
      if (versions === undefined) return
      for (const match of line.matchAll(/((?:@[a-z0-9-]+\/)?[a-z][a-z0-9-]*)@(\d+\.\d+[0-9A-Za-z.+-]*)/g)) {
        const [, name, found] = match as unknown as [string, string, string]
        const expected = versions.names.includes(name) ? versions.ours : name === 'tailwindcss' ? versions.tailwind : /^(create-nitro-ui|nitro-ui-[a-z-]+)$/.test(name) ? versions.nitro : undefined
        if (expected !== undefined && found !== expected) problems.push(`${file}:${i + 1}: ${name}@${found}, and the packages declare ${expected}: ${line.trim().slice(0, 100)}`)
      }
      if (/^\.github\/workflows\//.test(file)) {
        for (const match of line.matchAll(/\bv(\d+\.\d+\.\d+[0-9A-Za-z.-]*)/g)) {
          if (!/@[0-9a-f]{40} # v/.test(line) && match[1] !== versions.ours) problems.push(`${file}:${i + 1}: the tag v${match[1]}, and the packages are ${versions.ours}: ${line.trim().slice(0, 100)}`)
        }
      }
      if (/-/.test(versions.ours)) return
      for (const pattern of PRE_RELEASE) {
        if (pattern.test(line)) problems.push(`${file}:${i + 1}: a pre-release in a page of a release (${versions.ours}): ${line.trim().slice(0, 120)}`)
      }
    })
  }
}

for (const problem of problems) console.log(problem)
for (const waiting of pending) console.log(`pending: ${waiting}`)
console.log(problems.length === 0 ? 'check-docs: ok' : `check-docs: ${problems.length} problem(s)`)
process.exit(problems.length === 0 ? 0 : 1)
