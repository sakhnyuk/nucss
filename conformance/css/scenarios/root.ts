// The document root (nucss's `documentElement`, the engine's `nuc_document_root`): classes and attributes on
// Chrome's `<html>` and on the engine's document root, read by `:root`, descendant and attribute rules; its custom
// properties and font size reach the tree; `rem` is its font size.
import { el, type CssScenario } from '../types'

export const root: CssScenario[] = [
  {
    name: 'root/class-on-root-element',
    css: `:root { --w: 40px } :root.theme-blue { --w: 120px } .a { width: var(--w); height: 10px }`,
    document: { cls: 'theme-blue' },
    root: el('root', el('a')),
  },
  {
    name: 'root/descendant-of-a-root-class',
    css: `.dark .card { width: 70px } .card { width: 20px; height: 10px } .light .card { width: 5px }`,
    document: { cls: 'dark' },
    root: el('root', el('card'), el('box', el('card'))),
  },
  {
    name: 'root/tailwind-dark-variant',
    css: `.card { height: 10px } .card:where(.dark, .dark *) { width: 90px }`,
    document: { cls: 'dark' },
    root: el('root', el('card')),
  },
  {
    name: 'root/attribute-on-root-element',
    css: `[data-theme="blue"] .a { width: 60px } [data-theme="red"] .a { width: 10px } .a { height: 10px; width: 30px }`,
    document: { attrs: { 'data-theme': 'blue' } },
    root: el('root', el('a')),
  },
  {
    name: 'root/root-is-not-the-top-element',
    css: `:root { padding: 20px } .a { height: 10px }`,
    root: el('root', el('a')),
    notes: "`:root` is the document root, not the tree's top element. (The top element's parent is the document root in the engine and Chrome's wrapper here: child combinators from `:root` don't compare.)",
  },
  {
    name: 'root/rem-from-root-font-size',
    css: `:root { font-size: 20px } .a { width: 3rem; height: 1rem } .b { font-size: 10px; width: 2rem; height: 2em }`,
    root: el('root', el('a'), el('b')),
  },
  {
    name: 'root/rem-in-roots-own-font-size',
    css: `:root { font-size: 1.5rem } .a { width: 2rem; height: 1em }`,
    root: el('root', el('a')),
  },
  {
    name: 'root/inherited-font-size-for-em',
    css: `:root { font-size: 12px } .a { width: 10em; height: 1em }`,
    root: el('root', el('a')),
  },
]
