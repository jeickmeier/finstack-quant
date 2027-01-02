// Private serde-wasm-bindgen adapter. Only the freshly serialized tree enters
// this function. Traverse in JavaScript so numeric arrays cross WASM once.
export function plainMaps(value) {
  if (value === null || typeof value !== 'object') return value;
  if (value instanceof Map) {
    for (const [key, child] of value) {
      if (typeof key !== 'string')
        throw new TypeError('Map key is not a string and cannot be an object key');
      if (child !== null && typeof child === 'object') value.set(key, plainMaps(child));
    }
    // CreateDataProperty preserves even __proto__ as an ordinary own key.
    return Object.fromEntries(value);
  }
  if (Array.isArray(value)) {
    for (let i = 0; i < value.length; i++) {
      if (value[i] !== null && typeof value[i] === 'object') value[i] = plainMaps(value[i]);
    }
  } else {
    for (const key of Object.keys(value)) {
      if (value[key] !== null && typeof value[key] === 'object') value[key] = plainMaps(value[key]);
    }
  }
  return value;
}
