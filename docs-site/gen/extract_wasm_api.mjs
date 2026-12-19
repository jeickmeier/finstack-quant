// Extract structured WASM/TypeScript API metadata for docs-site from:
// - finstack-quant-wasm/facade-surface.json (authoritative namespaces/classes/functions)
// - finstack-quant-wasm/index.d.ts (namespace, free-function, and augmented class JSDoc)
// - finstack-quant-wasm/pkg/finstack_quant_wasm.d.ts (optional: full wasm-bindgen signatures)
// - finstack-quant-wasm/types/generated/<domain>/*.ts (optional: wire type names & summaries)
//
// Zero external dependencies: uses only Node built-ins so it works regardless of
// TypeScript major version or whether node_modules is installed.
//
// Usage: node docs-site/gen/extract_wasm_api.mjs [--wasm-dir <path>]

import { existsSync, readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const siteDir = path.resolve(scriptDir, '..');
const repoRoot = path.resolve(siteDir, '..');

function parseArgs(argv) {
  let wasmDir = path.join(repoRoot, 'finstack-quant-wasm');
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--wasm-dir' && argv[i + 1]) {
      wasmDir = path.resolve(argv[i + 1]);
      i += 1;
    }
  }
  return { wasmDir };
}

function stripRustSections(text, hasTags) {
  if (!hasTags || !text) return text;
  return text
    .replace(/\n*# (?:Arguments|Returns|Errors)\s*\n[\s\S]*?(?=\n# |\n*$)/gi, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

function parseJsDoc(raw) {
  if (!raw) {
    return { summary: '', description: '', params: [], returns: '', errors: '', examples: [] };
  }
  const lines = raw
    .replace(/^\/\*\*|\*\/$/g, '')
    .split('\n')
    .map((line) => line.replace(/^\s*\* ?/, '').replace(/\s+$/, ''));
  while (lines.length && !lines[0].trim()) lines.shift();
  while (lines.length && !lines.at(-1)?.trim()) lines.pop();

  const sections = [];
  let current = { tag: 'prose', lines: [] };
  for (const line of lines) {
    const match = /^\s*@(param|returns|return|throws|example|facadeClass|facadeType|member)\b(.*)$/.exec(line);
    if (match) {
      if (current.lines.length) sections.push(current);
      current = { tag: match[1], lines: [match[2].trimStart()] };
    } else {
      current.lines.push(line);
    }
  }
  if (current.lines.length) sections.push(current);

  const proseParts = [];
  const params = [];
  const returnsParts = [];
  const errorParts = [];
  const examples = [];

  for (const sec of sections) {
    if (sec.tag === 'prose') {
      proseParts.push(sec.lines.join('\n').trim());
    } else if (sec.tag === 'param') {
      const joined = sec.lines.join(' ').replace(/\s+/g, ' ').trim();
      const paramMatch = /^\{?([^}\s-]+)\}?\s*(?:-\s*|\s+)(.*)$/.exec(joined);
      if (paramMatch) {
        params.push({ name: paramMatch[1].replace(/^\.\.\./, ''), description: paramMatch[2].trim() });
      }
    } else if (sec.tag === 'returns' || sec.tag === 'return') {
      const val = sec.lines.join(' ').replace(/\s+/g, ' ').trim();
      if (val) returnsParts.push(val);
    } else if (sec.tag === 'throws') {
      const val = sec.lines.join(' ').replace(/\s+/g, ' ').trim();
      if (val) errorParts.push(val);
    } else if (sec.tag === 'example') {
      let ex = sec.lines.join('\n').trim();
      ex = ex.replace(/^```[a-zA-Z0-9_-]*\n?/, '').replace(/\n?```$/, '').trim();
      if (ex) examples.push(ex);
    }
  }

  let prose = proseParts.filter(Boolean).join('\n\n').trim();
  const hasTags = params.length > 0 || returnsParts.length > 0 || errorParts.length > 0;
  prose = stripRustSections(prose, hasTags);
  const paragraphs = prose.split(/\n\s*\n/).map((p) => p.trim()).filter(Boolean);
  const summary = paragraphs[0]?.replace(/\s+/g, ' ') ?? '';
  const description = paragraphs.slice(1).join('\n\n');

  return {
    summary,
    description,
    params,
    returns: returnsParts.join(' '),
    errors: errorParts.join(' '),
    examples,
  };
}

/**
 * Find the matching closing brace index for an opening `{` at `openIdx`,
 * skipping strings, line comments, and block comments.
 */
function findMatchingBrace(text, openIdx) {
  let depth = 0;
  let i = openIdx;
  const n = text.length;
  while (i < n) {
    const ch = text[i];
    const next = text[i + 1];
    if (ch === '/' && next === '/') {
      const nl = text.indexOf('\n', i + 2);
      i = nl === -1 ? n : nl + 1;
      continue;
    }
    if (ch === '/' && next === '*') {
      const end = text.indexOf('*/', i + 2);
      i = end === -1 ? n : end + 2;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      i += 1;
      while (i < n) {
        if (text[i] === '\\') {
          i += 2;
          continue;
        }
        if (text[i] === ch) {
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    if (ch === '{') depth += 1;
    else if (ch === '}') {
      depth -= 1;
      if (depth === 0) return i;
    }
    i += 1;
  }
  return -1;
}

/**
 * Extract the immediately preceding `/** ... *\/` JSDoc block before `pos`
 * (allowing only whitespace between the comment end and `pos`).
 */
function precedingJsDoc(text, pos) {
  let end = pos;
  while (end > 0 && /\s/.test(text[end - 1])) end -= 1;
  if (end < 2 || text[end - 2] !== '*' || text[end - 1] !== '/') return '';
  const start = text.lastIndexOf('/**', end - 2);
  if (start === -1) return '';
  // Ensure there is no intervening `*/` closing an earlier comment.
  const between = text.slice(start + 3, end - 2);
  if (between.includes('*/')) return '';
  return text.slice(start, end);
}

/**
 * Parse semicolon-terminated member declarations with optional leading JSDoc
 * inside an interface or class body.
 */
function parseBodyMembers(body) {
  const members = [];
  let i = 0;
  const n = body.length;
  while (i < n) {
    while (i < n && /\s/.test(body[i])) i += 1;
    if (i >= n) break;
    if (body[i] === '/' && body[i + 1] === '/') {
      const nl = body.indexOf('\n', i + 2);
      i = nl === -1 ? n : nl + 1;
      continue;
    }
    if (body[i] === '/' && body[i + 1] === '*') {
      const end = body.indexOf('*/', i + 2);
      i = end === -1 ? n : end + 2;
      continue;
    }
    const declStart = i;
    let paren = 0;
    let brace = 0;
    let bracket = 0;
    while (i < n) {
      const ch = body[i];
      if (ch === '/' && body[i + 1] === '/') {
        const nl = body.indexOf('\n', i + 2);
        i = nl === -1 ? n : nl + 1;
        continue;
      }
      if (ch === '/' && body[i + 1] === '*') {
        const end = body.indexOf('*/', i + 2);
        i = end === -1 ? n : end + 2;
        continue;
      }
      if (ch === '"' || ch === "'") {
        const q = ch;
        i += 1;
        while (i < n) {
          if (body[i] === '\\') {
            i += 2;
            continue;
          }
          if (body[i] === q) {
            i += 1;
            break;
          }
          i += 1;
        }
        continue;
      }
      if (ch === '(') paren += 1;
      else if (ch === ')') paren = Math.max(0, paren - 1);
      else if (ch === '{') brace += 1;
      else if (ch === '}') brace = Math.max(0, brace - 1);
      else if (ch === '[') bracket += 1;
      else if (ch === ']') bracket = Math.max(0, bracket - 1);
      else if (ch === ';' && paren === 0 && brace === 0 && bracket === 0) {
        break;
      }
      i += 1;
    }
    const rawDecl = body.slice(declStart, i).replace(/\/\*[\s\S]*?\*\//g, '').replace(/\s+/g, ' ').trim();
    if (rawDecl) {
      members.push({
        signature: rawDecl,
        doc: parseJsDoc(precedingJsDoc(body, declStart)),
      });
    }
    i += 1;
  }
  return members;
}

function parseInterfaceMembers(body) {
  const map = new Map();
  for (const m of parseBodyMembers(body)) {
    const propMatch = /^(?:readonly\s+)?([A-Za-z_$][\w$]*)\??\s*:\s*(.+)$/.exec(m.signature);
    if (propMatch) {
      map.set(propMatch[1], { kind: 'property', name: propMatch[1], typeText: propMatch[2].trim(), ...m });
      continue;
    }
    const getMatch = /^(?:readonly\s+)?get\s+([A-Za-z_$][\w$]*)\s*\(/.exec(m.signature);
    if (getMatch) {
      map.set(getMatch[1], { kind: 'getter', name: getMatch[1], ...m });
      continue;
    }
    const methodMatch = /^([A-Za-z_$][\w$]*)\s*(?:<[^>]*>)?\s*\(/.exec(m.signature);
    if (methodMatch) {
      map.set(methodMatch[1], { kind: 'method', name: methodMatch[1], ...m });
    }
  }
  return map;
}

function parseIndexDts(indexPath) {
  const text = readFileSync(indexPath, 'utf8');
  const namespaces = new Map();
  const constTypes = new Map();
  const augmentations = new Map();

  // 1. Exported namespace interfaces: `export interface FooNamespace { ... }`
  const nsRe = /^export\s+interface\s+([A-Za-z_$][\w$]*Namespace)\s*\{/gm;
  let match;
  while ((match = nsRe.exec(text)) !== null) {
    const openIdx = text.indexOf('{', match.index);
    const closeIdx = findMatchingBrace(text, openIdx);
    if (closeIdx === -1) continue;
    const body = text.slice(openIdx + 1, closeIdx);
    namespaces.set(match[1], {
      doc: parseJsDoc(precedingJsDoc(text, match.index)),
      members: parseInterfaceMembers(body),
    });
  }

  // 2. Exported top-level namespace consts: `export declare const core: CoreNamespace;`
  const constRe = /^export\s+declare\s+const\s+([A-Za-z_$][\w$]*)\s*:\s*([A-Za-z_$][\w$]*)\s*;/gm;
  while ((match = constRe.exec(text)) !== null) {
    constTypes.set(match[1], match[2]);
  }

  // 3. Module augmentations: `declare module './pkg/finstack_quant_wasm.js' { interface X { ... } }`
  const modRe = /^declare\s+module\s+['"][^'"]+['"]\s*\{/gm;
  while ((match = modRe.exec(text)) !== null) {
    const openIdx = text.indexOf('{', match.index);
    const closeIdx = findMatchingBrace(text, openIdx);
    if (closeIdx === -1) continue;
    const modBody = text.slice(openIdx + 1, closeIdx);
    const ifaceRe = /\binterface\s+([A-Za-z_$][\w$]*)\s*\{/g;
    let im;
    while ((im = ifaceRe.exec(modBody)) !== null) {
      const iOpen = modBody.indexOf('{', im.index);
      const iClose = findMatchingBrace(modBody, iOpen);
      if (iClose === -1) continue;
      const clsName = im[1];
      if (!augmentations.has(clsName)) augmentations.set(clsName, new Map());
      const target = augmentations.get(clsName);
      for (const [mName, mData] of parseInterfaceMembers(modBody.slice(iOpen + 1, iClose))) {
        target.set(mName, {
          name: mName,
          kind: mData.kind === 'getter' ? 'getter' : 'method',
          signature: mData.signature,
          ...mData.doc,
        });
      }
    }
  }

  return { namespaces, constTypes, augmentations };
}

function parsePkgDts(pkgPath) {
  const text = readFileSync(pkgPath, 'utf8');
  const functions = new Map();
  const classes = new Map();

  // Exported functions: `export function foo(...): ...;`
  const fnRe = /^export\s+function\s+([A-Za-z_$][\w$]*)\s*\(/gm;
  let match;
  while ((match = fnRe.exec(text)) !== null) {
    const name = match[1];
    const start = match.index;
    const semi = text.indexOf(';', start);
    if (semi === -1) continue;
    const sig = text
      .slice(start, semi)
      .replace(/^export\s+/, '')
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .replace(/\s+/g, ' ')
      .trim();
    functions.set(name, {
      signature: sig,
      doc: parseJsDoc(precedingJsDoc(text, start)),
    });
  }

  // Exported classes: `export class Foo { ... }`
  const clsRe = /^export\s+class\s+([A-Za-z_$][\w$]*)\s*(?:extends\s+[^{]+)?\{/gm;
  while ((match = clsRe.exec(text)) !== null) {
    const name = match[1];
    const openIdx = text.indexOf('{', match.index);
    const closeIdx = findMatchingBrace(text, openIdx);
    if (closeIdx === -1) continue;
    const body = text.slice(openIdx + 1, closeIdx);
    const clsDoc = parseJsDoc(precedingJsDoc(text, match.index));
    const members = new Map();
    let ctor = null;
    for (const m of parseBodyMembers(body)) {
      if (/^(?:private\s+)?constructor\s*\(/.test(m.signature)) {
        if (!m.signature.startsWith('private ')) {
          ctor = { name: 'constructor', kind: 'constructor', signature: m.signature, ...m.doc };
        }
        continue;
      }
      const staticMatch = /^static\s+([A-Za-z_$][\w$]*)\s*(?:<[^>]*>)?\s*\(/.exec(m.signature);
      if (staticMatch) {
        members.set(`staticmethod:${staticMatch[1]}`, {
          name: staticMatch[1],
          kind: 'staticmethod',
          signature: m.signature,
          ...m.doc,
        });
        continue;
      }
      const getMatch = /^(?:readonly\s+)?get\s+([A-Za-z_$][\w$]*)\s*\(/.exec(m.signature);
      if (getMatch) {
        members.set(`getter:${getMatch[1]}`, {
          name: getMatch[1],
          kind: 'getter',
          signature: m.signature,
          ...m.doc,
        });
        continue;
      }
      const methodMatch = /^([A-Za-z_$][\w$]*)\s*(?:<[^>]*>)?\s*\(/.exec(m.signature);
      if (methodMatch) {
        members.set(`method:${methodMatch[1]}`, {
          name: methodMatch[1],
          kind: 'method',
          signature: m.signature,
          ...m.doc,
        });
        continue;
      }
      const propMatch = /^(?:readonly\s+)?([A-Za-z_$][\w$]*)\??\s*:/.exec(m.signature);
      if (propMatch) {
        members.set(`property:${propMatch[1]}`, {
          name: propMatch[1],
          kind: 'property',
          signature: m.signature,
          ...m.doc,
        });
      }
    }
    classes.set(name, { doc: clsDoc, constructor: ctor, members });
  }

  return { functions, classes };
}

function resolveNamespaceInterface(nsPath, indexData) {
  const parts = nsPath.split('.');
  let currentName = indexData.constTypes.get(parts[0]);
  if (!currentName) return null;
  for (let i = 1; i < parts.length; i += 1) {
    const iface = indexData.namespaces.get(currentName);
    const prop = iface?.members.get(parts[i]);
    if (!prop?.typeText) return null;
    currentName = prop.typeText;
  }
  return indexData.namespaces.get(currentName) ?? null;
}

function extractWireTypes(typesRoot) {
  const byDomain = {};
  if (!existsSync(typesRoot)) return byDomain;
  for (const entry of readdirSync(typesRoot, { withFileTypes: true })) {
    if (!entry.isDirectory() || entry.name.startsWith('_')) continue;
    const domain = entry.name;
    const items = [];
    const seen = new Set();
    const visitDir = (dir) => {
      for (const child of readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, child.name);
        if (child.isDirectory()) visitDir(full);
        else if (child.name.endsWith('.ts') && child.name !== 'index.ts') {
          const text = readFileSync(full, 'utf8');
          const re = /^export\s+(interface|type)\s+([A-Za-z_$][\w$]*)\b/gm;
          let m;
          while ((m = re.exec(text)) !== null) {
            if (seen.has(m[2])) continue;
            seen.add(m[2]);
            const doc = parseJsDoc(precedingJsDoc(text, m.index));
            items.push({
              name: m[2],
              kind: 'type',
              signature: m[1] === 'interface' ? `interface ${m[2]}` : `type ${m[2]} = ...`,
              summary: doc.summary,
            });
          }
        }
      }
    };
    visitDir(path.join(typesRoot, domain));
    if (items.length > 0) {
      byDomain[domain] = items.sort((a, b) => a.name.localeCompare(b.name));
    }
  }
  return byDomain;
}

function cleanMember(member) {
  const out = {
    name: member.name,
    kind: member.kind,
    signature: member.signature,
    summary: member.summary || '',
  };
  if (member.description) out.description = member.description;
  if (member.params?.length) out.params = member.params;
  if (member.returns) out.returns = member.returns;
  if (member.errors) out.errors = member.errors;
  if (member.examples?.length) out.examples = member.examples;
  return out;
}

function main() {
  const { wasmDir } = parseArgs(process.argv.slice(2));
  const facadePath = path.join(wasmDir, 'facade-surface.json');
  const indexPath = path.join(wasmDir, 'index.d.ts');
  const pkgPath = path.join(wasmDir, 'pkg', 'finstack_quant_wasm.d.ts');
  const typesRoot = path.join(wasmDir, 'types', 'generated');

  if (!existsSync(facadePath) || !existsSync(indexPath)) {
    throw new Error(`Missing facade-surface.json or index.d.ts under ${wasmDir}`);
  }

  const facade = JSON.parse(readFileSync(facadePath, 'utf8'));
  const indexData = parseIndexDts(indexPath);
  const wasmComplete = existsSync(pkgPath);
  const pkgData = wasmComplete ? parsePkgDts(pkgPath) : { functions: new Map(), classes: new Map() };

  const namespaces = {};
  for (const [key, entry] of Object.entries(facade)) {
    if (entry.kind !== 'namespace') continue;
    const iface = resolveNamespaceInterface(key, indexData);
    namespaces[key] = {
      path: key,
      summary: iface?.doc.summary ?? '',
      description: iface?.doc.description ?? '',
      examples: iface?.doc.examples ?? [],
      items: [],
    };
  }

  for (const [key, entry] of Object.entries(facade)) {
    if (entry.kind === 'namespace') continue;
    const lastDot = key.lastIndexOf('.');
    const nsKey = key.slice(0, lastDot);
    const localName = key.slice(lastDot + 1);
    const ns = namespaces[nsKey];
    if (!ns) continue;

    const iface = resolveNamespaceInterface(nsKey, indexData);
    const prop = iface?.members.get(localName);
    const typeofMatch = prop?.typeText ? /^typeof wasm\.([A-Za-z0-9_$]+)$/.exec(prop.typeText) : null;
    const wasmSymbol = typeofMatch ? typeofMatch[1] : localName;

    if (entry.kind === 'function') {
      const pkgFn = pkgData.functions.get(wasmSymbol);
      const doc = (prop?.doc.summary ? prop.doc : pkgFn?.doc) ?? prop?.doc ?? { summary: '', description: '', params: [], returns: '', errors: '', examples: [] };
      const signature = pkgFn?.signature ?? (prop?.typeText && !typeofMatch ? `${localName}: ${prop.typeText}` : `function ${localName}(...)`);
      const item = {
        id: `wasm-${localName}`,
        name: localName,
        kind: 'function',
        signature,
        summary: doc.summary,
      };
      if (doc.description) item.description = doc.description;
      if (doc.params?.length) item.params = doc.params;
      if (doc.returns) item.returns = doc.returns;
      if (doc.errors) item.errors = doc.errors;
      if (doc.examples?.length) item.examples = doc.examples;
      ns.items.push(item);
    } else if (entry.kind === 'class') {
      const pkgCls = pkgData.classes.get(wasmSymbol);
      const aug = indexData.augmentations.get(wasmSymbol);
      const clsDoc = (pkgCls?.doc.summary ? pkgCls.doc : prop?.doc) ?? { summary: '', description: '', params: [], returns: '', errors: '', examples: [] };
      const members = [];

      if (entry.constructor) {
        members.push(
          pkgCls?.constructor
            ? cleanMember(pkgCls.constructor)
            : { name: 'constructor', kind: 'constructor', signature: `new ${localName}(...)`, summary: '' },
        );
      }
      for (const staticName of entry.statics ?? []) {
        const m = pkgCls?.members.get(`staticmethod:${staticName}`);
        members.push(
          m ? cleanMember(m) : { name: staticName, kind: 'staticmethod', signature: `static ${staticName}(...)`, summary: '' },
        );
      }
      for (const getterName of entry.getters ?? []) {
        const m = aug?.get(getterName) ?? pkgCls?.members.get(`getter:${getterName}`) ?? pkgCls?.members.get(`property:${getterName}`);
        members.push(
          m ? cleanMember(m) : { name: getterName, kind: 'getter', signature: `get ${getterName}`, summary: '' },
        );
      }
      for (const methodName of entry.methods ?? []) {
        const m = aug?.get(methodName) ?? pkgCls?.members.get(`method:${methodName}`);
        members.push(
          m ? cleanMember(m) : { name: methodName, kind: 'method', signature: `${methodName}(...)`, summary: '' },
        );
      }

      const item = {
        id: `wasm-${localName}`,
        name: localName,
        kind: 'class',
        signature: `class ${localName}`,
        summary: clsDoc.summary,
        members,
      };
      if (clsDoc.description) item.description = clsDoc.description;
      if (clsDoc.examples?.length) item.examples = clsDoc.examples;
      ns.items.push(item);
    }
  }

  for (const ns of Object.values(namespaces)) {
    ns.items.sort((a, b) => {
      const rank = (kind) => (kind === 'class' ? 0 : kind === 'function' ? 1 : 2);
      return rank(a.kind) - rank(b.kind) || a.name.localeCompare(b.name);
    });
  }

  const output = {
    wasm_complete: wasmComplete,
    namespaces,
    wire_types: extractWireTypes(typesRoot),
  };
  process.stdout.write(`${JSON.stringify(output)}\n`);
}

main();
