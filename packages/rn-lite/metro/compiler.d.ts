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
}

export interface Compiled {
  ok: boolean
  rules: number
  files: string[]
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

export type RnLiteCompileTarget = 'rn-lite' | 'rn-full' | 'nitro'

export declare const wasmPath: string

/** Compiles CSS sources using the `@nucss/rn-lite` target profile (mode 3) by default. */
export declare function compileRnLite(
  sources: Source[],
  files?: Files,
  target?: RnLiteCompileTarget,
): Compiled

/** Lists all files contributing to the stylesheet (listed files + `@import`s) in cascade order. */
export declare function stylesheetFiles(sources: Source[], files?: Files): string[]

/** Disk file loader matching web/Metro `@import` resolution (relative paths + package exports). */
export declare const diskFiles: Files

/** Normalizes a file path relative to `root` using forward slashes. */
export declare function appName(root: string, file: string): string

/** Disk file loader using project-relative names. */
export declare function appFiles(root: string): Files

/** Formats compiler diagnostics into a single readable string. */
export declare function formatDiagnostics(diagnostics: Diagnostic[]): string
