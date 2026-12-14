// Run with the consumer's Node, compiler, TypeScript parser and source map.
const assert = require('node:assert/strict')
const { createRequire, SourceMap } = require('node:module')
const { readFileSync } = require('node:fs')
const { resolve } = require('node:path')
const read = file => readFileSync(file, 'utf8')

function checkStartup(start, name) {
  const core = start.findLastIndex(file => /react-native\/(Libraries\/Core\/InitializeCore|src\/setup-env)\.js$/.test(file))
  const boot = start.filter(file => file.endsWith(name + '/src/bootstrap.ts'))
  assert.equal(boot.length, 1, 'expected a single startup call to ' + name)
  assert(core >= 0 && start[core + 1] === boot[0], 'bootstrap must follow RN initialization')
  assert(start.at(-1).endsWith('/index.js') && !start.at(-1).includes('/node_modules/') && core + 1 < start.length - 1, 'missing app startup')
  assert(!start.slice(0, core).some(file => file.includes('expo')), 'Expo ran before bootstrap')
}

function checkSheet(result, source, placeholder) {
  assert(result.rules > 0 && result.bytes.length > 20 && result.base64, 'empty stylesheet')
  assert(!source.includes(placeholder), 'unreplaced stylesheet token')
  assert(source.includes(result.base64), 'consumer payload differs from the installed compiler')
}

// Metro can end a definition with an unmapped segment (for instance after injecting
// a longer stylesheet string). Walk back to a mapping inside this exact factory.
function moduleSource(map, file, body) {
  let offset = body.end - 2
  while (offset >= body.pos) {
    const pos = file.getLineAndCharacterOfPosition(offset)
    const entry = map.findEntry(pos.line, pos.character)
    if (entry.generatedLine == null) break
    const start = file.getPositionOfLineAndCharacter(entry.generatedLine, entry.generatedColumn)
    if (start < body.pos || start > offset) break
    if (entry.originalSource) return entry.originalSource
    offset = start - 1
  }
}

// Read top-level Metro definitions and run statements without evaluating the app.
function inspect(ts, source, map, result, name) {
  const file = ts.createSourceFile('bundle.js', source, ts.ScriptTarget.Latest, false, ts.ScriptKind.JS)
  const modules = new Map()
  const start = []
  let registered = 0
  for (const statement of file.statements) {
    if (!ts.isExpressionStatement(statement) || !ts.isCallExpression(statement.expression)) continue
    const call = statement.expression
    const fn = call.expression.getText(file)
    const [body, id] = call.arguments
    if (fn === '__d' && body && id) {
      const path = moduleSource(map, file, body)
      modules.set(id.text, path)
      if (body.getText(file).includes(result.base64)) {
        assert(path?.endsWith('/global.sheet.js'), 'payload outside the Metro sheet module')
        const visit = node => {
          if (ts.isCallExpression(node) && node.arguments[0]?.text === result.base64 &&
              node.expression.getText(file).includes('registerEncodedStyles')) registered++
          ts.forEachChild(node, visit)
        }
        visit(body)
      }
    }
    if (fn === '__r') {
      const path = modules.get(body.text)
      assert(path, 'missing startup module ' + body.text)
      start.push(path)
    }
  }
  assert.equal(registered, 1, 'expected a single stylesheet registration')
  checkStartup(start, name)
  return start
}

function verify() {
  const [name, phase, path] = process.argv.slice(2)
  const local = createRequire(resolve('package.json'))
  const metro = local(name + '/metro')
  try {
    const compile = files => metro.compileStylesheets({ files, projectRoot: process.cwd(), silentWarnings: true })
    const files = ['styles.css']
    const plain = compile(files)
    if (phase === 'tailwind') files.push('utilities.css')
    const result = compile(files)
    const source = read(path)
    checkSheet(result, source, metro.SHEET_PLACEHOLDER)
    assert(result.dependencies.some(file => file.endsWith('/hi.css')), 'missing conditional CSS import')
    assert.equal(result.warnings.some(w => w.message.includes('Yoga') && w.message.includes('display: grid')),
      name === '@nucss/rn-lite', 'unexpected grid diagnostic')
    if (phase === 'tailwind') {
      assert(result.rules > plain.rules && result.hash !== plain.hash, 'no utility generated')
      assert(Buffer.from(result.bytes).includes('w-[73px]'), 'missing Tailwind width')
    }
    const map = new SourceMap(JSON.parse(read(path + '.map')))
    const start = inspect(local('typescript'), source, map, result, name)
    console.log(JSON.stringify({ name, phase, start, rules: result.rules, hash: result.hash, bytes: result.bytes.length }))
  } finally {
    metro.shutdownTailwindWorker()
  }
}

if (require.main === module) verify()
module.exports = { checkSheet, checkStartup, moduleSource }
