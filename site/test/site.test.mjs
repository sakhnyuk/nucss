import assert from 'node:assert/strict'
import { test, before, after } from 'node:test'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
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
  await p.locator('#menu a[href="/reference/?package=nitro"]').click()
  await p.locator('main a[href="/reference/clip-path/?package=nitro"]').click()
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
    ['ios:', 'react-native/tailwind/#platform-variants'],
    ['android:', 'react-native/tailwind/#platform-variants'],
    ['useCSSVariable', 'js-values/#hooks-and-packages'],
    ['useColorScheme', 'js-values/#hooks-and-packages'],
    ['!important', 'cascade/'],
    ['architecture', 'how-it-works/'],
    ['md:flex', 'how-it-works/#why-a-style-can-look-different'],
    ['border-hairline', 'react-native/tailwind/#hairline-borders'],
    ['pt-safe', 'react-native/tailwind/#safe-area-utilities'],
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

test('Lite search goes straight to native variants and keeps the section across frameworks', async (t) => {
  const p = await fixture(t, 360)
  await p.goto(origin + '/guides/?package=lite')
  await p.locator('.find').click()
  await p.locator('#search input').fill('ios:pt-4')
  const first = p.locator('.hits a').first()
  assert.match(await first.innerText(), /React Native Lite/)
  await first.click()
  const rn = '/guides/react-native/tailwind/?package=lite#platform-variants'
  await p.waitForURL(origin + rn)
  const article = p.locator('.prose')
  assert.match(await article.innerText(), /@nucss\/rn-lite\/metro/)
  assert.doesNotMatch(await article.innerText(), /NitroUI|nitro-ui|@nucss\/rn\/metro/)
  const switchTo = async (key) => {
    await p.locator('.context [data-open=profile-picker]').click()
    await p.locator('#profile-picker [data-select=' + key + ']').click()
  }
  await switchTo('nitro')
  await p.waitForURL(origin + '/guides/nitro-ui/tailwind/?package=nitro#platform-variants')
  assert.match(await article.innerText(), /@nucss\/tailwind\/bundler/)
  assert.doesNotMatch(await article.innerText(), /withNucss|Metro|@nucss\/rn/)
  await switchTo('rn')
  await p.waitForURL(origin + rn)
  await switchTo('full')
  assert.match(await article.innerText(), /@nucss\/rn\/metro/)
  assert.equal(new URL(p.url()).hash, '#platform-variants')
  await p.locator('.find').click()
  await p.locator('#search input').fill('NitroUI ios:pt-4')
  assert.match(await first.getAttribute('href'), /nitro-ui\/tailwind\/\?package=nitro#platform-variants/)
})

test('old anchors resolve to real sections and direct links leave preferences alone', async (t) => {
  const p = await fixture(t, 390)
  await p.goto(origin + '/start/')
  await p.locator('.pkg[data-select=lite]').click()
  for (const [source, target] of [
    ['tailwind/#platform-variants', 'react-native/tailwind/?package=lite#platform-variants'],
    ['tailwind/?package=nitro#hairline-borders', 'nitro-ui/tailwind/?package=nitro#hairline-borders'],
    ['tailwind/#how-it-works', 'nitro-ui/tailwind/?package=nitro#how-it-works'],
    [
      'js-values/#color-scheme-and-custom-themes',
      'react-native/hooks/?package=lite#color-scheme-and-custom-themes',
    ],
    ['motion/#limits', 'nitro-ui/motion/?package=nitro#limits'],
  ]) {
    await p.goto(origin + '/guides/' + source)
    await p.waitForURL(origin + '/guides/' + target)
    assert.equal(await p.locator(new URL(p.url()).hash).count(), 1)
    assert.equal(await p.evaluate(() => localStorage.getItem('nucss-package')), 'lite')
  }
  await p.goto(origin + '/guides/components/?package=lite')
  assert.equal(await p.locator('html').getAttribute('data-profile'), 'nitro')
  await p.goto(origin + '/reference/display-grid/')
  assert.equal(await p.locator('.picking.on').getAttribute('data-select'), 'lite')
})

test('navigation and local headings stay accessible from phone through desktop', async (t) => {
  const p = await fixture(t, 320)
  for (const width of [320, 360, 390, 820, 1024, 1280]) {
    await p.setViewportSize({ width, height: 800 })
    await p.goto(origin + '/guides/css-for-native-apps/?package=lite')
    assert.ok(await p.locator('main .gate .previous').isVisible())
    await p.locator('main .switch').click()
    assert.equal(await p.locator('main .gate .previous').count(), 0)
    assert.equal(await p.evaluate(() => document.body.scrollWidth <= innerWidth), true)
    if (width <= 1040) {
      await p.locator('[data-open=outline]').click()
      await p.locator('#outline a[href="#respond-to-a-change"]').click()
    } else {
      await p.locator('.rail a[href="#respond-to-a-change"]').click()
    }
    const heading = await p.locator('#respond-to-a-change').boundingBox()
    assert.ok(
      heading.y >= (width <= 760 ? 105 : width <= 1040 ? 120 : 76),
      width + 'px heading y ' + heading.y,
    )
    if (width <= 760) await p.locator('#open-menu').click()
    const tree = p.locator(width <= 760 ? '#menu .tree' : '.toc .tree')
    await tree.getByRole('link', { name: 'Installation', exact: true }).click()
    await p.waitForURL(origin + '/guides/rn-lite/?package=lite#setup')
    assert.equal(await tree.locator('[aria-current]').innerText(), 'Installation')
    assert.match(await p.locator('.pager [rel=next]').innerText(), /Styling components/)
  }
})

async function captureCopy(p) {
  await p.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async (text) => {
          window.copied = text
        },
      },
    })
  })
}

