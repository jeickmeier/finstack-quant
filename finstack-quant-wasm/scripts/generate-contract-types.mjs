// Generate the package's TypeScript contract types from the Rust JSON Schemas.
//
// One mechanism (json-schema-to-typescript over Rust-generated schemas), two
// outputs:
//
// 1. `types/valuation-result.d.ts`: the host valuation-result contract
//    (`schemas/host/1/valuation_result.schema.json`). It crosses the boundary
//    through `to_js_value_with_bigints`, so its 64-bit integers are `bigint`.
// 2. `types/generated/<crate>/<crate>.ts`: every crate's checked-in schema
//    artifacts (listed by `<crate>/schemas/index.json`), bundled into one
//    module per crate. These are JSON envelopes, so integers are `number`.
//
// A crate bundle merges the `$defs` of all of its artifacts and adds every root
// under its Rust type name (`type_name` in the schema index). A `$ref` to
// another crate's artifact becomes a type import of that crate's module. A
// name defined twice with different assertions is a generator error. The
// barrels (`<crate>/index.ts`, `index.ts`) are written by
// `scripts/sync_generated_ts_index.py`.
//
// A name that several crate bundles define is declared once, in
// `types/generated/_common.ts`, when every bundle defines it with the same
// assertions and everything it references is shared too (its description is
// taken from the first such crate in name order). Each crate module imports it
// from there and re-exports it, so `generated.<crate>.<Name>` still resolves
// for every type of that crate's schemas. `_common.ts` sits beside the crate
// directories, so the barrels do not publish it as a namespace of its own.
//
// Schema descriptions are Rustdoc. Its Rust code examples mean nothing to a
// TypeScript reader, so `stripRustdocExamples` removes them from every
// description before the declarations are emitted (the schemas keep them).
//
// `--check` compares every output byte-for-byte and fails on stale files.
import { mkdir, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { availableParallelism } from 'node:os';
import { isDeepStrictEqual } from 'node:util';
import { isMainThread, parentPort, Worker } from 'node:worker_threads';
import { byCodeUnit } from './order.mjs';
import { prepareSchema } from './prepare-schema.mjs';

const PACKAGE = new URL('../', import.meta.url);
const WORKSPACE = new URL('../finstack-quant/', PACKAGE);
const GENERATED = new URL('types/generated/', PACKAGE);
const CHECK = process.argv.includes('--check');
const ROOT = '__FinstackContractBundle';
const COMMON = '_common';

// Per-instrument envelopes are the branches of `instrument.schema.json`'s
// `InstrumentJson` union, and their roots share one generic Rust wrapper type.
const SKIPPED_ARTIFACTS = [/^schemas\/instruments\/1\/[^/]+\/[^/]+\.schema\.json$/];
// Keywords that annotate without constraining; ignored when comparing duplicates.
const ANNOTATIONS = new Set([
  '$comment',
  'default',
  'deprecated',
  'description',
  'examples',
  'readOnly',
  'title',
  'writeOnly',
]);

// Info strings rustdoc treats as Rust code (a bare fence is Rust too).
const RUST_FENCE = /^(?:rust|no_run|ignore|should_panic|compile_fail|edition\d+)?$/;

/**
 * Remove Rust code from a Rustdoc description.
 *
 * A fenced block is Rust when its info string says so, or when it is a `text`
 * block that imports a Rust path (`use a::b;`, the spelling of an example that
 * is not a doctest). Rust blocks are dropped wherever they occur; other `text`
 * and `json` blocks are kept. An `# Examples` section left without any code
 * block is dropped whole, heading and lead-in prose included.
 *
 * @param {string} description - Rustdoc text of one schema node.
 * @returns {string} The description without Rust code examples.
 */
function stripRustdocExamples(description) {
  if (!description.includes('```')) return description.replace(/\n{3,}/g, '\n\n').trim();
  // Split into sections at Markdown headings that are outside code fences.
  const sections = [{ heading: null, lines: [] }];
  let fence = null;
  for (const line of description.split('\n')) {
    const section = sections.at(-1);
    const mark = line.match(/^\s*```(.*)$/);
    if (fence) {
      fence.lines.push(line);
      if (!mark) continue;
      const tokens = fence.info.split(',').map((token) => token.trim());
      const rust =
        tokens.every((token) => RUST_FENCE.test(token)) ||
        (fence.info.trim() === 'text' &&
          fence.lines.some((body) => /^\s*use \w+(::[\w{}*, ]+)+;/.test(body)));
      if (rust) section.dropped = true;
      else section.lines.push(...fence.lines);
      fence = null;
    } else if (mark) {
      fence = { info: mark[1], lines: [line] };
    } else if (/^#+\s/.test(line)) {
      sections.push({ heading: line, lines: [] });
    } else {
      section.lines.push(line);
    }
  }
  if (fence) sections.at(-1).lines.push(...fence.lines);
  return sections
    .filter(
      (section) =>
        !(
          section.dropped &&
          /^#+\s*Examples?\s*$/.test(section.heading ?? '') &&
          !section.lines.some((line) => /^\s*```/.test(line))
        )
    )
    .flatMap((section) =>
      section.heading === null ? section.lines : [section.heading, ...section.lines]
    )
    .join('\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

// Every `description` string of a schema, with Rust examples removed.
function withoutRustExamples(value) {
  if (Array.isArray(value)) return value.map(withoutRustExamples);
  if (!value || typeof value !== 'object') return value;
  return Object.fromEntries(
    Object.entries(value).map(([key, child]) => [
      key,
      key === 'description' && typeof child === 'string'
        ? stripRustdocExamples(child)
        : withoutRustExamples(child),
    ])
  );
}

function assertions(value) {
  if (Array.isArray(value)) return value.map(assertions);
  if (!value || typeof value !== 'object') return value;
  return Object.fromEntries(
    Object.entries(value)
      .filter(([key]) => !ANNOTATIONS.has(key))
      .map(([key, child]) => [key, assertions(child)])
  );
}

function hostTypes(value) {
  if (!value || typeof value !== 'object') return value;
  if (Array.isArray(value)) return value.map(hostTypes);
  const result = Object.fromEntries(
    Object.entries(value).map(([key, child]) => [key, hostTypes(child)])
  );
  if (value.type === 'integer' && ['uint64', 'int64'].includes(value.format))
    result.tsType = 'bigint';
  return result;
}

// A struct that flattens a tagged enum is an object with `properties` and a
// `oneOf` of variants. Emit it as a union of complete objects (shared fields
// copied into every variant); `unevaluatedProperties: false` on the shared part
// means exactly "no keys beyond shared + variant" in each merged branch.
function distribute(node) {
  if (!node.properties || !Array.isArray(node.oneOf) || node.anyOf || node.allOf) return node;
  const { properties, required = [], oneOf, unevaluatedProperties, ...rest } = node;
  delete rest.type;
  const closed = unevaluatedProperties === false ? { additionalProperties: false } : {};
  return {
    ...rest,
    oneOf: oneOf.map((variant) => ({
      ...variant,
      ...closed,
      type: 'object',
      properties: { ...properties, ...variant.properties },
      required: [...new Set([...required, ...(variant.required ?? [])])],
    })),
  };
}

function bundle(crate, artifacts, owners) {
  const defs = new Map();
  const define = (name, schema, origin) => {
    const existing = defs.get(name);
    if (!existing) defs.set(name, { schema, origin, assertions: null });
    else {
      existing.assertions ??= assertions(existing.schema);
      if (!isDeepStrictEqual(existing.assertions, assertions(schema)))
        throw new Error(
          `${crate.name}: '${name}' differs between ${existing.origin} and ${origin}`
        );
    }
  };
  const rewrite = (value, rootName) => {
    if (Array.isArray(value)) return value.map((child) => rewrite(child, rootName));
    if (!value || typeof value !== 'object') return value;
    const result = {};
    for (const [key, child] of Object.entries(value)) {
      // TypeScript has no use for these; json-schema-to-typescript would
      // otherwise infer `X & string` from a string `default` beside a `$ref`.
      if (key === 'title' || key === 'examples' || key === 'default') continue;
      if (key !== '$ref') result[key] = rewrite(child, rootName);
      else if (child === '#') result.$ref = `#/$defs/${rootName}`;
      else if (/^#\/\$defs\/[^/]+$/.test(child)) result.$ref = child;
      else {
        const owner = owners.get(child);
        if (!owner) throw new Error(`${crate.name}: unresolved $ref ${child}`);
        if (owner.module === crate.module) result.$ref = `#/$defs/${owner.name}`;
        else result.tsType = `${owner.module}.${owner.name}`;
      }
    }
    // A `$ref` with sibling annotations makes json-schema-to-typescript
    // dereference into a fresh copy (named `Money1`, ...). Keep the reference
    // bare and hang the annotations on a one-branch `allOf`.
    const { $ref, ...rest } = result;
    if ($ref !== undefined && Object.keys(rest).length) return { ...rest, allOf: [{ $ref }] };
    return distribute(result);
  };
  for (const artifact of artifacts) {
    const { $defs = {}, ...root } = artifact.schema;
    delete root.$id;
    delete root.$schema;
    for (const [name, schema] of Object.entries($defs))
      define(name, rewrite(schema, artifact.type_name), artifact.path);
    define(artifact.type_name, rewrite(root, artifact.type_name), artifact.path);
  }
  const names = [...defs.keys()].sort(byCodeUnit);
  return { $defs: Object.fromEntries(names.map((name) => [name, defs.get(name).schema])) };
}

// The name of the definition a reference points at (`#/$defs/X` or `crate.X`).
const refName = (target) => target.split(/[/.]/).at(-1);

// Every definition name a bundled schema refers to, local or imported.
function references(value, found = new Set()) {
  if (Array.isArray(value)) for (const child of value) references(child, found);
  else if (value && typeof value === 'object')
    for (const [key, child] of Object.entries(value)) {
      if (key === '$ref' || key === 'tsType') found.add(refName(child));
      else references(child, found);
    }
  return found;
}

// Point every reference to a shared name at the shared module (`tsType`) or,
// inside it, at its local definition (the bare `$ref` or one-branch `allOf`
// shapes `bundle` writes).
function retarget(value, shared, inCommon) {
  if (Array.isArray(value)) return value.map((child) => retarget(child, shared, inCommon));
  if (!value || typeof value !== 'object') return value;
  const rest = Object.fromEntries(
    Object.entries(value).map(([key, child]) => [key, retarget(child, shared, inCommon)])
  );
  const sharedTarget = (node) => {
    const target = node.$ref ?? node.tsType;
    return typeof target === 'string' && shared.has(refName(target)) ? refName(target) : null;
  };
  let name = sharedTarget(rest);
  if (name !== null) {
    delete rest.$ref;
    delete rest.tsType;
  } else if (
    Array.isArray(rest.allOf) &&
    rest.allOf.length === 1 &&
    Object.keys(rest.allOf[0]).length === 1 &&
    (name = sharedTarget(rest.allOf[0])) !== null
  ) {
    delete rest.allOf;
  }
  if (name === null) return rest;
  if (!inCommon) return { ...rest, tsType: `${COMMON}.${name}` };
  const ref = { $ref: `#/$defs/${name}` };
  return Object.keys(rest).length ? { ...rest, allOf: [ref] } : ref;
}

// Names to declare once in the shared module: defined by more than one crate
// bundle, with the same assertions everywhere, referring only to shared names.
function sharedNames(bundles) {
  const homes = new Map();
  for (const module of [...bundles.keys()].sort(byCodeUnit))
    for (const name of Object.keys(bundles.get(module).$defs)) {
      if (!homes.has(name)) homes.set(name, []);
      homes.get(name).push(module);
    }
  let shared = new Set(
    [...homes].filter(([, modules]) => modules.length > 1).map(([name]) => name)
  );
  for (;;) {
    const kept = new Set();
    for (const name of shared) {
      const nodes = homes.get(name).map((module) => bundles.get(module).$defs[name]);
      if (nodes.some((node) => [...references(node)].some((target) => !shared.has(target))))
        continue;
      const forms = nodes.map((node) => assertions(retarget(node, shared, true)));
      if (forms.every((form) => isDeepStrictEqual(form, forms[0]))) kept.add(name);
    }
    if (kept.size === shared.size) return { shared, homes };
    shared = kept;
  }
}

async function compileJob(job, compile) {
  if (job.kind === 'host') {
    const hostSchema = JSON.parse(
      await readFile(new URL('schemas/host/1/valuation_result.schema.json', PACKAGE), 'utf8')
    );
    return compile(prepareSchema(withoutRustExamples(hostTypes(hostSchema))), 'ValuationResult', {
      bannerComment:
        '// Generated from the Rust facade host schema by scripts/generate-contract-types.mjs. Do not edit.',
      unknownAny: true,
      unreachableDefinitions: true,
      $refOptions: { resolve: { file: false, http: false } },
    });
  }

  const { schema } = job;
  const compiled = await compile(prepareSchema(withoutRustExamples(schema)), ROOT, {
    bannerComment: '',
    unknownAny: true,
    unreachableDefinitions: true,
    customName: (_schema, key) => key,
    $refOptions: { resolve: { file: false, http: false } },
  });
  const rootDeclaration = new RegExp(
    `^export interface ${ROOT} \\{\\n  \\[k: string\\]: unknown;\\n\\}\\n`,
    'm'
  );
  if (!rootDeclaration.test(compiled)) throw new Error(`${job.name}: bundle root not emitted`);
  const declared = [...compiled.matchAll(/^export (?:type|interface) (\w+)/gm)].map((m) => m[1]);
  const invented = declared.filter((name) => name !== ROOT && !(name in schema.$defs));
  if (invented.length)
    throw new Error(`${job.name}: names not in the Rust schemas: ${invented.join(', ')}`);
  const header = [
    `// Generated from the ${job.title} JSON schemas by scripts/generate-contract-types.mjs. Do not edit.`,
    ...importedModules(schema).map((module) =>
      module === COMMON
        ? `import type * as ${COMMON} from '../${COMMON}.js';`
        : `import type * as ${module} from '../${module}/index.js';`
    ),
  ].join('\n');
  const reexport = job.reexports.length
    ? `\n\nexport type {\n${job.reexports.map((name) => `  ${name},\n`).join('')}} from '../${COMMON}.js';`
    : '';
  const body = compiled
    .replace(rootDeclaration, '')
    .replace(
      /(?: \*\n)? \* This (?:interface|type) was referenced by `\w+`'s JSON-Schema\n \* via the `definition` "\w+"\.\n/g,
      ''
    )
    .replace(/\/\*\*\n \*\/\n/g, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
  if (body.includes(ROOT)) throw new Error(`${job.name}: bundle root leaked into the output`);
  return `${header}${reexport}${body ? `\n\n${body}` : ''}\n`;
}

// The shared module is too large for one reviewable file, so its declarations
// are packed in order into `_common/part-<n>.ts` files whose declarations stay
// below COMMON_PART_BYTES (UTF-8), each importing the shared names it uses from
// the other parts, and
// `_common.ts` re-exports every part. The directory holds no `_common.ts`, so
// the barrels do not publish it as a crate namespace.
const COMMON_PART_BYTES = 400 * 1024;
// The `check-added-large-files` pre-commit limit (`--maxkb=500`); a finished
// part, import header included, must stay under it.
const COMMON_PART_LIMIT_BYTES = 500 * 1024;

function splitCommon(text) {
  const [banner, ...rest] = text.split('\n');
  // A top-level declaration starts at column 0 with its doc comment or with
  // `export`; a doc comment piece joins the declaration it documents.
  const declarations = [];
  for (const piece of rest
    .join('\n')
    .trim()
    .split(/\n+(?=\/\*\*\n|export (?:type|interface) )/)) {
    const last = declarations.at(-1);
    if (last !== undefined && last.startsWith('/**') && !/^export /m.test(last))
      declarations[declarations.length - 1] = `${last}\n${piece}`;
    else declarations.push(piece);
  }
  const parts = [[]];
  let size = 0;
  for (const declaration of declarations) {
    const bytes = Buffer.byteLength(declaration) + 1;
    if (size + bytes > COMMON_PART_BYTES && parts.at(-1).length) {
      parts.push([]);
      size = 0;
    }
    parts.at(-1).push(declaration);
    size += bytes;
  }
  const home = new Map();
  parts.forEach((part, index) => {
    for (const declaration of part)
      for (const match of declaration.matchAll(/^export (?:type|interface) (\w+)/gm))
        home.set(match[1], index);
  });
  const partUrl = (index) => new URL(`${COMMON}/part-${index}.ts`, GENERATED);
  const outputs = parts.map((part, index) => {
    const body = part.join('\n');
    const code = body.replace(/\/\*[\s\S]*?\*\//g, '').replace(/'[^'\n]*'|"[^"\n]*"/g, '');
    const imports = new Map();
    for (const [token] of code.matchAll(/\b[A-Za-z_]\w*\b/g)) {
      const owner = home.get(token);
      if (owner === undefined || owner === index) continue;
      if (!imports.has(owner)) imports.set(owner, new Set());
      imports.get(owner).add(token);
    }
    const lines = [...imports.keys()]
      .sort((a, b) => a - b)
      .map(
        (owner) =>
          `import type { ${[...imports.get(owner)].sort(byCodeUnit).join(', ')} } from './part-${owner}.js';`
      );
    const header = [banner, ...lines].join('\n');
    const text = `${header}\n\n${body}\n`;
    if (Buffer.byteLength(text) >= COMMON_PART_LIMIT_BYTES)
      throw new Error(`_common/part-${index}.ts exceeds ${COMMON_PART_LIMIT_BYTES} bytes`);
    return [partUrl(index), text];
  });
  const barrel = [
    banner,
    ...parts.map((_, index) => `export type * from './${COMMON}/part-${index}.js';`),
  ].join('\n');
  return [[new URL(`${COMMON}.ts`, GENERATED), `${barrel}\n`], ...outputs];
}

// The modules a bundled schema imports types from (`tsType: "<module>.<Name>"`).
function importedModules(value, found = new Set()) {
  if (Array.isArray(value)) for (const child of value) importedModules(child, found);
  else if (value && typeof value === 'object')
    for (const [key, child] of Object.entries(value)) {
      if (key === 'tsType') found.add(child.split('.')[0]);
      else importedModules(child, found);
    }
  return [...found].sort(byCodeUnit);
}

if (!isMainThread) {
  const { compile } = await import('json-schema-to-typescript');
  parentPort.on('message', async (job) => {
    try {
      const text = await compileJob(job, compile);
      parentPort.postMessage({ order: job.order, text });
    } catch (error) {
      parentPort.postMessage({
        order: job.order,
        error: error?.stack ?? error?.message ?? String(error),
      });
    }
  });
} else {
  const stale = [];
  const expected = new Set();

  const emit = async (url, text) => {
    expected.add(url.href);
    if (/^[ \t]*\*[ \t]*```rust\b/m.test(text))
      throw new Error(`${url.pathname}: a Rust code example reached the TypeScript declarations`);
    const current = await readFile(url, 'utf8').catch(() => null);
    if (current === text) return;
    if (CHECK) {
      stale.push(url.pathname);
      return;
    }
    await mkdir(new URL('./', url), { recursive: true });
    await writeFile(url, text);
  };

  const entries = (await readdir(WORKSPACE, { withFileTypes: true }))
    .filter((entry) => entry.isDirectory())
    .sort((a, b) => byCodeUnit(a.name, b.name));

  const crateManifests = (
    await Promise.all(
      entries.map(async (entry) => {
        const index = await readFile(
          new URL(`${entry.name}/schemas/index.json`, WORKSPACE),
          'utf8'
        ).catch(() => null);
        if (!index) return null;
        const active = JSON.parse(index).artifacts.filter(
          (row) => !SKIPPED_ARTIFACTS.some((pattern) => pattern.test(row.path))
        );
        const weight = active.reduce((sum, row) => sum + (row.bytes ?? 0), 0);
        return {
          name: entry.name,
          module: entry.name.replaceAll('-', '_'),
          artifacts: active,
          weight,
        };
      })
    )
  ).filter((crate) => crate !== null);

  // `$id` of every bundled root -> owning crate module and Rust type name.
  const owners = new Map();
  for (const crate of crateManifests)
    for (const artifact of crate.artifacts)
      owners.set(artifact.$id, { module: crate.module, name: artifact.type_name });

  // Bundle every crate, then move the definitions several crates share into
  // one module (see the header comment).
  const bundles = new Map();
  for (const crate of crateManifests) {
    const artifacts = await Promise.all(
      crate.artifacts.map(async (row) => {
        const text = await readFile(new URL(`${crate.name}/${row.path}`, WORKSPACE), 'utf8');
        return { ...row, schema: JSON.parse(text) };
      })
    );
    bundles.set(crate.module, bundle(crate, artifacts, owners));
  }
  const { shared, homes } = sharedNames(bundles);
  const sharedSorted = [...shared].sort(byCodeUnit);
  const commonDefs = Object.fromEntries(
    sharedSorted.map((name) => [
      name,
      retarget(bundles.get(homes.get(name)[0]).$defs[name], shared, true),
    ])
  );
  const crateJob = (module, title, defs, reexports, weight) => ({
    kind: 'crate',
    name: module,
    title,
    schema: prepareSchema(withoutRustExamples({ $defs: defs })),
    reexports,
    weight,
  });

  const canonicalJobs = [
    {
      url: new URL('types/valuation-result.d.ts', PACKAGE),
      job: { kind: 'host', weight: 0 },
    },
    {
      url: new URL(`${COMMON}.ts`, GENERATED),
      job: crateJob(COMMON, "finstack-quant crates' shared", commonDefs, [], Infinity),
    },
    ...crateManifests.map((crate) => {
      const defs = bundles.get(crate.module).$defs;
      const names = Object.keys(defs);
      return {
        url: new URL(`${crate.module}/${crate.module}.ts`, GENERATED),
        job: crateJob(
          crate.module,
          `finstack-quant-${crate.name}`,
          Object.fromEntries(
            names
              .filter((name) => !shared.has(name))
              .map((name) => [name, retarget(defs[name], shared, false)])
          ),
          names.filter((name) => shared.has(name)).sort(byCodeUnit),
          crate.weight
        ),
      };
    }),
  ];
  canonicalJobs.forEach((entry, order) => {
    entry.job.order = order;
  });

  // Dispatch heaviest crates first to minimize tail idle time across worker threads.
  const dispatchJobs = canonicalJobs
    .map((entry) => entry.job)
    .sort((a, b) => b.weight - a.weight || a.order - b.order);

  const results = new Array(canonicalJobs.length);
  const workerCount = Math.max(1, Math.min(availableParallelism(), 6, dispatchJobs.length));

  if (workerCount === 1) {
    const { compile } = await import('json-schema-to-typescript');
    for (const job of dispatchJobs) results[job.order] = await compileJob(job, compile);
  } else {
    const workers = [];
    try {
      await new Promise((resolve, reject) => {
        let nextIdx = 0;
        let completed = 0;
        let settled = false;

        const fail = (error) => {
          if (settled) return;
          settled = true;
          reject(error);
        };

        const dispatch = (worker) => {
          if (settled || nextIdx >= dispatchJobs.length) return;
          worker.postMessage(dispatchJobs[nextIdx++]);
        };

        for (let i = 0; i < workerCount; i++) {
          const worker = new Worker(new URL(import.meta.url));
          workers.push(worker);
          worker.on('message', (message) => {
            if (settled) return;
            if (message.error) {
              fail(new Error(message.error));
              return;
            }
            results[message.order] = message.text;
            completed++;
            if (completed === dispatchJobs.length) {
              settled = true;
              resolve();
            } else {
              dispatch(worker);
            }
          });
          worker.on('error', fail);
          worker.on('exit', (code) => {
            if (!settled && code !== 0)
              fail(new Error(`contract type worker exited with code ${code}`));
          });
          dispatch(worker);
        }
      });
    } finally {
      await Promise.all(workers.map((worker) => worker.terminate()));
    }
  }

  for (const entry of canonicalJobs) {
    const text = results[entry.job.order];
    if (entry.job.name === COMMON) {
      for (const [url, part] of splitCommon(text)) await emit(url, part);
    } else {
      await emit(entry.url, text);
    }
  }

  // Barrels belong to sync_generated_ts_index.py; every other file under
  // types/generated must be an output of this run.
  const present = [];
  const walk = async (dir) => {
    for (const entry of await readdir(dir, { withFileTypes: true }).catch(() => [])) {
      const url = new URL(entry.name + (entry.isDirectory() ? '/' : ''), dir);
      if (entry.isDirectory()) await walk(url);
      else if (entry.name !== 'index.ts') present.push(url);
    }
  };
  await walk(GENERATED);
  for (const url of present.filter((candidate) => !expected.has(candidate.href))) {
    if (CHECK) stale.push(url.pathname);
    else await rm(url);
  }
  if (stale.length)
    throw new Error(`Generated contract types drift; run mise run gen-write:\n${stale.join('\n')}`);
}
