import { z } from 'zod';
import { converterSchema, mapChildren, schemaAt } from './schema.mjs';

function structuralSchema(schema, features) {
  if (typeof schema === 'boolean') return schema;
  for (const key of ['not', 'contains', 'patternProperties']) {
    if (Object.hasOwn(schema, key)) throw new Error(`Unsupported codec constraint: ${key}`);
  }
  if (Object.hasOwn(schema, 'propertyNames')) {
    // The pinned Zod converter checks the name pattern on every raw key
    // before applying the map's value schema. Keep other shapes closed.
    const names = schema.propertyNames;
    if (
      schema.type !== 'object' ||
      names?.type !== 'string' ||
      typeof names.pattern !== 'string' ||
      Object.keys(names).some((key) => key !== 'type' && key !== 'pattern') ||
      schema.additionalProperties?.type !== 'string' ||
      Object.keys(schema.additionalProperties).length !== 1 ||
      Object.keys(schema).some(
        (key) => !['type', 'description', 'propertyNames', 'additionalProperties'].includes(key)
      )
    ) {
      throw new Error('Unsupported codec constraint: propertyNames');
    }
    features.mapKeys = true;
  }
  return mapChildren(schema, (child) => structuralSchema(child, features));
}

// Zod strips __proto__ before a catchall runs. Apply the compiled value
// validator to that raw entry *inside* each map, so anyOf and oneOf select
// branches using every value. Keep Zod's key guards, references and checks.
function guardMapValues(root) {
  const cache = new WeakMap();
  function visit(schema) {
    if (cache.has(schema)) return cache.get(schema);
    const def = { ...schema.def };
    const children = ['innerType', 'element', 'rest', 'left', 'right', 'in', 'out', 'catchall'];
    for (const key of children) if (def[key]) def[key] = visit(def[key]);
    if (def.type === 'lazy') def.getter = () => visit(schema.def.getter());
    if (def.type === 'tuple') def.items = def.items.map(visit);
    if (def.type === 'union') def.options = def.options.map(visit);
    if (def.type === 'object')
      def.shape = Object.fromEntries(
        Object.entries(def.shape).map(([key, child]) => [key, visit(child)])
      );
    let result = schema.clone(def);
    const declared = def.type === 'object' && Object.hasOwn(def.shape, '__proto__');
    const entry = declared ? def.shape.__proto__ : def.catchall;
    if (declared || (entry && !['never', 'unknown', 'any'].includes(entry.type))) {
      result = z.preprocess((value, context) => {
        if (value && typeof value === 'object' && !Array.isArray(value)) {
          const present = Object.hasOwn(value, '__proto__');
          if (!present && !declared) return value;
          const parsed = entry.safeParse(present ? value.__proto__ : undefined);
          if (!parsed.success)
            for (const issue of parsed.error.issues)
              context.addIssue({ ...issue, path: ['__proto__', ...issue.path] });
        }
        return value;
      }, result);
    }
    cache.set(schema, result);
    return result;
  }
  return visit(root);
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
  const features = {};
  const structural = structuralSchema(schema, features);
  const compiled = z.fromJSONSchema(structural);
  const rootValidator = features.mapKeys ? guardMapValues(compiled) : compiled;
  /** Whether `value` carries every tag constant `branch` declares (and it declares one). */
  function carriesTag(branch, value) {
    if (typeof branch === 'boolean' || !value || typeof value !== 'object') return false;
    const resolved = branch.$ref ? { ...schemaAt(schema, branch.$ref), ...branch } : branch;
    const tags = Object.entries(resolved.properties ?? {}).filter(
      ([, property]) => property && Object.hasOwn(property, 'const')
    );
    return tags.length > 0 && tags.every(([key, property]) => value[key] === property.const);
  }
  // The compiled validator already checked each union. On failure, surface the
  // issues for the selected tag without validating branches a second time.
  function diagnostics(issues, node, value, prefix = []) {
    return issues.flatMap((issue) => {
      const path = [...prefix, ...issue.path];
      if (issue.code !== 'invalid_union') return [{ ...issue, path }];
      let shape = node;
      let input = value;
      for (const key of issue.path) {
        if (shape?.$ref) shape = schemaAt(schema, shape.$ref);
        shape = Array.isArray(input)
          ? (shape?.prefixItems?.[key] ?? shape?.items)
          : (shape?.properties?.[key] ?? shape?.additionalProperties);
        input = input?.[key];
      }
      if (shape?.$ref) shape = schemaAt(schema, shape.$ref);
      const branches = shape?.oneOf ?? shape?.anyOf ?? [];
      if (branches.length === issue.errors.length) {
        const tagged = branches.flatMap((branch, i) => (carriesTag(branch, input) ? [i] : []));
        if (tagged.length === 1) {
          const i = tagged[0];
          return diagnostics(issue.errors[i], branches[i], input, path);
        }
      }
      return [{ ...issue, path, message: wireError(path, issue.message).message }];
    });
  }
  function normalize(value) {
    const checked = tree(value, numeric);
    const result = rootValidator.safeParse(checked);
    if (!result.success) throw new z.ZodError(diagnostics(result.error.issues, schema, checked));
    return checked;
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
