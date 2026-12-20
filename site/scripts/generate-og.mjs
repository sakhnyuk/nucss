import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { chromium } from 'playwright-core'

const root = resolve(import.meta.dirname, '..')
const repoRoot = resolve(root, '..')

function toDataUri(path, mime) {
  return `data:${mime};base64,${readFileSync(path).toString('base64')}`
}

const rnPass = toDataUri(resolve(repoRoot, 'docs/screens/rn-boarding-pass.png'), 'image/png')
const nitroPass = toDataUri(resolve(repoRoot, 'docs/screens/showcase-boarding-pass.png'), 'image/png')
const logoSvg = readFileSync(resolve(root, 'public/n.svg'), 'utf8')

const rects = Array.from({ length: 30 }, (_, i) => {
  const x = 190 - i * 10
  const y = 155 - i * 10
  const width = 120 + i * 20
  const height = 130 + i * 20
  const rx = 10 + i * 2.8
  const rot = (i * 1.75 - 24).toFixed(2)
  return `<rect x="${x}" y="${y}" width="${width}" height="${height}" rx="${rx.toFixed(1)}" transform="rotate(${rot} 250 220)" />`
}).join('')

const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    width: 1200px;
    height: 630px;
    background: #faf9f3;
    color: #22211e;
    font-family: 'Helvetica Neue', Helvetica, Arial, sans-serif;
    letter-spacing: -0.02em;
    -webkit-font-smoothing: antialiased;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    padding: 44px 56px 40px;
    position: relative;
  }
  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 24px;
    border-bottom: 1px solid #dad8ce;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 32px;
    font-weight: 700;
    letter-spacing: -0.055em;
  }
  .brand svg { width: 38px; height: 38px; display: block; }
  .mono {
    font-family: 'SFMono-Regular', 'Liberation Mono', Consolas, monospace;
    font-size: 14px;
    font-weight: 500;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #69665d;
  }
  .main {
    flex: 1;
    display: grid;
    grid-template-columns: 1.04fr 0.96fr;
    gap: 44px;
    align-items: center;
    padding-top: 24px;
  }
  .tag {
    display: flex;
    align-items: center;
    gap: 11px;
    color: #be3915;
    font-family: 'SFMono-Regular', 'Liberation Mono', Consolas, monospace;
    font-size: 14px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .slash {
    width: 30px;
    height: 15px;
    background: repeating-linear-gradient(112deg, #ff552b 0 3.5px, transparent 3.5px 7px);
  }
  h1 {
    font-size: 86px;
    font-weight: 600;
    line-height: 0.95;
    letter-spacing: -0.055em;
    margin: 22px 0 22px;
  }
  h1 em {
    font-family: Georgia, 'Times New Roman', serif;
    font-style: italic;
    font-weight: 400;
    color: #be3915;
    letter-spacing: -0.035em;
    font-size: 1.06em;
    margin-right: 4px;
  }
  .lead {
    font-size: 24px;
    line-height: 1.38;
    color: #69665d;
    letter-spacing: -0.018em;
    max-width: 500px;
  }
  .lead b { color: #22211e; font-weight: 600; }
  .foot {
    margin-top: 26px;
    padding-top: 18px;
    border-top: 1px solid #dad8ce;
    font-family: 'SFMono-Regular', 'Liberation Mono', Consolas, monospace;
    font-size: 13.5px;
    color: #69665d;
    letter-spacing: 0.01em;
  }
  .stage {
    position: relative;
    isolation: isolate;
    border-radius: 16px;
    overflow: hidden;
    background: #ff6438;
    padding: 20px 24px 20px;
    color: #251709;
    height: 446px;
    display: flex;
    flex-direction: column;
    justify-content: center;
  }
  .contours {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: -1;
  }
  .ticketheads,
  .tickets {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 20px;
  }
  .tickets {
    position: relative;
  }
  .ticketname {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-weight: 600;
    font-size: 14px;
    letter-spacing: -0.02em;
    margin-bottom: 8px;
  }
  .ticketname small {
    font-family: 'SFMono-Regular', 'Liberation Mono', Consolas, monospace;
    font-size: 11.5px;
    font-weight: 500;
  }
  .crop {
    aspect-ratio: 0.682;
    position: relative;
    width: 100%;
    overflow: hidden;
    border-radius: 14px;
    box-shadow: 0 10px 18px rgba(130, 49, 13, 0.25);
  }
  .crop.nitro {
    background: #141519;
  }
  .crop img {
    width: 109.1%;
    height: auto;
    left: -4.55%;
    top: -21.2%;
    position: absolute;
  }
  .crop.nitro img {
    width: 110.2%;
    left: -5.1%;
    top: -44.9%;
  }
  .callout-svg {
    position: absolute;
    left: 0;
    top: 0;
    width: 100%;
    height: auto;
    overflow: visible;
    pointer-events: none;
    z-index: 2;
  }
  .callout-svg .leader-halo {
    stroke: #faf9f3;
    stroke-opacity: 0.92;
    stroke-width: 9;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .callout-svg .leader-line {
    stroke: #1c1b18;
    stroke-width: 3.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .callout-svg .leader-dot {
    fill: #ff552b;
    stroke: #faf9f3;
    stroke-width: 5.5;
  }
  .callouts {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 30px;
  }
  .callout-pill {
    display: inline-flex;
    align-items: center;
    background: #1c1b18;
    color: #faf9f3;
    border: 1.5px solid rgba(250, 249, 243, 0.16);
    border-radius: 7px;
    padding: 7px 10px;
    font-family: 'SFMono-Regular', 'Liberation Mono', Consolas, monospace;
    font-size: 11.5px;
    font-weight: 500;
    letter-spacing: -0.02em;
    box-shadow: 0 4px 12px rgba(59, 20, 4, 0.22);
    white-space: nowrap;
  }
</style>
</head>
<body>
  <div class="topbar">
    <div class="brand">${logoSvg} NuCSS</div>
    <div class="mono">Native Universal CSS</div>
  </div>
  <div class="main">
    <div>
      <div class="tag"><span class="slash"></span>iOS &amp; Android</div>
      <h1><em>CSS</em> for<br />native apps.</h1>
      <p class="lead">
        Write real CSS and <b>Tailwind CSS 4</b> for <b>React Native</b> and <b>NitroUI</b>.
      </p>
      <div class="foot">Build-time WASM compiler · Native engine · No Rust required</div>
    </div>
    <div class="stage">
      <svg class="contours" viewBox="0 0 500 440" fill="none" stroke="#ffca98" stroke-opacity=".68" stroke-width="1.25" preserveAspectRatio="xMidYMid slice">
        ${rects}
      </svg>
      <div class="ticketheads">
        <div class="ticketname">React Native Full <small>iOS</small></div>
        <div class="ticketname">NitroUI <small>iOS</small></div>
      </div>
      <div class="tickets">
        <div class="crop"><img src="${rnPass}" alt="" /></div>
        <div class="crop nitro"><img src="${nitroPass}" alt="" /></div>
        <svg class="callout-svg" viewBox="0 0 1000 748" fill="none">
          <path class="leader-halo" d="M 118 746 L 118 706 L -20 706 L -20 356 L 26 356" />
          <path class="leader-line" d="M 118 746 L 118 706 L -20 706 L -20 356 L 26 356" />
          <circle class="leader-dot" cx="26" cy="356" r="10.5" />
          <path class="leader-halo" d="M 468 524 L 500 554 L 500 700 L 424 700 L 424 746 M 532 500 L 500 530 L 500 554" />
          <path class="leader-line" d="M 468 524 L 500 554 L 500 700 L 424 700 L 424 746 M 532 500 L 500 530 L 500 554" />
          <circle class="leader-dot" cx="468" cy="524" r="10.5" />
          <circle class="leader-dot" cx="532" cy="500" r="10.5" />
          <path class="leader-halo" d="M 800 746 L 800 592" />
          <path class="leader-line" d="M 800 746 L 800 592" />
          <circle class="leader-dot" cx="800" cy="592" r="10.5" />
        </svg>
      </div>
      <div class="callouts">
        <span class="callout-pill">display: grid</span>
        <span class="callout-pill">mask-image</span>
        <span class="callout-pill">repeating-linear-gradient()</span>
      </div>
    </div>
  </div>
</body>
</html>`

const browser = await chromium.launch(
  process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' },
)
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 1 })
  await page.setContent(html, { waitUntil: 'load' })
  await page.screenshot({ path: resolve(root, 'public/og.png'), type: 'png' })
  console.log('Generated site/public/og.png (1200x630)')
} finally {
  await browser.close()
}
