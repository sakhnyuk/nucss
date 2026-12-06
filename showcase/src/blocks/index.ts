import type { PageEntry } from '../shell/registry'
import { blockApp } from './app'
import { blockScreen } from './BlockScreen'
import { BoardingPassApp } from './boarding-pass/BoardingPass'
import boardingPassSource from './boarding-pass/BoardingPass.tsx?source'
import boardingPassCss from './boarding-pass/boarding-pass.css?source'
import { ChatList, Thread, threadOptions } from './chat/Chat'
import chatSource from './chat/Chat.tsx?source'
import chatCss from './chat/chat.css?source'
import chatData from './chat/data.ts?source'
import { Dashboard } from './Dashboard'
import dashboardSource from './Dashboard.tsx?source'
import { DayApp } from './day/Day'
import daySource from './day/Day.tsx?source'
import dayCss from './day/day.css?source'
import dayData from './day/data.ts?source'
import { mail } from './mail'
import { Settings } from './Settings'
import settingsSource from './Settings.tsx?source'
import { SignUp } from './SignUp'
import signUpSource from './SignUp.tsx?source'
import { TrainingApp } from './training/Training'
import trainingSource from './training/Training.tsx?source'
import trainingCss from './training/training.css?source'
import { WalletApp } from './wallet/Wallet'
import walletSource from './wallet/Wallet.tsx?source'
import walletCss from './wallet/wallet.css?source'
import { WeatherApp } from './weather/Weather'
import weatherSource from './weather/Weather.tsx?source'
import weatherCss from './weather/weather.css?source'
import weatherData from './weather/data.ts?source'

export const blockPages: PageEntry[] = [
  { name: 'dashboard', title: 'Dashboard', summary: 'Stat cards, a chart, recent sales, transactions', Page: blockScreen(Dashboard, dashboardSource), group: 'Screens' },
  { name: 'settings', title: 'Settings', summary: 'Grouped rows, switches, platform shapes', Page: blockScreen(Settings, settingsSource), group: 'Screens' },
  ...blockApp(mail),
  { name: 'sign-up', title: 'Sign-up form', summary: 'Fields, a choice, consent, validation', Page: blockScreen(SignUp, signUpSource), group: 'Screens' },
  ...blockApp({ name: 'boarding-pass', title: 'Boarding pass', summary: 'Masked notches, a stack of passes, pictures of gradients', Root: BoardingPassApp, files: [{ path: 'BoardingPass.tsx', code: boardingPassSource }, { path: 'boarding-pass.css', code: boardingPassCss }] }),
  ...blockApp({ name: 'weather', title: 'Weather', summary: 'Skies of gradients, day and night, bars on one scale', Root: WeatherApp, files: [{ path: 'Weather.tsx', code: weatherSource }, { path: 'weather.css', code: weatherCss }, { path: 'data.ts', code: weatherData }] }),
  ...blockApp({
    name: 'chat',
    title: 'Chat',
    summary: 'Runs of bubbles by structure, reactions, a poll, a photo',
    Root: ChatList,
    screens: [{ name: 'thread', title: 'Chat', Screen: Thread, options: threadOptions }],
    files: [{ path: 'Chat.tsx', code: chatSource }, { path: 'chat.css', code: chatCss }, { path: 'data.ts', code: chatData }],
  }),
  ...blockApp({ name: 'wallet', title: 'Wallet', summary: 'Card materials of gradients, a stack that opens, a 3D press', Root: WalletApp, files: [{ path: 'Wallet.tsx', code: walletSource }, { path: 'wallet.css', code: walletCss }] }),
  ...blockApp({ name: 'day', title: 'Day', summary: 'Events placed from their times, container queries, hatching', Root: DayApp, files: [{ path: 'Day.tsx', code: daySource }, { path: 'day.css', code: dayCss }, { path: 'data.ts', code: dayData }] }),
  ...blockApp({ name: 'training', title: 'Training', summary: 'Conic arcs cut by masks, round caps, bars and zones', Root: TrainingApp, files: [{ path: 'Training.tsx', code: trainingSource }, { path: 'training.css', code: trainingCss }] }),
]
