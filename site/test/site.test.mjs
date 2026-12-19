import assert from 'node:assert/strict'
import { test, before, after } from 'node:test'
import { existsSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { chromium } from 'playwright-core'

const origin = 'https://nucss.test'
const dist = resolve('dist')
let browser
before(async () => {
  browser = await chromium.launch(
    process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' },
  )
})
after(async () => {
  await browser?.close()
})

async function fixture(t, width) {
  const page = await browser.newPage({ viewport: { width, height: 850 } })
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  page.setDefaultTimeout(6000)
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url())
    const path = resolve(dist, '.' + url.pathname + (url.pathname.endsWith('/') ? 'index.html' : ''))
    if (url.origin !== origin || !path.startsWith(dist + '/') || !existsSync(path)) {
      errors.push(url.href)
      return route.abort()
    }
    return route.fulfill({ path })
  })
  t.after(async () => {
    await page.close()
    assert.deepEqual(errors, [])
  })
  return page
}
test('every page fits small screens and links to existing pages and headings', async (t) => {
  const page = await fixture(t, 320)
  const routes = readdirSync(dist, { recursive: true })
    .filter((f) => f.endsWith('.html'))
    .map((f) => '/' + f.replace(/index\.html$/, ''))
  const pages = new Map()
  const failures = []
  for (const route of routes) {
    await page.goto(origin + route)
    const info = await page.evaluate(() => ({
      ids: Array.from(document.querySelectorAll('[id]'), (el) => el.id),
      links: Array.from(document.links, (el) => el.href),
      overflow:
        document.documentElement.scrollWidth > innerWidth ||
        [...document.querySelectorAll('table')].some((table) => table.scrollWidth > table.clientWidth + 1),
    }))
    if (info.overflow) failures.push(route + ' overflows')
    pages.set(route, info)
  }
  for (const [route, page] of pages) {
    for (const link of page.links) {
      const { origin: host, pathname, hash } = new URL(link)
      if (host !== origin || pathname.startsWith('/_astro/')) continue
      const target = pages.get(pathname)
      if (!target || (hash && !target.ids.includes(decodeURIComponent(hash.slice(1)))))
        failures.push(route + ' → ' + link)
    }
  }
  assert.deepEqual(failures, [])
})
test('mobile inspector, profile, setup and theme', async (t) => {
  const p = await fixture(t, 390)
  await p.goto(origin)
  await p.locator('[data-part-choice=mask]').click()
  assert.equal(await p.locator('.mask:visible').count(), 4)
  await p.locator('[data-part-choice=grid]').click()
  await p.locator('.inspect-result:visible a').click()
  await p.locator('.picking[data-select=lite]').click()
  assert.equal(await p.locator('.picking:visible').count(), 3)
  assert.match(await p.locator('.note').innerText(), /Yoga/)
  assert.match(p.url(), /package=lite/)
  await p.locator('.rows [data-row="1"]').click()
  assert.equal(await p.locator('.lit').count(), 3)
  await p.locator('#theme').click()
  await p.locator('a[data-profile-link]').click()
  assert.match(await p.locator('main').innerText(), /@nucss\/rn-lite@/)
  assert.ok(await p.locator('html.dark').count())
  await p.locator('[data-host=expo]').click()
  assert.match(await p.locator('main').innerText(), /expo\/metro-config/)
  await p.locator('.pkg[data-select=nitro]').click()
  assert.match(await p.locator('main').innerText(), /layoutEngine/)
  await p.locator('#open-menu').click()
  await p.locator('#menu a[href="/reference/"]').click()
  await p.locator('main a[href="/reference/clip-path/"]').click()
  assert.equal(await p.locator('.picking.on').getAttribute('data-select'), 'nitro')
  assert.match(await p.locator('.note').innerText(), /iOS only/)
})
test('keyboard search uses CSS aliases, diagnostics and the full-text index', async (t) => {
  const p = await fixture(t, 1280)
  await p.goto(origin)
  const input = p.locator('#search input')
  await p.keyboard.press('Control+k')
  await input.fill('grid-cols-3')
  await input.press('Enter')
  await p.waitForURL('**/reference/display-grid/')
  await p.locator('.find').click()
  await input.fill("display: grid is not supported by React Native's Yoga engine")
  assert.match(await p.locator('.hits').innerText(), /display: grid/)
  await input.fill('Podfile')
  await p.locator('.hits a[href^="/guides/rn-"]').first().waitFor()
  await input.press('Escape')
  assert.equal(await p.locator('#search').isVisible(), false)
})

test('mobile search takes native CSS questions to the right guide section', async (t) => {
  const page = await fixture(t, 360)
  await page.goto(origin + '/guides/')
  for (const [query, destination] of [
    ['ios:', 'tailwind/#platform-variants'],
    ['android:', 'tailwind/#platform-variants'],
    ['useCSSVariable', 'js-values/#hooks-and-packages'],
    ['useColorScheme', 'js-values/#hooks-and-packages'],
    ['!important', 'cascade/'],
    ['architecture', 'how-it-works/'],
    ['md:flex', 'how-it-works/#why-a-style-can-look-different'],
    ['border-hairline', 'tailwind/#hairline-borders'],
    ['pt-safe', 'tailwind/#safe-area-utilities'],
  ]) {
    await page.locator('.find').click()
    await page.locator('#search input').fill(query)
    const first = page.locator('.hits a').first()
    assert.equal(await first.getAttribute('href'), '/guides/' + destination)
    await first.click()
    await page.waitForURL(origin + '/guides/' + destination)
    const hash = new URL(page.url()).hash
    if (hash) assert.equal(await page.locator(hash).count(), 1)
  }
})

test('switch from NitroUI back to React Native and inspect a shared selector', async (t) => {
  const p = await fixture(t, 820)
  await p.goto(origin + '/?package=nitro')
  await p.locator('.primary').first().click()
  assert.equal(await p.locator('.pkg.on').getAttribute('data-select'), 'full')
  await p.goto(origin + '/reference/has/')
  const color = () => p.locator('.gate').evaluate((el) => getComputedStyle(el).color)
  const previous = await color()
  await p.locator('.switch').click()
  assert.notEqual(await color(), previous)
  await p.locator('.switch').click()
  assert.equal(await color(), previous)
  await p.locator('.picking[data-select=nitro]').click()
  assert.match(await p.locator('main').innerText(), /from '@nucss\/nitro-ui'/)
})
