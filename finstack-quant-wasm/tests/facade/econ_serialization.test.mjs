import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

// AccuracyFit embeds ForecastEvaluation without adding any maps. Both use
// evaluation/forecast.rs index_models before forming cohorts and scores.
const forecastMaps = {
  pointers: [
    '#/$defs/ForecastCohort/properties/crossings',
    '#/$defs/ForecastCohort/properties/intervals',
    '#/$defs/ForecastCohort/properties/quantiles',
    '#/$defs/ForecastSummary/properties/scores',
  ],
};

// The national table constructors and catalogue loader leave scenario shocks unset.
// The IO and workflow cases check both fields are null.
const baselineMaps = {
  pointers: [
    '#/$defs/IoSpec/properties/fixed_output_change',
    '#/$defs/IoSpec/properties/named_demand_shock',
  ],
};

// Output schemas whose open-map fields have been audited for `__proto__` safety.
// Keys are exact schema filenames; values list every permitted open-map JSON Pointer.
const OPEN_MAP_ALLOWLIST = new Map([
  ['dataset_fit.schema.json', baselineMaps],
  // These result paths use keyed_result. Archives include the original release columns.
  ['generator_batch_fit.schema.json', { pointers: ['#/$defs/GeneratorFit/properties/truth'] }],
  ['generator_fit.schema.json', { pointers: ['#/properties/truth'] }],
  [
    'study_archive_fit.schema.json',
    {
      pointers: [
        '#/$defs/GeneratorFit/properties/truth',
        '#/$defs/PreparationSpec/properties/columns',
      ],
    },
  ],
  [
    'dsge_var_fit.schema.json',
    {
      // dsge_var uses keyed_result for arbitrary calibration labels on each prior point.
      pointers: ['#/$defs/DsgeVarPoint/properties/parameters'],
    },
  ],
  ['io_read_fit.schema.json', baselineMaps],
  ['balance_fit.schema.json', baselineMaps],
  [
    'event_evaluation.schema.json',
    {
      pointers: ['#/properties/grades', '#/properties/segments', '#/properties/vintages'],
      // Protected by keyed_result (JSON.parse) in finstack-quant-wasm/src/api/econ/evaluation.rs:11-14,177.
    },
  ],
  [
    'joint_metric_test.schema.json',
    {
      pointers: ['#/$defs/JointMetricSpec/properties/null_values'],
      // Protected by keyed_result (JSON.parse) in finstack-quant-wasm/src/api/econ/research.rs:75.
    },
  ],
  ['forecast_evaluation.schema.json', forecastMaps],
  ['accuracy_fit.schema.json', forecastMaps],
  [
    'ardl_simulation.schema.json',
    {
      pointers: ['#/$defs/PredictiveDistribution/properties/failures'],
      // Serialized via to_js_value; keys are internal error strings ("nonfinite simulated
      // target" or e.to_string()) in finstack-quant/econ/src/forecast/simulation.rs:342-345.
    },
  ],
]);

function inspectSchema(rootSchema, name) {
  const openMaps = [];
  const visit = (node, pointer) => {
    if (!node || typeof node !== 'object') return;
    if (Array.isArray(node)) {
      node.forEach((item, index) => visit(item, `${pointer}/${index}`));
      return;
    }
    const types = Array.isArray(node.type) ? node.type : [node.type];
    const isObject =
      types.includes('object') ||
      Object.hasOwn(node, 'properties') ||
      Object.hasOwn(node, 'patternProperties') ||
      Object.hasOwn(node, 'additionalProperties');
    if (isObject) {
      assert.ok(!Object.hasOwn(node.properties ?? {}, '__proto__'), `${name} at ${pointer}`);
      if (node.additionalProperties !== false) {
        openMaps.push(pointer);
      }
    }
    if (node.$ref) {
      assert.ok(node.$ref.startsWith('#/'), `${name} needs a bundled schema`);
    }
    for (const mapKey of ['properties', 'patternProperties', '$defs', 'definitions']) {
      const child = node[mapKey];
      if (child && typeof child === 'object' && !Array.isArray(child)) {
        for (const [key, value] of Object.entries(child)) {
          visit(value, `${pointer}/${mapKey}/${key}`);
        }
      }
    }
    if (
      node.additionalProperties &&
      typeof node.additionalProperties === 'object' &&
      !Array.isArray(node.additionalProperties)
    ) {
      visit(node.additionalProperties, `${pointer}/additionalProperties`);
    }
    for (const key of ['items', 'not', 'if', 'then', 'else']) {
      if (node[key] && typeof node[key] === 'object') {
        visit(node[key], `${pointer}/${key}`);
      }
    }
    for (const key of ['prefixItems', 'anyOf', 'oneOf', 'allOf']) {
      if (Array.isArray(node[key])) {
        visit(node[key], `${pointer}/${key}`);
      }
    }
  };
  visit(rootSchema, '#');
  return openMaps.sort();
}

