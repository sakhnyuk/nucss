// `import code from './Example.tsx?source'`: the file's text (bundler/source.ts).
declare module '*?source' {
  const text: string
  export default text
}
