// Record the directly readable fields of each published TypeScript wire type.
// Python's parity tests read the committed manifest without invoking Node.
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { format, resolveConfig } from 'prettier';
import ts from 'typescript';
import { byCodeUnit } from './order.mjs';

const PACKAGE = fileURLToPath(new URL('../', import.meta.url));
const GENERATED = path.join(PACKAGE, 'types/generated');
const OUTPUT = path.join(PACKAGE, 'wire-type-fields.json');

const inputs = readdirSync(GENERATED, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile() && entry.name.endsWith('.ts') && entry.name !== 'index.ts')
  .map((entry) => path.join(entry.parentPath, entry.name))
  .sort(byCodeUnit);
inputs.push(
  path.join(PACKAGE, 'types/valuation-result.d.ts'),
  path.join(PACKAGE, 'src/prelude.d.ts')
);

const program = ts.createProgram(inputs, {
  module: ts.ModuleKind.NodeNext,
  moduleResolution: ts.ModuleResolutionKind.NodeNext,
  skipLibCheck: true,
  strict: true,
  target: ts.ScriptTarget.ESNext,
  types: [],
});

const diagnostics = ts.getPreEmitDiagnostics(program);
if (diagnostics.length > 0) {
  throw new Error(
    ts.formatDiagnostics(diagnostics, {
      getCanonicalFileName: (name) => name,
      getCurrentDirectory: () => PACKAGE,
      getNewLine: () => '\n',
    })
  );
}

const checker = program.getTypeChecker();
const wireFiles = new Set(inputs.map((file) => program.getSourceFile(file)));
const types = new Map();
for (const file of wireFiles) {
  for (const declaration of file.statements) {
    if (!ts.isInterfaceDeclaration(declaration) && !ts.isTypeAliasDeclaration(declaration))
      continue;

    // The compiler resolves aliases, imported types, inheritance and mapped
    // fields. getPropertiesOfType yields only members shared by every union arm.
    // Ignore properties declared on TypeScript's primitive or array prototypes.
    const fields = checker
      .getPropertiesOfType(checker.getTypeAtLocation(declaration))
      .filter((symbol) =>
        symbol.declarations?.some(
          (member) => ts.isPropertySignature(member) && wireFiles.has(member.getSourceFile())
        )
      )
      .map((symbol) => symbol.name)
      .sort(byCodeUnit);
    const name = declaration.name.text;
    const earlier = types.get(name);
    const source = path.relative(PACKAGE, file.fileName);
    if (earlier && JSON.stringify(earlier.fields) !== JSON.stringify(fields)) {
      // The Python ledger uses bare wire names, which must have one shape.
      throw new Error(
        `Different direct fields for TypeScript type ${name} in ${earlier.source} and ${source}`
      );
    }
    types.set(name, { fields, source });
  }
}

const manifest = Object.fromEntries(
  [...types.keys()].sort(byCodeUnit).map((name) => [name, types.get(name).fields])
);
const text = await format(JSON.stringify(manifest), {
  ...(await resolveConfig(OUTPUT)),
  filepath: OUTPUT,
});

const current = existsSync(OUTPUT) ? readFileSync(OUTPUT, 'utf8') : null;
if (current !== text) {
  if (process.argv.includes('--check')) {
    throw new Error('The TypeScript wire field manifest is stale. Run mise run gen-write.');
  }
  writeFileSync(OUTPUT, text);
}
