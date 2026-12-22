import assert from 'node:assert/strict'
import { test, before, after } from 'node:test'
import { existsSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { chromium } from 'playwright-core'

const origin = 'https://nucss.test'
const dist = resolve('dist')
let browser

const newScreens = [
  { slug: 'boarding-pass', title: 'Boarding pass', darkLabel: 'Dark', lightLabel: 'Light' },
  { slug: 'weather', title: 'Weather', darkLabel: 'Night', lightLabel: 'Day' },
  { slug: 'chat', title: 'Chat', darkLabel: 'Dark', lightLabel: 'Light' },
  { slug: 'wallet', title: 'Wallet', darkLabel: 'Dark', lightLabel: 'Light' },
  { slug: 'day', title: 'Day planner', darkLabel: 'Dark', lightLabel: 'Light' },
  { slug: 'training', title: 'Training', darkLabel: 'Dark', lightLabel: 'Light' },
]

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

test('Showcase hub links all 7 screens and updates sitemap and llms.txt', async (t) => {
  const page = await fixture(t, 1280)
  await page.goto(origin + '/showcase/')

  assert.equal(await page.locator('.showcase-nav .showcase-pill').count(), 7)
  assert.equal(await page.locator('.showcase-nav .showcase-pill.active').innerText(), 'FM radio')
  assert.equal(await page.locator('.screen-grid .screen-card').count(), 6)

  const siteOrigin = (process.env.SITE_URL ?? 'https://nucss.dev').replace(/\/$/, '')
  const sitemap = readFileSync(resolve(dist, 'sitemap.xml'), 'utf8')
  const llms = readFileSync(resolve(dist, 'llms.txt'), 'utf8')
  for (const { slug } of newScreens) {
    const url = `${siteOrigin}/showcase/${slug}/`
    assert.ok(sitemap.includes(`<loc>${url}</loc>`), `Missing ${url} in sitemap.xml`)
    assert.ok(llms.includes(url), `Missing ${url} in llms.txt`)
  }
})

test('Every showcase page supports local Light/Dark isolation, inspector tabs, galleries, and no overflow', async (t) => {
  const page = await fixture(t, 1280)

  for (const screen of newScreens) {
    await page.goto(`${origin}/showcase/${screen.slug}/`)

    // Active top pill matches page
    assert.equal(await page.locator('.showcase-nav .showcase-pill.active').innerText(), screen.title)

    // Shadow DOM mounted and Light/Dark isolated from site theme
    const host = page.locator(`[data-stage-host="${screen.slug}"]`)
    assert.equal(await host.getAttribute('data-theme'), 'light')
    assert.equal(
      await host.evaluate((el) => Boolean(el.shadowRoot && !el.shadowRoot.querySelector('.stage-root')?.classList.contains('dark'))),
      true,
    )

    // Toggle site theme to dark — stage remains light
    await page.locator('#theme').click()
    assert.equal(await page.locator('html').evaluate((el) => el.classList.contains('dark')), true)
    assert.equal(await host.getAttribute('data-theme'), 'light')

    // Toggle stage to dark, then back to light
    await page.locator('.theme-seg button', { hasText: screen.darkLabel }).click()
    assert.equal(await host.getAttribute('data-theme'), 'dark')
    assert.equal(
      await host.evaluate((el) => Boolean(el.shadowRoot?.querySelector('.stage-root')?.classList.contains('dark'))),
      true,
    )
    await page.locator('.theme-seg button', { hasText: screen.lightLabel }).click()
    assert.equal(await host.getAttribute('data-theme'), 'light')

    // Restore site theme to light
    await page.locator('#theme').click()

    // Inspector tabs switch cleanly
    const topicButtons = page.locator('.topics button')
    assert.equal(await topicButtons.count(), 4)
    await topicButtons.nth(1).click()
    assert.equal(await topicButtons.nth(1).getAttribute('aria-pressed'), 'true')
    assert.equal(await page.locator('.example:visible').count(), 1)

    // Native screenshot gallery switches iOS/Android and opens Lightbox with loaded WebP
    const gallery = page.locator('#screenshots')
    for (const platform of ['iOS', 'Android']) {
      const choice = gallery.getByRole('button', { name: platform, exact: true })
      await choice.click()
      assert.equal(await choice.getAttribute('aria-pressed'), 'true')
      const shots = gallery.locator('.platform:visible .captures button')
      assert.equal(await shots.count(), 3)
      await shots.first().click()
      const img = gallery.locator('dialog[open] img')
      await img.evaluate((el) => el.decode())
      assert.match(await img.getAttribute('src'), /\.webp$/)
      assert.ok((await img.evaluate((el) => el.naturalWidth)) > 0)
      await page.keyboard.press('Escape')
    }

    // No horizontal overflow on mobile
    await page.setViewportSize({ width: 320, height: 850 })
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)
    assert.equal(overflow, false, `/showcase/${screen.slug}/ overflows at 320px`)
    await page.setViewportSize({ width: 1280, height: 900 })
  }
})

