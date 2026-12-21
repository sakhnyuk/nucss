import assert from 'node:assert/strict'
import { test, before, after } from 'node:test'
import { existsSync, readFileSync } from 'node:fs'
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
  const page = await browser.newPage({ viewport: { width, height: 900 } })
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

test('Pass shows always-visible CSS callouts, uses WebP, and opens lightbox', async (t) => {
  const page = await fixture(t, 1280)
  await page.goto(origin + '/')

  const pass = page.locator('.pass')
  assert.equal(await pass.getAttribute('data-focus'), '')
  assert.equal(await pass.locator('.callout-svg .callout-item').count(), 3)
  assert.deepEqual(await pass.locator('[data-callout]').allTextContents(), [
    'display: grid',
    'mask-image',
    'repeating-linear-gradient()',
  ])
  assert.equal(await pass.locator('[data-callout=grid]').getAttribute('href'), '/reference/display-grid/')
  assert.equal(await pass.locator('[data-callout=mask]').getAttribute('href'), '/reference/mask-image/')
  assert.equal(
    await pass.locator('[data-callout=barcode]').getAttribute('href'),
    '/reference/repeating-linear-gradient/',
  )

  // Every boarding-pass image is optimized WebP with dimensions
  const imgInfo = await pass.locator('.crop img').evaluateAll((imgs) =>
    imgs.map((img) => ({
      src: img.getAttribute('src'),
      width: img.getAttribute('width'),
      height: img.getAttribute('height'),
      loaded: img.complete && img.naturalWidth > 0,
    })),
  )
  assert.equal(imgInfo.length, 2)
  for (const img of imgInfo) {
    assert.match(img.src, /\.webp$/)
    assert.ok(Number(img.width) > 0 && Number(img.height) > 0)
    assert.equal(img.loaded, true)
  }

  // Hovering/focusing a callout highlights its leader and clears on leave
  await pass.locator('[data-callout=mask]').hover()
  assert.equal(await pass.getAttribute('data-focus'), 'mask')
  await page.mouse.move(10, 10)
  assert.equal(await pass.getAttribute('data-focus'), '')

  // Clicking a ticket opens the lightbox modal instead of navigating away
  const dialog = pass.locator('dialog.lightbox')
  assert.equal(await dialog.isVisible(), false)
  await pass.locator('.crop').first().click()
  assert.equal(page.url(), origin + '/')
  assert.equal(await dialog.isVisible(), true)
  assert.match(await dialog.locator('[data-lightbox-caption]').innerText(), /React Native · iOS/)
  assert.match(await dialog.locator('[data-lightbox-img]').getAttribute('src'), /\.webp$/)

  // Close with close button
  await dialog.locator('[data-close]').click()
  assert.equal(await dialog.isVisible(), false)

  // Reopen second ticket and close with Escape
  await pass.locator('.crop').nth(1).click()
  assert.equal(await dialog.isVisible(), true)
  assert.match(await dialog.locator('[data-lightbox-caption]').innerText(), /NitroUI · iOS/)
  await page.keyboard.press('Escape')
  assert.equal(await dialog.isVisible(), false)

  // Reopen and close via real backdrop click outside the dialog box
  await pass.locator('.crop').first().click()
  assert.equal(await dialog.isVisible(), true)
  const box = await dialog.boundingBox()
  assert.ok(box && box.x > 12, 'expected backdrop margin around lightbox dialog')
  await page.mouse.click(Math.max(4, Math.floor(box.x / 2)), Math.floor(box.y + box.height / 2))
  assert.equal(await dialog.isVisible(), false)
})

test('footer links to the repository with a decorative GitHub mark', async (t) => {
  const page = await fixture(t, 390)
  await page.goto(origin + '/')
  const link = page.locator('footer').getByRole('link', { name: 'GitHub', exact: true })
  assert.equal(await link.getAttribute('href'), 'https://github.com/sakhnyuk/nucss')
  assert.ok(await link.locator('svg[aria-hidden="true"]').isVisible())
})

test('search input suppresses native cancel button', async (t) => {
  const page = await fixture(t, 1280)
  await page.goto(origin + '/')
  await page.locator('.find').click()
  await page.locator('#search input').fill('grid')
  const suppressed = await page.evaluate(() => {
    for (const sheet of document.styleSheets) {
      for (const rule of sheet.cssRules) {
        if (
          rule instanceof CSSStyleRule &&
          rule.selectorText.includes('::-webkit-search-cancel-button') &&
          rule.style.display === 'none'
        )
          return true
      }
    }
    return false
  })
  assert.equal(suppressed, true)
})

