import type { ComponentType } from 'react'

export declare function registerWebCssTarget(
  componentOrComponents: ComponentType<any> | readonly ComponentType<any>[] | string | readonly string[],
): void

export declare function isWebCssTarget(type: unknown): boolean

export declare function buildRnwCssStyle(className: string): Record<string, unknown> | undefined

export declare function prependCssStyle(className: string, existingStyle: unknown): unknown

export declare function adaptWebTargetProps<P>(type: unknown, props: P): P
