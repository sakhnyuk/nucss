#!/usr/bin/env bun
// Writes THIRD-PARTY-NOTICES.md for the packages that carry compiled Rust: the layout provider (the NitroUI engine
// archives), the main package (the bundler CSS compiler as WebAssembly), the shared React Native package (the Metro
// CSS compiler as WebAssembly), and the React Native Fabric runtime packages (`@nucss/rn-lite` and `@nucss/rn`).
//
//   bun scripts/licenses/rust-notices.ts            write the notices
//   bun scripts/licenses/rust-notices.ts --check    fail if a committed notice is stale or a licence is not allowed
//
// The crates are exactly those linked into each binary: `cargo tree` of the binary's root crate for its targets,
// normal dependencies only, with the features that crate alone turns on (the workspace's other crates turn on more).
// Procedural macros run at compile time and are not in the binary; they are listed without their texts. Licences
// are checked against scripts/licenses/allow.json: `linked` for what goes into an app, `buildTool` for the compiler.
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'

const root = resolve(import.meta.dir, '../..')
const check = process.argv.includes('--check')
const roles = JSON.parse(readFileSync(join(root, 'scripts/release/packages.json'), 'utf8')) as Record<string, string>
const allow = JSON.parse(readFileSync(join(root, 'scripts/licenses/allow.json'), 'utf8')) as Record<string, string[]>

interface BinaryPart {
  heading: string
  crate: string
  features?: string[]
  targets: string[]
  allowed: string[]
}

interface Binary {
  output: string
  title: string
  intro: string
  crate?: string
  features?: string[]
  targets?: string[]
  allowed?: string[]
  parts?: BinaryPart[]
  sections: string[]
}

interface Package {
  name: string
  version: string
  license: string | null
  manifest_path: string
  repository: string | null
  source: string | null
  id: string
}

const MIT_TEXT = (holder: string) => `${holder}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`

const rustStd = `## The Rust standard library

The binary contains parts of the Rust standard library (\`core\`, \`alloc\`, \`std\` and the crates they are built
from, among them \`compiler_builtins\`, \`hashbrown\`, \`libc\`, \`memchr\`, \`miniz_oxide\`, \`rustc-demangle\`,
\`gimli\`, \`object\`, \`addr2line\`, \`unwind\`), used under the MIT licence (the library is offered under
MIT OR Apache-2.0). Source: <https://github.com/rust-lang/rust>.

\`\`\`text
${MIT_TEXT('Copyright (c) The Rust Project Contributors')}
\`\`\``

const nitroUI = `## NitroUI

The package contains code copied or adapted from NitroUI (<https://github.com/margelo/nitro-ui>). MIT licence.

- In its TypeScript (\`src/components.ts\`, \`src/ScrollView.ts\`, \`src/Image.ts\`): the prop setters of \`Text\`,
  \`ScrollView\` and \`Image\`.
- \`Package.swift\`: its layout.
- \`ios/Text/CssLabel.swift\`: NitroUI's \`LabelView.swift\`.
- \`ios/Text/HybridCssRichText.swift\`: the prop rules, the measure function and \`setFrame\` of \`HybridLabel.swift\`.
- \`android/src/main/java/com/margelo/nitro/css/text/CssTextView.kt\`: \`ParagraphTextView\` of \`HybridLabel.kt\`,
  \`textMeasure\` of \`TextMeasurement.kt\` and \`TextLineHeightSpan.kt\`.
- \`android/src/main/java/com/margelo/nitro/css/HybridCssRichText.kt\`: the props of \`HybridLabel.kt\`.

\`\`\`text
${MIT_TEXT('MIT License\n\nCopyright (c) 2026 Margelo')}
\`\`\``

