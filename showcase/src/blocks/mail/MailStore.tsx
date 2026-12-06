// The mail app's one store, for every screen of it: a React context whose value is the store (the app's own unless a
// test provides another), read with useSyncExternalStore, as a zustand store is. It lives as long as the app runs.
import { createContext, useContext, useSyncExternalStore } from 'react'
import { generateMail } from './data'
import { createMailStore, type Action, type MailState, type MailStoreApi } from './store'

const appStore = createMailStore(generateMail(Date.now()))

export const MailStoreContext = createContext<MailStoreApi>(appStore)

/** The mail as it is now; the screen renders again when it changes. */
export function useMail(): MailState {
  const store = useContext(MailStoreContext)
  return useSyncExternalStore(store.subscribe, store.getState)
}

export function useMailDispatch(): (action: Action) => void {
  return useContext(MailStoreContext).dispatch
}