test('focused rules change colors with the theme and copy verbatim', async (t) => {
  const p = await fixture(t, 360)
  await captureCopy(p)
  await p.goto(origin + '/guides/cascade/')
  const block = p.locator('.prose .block:has(.with-focus)')
  assert.deepEqual(await block.locator('.focused').allTextContents(), [
    '.gate:has(.previous) {',
    '  color: var(--accent);',
    '}',
  ])
  const colors = () =>
    block
      .locator('.line > span')
      .evaluateAll((nodes) =>
        ['.gate', 'color', '#172033'].map(
          (text) => getComputedStyle(nodes.find((node) => node.textContent.trim() === text)).color,
        ),
      )
  const light = await colors()
  await p.locator('#theme').click()
  const dark = await colors()
  assert.equal(new Set(light).size, 3)
  assert.equal(new Set(dark).size, 3)
  assert.ok(light.every((color, i) => color !== dark[i]))
  await block.locator('button').click()
  const source = readFileSync('../docs/CASCADE.md', 'utf8')
  const rule = source.match(/^```css .*\n([\s\S]*?)\n```/m)[1]
  assert.equal(await p.evaluate(() => window.copied), rule)
})

test('both Tailwind guides distinguish stacked variants inside JSX', async (t) => {
  const p = await fixture(t, 360)
  for (const framework of ['react-native', 'nitro-ui']) {
    await p.goto(origin + '/guides/' + framework + '/tailwind/')
    const line = p.locator('.prose .focused')
    assert.deepEqual(await line.locator('.variant').allTextContents(), ['ios:', 'android:', 'android:dark:'])
    assert.equal(await line.textContent(), '  className="gate ios:pt-4 android:pt-2 android:dark:bg-black"')
  }
})

test('desktop tree follows the profile, and copy uses the displayed import', async (t) => {
  const p = await fixture(t, 1280)
  await captureCopy(p)
  await p.goto(origin + '/guides/react-native/tailwind/?package=full#configure-metro')
  for (const key of ['lite', 'full']) {
    await p.locator('.toc [data-select=' + key + ']').click()
    await p.locator('.prose .block').filter({ hasText: 'getDefaultConfig' }).locator('button').click()
    const copied = await p.evaluate(() => window.copied)
    assert.ok(copied.includes(key === 'lite' ? '@nucss/rn-lite/metro' : '@nucss/rn/metro'))
    assert.equal(new URL(p.url()).hash, '#configure-metro')
  }
  await p.locator('.toc [data-select=lite]').click()
  await p.locator('.toc').getByRole('link', { name: 'Troubleshooting' }).click()
  await p.waitForURL(origin + '/guides/rn-lite/?package=lite#troubleshooting')
  await p.locator('.toc [data-select=nitro]').click()
  await p.waitForURL(origin + '/guides/troubleshooting/?package=nitro')
  await p.locator('.toc [data-select=rn]').click()
  await p.waitForURL(origin + '/guides/rn-lite/?package=lite#troubleshooting')
})

test('search honors an explicit profile and old links work without storage', async (t) => {
  const p = await fixture(t, 390)
  await p.addInitScript(() =>
    Object.defineProperty(window, 'localStorage', {
      get() {
        throw Error('disabled')
      },
    }),
  )
  await p.goto(origin + '/guides/nitro-ui/hooks/')
  await p.locator('.find').click()
  await p.locator('#search input').fill('React Native Lite ios:pt-4')
  await p.locator('#search input').press('Enter')
  await p.waitForURL(origin + '/guides/react-native/tailwind/?package=lite#platform-variants')
  await p.locator('.pager [rel=next]').click()
  await p.waitForURL(origin + '/guides/react-native/hooks/?package=lite')
  assert.match(await p.locator('.prose').innerText(), /@nucss\/rn-lite/)
})