test('landing page covers Tailwind 4, architecture with Android, TSX+CSS gate, frameworks, and spacing', async (t) => {
  const page = await fixture(t, 1440)
  await page.goto(origin + '/')

  const text = await page.locator('main').innerText()
  assert.match(text, /come with it\.\s+How NuCSS works →/)
  assert.match(text, /Tailwind CSS 4/i)
  assert.match(text, /@nucss\/tailwind/)
  assert.match(text, /25,168 Tailwind 4 utilities/)
  assert.match(text, /no Rust toolchain required/i)
  assert.match(text, /Hot CSS reload/)
  assert.match(text, /~1\.8 ms/)
  assert.doesNotMatch(text, /\b(?:Full|Lite)\b/i)
  assert.match(text, /React Native/)
  assert.match(text, /NitroUI/)

  // Gate on landing shows compact TSX + CSS pair
  assert.equal(await page.locator('.sample .code-pane').count(), 2)
  assert.match(await page.locator('.sample').innerText(), /Gate\.tsx/)
  assert.match(await page.locator('.sample').innerText(), /gate\.css/)

  // Tailwind snippet highlights native/dark variants
  assert.deepEqual(await page.locator('#tailwind .variant').allTextContents(), [
    'ios:',
    'android:',
    'dark:',
    'dark:',
    'dark:',
  ])

  // Android paint screenshot switches between light and dark WebP with theme
  const lightVisible = await page.locator('.android-crop .shot-light').isVisible()
  const darkVisible = await page.locator('.android-crop .shot-dark').isVisible()
  assert.equal(lightVisible, true)
  assert.equal(darkVisible, false)
  assert.match(await page.locator('.android-crop .shot-light').getAttribute('src'), /\.webp$/)

  await page.locator('#theme').click()
  assert.equal(await page.locator('.android-crop .shot-light').isVisible(), false)
  assert.equal(await page.locator('.android-crop .shot-dark').isVisible(), true)
  assert.match(await page.locator('.android-crop .shot-dark').getAttribute('src'), /\.webp$/)

  // Reference /has/ keeps single-pane Gate without duplicate JSX
  await page.goto(origin + '/reference/has/')
  assert.equal(await page.locator('.sample .code-pane').count(), 0)
})

test('home offers frameworks and leaves the profile choice to React Native setup', async (t) => {
  const page = await fixture(t, 390)
  await page.goto(origin + '/?package=lite')
  await page.locator('#open-menu').click()
  const menu = page.locator('#menu')
  assert.doesNotMatch(await menu.innerText(), /\b(?:Full|Lite)\b/i)
  assert.equal(await menu.locator('[data-select]').count(), 0)
  assert.equal(await menu.locator('a[href="/guides/react-native/overview/"]').innerText(), 'React Native')
  assert.equal(await menu.locator('a[href="/guides/nitro-ui/overview/"]').innerText(), 'NitroUI')
  await menu.locator('[data-close]').click()

  // Both paths into setup remember the last React Native profile.
  const links = page.locator('main a[href^="/start/"][href*="#react-native"], main a[href$="#nitro"]')
  const pair = ['/start/?package=lite#react-native', '/start/?package=nitro#nitro']
  assert.deepEqual(await links.evaluateAll((items) => items.map((a) => a.getAttribute('href'))), [
    ...pair,
    ...pair,
  ])
  await links.nth(2).click()
  assert.equal(await page.locator('.pkg.on').getAttribute('data-select'), 'lite')
  assert.deepEqual(await page.locator('.pkg strong').allTextContents(), ['Full', 'Lite', 'NitroUI'])
})

