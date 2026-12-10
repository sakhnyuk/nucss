/**
 * Evaluates one media query list for web, where nucss's `platform` feature is `web`: `true` (always holds),
 * `false` (never holds), the query list left for the browser, or `null` when the list has no `platform` query.
 */
export declare function evaluatePlatformQueryList(prelude: string): boolean | string | null

/** Resolves every `@media` rule that uses nucss's `platform` feature, for the browser. */
export declare function resolvePlatformMediaForWeb(css: string): string
