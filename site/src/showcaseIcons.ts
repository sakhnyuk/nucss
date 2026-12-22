const rawIcons = import.meta.glob<string>(
  ['../../showcase/src/blocks/icons/*.svg', '../../showcase/src/assets/kit/*.svg'],
  {
    query: '?raw',
    import: 'default',
    eager: true,
  },
)

const iconMap = new Map<string, string>()
for (const [path, svg] of Object.entries(rawIcons)) {
  const name = path.split('/').pop()!.replace(/\.svg$/, '')
  iconMap.set(name, svg.trim())
}

export function blockIcon(name: string, size = 18, color = 'currentColor'): string {
  const raw = iconMap.get(name)
  if (!raw) throw new Error(`Missing showcase SVG icon: ${name}`)
  return raw
    .replace(/width="\d+"/, `width="${size}"`)
    .replace(/height="\d+"/, `height="${size}"`)
    .replace(/stroke="#000000"/, `stroke="${color}"`)
    .replace('<svg ', '<svg aria-hidden="true" ')
}
