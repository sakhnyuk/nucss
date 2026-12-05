import type { PageEntry } from '../shell/registry'
import { blockApp } from './app'
import { blockScreen } from './BlockScreen'
import { Dashboard } from './Dashboard'
import dashboardSource from './Dashboard.tsx?source'
import { InboxApp } from './Inbox'
import inboxSource from './Inbox.tsx?source'
import { Settings } from './Settings'
import settingsSource from './Settings.tsx?source'
import { SignUp } from './SignUp'
import signUpSource from './SignUp.tsx?source'

export const blockPages: PageEntry[] = [
  { name: 'dashboard', title: 'Dashboard', summary: 'Stat cards, a chart, recent sales, transactions', Page: blockScreen(Dashboard, dashboardSource), group: 'Screens' },
  { name: 'settings', title: 'Settings', summary: 'Grouped rows, switches, platform shapes', Page: blockScreen(Settings, settingsSource), group: 'Screens' },
  ...blockApp({ name: 'mail', title: 'Mail', summary: 'A list and its detail', Root: InboxApp, files: [{ path: 'Inbox.tsx', code: inboxSource }] }),
  { name: 'sign-up', title: 'Sign-up form', summary: 'Fields, a choice, consent, validation', Page: blockScreen(SignUp, signUpSource), group: 'Screens' },
]
