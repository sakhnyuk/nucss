import assert from 'node:assert/strict'
import { mkdirSync, realpathSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { parseArgs } from 'node:util'
import templates from '../rn-compat/versions.json'
import { write } from '../rn-compat/project'
import { json, root, type Profile } from '../rn-compat/verify'
import { fresh, inputs, outside, platforms, resume, targets, type Platform, type RN } from './io'
import { select } from './matrix'
import { prepare } from './prepare'
import { newObservations, report, verifyQuick } from './report'
import { build } from './native'

const [command, ...args] = process.argv.slice(2)
const syntax = {
  quick: ['tarballs', 'out', 'source', 'rn'],
  prepare: ['tarballs', 'work', 'rn', 'profile', 'ios-manager'],
  expo: ['tarballs', 'work', 'profile', 'source', 'sdk', 'ios-manager', 'upgrade-from'],
  build: ['work', 'platform', 'abi'],
  debug: ['work', 'platform', 'abi'],
  report: ['tarballs', 'out'],
}
assert(Object.hasOwn(syntax, command), 'expected quick, prepare, expo, build, debug or report')
const options = Object.fromEntries(syntax[command as keyof typeof syntax].map(key => [key, { type: 'string' as const }]))
const { values: v } = parseArgs({ args, options })
const source = v.source ? realpathSync(v.source) : root
if (command === 'build' || command === 'debug') {
  const platform = v.platform as Platform
  assert(v.work && platforms.includes(platform), 'expected --work and --platform')
  const work = outside(v.work, root)
  build(work, resume(work), platform, v.abi, command === 'debug')
} else {
  assert(v.tarballs, 'expected --tarballs')
  const pack = inputs(v.tarballs, source)
  const rn = (v.rn ?? (command === 'quick' ? '0.89.1' : '0.88.2')) as RN
  assert(Object.hasOwn(templates, rn), 'unsupported React Native version')
  if (command === 'quick') {
    assert(v.out, 'expected a new --out directory')
    const out = fresh(v.out, source)
    const start = Date.now()
    write(join(out, 'quick.json'), { status: 'incomplete', pack, rn })
    for (const profile of [...targets, 'missing'] as const) {
      const work = join(out, profile)
      mkdirSync(work)
      try {
        if (profile === 'missing') prepare(work, pack, { rn, manager: 'cocoapods' }, 'lite', 'missing')
        else prepare(work, pack, { rn, manager: 'cocoapods' }, profile, 'bare')
      } finally {
        for (const file of ['app', 'template.tgz']) rmSync(join(work, file), { recursive: true, force: true })
      }
    }
    const results = verifyQuick(out, pack, rn)
    assert.deepEqual(inputs(v.tarballs, source), pack, 'source or archives changed during the run')
    write(join(out, 'quick.json'), { status: 'passed', pack, rn, results, ms: Date.now() - start })
    console.log('Both profiles passed on', rn, 'with and without Tailwind for iOS and Android')
  } else if (command === 'report') {
    assert(v.out)
    report(outside(v.out, root), pack)
  } else {
    const profile = v.profile as Profile
    assert(v.work && targets.includes(profile), 'expected --work and --profile full or lite')
    const kind = command === 'expo' ? 'expo' : 'bare'
    const selection = select(kind, v)
    const work = fresh(v.work, source)
    prepare(work, pack, selection, profile, kind)
    write(join(work, 'observations.json'), newObservations(json(join(work, 'project.json'))))
  }
}