test('SEO metadata, OpenGraph, robots.txt, sitemap.xml, and llms.txt are valid', async (t) => {
  const page = await fixture(t, 1280)
  await page.goto(origin + '/')

  assert.equal(await page.title(), 'NuCSS — CSS for React Native and NitroUI')
  const meta = await page.evaluate(() => ({
    canonical: document.querySelector('link[rel="canonical"]')?.getAttribute('href'),
    llms: document.querySelector('link[rel="alternate"][type="text/plain"]')?.getAttribute('href'),
    ogTitle: document.querySelector('meta[property="og:title"]')?.getAttribute('content'),
    ogDesc: document.querySelector('meta[property="og:description"]')?.getAttribute('content'),
    ogType: document.querySelector('meta[property="og:type"]')?.getAttribute('content'),
    ogUrl: document.querySelector('meta[property="og:url"]')?.getAttribute('content'),
    ogImage: document.querySelector('meta[property="og:image"]')?.getAttribute('content'),
    twitterCard: document.querySelector('meta[name="twitter:card"]')?.getAttribute('content'),
  }))
  const siteOrigin = (process.env.SITE_URL ?? 'https://nucss.dev').replace(/\/$/, '')
  assert.equal(meta.canonical, `${siteOrigin}/`)
  assert.equal(meta.llms, '/llms.txt')
  assert.equal(meta.ogTitle, 'NuCSS — CSS for React Native and NitroUI')
  assert.ok(meta.ogDesc && meta.ogDesc.length > 40)
  assert.doesNotMatch(meta.ogDesc, /\b(?:Full|Lite)\b/i)
  assert.equal(meta.ogType, 'website')
  assert.equal(meta.ogUrl, `${siteOrigin}/`)
  assert.equal(meta.ogImage, `${siteOrigin}/og.png`)
  assert.equal(meta.twitterCard, 'summary_large_image')

  // Canonical strips ?package= query parameters
  await page.goto(origin + '/start/?package=lite')
  assert.equal(
    await page.locator('link[rel="canonical"]').getAttribute('href'),
    `${siteOrigin}/start/`,
  )

  // 404 has noindex and no canonical
  await page.goto(origin + '/404.html')
  assert.equal(await page.locator('meta[name="robots"]').getAttribute('content'), 'noindex')
  assert.equal(await page.locator('link[rel="canonical"]').count(), 0)

  // OG PNG is 1200x630
  const og = readFileSync(resolve(dist, 'og.png'))
  assert.equal(og.subarray(0, 8).toString('hex'), '89504e470d0a1a0a')
  assert.equal(og.readUInt32BE(16), 1200)
  assert.equal(og.readUInt32BE(20), 630)

  // robots.txt
  const robots = readFileSync(resolve(dist, 'robots.txt'), 'utf8')
  assert.match(robots, /User-agent: \*/)
  assert.ok(robots.includes(`Sitemap: ${siteOrigin}/sitemap.xml`))

  // sitemap.xml — every URL resolves to a built HTML page
  const sitemap = readFileSync(resolve(dist, 'sitemap.xml'), 'utf8')
  const locs = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1])
  assert.ok(locs.length >= 40)
  for (const loc of locs) {
    const { pathname, origin } = new URL(loc)
    assert.equal(origin, siteOrigin)
    assert.ok(existsSync(resolve(dist, '.' + pathname + 'index.html')), `Missing built page for ${loc}`)
  }

  // llms.txt — clearly separates React Native Full, React Native Lite, and NitroUI
  const llms = readFileSync(resolve(dist, 'llms.txt'), 'utf8')
  for (const host of ['react-native', 'nitro-ui']) {
    for (const topic of ['overview', 'how-it-works']) {
      const url = siteOrigin + '/guides/' + host + '/' + topic + '/'
      assert.ok(locs.includes(url))
      assert.ok(llms.includes(url))
    }
  }
  assert.match(llms, /^# NuCSS/m)
  assert.ok(llms.includes(siteOrigin + '/start/'))
  assert.match(llms, /React Native Full \(`@nucss\/rn@/)
  assert.match(llms, /React Native Lite \(`@nucss\/rn-lite@/)
  assert.match(llms, /NitroUI \(`@nucss\/nitro-ui@/)
  assert.match(llms, /Tailwind CSS 4 \(`@nucss\/tailwind@/)
  assert.match(llms, /## Guides/)
  assert.match(llms, /## CSS Reference/)
  assert.match(llms, /\/reference\/display-grid\//)
})

test('tables stay tabular on 900px tablet, fold cleanly on 320px, and landing has no overflow', async (t) => {
  const page = await fixture(t, 900)
  await page.goto(origin + '/guides/how-it-works/')
  const tablet = await page.evaluate(() => {
    const tr = document.querySelector('.prose table tbody tr')
    const col = document.querySelector('.prose table .column')
    return {
      trDisplay: getComputedStyle(tr).display,
      colDisplay: getComputedStyle(col).display,
      overflow: document.documentElement.scrollWidth > innerWidth,
    }
  })
  assert.equal(tablet.trDisplay, 'table-row')
  assert.equal(tablet.colDisplay, 'none')
  assert.equal(tablet.overflow, false)

  await page.setViewportSize({ width: 320, height: 850 })
  const phone = await page.evaluate(() => {
    const tr = document.querySelector('.prose table tbody tr')
    const col = document.querySelector('.prose table .column')
    return {
      trDisplay: getComputedStyle(tr).display,
      colDisplay: getComputedStyle(col).display,
      overflow:
        document.documentElement.scrollWidth > innerWidth ||
        [...document.querySelectorAll('table')].some((tbl) => tbl.scrollWidth > tbl.clientWidth + 1),
    }
  })
  assert.equal(phone.trDisplay, 'block')
  assert.equal(phone.colDisplay, 'block')
  assert.equal(phone.overflow, false)

  for (const width of [320, 390, 900, 1440]) {
    await page.setViewportSize({ width, height: 900 })
    await page.goto(origin + '/')
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)
    assert.equal(overflow, false, `Landing page overflows at ${width}px`)
  }
})
