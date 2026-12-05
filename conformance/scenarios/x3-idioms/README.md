# X3 idioms: the source of `../x3-idioms.ts`

`../x3-idioms.ts` holds 41 everyday React Native layout idioms as NitroUI `layout` props. It is a transcription of
the two Rust files in this folder, which are kept so that the scenarios can be checked against them:

- `idioms.rs.txt`: the tree of each idiom.
- `spec.rs.txt`: the style fields (`St`) and the text metrics the trees use: `WORD_W` 30, `LINE_H` 18, a root of
  390 × 844.

The files are text (`.rs.txt`): nothing here compiles them. How each `St` field maps to a `layout` prop is listed at
the top of `../x3-idioms.ts`.
