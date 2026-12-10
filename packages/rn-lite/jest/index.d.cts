/** Jest support for apps that use `@nucss/rn-lite`: spread `moduleNameMapper` into the Jest config. */
export declare const nucssJest: {
  readonly moduleNameMapper: Readonly<Record<string, string>>
  /** An empty module, e.g. for the app's global stylesheet: `'\\.css$': nucssJest.emptyModule`. */
  readonly emptyModule: string
  /** The in-memory mock that stands in for `@nucss/rn-lite`. */
  readonly mockModule: string
}
