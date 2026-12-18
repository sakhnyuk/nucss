// @nucss/tailwind's bundler plugin: Tailwind CSS 4 in a NitroUI app.
//
//   app.json:  { "bundler": { "plugins": ["@nucss/tailwind/bundler"] } }   (in place of "@nucss/nitro-ui/bundler")
//
// It is nucss's plugin with Tailwind's own compiler in front of it: every `.css` file the app imports goes
// through Tailwind first, which expands `@import "tailwindcss"`, `@theme`, `@apply` and the rest and writes the CSS
// of the classes it finds in the app's sources; nucss then compiles that CSS as it compiles any other. The
// plugin never edits what Tailwind wrote. How it works and what Tailwind's CSS does on a phone: docs/TAILWIND.md.
import { cssPlugin, type BuildContext, type Preprocess } from '@nucss/nitro-ui/bundler'
import { checkVersions, createTailwind } from './core.ts'

/**
 * Tailwind as a `preprocess` of nucss's plugin, for a package that wraps both. `appRoot` is the app folder:
 * where Tailwind's automatic source detection starts.
 */
export function tailwind(appRoot: string): Preprocess {
  const process = createTailwind(appRoot)
  return ({ file, css }) => process({ file, css })
}

/** The plugin as `app.json` lists it: `"bundler": { "plugins": ["@nucss/tailwind/bundler"] }`. It takes no options. */
export default function nucssTailwind(context: BuildContext, options?: unknown): ReturnType<typeof cssPlugin> {
  if (options !== undefined && options !== null && (typeof options !== 'object' || Object.keys(options).length > 0)) {
    throw new Error(
      `@nucss/tailwind/bundler takes no options in app.json; got ${JSON.stringify(options)}. Tailwind is configured in CSS (@theme, @source, @plugin).`,
    )
  }
  checkVersions(context.root)
  return cssPlugin(context, { preprocess: tailwind(context.root) })
}