const binaries: Binary[] = [
  {
    output: join(roles.main!, 'layout', 'THIRD-PARTY-NOTICES.md'),
    title: 'Third-party notices: the layout engine',
    intro: 'The prebuilt engine in this package (`NucssEngine.xcframework`, `android/*/libnucss_engine.a`) is linked into the app. It is compiled from this project\'s own Rust code (MIT, see LICENSE) and from the code listed here.',
    crate: 'nucss-engine',
    targets: ['aarch64-apple-ios', 'aarch64-apple-ios-sim', 'x86_64-apple-ios', 'aarch64-linux-android', 'x86_64-linux-android'],
    allowed: allow.linked!,
    sections: [rustStd],
  },
  {
    output: join(roles.main!, 'THIRD-PARTY-NOTICES.md'),
    title: 'Third-party notices: the CSS compiler and adapted code',
    intro: 'The CSS compiler in this package (`bundler/nuc_css.wasm`) runs when the app is bundled and is not part of the app. It is compiled from this project\'s own Rust code (MIT, see LICENSE) and from the code listed here. Crates under MPL-2.0 are used unmodified; their source is at the links given.',
    crate: 'nuc-css-wasm',
    targets: ['wasm32-unknown-unknown'],
    allowed: allow.buildTool!,
    sections: [rustStd, nitroUI],
  },
  {
    output: join(roles['rn-shared']!, 'THIRD-PARTY-NOTICES.md'),
    title: 'Third-party notices: the React Native Metro CSS compiler',
    intro: 'The CSS compiler in this package (`metro/nuc_css.wasm`) runs during Metro bundling and is not part of the app. It is compiled from this project\'s own Rust code (MIT, see LICENSE) and from the crates listed here. Crates under MPL-2.0 are used unmodified in the build-time compiler only; their source is at the links given.',
    crate: 'nuc-css-wasm',
    targets: ['wasm32-unknown-unknown'],
    allowed: allow.buildTool!,
    sections: [rustStd],
  },
  {
    output: join(roles['rn-lite']!, 'THIRD-PARTY-NOTICES.md'),
    title: 'Third-party notices: the React Native Fabric runtime (`@nucss/rn-lite`)',
    intro: 'This package ships prebuilt native Fabric engine archives (`ios/NucssRnLite.xcframework`, `android/prebuilt/*/libnucss_rn.a`) linked into the app. They are compiled from this project\'s own Rust code (MIT, see LICENSE) and from the crates listed here.',
    crate: 'nucss-rn',
    targets: ['aarch64-apple-ios', 'aarch64-apple-ios-sim', 'x86_64-apple-ios', 'aarch64-linux-android', 'x86_64-linux-android'],
    allowed: allow.linked!,
    sections: [rustStd],
  },
  {
    output: join(roles.rn!, 'THIRD-PARTY-NOTICES.md'),
    title: 'Third-party notices: the React Native Fabric full runtime (`@nucss/rn`)',
    intro: 'This package ships prebuilt native Fabric engine archives (`ios/NucssRn.xcframework`, `android/prebuilt/*/libnucss_rn.a`) linked into the app. They are compiled from this project\'s own Rust code (MIT, see LICENSE) and from the crates listed here.',
    crate: 'nucss-rn',
    features: ['full'],
    targets: ['aarch64-apple-ios', 'aarch64-apple-ios-sim', 'x86_64-apple-ios', 'aarch64-linux-android', 'x86_64-linux-android'],
    allowed: allow.linked!,
    sections: [rustStd],
  },
]

function run(args: string[]): string {
  const result = Bun.spawnSync(args, { cwd: root, stdout: 'pipe', stderr: 'pipe' })
  if (result.exitCode !== 0) throw new Error(`${args.join(' ')}: ${result.stderr.toString()}`)
  return result.stdout.toString()
}

const metadata = JSON.parse(run(['cargo', 'metadata', '--format-version', '1', '--locked'])) as {
  packages: Package[]
  workspace_members: string[]
}
const members = new Set(metadata.workspace_members)

