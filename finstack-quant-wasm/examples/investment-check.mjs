import assert from 'node:assert/strict';

// Match all fields including missing estimates, reasons and discrete dates.
export function check(actual, expected, path) {
  if (Array.isArray(expected)) {
    assert.ok(Array.isArray(actual), path);
    assert.equal(actual.length, expected.length, path);
    expected.forEach((item, i) => check(actual[i], item, `${path}[${i}]`));
  } else if (expected !== null && typeof expected === 'object') {
    assert.ok(actual !== null && typeof actual === 'object' && !Array.isArray(actual), path);
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), path);
    for (const [name, item] of Object.entries(expected)) {
      check(actual[name], item, `${path}.${name}`);
    }
  } else if (
    typeof expected === 'number' &&
    (!Number.isInteger(expected) || !Number.isInteger(actual))
  ) {
    // A 12-digit schema example can round a continuous coefficient to an
    // integer. Compare two integers exactly, including dates and iterations.
    assert.ok(
      Number.isFinite(actual) && Math.abs(actual - expected) <= 1e-10 + 1e-8 * Math.abs(expected),
      `${path} expected ${expected}, got ${actual}`
    );
  } else {
    assert.equal(actual, expected, path);
  }
}
