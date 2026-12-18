// A stand-in for NitroUI's asset plugin in the timing scripts' dev server (test/devServer.ts has the dev engine's
// options, not NitroUI's own plugins): an image or font file a stylesheet names is a module with an empty value.
// What the asset is does not enter the time from a saved `.css` file to its patch.
import type { Plugin } from 'rolldown'

export default function assets(): Plugin {
  return {
    name: 'bench-assets',
    load(id) {
      if (/\.(svg|png|jpe?g|webp|gif|ttf|otf)$/.test(id)) return { code: 'export default {}\n', moduleType: 'js' }
      return undefined
    },
  }
}
