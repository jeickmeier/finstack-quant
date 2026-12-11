import { z } from 'zod';
import { converterSchema, mapChildren, schemaAt } from './schema.mjs';

function structuralSchema(schema) {
  if (typeof schema === 'boolean') return schema;
  for (const key of ['not', 'contains', 'patternProperties', 'propertyNames']) {
    if (Object.hasOwn(schema, key)) throw new Error(`Unsupported codec constraint: ${key}`);
  }
  return mapChildren(schema, structuralSchema);
}

// Keep machine-readable path segments beside transport diagnostics. Consumers must
// not reconstruct field semantics from prose or split punctuation-bearing keys.
function wireError(path, message) {
  const pointer = path
    .map((key) => String(key).replaceAll('~', '~0').replaceAll('/', '~1'))
    .join('/');
  return Object.assign(new TypeError(`${path.length ? '/' : ''}${pointer}: ${message}`), { path });
}

// Every integer the engine writes as a JSON number fits the safe range: a
// 64-bit seed crosses as a decimal string. An integer outside that range was
// rounded on the way in, so it is rejected instead of passed on.
function numeric(value, path) {
  if (typeof value === 'bigint')
    throw wireError(path, 'bigint is not a JSON value; a 64-bit seed is a decimal string');
  if (
    typeof value === 'number' &&
    (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value)))
  )
    throw wireError(path, 'unsafe numeric value; a 64-bit integer crosses as a decimal string');
  return value;
}

/** Convert JSON-compatible trees without invoking toJSON or dropping unsupported values. */
function tree(value, leaf, path = [], ancestors = new Set()) {
  if (value === null || typeof value !== 'object') {
    if (value === undefined || ['function', 'symbol'].includes(typeof value))
      throw wireError(path, 'not a JSON value');
    return leaf(value, path);
  }
  if (ancestors.has(value)) throw wireError(path, 'cyclic input');
  if (!Array.isArray(value) && ![Object.prototype, null].includes(Object.getPrototypeOf(value)))
    throw wireError(path, 'host object requires an explicit adapter');
  ancestors.add(value);
  const entries = Object.entries(value).map(([key, child]) => [
    key,
    tree(child, leaf, [...path, Array.isArray(value) ? Number(key) : key], ancestors),
  ]);
  const output = Array.isArray(value)
    ? entries.map(([, child]) => child)
    : Object.fromEntries(entries);
  if (
    Array.isArray(value) &&
    (entries.length !== value.length || entries.some(([key], index) => key !== String(index)))
  )
    throw wireError(path, 'sparse array');
  ancestors.delete(value);
  return output;
}

/**
 * Build cached structural validators over one schema.
 * Domain validation beyond structure stays in the engine. The published
 * contract is documented in `codec.d.mts`.
 */
export function createWireCodec(source) {
  const schema = converterSchema(source);
  const structural = structuralSchema(schema);
  // A branch validator still resolves recursive '#' references to the original
  // document root, not to the branch being tested.
  let rootKey = 'codecRoot';
  while (Object.hasOwn(structural.$defs ?? {}, rootKey)) rootKey += '_';
  function rebase(node) {
    if (typeof node === 'boolean') return node;
    const mapped = mapChildren(node, rebase);
    if (mapped.$ref === '#') mapped.$ref = `#/$defs/${rootKey}`;
    return mapped;
  }
  const { $defs: definitions, ...rootShape } = rebase(structural);
  const branchDefinitions = { ...definitions, [rootKey]: rootShape };
  const validators = new WeakMap();
  function validatorFor(node) {
    if (typeof node === 'boolean') return node ? z.any() : z.never();
    if (!validators.has(node))
      validators.set(
        node,
        z.fromJSONSchema({
          ...rebase(structuralSchema(node)),
          $defs: branchDefinitions,
        })
      );
    return validators.get(node);
  }
  const rootValidator = z.fromJSONSchema(structural);
  /** Whether `value` carries every tag constant `branch` declares (and it declares one). */
  function carriesTag(branch, value) {
    if (typeof branch === 'boolean' || !value || typeof value !== 'object') return false;
    const resolved = branch.$ref ? { ...schemaAt(schema, branch.$ref), ...branch } : branch;
    const tags = Object.entries(resolved.properties ?? {}).filter(
      ([, property]) => property && Object.hasOwn(property, 'const')
    );
    return tags.length > 0 && tags.every(([key, property]) => value[key] === property.const);
  }
  function walk(node, value, path) {
    if (typeof node === 'boolean') return value;
    if (node.$ref) {
      return walk(schemaAt(schema, node.$ref), value, path);
    }
    if (value === null) return value;
    for (const keyword of ['oneOf', 'anyOf']) {
      if (!node[keyword]) continue;
      const matches = [];
      // Failures of the branches whose tag constants the value carries.
      const tagged = [];
      for (const branch of node[keyword]) {
        try {
          const converted = walk(branch, value, path);
          const check = validatorFor(branch).safeParse(converted);
          if (check.success) matches.push(converted);
          else if (carriesTag(branch, value))
            tagged.push(
              new z.ZodError(
                check.error.issues.map((issue) => ({
                  ...issue,
                  path: [...path, ...issue.path],
                }))
              )
            );
        } catch (error) {
          if (!(error instanceof z.ZodError || error instanceof TypeError)) throw error;
          if (carriesTag(branch, value)) tagged.push(error);
        }
      }
      // A tagged value failing only its own branch reports that branch's issues.
      if (!matches.length && tagged.length === 1) throw tagged[0];
      if (!matches.length || (keyword === 'oneOf' && matches.length !== 1))
        throw wireError(path, `no unambiguous ${keyword} wire representation`);
      value = matches[0];
    }
    if (node.allOf) for (const branch of node.allOf) value = walk(branch, value, path);
    if (Array.isArray(value))
      return value.map((item, i) =>
        walk(node.prefixItems?.[i] ?? node.items ?? true, item, [...path, i])
      );
    if (value && typeof value === 'object') {
      return Object.fromEntries(
        Object.entries(value).map(([key, item]) => [
          key,
          walk(node.properties?.[key] ?? node.additionalProperties ?? true, item, [...path, key]),
        ])
      );
    }
    return value;
  }
  function normalize(value) {
    // Check cycles, unsupported host objects and unsafe numbers before schema recursion.
    value = walk(schema, tree(value, numeric), []);
    rootValidator.parse(value);
    return value;
  }
  const validator = z.unknown().transform((value, context) => {
    try {
      return normalize(value);
    } catch (error) {
      if (error instanceof z.ZodError) for (const issue of error.issues) context.addIssue(issue);
      else
        context.addIssue({
          code: 'custom',
          message: String(error),
          path: error instanceof TypeError && Array.isArray(error.path) ? error.path : [],
        });
      return z.NEVER;
    }
  });
  return {
    validator,
    parse: (text) => validator.parse(JSON.parse(text)),
    stringify(value, canonicalize) {
      const text = JSON.stringify(normalize(value));
      return canonicalize ? canonicalize(text) : text;
    },
  };
}
