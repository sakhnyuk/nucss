// Web pass-through bootstrap no-op (zero native imports, zero module side effects).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
export function bootstrapRnLite() {
  return false
}

export function bootstrapRn() {
  return false
}
