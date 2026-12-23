import { expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

// Feed the shell helper readelf output by library path. A real NDK is optional on the host.
function check(ndk: string, abis: string, pkg = '@nucss/rn') {
  const script = `
    set -euo pipefail
    ROOT=.
    source "$1"
    ANDROID_NDK_HOME="$2"
    unzip() {
      case "$3" in
        lib/arm64-v8a/libnucss_rn_fabric.so|lib/*/libnucss_rn_lite_fabric.so) echo ' LOAD 0x4000' ;;
        lib/x86_64/libnucss_rn_fabric.so) printf ' LOAD 0x4000\\n LOAD 0x1000\\n' ;;
        *) return 1 ;;
      esac
    }
    rn_check_page_size sample.apk "$3" "$4"
  `
  const result = Bun.spawnSync(['bash', '-c', script, 'bash', join(import.meta.dir, 'rn-common.sh'), ndk, abis, pkg])
  return { status: result.exitCode, error: result.stderr.toString().trim() }
}

test('page-size checks reject malformed ABI lists before looking for the NDK', () => {
  for (const abis of ['', ' ', ',x86_64', 'x86_64,', 'arm64-v8a,,x86_64', 'arm64-v8a, x86_64',
    'arm64-v8a\nx86_64', '../other', '..', '*', 'arm?']) {
    const result = check('/missing-ndk', abis)
    expect(result.error).toContain('invalid Android ABI list')
    expect(result.status).toBe(2)
  }
})

test('page-size checks inspect every segment of every requested ABI', () => {
  const ndk = mkdtempSync(join(tmpdir(), 'nucss-ndk-'))
  try {
    expect(check(ndk, 'arm64-v8a').error).toContain('missing llvm-readelf')
    const readelf = join(ndk, 'toolchains/llvm/prebuilt/host/bin/llvm-readelf')
    mkdirSync(dirname(readelf), { recursive: true })
    writeFileSync(readelf, '#!/bin/sh\ncat\n', { mode: 0o755 })
    expect(check(ndk, 'arm64-v8a').status).toBe(0)
    expect(check(ndk, 'arm64-v8a,x86_64', '@nucss/rn-lite').status).toBe(0)
    expect(check(ndk, 'arm64-v8a,x86_64').error).toContain('x86_64/libnucss_rn_fabric.so has LOAD alignment 0x1000')
    expect(check(ndk, 'arm64-v8a,riscv64').error).toContain('cannot inspect lib/riscv64/')
  } finally {
    rmSync(ndk, { recursive: true, force: true })
  }
})