/** The crates of `cargo tree` for one root and target: `name version`, and whether each is a procedural macro. */
function tree(crate: string, target: string, edges: string, features?: string[]): Map<string, boolean> {
  const args = ['cargo', 'tree', '--locked', '-p', crate]
  if (features !== undefined && features.length > 0) {
    args.push('--features', features.join(','))
  }
  args.push('--target', target, '-e', edges, '--prefix', 'none', '--format', '{p}')
  const out = run(args)
  const found = new Map<string, boolean>()
  for (const line of out.split('\n')) {
    const match = /^(\S+) v(\S+)/.exec(line)
    if (match !== null) found.set(`${match[1]} ${match[2]}`, line.includes('(proc-macro)'))
  }
  return found
}

function packageOf(key: string): Package {
  const [name, version] = key.split(' ')
  const found = metadata.packages.filter((item) => item.name === name && item.version === version)
  if (found.length !== 1) throw new Error(`cargo metadata has ${found.length} packages ${key}`)
  return found[0]!
}

/**
 * The licence taken from an SPDX expression: the first allowed alternative of every `AND` part, or undefined when a
 * part has none. `MIT/Apache-2.0` is the old spelling of `MIT OR Apache-2.0`.
 */
function choose(expression: string, allowed: string[]): string[] | undefined {
  const taken: string[] = []
  for (const part of expression.replaceAll('/', ' OR ').split(' AND ')) {
    const alternatives = part.replaceAll(/[()]/g, '').split(' OR ').map((item) => item.trim())
    const pick = allowed.find((item) => alternatives.includes(item))
    if (pick === undefined) return undefined
    taken.push(pick)
  }
  return taken
}

const textFiles: Record<string, RegExp[]> = {
  MIT: [/^LICEN[CS]E-MIT/i, /^LICEN[CS]E(\.md|\.txt)?$/i, /^COPYING$/i],
  'Apache-2.0': [/^LICEN[CS]E-APACHE/i, /^LICEN[CS]E(\.md|\.txt)?$/i],
  'MPL-2.0': [/^LICEN[CS]E(-MPL.*|\.md|\.txt)?$/i],
  Zlib: [/^LICEN[CS]E(-ZLIB.*|\.md|\.txt)?$/i],
}

function licenceText(directory: string, licence: string, crate: string): string {
  const files = readdirSync(directory)
  for (const pattern of textFiles[licence] ?? [/^LICEN[CS]E/i]) {
    const file = files.find((item) => pattern.test(item))
    if (file !== undefined) return readFileSync(join(directory, file), 'utf8').trim()
  }
  throw new Error(`${crate}: no ${licence} licence text in ${directory}`)
}

const problems: string[] = []

function collectPart(part: BinaryPart): {
  rows: string[]
  macros: string[]
  crateTexts: Map<string, string>
} {
  const linked = new Map<string, boolean>()
  const everything = new Map<string, boolean>()
  for (const target of part.targets) {
    for (const [key, macro] of tree(part.crate, target, 'normal,no-proc-macro', part.features)) linked.set(key, macro)
    for (const [key, macro] of tree(part.crate, target, 'normal', part.features)) everything.set(key, macro)
  }
  const crateTexts = new Map<string, string>()
  const rows: string[] = []
  for (const key of Array.from(linked.keys()).sort()) {
    const item = packageOf(key)
    if (members.has(item.id)) continue
    const fork = item.source === null
    const expression = item.license ?? ''
    const taken = choose(expression, part.allowed)
    if (taken === undefined) {
      problems.push(`${part.crate}: ${key} is under "${expression}", which scripts/licenses/allow.json does not allow here`)
      continue
    }
    const directory = dirname(item.manifest_path)
    const source = fork ? 'https://github.com/DioxusLabs/taffy (this project\'s fork: vendor/taffy/FORK.md in the repository)' : `https://crates.io/crates/${item.name}/${item.version}`
    rows.push(`| ${item.name} | ${item.version} | ${expression} | ${taken.join(', ')} |`)
    const texts = taken.map((licence) => `\`\`\`text\n${licenceText(directory, licence, key)}\n\`\`\``)
    const repository = item.repository !== null && !fork ? `, <${item.repository}>` : ''
    crateTexts.set(
      key,
      `### ${item.name} ${item.version}\n\nLicence: ${expression}${taken.join(', ') === expression ? '' : `, used under ${taken.join(' and ')}`}. Source: ${source.startsWith('https://crates.io') ? `<${source}>` : source}${repository}.\n\n${texts.join('\n\n')}`,
    )
  }
  const macros: string[] = []
  for (const [key, macro] of Array.from(everything).sort(([a], [b]) => a.localeCompare(b))) {
    if (macro === false || linked.has(key)) continue
    const item = packageOf(key)
    if (members.has(item.id)) continue
    const expression = item.license ?? ''
    if (choose(expression, allow.buildTool!) === undefined) problems.push(`${part.crate}: the macro ${key} is under "${expression}", which scripts/licenses/allow.json does not allow`)
    macros.push(`| ${item.name} | ${item.version} | ${expression} | <https://crates.io/crates/${item.name}/${item.version}> |`)
  }
  return { rows, macros, crateTexts }
}

