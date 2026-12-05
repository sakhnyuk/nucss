import type { PageEntry } from '../shell/registry'
import { blockApp } from './app'
import { blockScreen } from './BlockScreen'
import { BoardingPassApp } from './boarding-pass/BoardingPass'
import boardingPassSource from './boarding-pass/BoardingPass.tsx?source'
import boardingPassCss from './boarding-pass/boarding-pass.css?source'
import { Dashboard } from './Dashboard'
import { mail } from './mail'
import dashboardSource from './Dashboard.tsx?source'
import { Settings } from './Settings'
import settingsSource from './Settings.tsx?source'
import { SignUp } from './SignUp'
import signUpSource from './SignUp.tsx?source'

export const blockPages: PageEntry[] = [
  { name: 'dashboard', title: 'Dashboard', summary: 'Stat cards, a chart, recent sales, transactions', Page: blockScreen(Dashboard, dashboardSource), group: 'Screens' },
  { name: 'settings', title: 'Settings', summary: 'Grouped rows, switches, platform shapes', Page: blockScreen(Settings, settingsSource), group: 'Screens' },
  ...blockApp(mail),
  { name: 'sign-up', title: 'Sign-up form', summary: 'Fields, a choice, consent, validation', Page: blockScreen(SignUp, signUpSource), group: 'Screens' },
  ...blockApp({ name: 'boarding-pass', title: 'Boarding pass', summary: 'Masked notches, a stack of passes, pictures of gradients', Root: BoardingPassApp, files: [{ path: 'BoardingPass.tsx', code: boardingPassSource }, { path: 'boarding-pass.css', code: boardingPassCss }] }),
]