test('Live interactive behaviors work across all six new showcase demos', async (t) => {
  const page = await fixture(t, 1280)

  // 1. Boarding pass: bring second leg forward & pause flight
  await page.goto(`${origin}/showcase/boarding-pass/`)
  await page.locator('.bp-leg[data-leg-id="island"]').click()
  assert.equal(await page.locator('.bp-pass[data-leg-id="island"]').getAttribute('data-pos'), '0')
  assert.equal(await page.locator('[data-notes-for="island"]').isVisible(), true)
  await page.getByRole('button', { name: 'Pause flight' }).click()
  assert.equal(await page.locator('.bp-screen').evaluate((el) => el.classList.contains('paused')), true)

  // 2. Weather: switch to rain hour and Night mode
  await page.goto(`${origin}/showcase/weather/`)
  await page.locator('[data-hour-time="18"]').click()
  assert.equal(await page.locator('.wx').getAttribute('data-sky'), 'rain')
  assert.equal(await page.locator('[data-wx-temp]').innerText(), '12°')
  await page.locator('[data-hour-time="Now"]').click()
  await page.locator('.theme-seg button', { hasText: 'Night' }).click()
  assert.equal(
    await page.locator('.wx-by-night').first().evaluate((el) => getComputedStyle(el).display),
    'flex',
  )
  assert.equal(
    await page.locator('.wx-by-day').first().evaluate((el) => getComputedStyle(el).display),
    'none',
  )

  // 3. Chat: vote in poll (:has()), send message (@starting-style), search chat list
  await page.goto(`${origin}/showcase/chat/`)
  const poll = page.locator('[data-poll]').first()
  await poll.locator('[data-poll-option="0"]').click()
  assert.equal(await poll.locator('.ch-poll-hint').evaluate((el) => getComputedStyle(el).display), 'none')
  await page.locator('[data-chat-thread="cabin"] [data-prefill]').click()
  assert.equal(await page.locator('[data-chat-thread="cabin"] .ch-composer').getAttribute('data-empty'), null)
  await page.locator('[data-chat-thread="cabin"] button[type="submit"]').click()
  assert.equal(await page.locator('[data-chat-thread="cabin"] .ch-msg-new').count(), 1)
  await page.getByRole('button', { name: 'Chat list', exact: true }).click()
  await page.locator('[data-chat-search]').fill('marta')
  assert.equal(await page.locator('[data-open-chat]:visible').count(), 1)

  // 4. Wallet: open and close card in stack (click exposed top 64px strip)
  await page.goto(`${origin}/showcase/wallet/`)
  const firstCard = page.locator('[data-card-id="titanium"]')
  await firstCard.click({ position: { x: 40, y: 24 } })
  assert.equal(await firstCard.getAttribute('aria-expanded'), 'true')
  assert.equal(await firstCard.getAttribute('data-open'), '')
  await firstCard.click({ position: { x: 40, y: 24 } })
  assert.equal(await firstCard.getAttribute('aria-expanded'), 'false')

  // 5. Day planner: switch day, highlight event, toggle Narrow width
  await page.goto(`${origin}/showcase/day/`)
  await page.locator('[data-event-id="t5"]').click()
  assert.equal(await page.locator('[data-event-id="t5"]').getAttribute('data-selected'), '')
  await page.getByRole('button', { name: 'Narrow width' }).click()
  assert.equal(await page.locator('.dy-screen').evaluate((el) => el.classList.contains('narrow')), true)
  await page.locator('[data-day-index="1"]').click()
  assert.match(await page.locator('[data-dy-title]').innerText(), /Tuesday/)

  // 6. Training: replay @starting-style rings
  await page.goto(`${origin}/showcase/training/`)
  await page.getByRole('button', { name: 'Replay rings' }).click()
  assert.equal(await page.locator('.tr-ring').count(), 3)
})
