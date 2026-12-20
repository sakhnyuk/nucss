import type { APIRoute } from 'astro'
import { mainNav, topics } from '../catalog'
import { groups, guideURL } from '../navigation'

function escapeXml(value: string) {
  return value.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
}

export const GET: APIRoute = ({ site }) => {
  const origin = (site?.href ?? process.env.SITE_URL ?? 'https://nucss.sakhnyukmikhail.workers.dev').replace(
    /\/+$/,
    '',
  )
  const paths = new Set<string>(['/'])
  for (const item of mainNav) paths.add(item.href)
  for (const group of groups) {
    for (const item of group.topics) {
      for (const slug of [item.slug, item.lite]) {
        if (!slug) continue
        paths.add(guideURL(slug.split('#')[0]))
      }
    }
  }
  for (const topic of topics) paths.add(`/reference/${topic.slug}/`)

  const urls = [...paths]
    .sort()
    .map((pathname) => `  <url><loc>${escapeXml(new URL(pathname, origin + '/').href)}</loc></url>`)
    .join('\n')

  return new Response(
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}\n</urlset>\n`,
    { headers: { 'Content-Type': 'application/xml; charset=utf-8' } },
  )
}
