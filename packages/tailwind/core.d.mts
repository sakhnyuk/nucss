export interface TailwindInput {
  file: string
  css: string
  /**
   * Scanned classes to leave out of the CSS: those whose CSS the caller could not compile. A name the scan did not
   * find is not left out.
   */
  exclude?: string[]
}

/** Where a scanned class was found: a file relative to the app, and its line and column when the file is text. */
export interface TailwindFoundAt {
  file: string
  line?: number
  column?: number
  /** Found only in a test, a mock or a file outside JS/TS, or only in comments. */
  auxiliary?: boolean
  /** Found only in comments of this file. */
  comment?: boolean
}

export interface TailwindOutput {
  /** Optional metadata for native Metro. All indices count UTF-16 code units. */
  diagnostics?: {
    sources: Array<{ file: string; hash?: string; preflight?: boolean; auxiliary?: boolean; comment?: boolean }>
    /** Repeated [generatedStart, generatedEnd, sourceIndex, originalStart, originalEnd]. */
    ranges: Uint32Array
    usages: Map<string, Array<[sourceIndex: number, index: number]>>
  }
  css: string
  dependencies?: string[]
  /** The classes of `exclude` that the scan found and that were left out, with where they were found. */
  excluded?: Array<{ candidate: string; at: TailwindFoundAt[] }>
}

export type TailwindProcessor = (input: TailwindInput) => Promise<TailwindOutput>

export declare class Root {
  constructor(file: string, appRoot: string, diagnostics?: boolean, platform?: 'ios' | 'android' | 'native')
  generate(css: string, exclude?: Iterable<string>): Promise<TailwindOutput | undefined>
}

export interface CheckVersionsOptions {
  /** Logger for non-fatal minor/patch version mismatch warnings. Defaults to `console.warn`. */
  warn?: (message: string) => void
}

export declare function checkVersions(appRoot: string, options?: CheckVersionsOptions): void

export declare function createTailwind(appRoot: string, diagnostics?: boolean, platform?: 'ios' | 'android' | 'native'): TailwindProcessor