test('Econ output schemas contain only closed records except the audited map fields', () => {
  const outputs = econ.schema.index().artifacts.filter((entry) => entry.kind === 'output');
  assert.ok(outputs.length > 0);
  const seenOpen = new Map();
  for (const entry of outputs) {
    const name = entry.path.split('/').pop();
    const openMaps = inspectSchema(econ.schema.get(name), name);
    if (openMaps.length > 0) {
      const allowed = OPEN_MAP_ALLOWLIST.get(name);
      assert.ok(
        allowed,
        `Unlisted open-map output schema ${name}: ${openMaps.join(', ')} (use keyed_result or audit and allowlist)`
      );
      assert.deepEqual(
        openMaps,
        [...allowed.pointers].sort(),
        `${name} open-map pointers drifted from allowlist`
      );
      seenOpen.set(name, openMaps);
    }
  }
  assert.deepEqual(
    [...seenOpen.keys()].sort(),
    [...OPEN_MAP_ALLOWLIST.keys()].sort(),
    'allowlist must match the live open-map output schemas exactly'
  );
});

const fitSchemas = {
  studyArchive: ['study_archive_spec', 'study_archive_fit'],
  boundedRegression: ['bounded_regression_spec', 'bounded_regression_fit'],
  citations: ['citation_spec', 'citation_fit'],
  dataset: ['dataset_spec', 'dataset_fit'],
  exhibit: ['exhibit_spec', 'exhibit_fit'],
  expectation: ['expectation_spec', 'expectation_fit'],
  generateBatch: ['generator_batch_spec', 'generator_batch_fit'],
  generateSample: ['generator_spec', 'generator_fit'],
  matrixDiagnostics: ['matrix_diagnostics_spec', 'matrix_diagnostics_fit'],
  prepareSample: ['preparation_spec', 'preparation_fit'],
  restoreSample: ['restoration_spec', 'restoration_fit'],
  report: ['report_spec', 'report_fit'],
  steadyState: ['model_spec', 'steady_state_fit'],
  solvePolicy: ['policy_spec', 'policy_fit'],
  dynamics: ['dynamics_spec', 'dynamics_fit'],
  recoverability: ['recovery_spec', 'recovery_fit'],
  perturbation: ['perturbation_spec', 'perturbation_fit'],
  recursiveUtility: ['utility_spec', 'utility_fit'],
  transitionPath: ['transition_spec', 'transition_fit'],
  constrainedMinimum: ['minimum_spec', 'minimum_fit'],
  sovereignDefault: ['default_spec', 'default_fit'],
  collocation: ['collocation_spec', 'collocation_fit'],
  estimateModel: ['estimation_spec', 'estimation_fit'],
  matchModel: ['match_spec', 'match_fit'],
  dsgeVar: ['dsge_var_spec', 'dsge_var_fit'],
  particleFilter: ['particle_spec', 'particle_fit'],
  household: ['household_spec', 'household_fit'],
  cohorts: ['cohort_spec', 'cohort_fit'],
  continuousEconomy: ['continuous_spec', 'continuous_fit'],
  information: ['information_spec', 'information_fit'],
  counterfactual: ['counterfactual_spec', 'counterfactual_fit'],
  smcSquared: ['particle_spec', 'particle_fit'],
  temperedSmc: ['particle_spec', 'particle_fit'],
  aggregateLaw: ['aggregate_law_spec', 'aggregate_law_fit'],
  realize: ['realization_spec', 'realization_fit'],
  hank: ['hank_spec', 'hank_fit'],
  householdChoices: ['household_choice_spec', 'household_choice_fit'],
};