function notice(binary: Binary): string {
  if (binary.parts !== undefined) {
    const crateNames = binary.parts.map((part) => `\`${part.crate}\``).join(' and ')
    const sections: string[] = [
      `# ${binary.title}`,
      `${binary.intro}\n\nGenerated by \`scripts/licenses/rust-notices.ts\` from the dependency graphs of ${crateNames}; do not edit.`,
    ]
    const allTexts = new Map<string, string>()
    for (const part of binary.parts) {
      const { rows, macros, crateTexts } = collectPart(part)
      sections.push(`## ${part.heading}\n\n| Crate | Version | Licence | Used under |\n|---|---|---|---|\n${rows.join('\n')}`)
      if (macros.length !== 0) {
        sections.push(`Procedural macros that ran when \`${part.crate}\` was compiled (their own code is not in it):\n\n| Crate | Version | Licence | Source |\n|---|---|---|---|\n${macros.join('\n')}`)
      }
      for (const [key, text] of crateTexts) {
        if (!allTexts.has(key)) allTexts.set(key, text)
      }
    }
    for (const key of Array.from(allTexts.keys()).sort()) {
      sections.push(allTexts.get(key)!)
    }
    sections.push(...binary.sections)
    return `${sections.join('\n\n')}\n`
  }

  const { rows, macros, crateTexts } = collectPart({
    heading: 'Rust crates in the binary',
    crate: binary.crate!,
    features: binary.features,
    targets: binary.targets!,
    allowed: binary.allowed!,
  })
  const crateLabel = binary.features?.length
    ? `\`${binary.crate!}\` (\`--features ${binary.features.join(',')}\`)`
    : `\`${binary.crate!}\``
  const parts = [
    `# ${binary.title}`,
    `${binary.intro}\n\nGenerated by \`scripts/licenses/rust-notices.ts\` from the dependency graph of ${crateLabel}; do not edit.`,
    `## Rust crates in the binary\n\n| Crate | Version | Licence | Used under |\n|---|---|---|---|\n${rows.join('\n')}`,
  ]
  if (macros.length !== 0) parts.push(`Procedural macros that ran when the binary was compiled (their own code is not in it):\n\n| Crate | Version | Licence | Source |\n|---|---|---|---|\n${macros.join('\n')}`)
  parts.push(...Array.from(crateTexts.keys()).sort().map((key) => crateTexts.get(key)!), ...binary.sections)
  return `${parts.join('\n\n')}\n`
}

let stale = false
for (const binary of binaries) {
  const text = notice(binary)
  const path = join(root, binary.output)
  if (check) {
    const committed = existsSync(path) ? readFileSync(path, 'utf8') : ''
    if (committed !== text) {
      stale = true
      console.error(`${binary.output} is stale: run bun scripts/licenses/rust-notices.ts`)
    } else {
      console.log(`ok   ${binary.output}`)
    }
  } else {
    writeFileSync(path, text)
    console.log(`wrote ${binary.output}`)
  }
}
for (const problem of problems) console.error(`FAIL ${problem}`)
if (problems.length !== 0 || stale) process.exit(1)
