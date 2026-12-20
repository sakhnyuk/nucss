import type { Profile } from './catalog'
import { destination, groupFor, guideURL, linkContext, topicURL } from './navigation'
const root = document.documentElement
const menu = document.querySelector<HTMLDialogElement>('#menu')!
document.querySelector('#open-menu')!.addEventListener('click', () => menu.showModal())
for (const dialog of document.querySelectorAll('dialog')) {
  dialog.addEventListener('click', (e) => {
    if (e.target === dialog || (e.target as Element).closest('[data-close],a')) dialog.close()
  })
}
document.querySelector('#theme')!.addEventListener('click', () => {
  const dark = root.classList.toggle('dark')
  try {
    localStorage.setItem('nucss-theme', dark ? 'dark' : 'light')
  } catch {}
})
for (const button of document.querySelectorAll<HTMLButtonElement>('[data-open]')) {
  button.onclick = () => (document.getElementById(button.dataset.open!) as HTMLDialogElement).showModal()
}
const choices = document.querySelectorAll<HTMLButtonElement>('[data-select]')
const profile = () => root.dataset.profile as Profile
const lastRN = () => root.dataset.lastRn as Profile
const initial = new Map(Array.from(document.links, (link) => [link, link.getAttribute('href')!]))

function updateGuide() {
  const group = groupFor(location.pathname)
  if (!group) return
  const urls = group.topics.map((topic) => topicURL(topic, profile()))
  let index = urls.indexOf(location.pathname + location.hash)
  const target = document.getElementById(location.hash.slice(1))
  if (index < 0 && target) {
    const headings = document.querySelectorAll('.prose :is(h2,h3,h4)')
    for (const h of headings) {
      if (h.compareDocumentPosition(target) & Node.DOCUMENT_POSITION_PRECEDING) break
      const matched = urls.indexOf(location.pathname + '#' + h.id)
      if (matched >= 0 || h.tagName === 'H2') index = matched
    }
  }
  if (index < 0) index = urls.findIndex((url) => url.split('#')[0] === location.pathname)
  for (const a of document.querySelectorAll<HTMLAnchorElement>('[data-topic]')) {
    const active = a.pathname + a.hash === urls[index]
    a.classList.toggle('selected', active)
    if (active) a.setAttribute('aria-current', 'location')
    else a.removeAttribute('aria-current')
  }
  for (const link of document.querySelectorAll<HTMLAnchorElement>('.pager a')) {
    const i = index + (link.rel === 'prev' ? -1 : 1)
    link.hidden = index < 0 || !urls[i]
    if (link.hidden) link.removeAttribute('href')
    else {
      link.querySelector('span')!.textContent = group.topics[i].title
      link.href = contextual(urls[i])
    }
  }
}

function contextual(href: string) {
  return linkContext(href, profile(), lastRN()).href
}

function reflect() {
  const selection = profile()
  for (const el of document.querySelectorAll('[data-rn-import]')) {
    el.textContent = selection === 'lite' ? '@nucss/rn-lite' : '@nucss/rn'
  }
  for (const el of document.querySelectorAll('[data-host-import]')) {
    el.textContent = selection === 'nitro' ? '@nucss/nitro-ui' : 'react-native'
  }
  for (const b of choices) {
    const on = b.dataset.select === selection || (b.dataset.select === 'rn' && selection !== 'nitro')
    b.setAttribute('aria-pressed', String(on))
    b.classList.toggle(b.closest('.seg') ? 'chosen' : 'on', on)
  }
  for (const el of document.querySelectorAll<HTMLDetailsElement>('[data-group]:not([data-group=shared])')) {
    el.open =
      !location.pathname.startsWith('/reference/') &&
      el.dataset.group === (selection === 'nitro' ? 'nitro' : 'rn')
  }
  for (const [a, href] of initial) {
    if (
      a.origin !== location.origin ||
      href.startsWith('/_astro/') ||
      !href.startsWith('/') ||
      href.includes('?package=')
    )
      continue
    const target = lastRN() === 'lite' && a.dataset.lite ? a.dataset.lite : href
    if (target === '/start/#react-native') a.href = '/start/?package=' + lastRN() + '#react-native'
    else a.href = contextual(target)
  }
  updateGuide()
  const selected = document.querySelector<HTMLElement>('.toc .tree .selected')
  const sidebar = document.querySelector<HTMLElement>('.toc')
  if (sidebar && selected && selected.offsetTop > sidebar.clientHeight - 48)
    sidebar.scrollTop = selected.offsetTop - sidebar.clientHeight / 2
}

function selectPackage(id: Profile) {
  document.querySelector<HTMLDialogElement>('#profile-picker')?.close()
  const current = new URL(location.href)
  const url = id === profile() ? current : destination(current, id)
  root.dataset.profile = id
  if (id !== 'nitro') root.dataset.lastRn = id
  try {
    localStorage.setItem('nucss-package', id)
    localStorage.setItem('nucss-rn', lastRN())
  } catch {}
  url.searchParams.set('package', id)
  if (url.pathname !== location.pathname) {
    location.assign(url)
    return
  }
  history.replaceState(null, '', url)
  reflect()
}
for (const button of choices)
  button.addEventListener('click', () => {
    const choice = button.dataset.select!
    selectPackage(choice === 'rn' ? lastRN() : (choice as Profile))
  })
function followMovedSection() {
  const hash = location.hash.slice(1)
  if (!hash) return
  const moved = document.getElementById(hash)?.nextElementSibling
  const tailwind = location.pathname === '/guides/tailwind/'
  if (
    tailwind &&
    [
      'platform-variants',
      'platform-colors-in-the-theme',
      'safe-area-utilities',
      'hairline-borders',
      'screen-size-and-control-states',
      'warnings-and-errors',
    ].includes(hash)
  ) {
    const host = profile() === 'nitro' ? 'nitro-ui' : 'react-native'
    location.replace(contextual(guideURL(host + '/tailwind#' + hash)))
  } else if (moved instanceof HTMLAnchorElement && moved.previousElementSibling?.matches('.prose a[id]')) {
    location.replace(moved.href)
  }
}
reflect()
followMovedSection()
window.addEventListener('hashchange', () => {
  followMovedSection()
  updateGuide()
})
for (const button of document.querySelectorAll<HTMLButtonElement>('[data-copy]')) {
  button.addEventListener('click', async () => {
    const code = button.closest('.block')!.querySelector('code')!
    try {
      await navigator.clipboard.writeText(code.textContent!)
      button.textContent = 'Copied'
    } catch {
      const selection = getSelection()
      selection?.selectAllChildren(code)
      button.textContent = 'Select & copy'
    }
    setTimeout(() => (button.textContent = 'Copy'), 1800)
  })
}
