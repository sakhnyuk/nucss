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
const choices = document.querySelectorAll<HTMLButtonElement>('[data-select]')
function reflect() {
  const selection = root.dataset.profile!
  for (const a of document.querySelectorAll<HTMLAnchorElement>('a[href$="#react-native"]')) {
    if (a.pathname === '/start/') a.search = '?package=' + (selection === 'lite' ? 'lite' : 'full')
  }
  for (const b of choices) {
    const on = b.dataset.select === selection
    b.setAttribute('aria-pressed', String(on))
    b.classList.toggle(b.closest('.seg') ? 'chosen' : 'on', on)
  }
  for (const a of document.querySelectorAll<HTMLAnchorElement>('a[data-profile-link]')) {
    const url = new URL(a.href)
    url.searchParams.set('package', selection)
    a.href = url.href
  }
}
function selectPackage(id: string) {
  root.dataset.profile = id
  try {
    localStorage.setItem('nucss-package', id)
  } catch {}
  const url = new URL(location.href)
  url.searchParams.set('package', id)
  history.replaceState(null, '', url)
  reflect()
}
for (const button of choices) button.addEventListener('click', () => selectPackage(button.dataset.select!))
if (new URLSearchParams(location.search).get('package') === root.dataset.profile)
  selectPackage(root.dataset.profile!)
else reflect()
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
