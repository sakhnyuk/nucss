/** Pure-JS base64 decoder matching `@nucss/rn-shared` stylesheet decoding. */
export declare function decodeBase64(input: string): Uint8Array

/** No-op on Web: the browser applies CSS stylesheets directly. */
export declare function registerStyles(bytesOrBase64: Uint8Array | string): boolean

/** No-op on Web: the browser applies CSS stylesheets directly. */
export declare function registerEncodedStyles(base64: string, order?: number): boolean
