import rn from '../../apps/rn-showcase/src/screens/blocks/boarding-pass/boarding-pass.css?raw'
import nitro from '../../showcase/src/blocks/boarding-pass/boarding-pass.css?raw'
import readme from '../../README.md?raw'

export function rule(selector: string) {
  function extract(css: string) {
    const start = css.indexOf(selector + ' {')
    const end = css.indexOf('}', start)
    if (start < 0 || end < 0) throw Error('Missing showcase rule ' + selector)
    return css.slice(start, end + 1)
  }
  const rule = extract(rn)
  if (rule !== extract(nitro)) throw Error('Showcase examples differ for ' + selector)
  return rule
}
// The ticket inherits its paper color. Include it when the rule is copied on its own.
const paper = rule('.bp-screen, .bp').match(/--bp-paper:[^;]+;/)?.[0]
if (!paper) throw Error('Missing boarding pass paper color')
export const ticketCss = `:root { ${paper} }\n\n${rule('.bp-ticket')}`

const gate = readme.split('## A gate change')[1]
export const gateCss = gate.split('/* gate.css */')[1].split('```')[0].trim()
export const gateJsx = gate.split('```tsx')[1].split('```')[0].trim()
