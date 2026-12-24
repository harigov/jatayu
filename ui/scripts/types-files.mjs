// `types.ts` is a barrel over `types/`, so whatever reads the hand-written
// types as text reads every one of those files.

import { readFileSync, readdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import ts from 'typescript'

const lib = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'lib')

/** Each file of the types, parsed. A name exported by two of them is an error:
 *  `export *` would drop both from the barrel without saying so. */
export function typeFiles() {
  const names = [
    'types.ts',
    ...readdirSync(join(lib, 'types'))
      .filter((f) => f.endsWith('.ts'))
      .sort()
      .map((f) => `types/${f}`),
  ]
  const files = names.map((name) =>
    ts.createSourceFile(
      name,
      readFileSync(join(lib, name), 'utf8'),
      ts.ScriptTarget.Latest,
      /* setParentNodes */ true,
    ),
  )
  const where = new Map()
  for (const file of files) {
    for (const node of file.statements) {
      if (!node.modifiers?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword)) continue
      const declared = ts.isVariableStatement(node)
        ? node.declarationList.declarations.map((d) => d.name.getText(file))
        : [node.name.text]
      for (const name of declared) {
        if (where.has(name)) {
          console.error(`${name} is exported by both ${where.get(name)} and ${file.fileName}`)
          process.exit(1)
        }
        where.set(name, file.fileName)
      }
    }
  }
  return files
}
