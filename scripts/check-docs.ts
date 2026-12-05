#!/usr/bin/env bun
// Checks the repository's pages:
//   1. every relative Markdown link, and every link to this repository's files on GitHub, has its file and anchor;
//   2. every `docs/….md` named anywhere in a tracked file (code comments too) exists;
//   3. the public pages hold no placeholder and no path of one machine.
//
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
  /^(README|ROADMAP|CONTRIBUTING|CLAUDE)\.md$/.test(f) || /^(docs|\.github)\//.test(f) || /^packages\/[^/]+\/README\.md$/.test(f)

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
      if (line.includes('TODO(docs)') || /<[a-z-]*-version>/.test(line)) (release ? problems : pending).push(`${file}:${i + 1}: a placeholder: ${line.trim().slice(0, 120)}`)
      for (const [pattern, what] of LEFTOVERS) if (pattern.test(line)) problems.push(`${file}:${i + 1}: ${what}: ${line.trim().slice(0, 120)}`)
    })
  }
}

for (const problem of problems) console.log(problem)
for (const waiting of pending) console.log(`pending: ${waiting}`)
console.log(problems.length === 0 ? 'check-docs: ok' : `check-docs: ${problems.length} problem(s)`)
process.exit(problems.length === 0 ? 0 : 1)
