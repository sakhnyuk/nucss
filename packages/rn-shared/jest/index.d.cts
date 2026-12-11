export interface NucssJestPreset {
  readonly moduleNameMapper: Readonly<Record<string, string>>
  readonly emptyModule: string
  readonly mockModule: string
}

export declare function createNucssJest(options: {
  packageName: string
  mockModule: string
  emptyModule?: string
}): NucssJestPreset
