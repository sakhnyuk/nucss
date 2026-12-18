// `import './app.css'` in an app that uses the bundler plugin (`@nucss/nitro-ui/bundler`): a `.css` file is imported
// for its effect, the styles it adds to the app's stylesheet, and exports nothing. TypeScript checks side-effect
// imports in a NitroUI app, so it needs this declaration; it comes with the package's types (src/index.ts refers to
// it), and `/// <reference types="@nucss/nitro-ui/css" />` brings it into a project that imports `.css` files without
// importing the package.
declare module '*.css' {}
