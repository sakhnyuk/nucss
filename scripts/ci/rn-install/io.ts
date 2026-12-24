import type { Selection } from './matrix'
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { appendFileSync, closeSync, existsSync, mkdirSync, openSync, readFileSync, realpathSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { archives, json, read, root, type Archives, type Profile } from '../rn-compat/verify'
import templates from '../rn-compat/versions.json'

export type RN = keyof typeof templates
export type Platform = 'ios' | 'android'
export const platforms: Platform[] = ['android', 'ios']
export const targets: Profile[] = ['full', 'lite']
export const tailwind = '@nucss/tailwind'
export const here = import.meta.dir
export const hash = (file: string) => createHash('sha256').update(readFileSync(file)).digest('hex')
export const output = (cmd: string, ...args: string[]) => execFileSync(cmd, args, { encoding: 'utf8' }).trim()

export function revision(path: string) {
  const git = (...args: string[]) => output('git', '--no-optional-locks', '-C', path, ...args)
  assert.equal(realpathSync(git('rev-parse', '--show-toplevel')), path, 'expected a checkout root')
  assert.equal(git('status', '--porcelain'), '', 'checkout must be clean')
  return { commit: git('rev-parse', 'HEAD'), tree: git('rev-parse', 'HEAD^{tree}') }
}

export function inputs(dir: string, source: string) {
  const publisher = revision(source)
  const tool = source === root ? publisher : revision(root)
  const all = archives(realpathSync(dir), publisher.commit, source)
  return { publisher, tool, all, sums: hash(join(dir, 'SHA256SUMS')) }
}

export type Inputs = ReturnType<typeof inputs>
export type Project = Selection & {
  inputs: Inputs
  profile: Profile
  kind: 'bare' | 'expo' | 'missing'
  id: string
}

export function outside(path: string, source: string) {
  const actual = realpathSync(path)
  for (const dir of [root, source]) {
    assert(actual !== dir && !actual.startsWith(dir + '/'), 'work must be outside both checkouts')
  }
  return actual
}

export function fresh(path: string, source: string) {
  outside(dirname(resolve(path)), source)
  mkdirSync(path)
  return outside(path, source)
}

export function run(cwd: string, log: string, command: string, args: string[], failure = false) {
  console.log('==', command, ...args, '>', log)
  const fd = openSync(log, 'wx')
  const start = Date.now()
  try {
    const result = spawnSync(command, args, { cwd, stdio: ['ignore', fd, fd] })
    appendFileSync(join(dirname(log), 'commands.jsonl'), JSON.stringify({
      command, args, start, ms: Date.now() - start, status: result.status, signal: result.signal,
    }) + '\n')
    if (result.error) throw result.error
    assert(result.status !== null && (failure ? result.status !== 0 : result.status === 0),
      command + ' exited ' + (result.status ?? result.signal) + ', see ' + log + '\n' + read(log).slice(-2000))
  } finally {
    closeSync(fd)
  }
}

// Resume a staged build only with the original source, archives and project.
export function resume(work: string): Project {
  const project: Project = json(join(work, 'project.json'))
  const dir = dirname(Object.values(project.inputs.all)[0].file)
  assert.deepEqual(inputs(dir, root), project.inputs, 'inputs changed after prepare')
  assert.equal(realpathSync(join(work, 'app')), join(work, 'app'))
  assert(!existsSync(join(work, 'rust-used')), 'consumer invoked Rust')
  return project
}

export function subset(all: Archives, names: string[]): Archives {
  return Object.fromEntries(names.map(id => [id, all[id]]))
}
