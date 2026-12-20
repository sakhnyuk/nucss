import { defineConfig } from 'astro/config'

const site = (process.env.SITE_URL ?? 'https://nucss.sakhnyukmikhail.workers.dev').replace(/\/+$/, '')

export default defineConfig({
  site,
  devToolbar: { enabled: false },
  vite: { server: { fs: { allow: ['..'] } } },
})
