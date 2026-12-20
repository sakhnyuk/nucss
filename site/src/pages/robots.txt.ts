import type { APIRoute } from 'astro'

export const GET: APIRoute = ({ site }) => {
  const origin = (site?.href ?? process.env.SITE_URL ?? 'https://nucss.sakhnyukmikhail.workers.dev').replace(
    /\/+$/,
    '',
  )
  return new Response(`User-agent: *\nAllow: /\n\nSitemap: ${origin}/sitemap.xml\n`, {
    headers: { 'Content-Type': 'text/plain; charset=utf-8' },
  })
}