for (const [name, [input, output]] of Object.entries(fitSchemas)) {
  test(`Econ ${name} consumes a closed specification and produces a serializable fit`, () => {
    const spec = econ.schema.get(`${input}.schema.json`).examples[0];
    const fit = econ[name](spec);
    const schema = `${output}.schema.json`;
    assert.deepEqual(econ.schema.validate(schema, fit).has_errors, false);
    assert.deepEqual(econ.schema.validate(schema, JSON.stringify(fit)).has_errors, false);
    assert.throws(() => econ[name]({ ...spec, ['__proto__']: 1 }), { kind: 'validation' });
    assert.throws(() => econ[name](JSON.stringify(spec)), { kind: 'invalid_type' });
  });
}

test('Econ archives keep inherited property names as release labels', () => {
  const data = {
    rows: [{ id: 'first', entity: 'a', period: 1, period_end: 1, available: 1 }],
    columns: { ['__proto__']: { unit: 'USD', values: { float: [2] } } },
    peers: ['a'],
    as_of: 1,
    data_cutoff: 1,
    origin: 1,
    frequency: 12,
  };
  const { bytes } = econ.studyArchive({
    pack: { name: 'releases', entries: [{ key: 'quoted', input: { data } }] },
  });
  const { records } = econ.studyArchive({ read: { bytes, keys: ['quoted'] } });
  const { columns } = records[0].entry.input.data;
  assert.equal(Object.getPrototypeOf(columns), Object.prototype);
  assert.equal(Object.hasOwn(columns, '__proto__'), true);
  assert.deepEqual(columns['__proto__'].values, { float: [2] });
  assert.deepEqual(records[0].result.data.matrix, [[2]]);
});

test('Econ DSGE-VAR retains inherited property names in nested calibration maps', () => {
  const spec = econ.schema.get('dsge_var_spec.schema.json').examples[0];
  for (const name of ['__proto__', 'constructor', 'toString']) {
    spec.model.parameters[0].name = name;
    spec.model.equations[0].residual[2] = { parameter: name };
    spec.prior[0].parameters = { [name]: 0.8 };
    const { parameters } = econ.dsgeVar(spec).points[0].point;
    assert.equal(Object.getPrototypeOf(parameters), Object.prototype);
    assert.equal(Object.hasOwn(parameters, name), true);
    assert.equal(parameters[name], 0.8);
    assert.deepEqual(JSON.parse(JSON.stringify(parameters)), { [name]: 0.8 });
  }
});

test('Econ keeps numeric and inherited labels on ordinary event group objects', () => {
  const labels = ['__proto__', 'constructor', 'prototype', '42', '0042'];
  const { segments, vintages, grades } = econ.evaluateEvents({
    as_of: '2025-01-31',
    capacity: 1,
    outcome: 'deterioration',
    rows: labels.map((label, index) => ({
      entity: label,
      decision: '2025-01-01',
      maturity: '2025-01-31',
      segment: label,
      vintage: label,
      grade: label,
      probability: (index + 1) / (labels.length + 1),
      policy_flag: false,
      event_date: '2025-01-11',
    })),
  });
  for (const map of [segments, vintages, grades]) {
    assert.equal(Object.getPrototypeOf(map), Object.prototype);
    for (const key of labels) {
      assert.ok(Object.hasOwn(map, key), key);
      assert.ok(Object.prototype.propertyIsEnumerable.call(map, key), key);
      assert.equal(map[key].observed, 1);
    }
    assert.deepEqual(JSON.parse(JSON.stringify(map)), map);
  }
});

test('Econ distinguishes explicit missing data from malformed numeric inputs', () => {
  const spec = econ.schema.get('dynamic_regression_spec.schema.json').examples[0];
  const result = econ.dynamicRegression({ ...spec, y: [1, null, 2] });
  assert.deepEqual(result.predicted, [0, 1, 1.5]);
  assert.equal(result.iterations, null);
  assert.equal(result.train_rows, null);
  for (const invalid of [NaN, Infinity, -Infinity, undefined]) {
    assert.throws(() => econ.dynamicRegression({ ...spec, y: [1, invalid, 2] }), {
      kind: 'invalid_type',
    });
  }
});

test('Forecast accuracy rejects reserved keys before building any score maps', () => {
  const spec = econ.schema.get('accuracy_spec.schema.json').examples[0];
  const model = spec.evaluation.models[0];
  spec.evaluation.models[0] = '__proto__';
  for (const point of spec.evaluation.forecasts) {
    if (point.model === model) point.model = '__proto__';
  }
  spec.nested = [];
  assert.throws(() => econ.forecastAccuracy(spec), /__proto__/);
});
