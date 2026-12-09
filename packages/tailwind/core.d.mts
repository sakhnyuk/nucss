export interface TailwindInput {
  file: string
  css: string
}

export interface TailwindOutput {
  css: string
  dependencies?: string[]
}

export type TailwindProcessor = (input: TailwindInput) => Promise<TailwindOutput>

export declare class Root {
  constructor(file: string, appRoot: string)
  generate(css: string): Promise<TailwindOutput | undefined>
}

export declare function checkVersions(appRoot: string): void

export declare function createTailwind(appRoot: string): TailwindProcessor
