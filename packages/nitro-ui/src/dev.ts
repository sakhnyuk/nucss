/** Whether this is a development build (`__DEV__` is the bundler's; absent outside one, in a unit test). */
export function isDev(): boolean {
  return typeof __DEV__ !== 'undefined' && __DEV__
}

const told = new Set<string>()

/** Says something to the app's developer once, in a development build only. */
export function warnOnce(message: string): void {
  if (!isDev() || told.has(message)) return
  told.add(message)
  console.warn(message)
}
