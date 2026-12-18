/** A compiler warning or error with source location. */
export interface Diagnostic {
  file: string
  line: number
  column: number
  offset: number
  len: number
  message: string
  help: string | null
  text: string
  /** Scanned Tailwind class and its source locations, when available in Metro. */
  usage?: string
}

export interface Compiled {
  ok: boolean
  rules: number
  files: string[]
  fonts?: Array<{
    family: string
    style: 'normal' | 'italic'
    weight: [number, number]
    src: { file: string }[]
    file: string
    line: number
    column: number
  }>
  warnings: Diagnostic[]
  errors: Diagnostic[]
  bytes: Uint8Array
}

export interface Source {
  name: string
  css: string
}

export interface Files {
  locate(importer: string, url: string): string | undefined
  load(name: string): string
  loadBytes?(name: string): Uint8Array | undefined
}

export type RnCompileTarget = 'rn-lite' | 'rn-full' | 'nitro'
export type RnLiteCompileTarget = RnCompileTarget

export declare const wasmPath: string

/** Compiles CSS sources using the given target profile (`'rn-lite'` mode 3, `'rn-full'` mode 4, `'nitro'` mode 0). */
export declare function compileCss(
  sources: Source[],
  files?: Files,
  target?: RnCompileTarget,
  packageName?: string,
  platform?: 'ios' | 'android',
): Compiled

/** Compiles CSS sources using the `@nucss/rn-lite` target profile (mode 3) by default. */
export declare function compileRnLite(
  sources: Source[],
  files?: Files,
  target?: RnLiteCompileTarget,
  packageName?: string,
  platform?: 'ios' | 'android',
): Compiled

/** Compiles CSS sources using the `@nucss/rn` full target profile (mode 4: Taffy + CssPaint). */
export declare function compileRnFull(
  sources: Source[],
  files?: Files,
  packageName?: string,
  platform?: 'ios' | 'android',
): Compiled

/** Lists all files contributing to the stylesheet (listed files + `@import`s) in cascade order. */
export declare function stylesheetFiles(
  sources: Source[],
  files?: Files,
  packageName?: string,
): string[]

/** Disk file loader matching web/Metro `@import` resolution (relative paths + package exports). */
export declare const diskFiles: Files

/** Normalizes a file path relative to `root` using forward slashes. */
export declare function appName(root: string, file: string): string

/** Disk file loader using project-relative names. */
export declare function appFiles(root: string): Files

/** Formats compiler diagnostics into a single readable string. */
export declare function formatDiagnostics(diagnostics: Diagnostic[]): string
