/** Goldens for curve fitting: fits and served curves against R and SciPy. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { curve_fit } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const REFERENCE = load('curve_fit/categorical_fit.json');
const JOINT = load('curve_fit/joint_fit.json');
const SERVING = load('curve_fit/serving_curve.json');
const LADDER = load('curve_fit/sector_ladder.json');
const AS_OF = '2026-12-12';

// The fixture documents SciPy's independent Huber minimum and the 1e-5 bp
// allowance for stopping the iterative fit. Keep this separate from host parity.
for (const style of ['separate', 'support', 'joint', 'constrained']) {
  test(`sector ladder predictions match the SciPy minimum (${style})`, () => {
    const { inputs, expected } = LADDER;
    const model = curve_fit.fit(inputs.specs[style], inputs.data);
    try {
      const actual = model.predict(inputs.probe);
      const reference = expected[style].predictions;
      assert.equal(actual.length, reference.length);
      actual.forEach((value, i) => {
        assert.ok(
          Math.abs(value - reference[i]) <= 1e-5,
          `probe ${i}: ${value} vs ${reference[i]}`
        );
      });
      if (style === 'constrained') {
        const [order, , , premium] = model.getDiagnostics().constraints;
        const binding = order.rows.filter((row) => row.binding).map((row) => row.high_x);
        assert.deepEqual(binding, expected.constrained.active);
        assert.ok(Math.abs(premium.rows[0].multiplier - expected.constrained.premium_mu) <= 1e-5);
      }
    } finally {
      model.free();
    }
  });
}

const referenceSpec = () => ({
  schema: 'finstack_quant.curve_fit_spec/1',
  cohort: { mode: 'pooled', label: 'ALL' },
  response: { column: 'y', transform: 'identity', unit: 'bp' },
  weights: { kind: 'raw', column: 'w' },
  terms: [
    {
      kind: 'spline',
      name: 'base',
      x: 'x',
      basis: 'natural_cubic',
      knots: { kind: 'fixed', values: REFERENCE.inputs.knots },
      scope: 'per_cohort',
      penalties: [{ kind: 'curvature', weight: 'lambda' }],
    },
    {
      kind: 'categorical',
      name: 'ccy',
      column: 'level',
      unseen: 'zero',
      scope: 'per_cohort',
      penalties: [{ kind: 'ridge', weight: 'ridge' }],
    },
  ],
  loss: { kind: 'squared' },
  search: {
    kind: 'fixed',
    values: {
      lambda: { scalar: REFERENCE.inputs.lambda_spline },
      ridge: { scalar: REFERENCE.inputs.lambda_ridge },
    },
  },
  control: {
    tolerance: 1e-10,
    max_iterations: 200,
    min_pivot: 1e-10,
    feasibility_tolerance: 1e-9,
  },
  constraints: [],
});
const floats = (name, values) => ({ name, data: { type: 'float64', values: [...values] } });
const strings = (name, values) => ({ name, data: { type: 'string', values: [...values] } });
const referenceTable = () => ({
  row_count: REFERENCE.inputs.x.length,
  columns: [
    floats('x', REFERENCE.inputs.x),
    floats('y', REFERENCE.inputs.y),
    floats('w', REFERENCE.inputs.weight),
    strings('level', REFERENCE.inputs.level),
  ],
});
const query = (cohort, x, level) => ({
  cohort,
  x,
  levels: level === undefined ? {} : { ccy: level },
});
const withinRelative = (ours, reference, relative, what) => {
  const size = Math.max(...reference.map(Math.abs));
  assert.equal(ours.length, reference.length, what);
  ours.forEach((value, index) => {
    assert.ok(Math.abs(value - reference[index]) <= relative * size, `${what} ${index}`);
  });
};
/** A two-cohort fit of the reference rows, all of them in cohort `A`. */
const byRating = (unseen = 'zero') => {
  const spec = referenceSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.terms[1].unseen = unseen;
  const table = referenceTable();
  table.columns.push(
    strings(
      'rating',
      REFERENCE.inputs.x.map(() => 'A')
    )
  );
  return curve_fit.fit(spec, table);
};
const publishByRating = (unseen) => {
  const model = byRating(unseen);
  try {
    return model.publish(AS_OF);
  } finally {
    model.free();
  }
};

test('a fit equals the independent reference, from an object and from JSON text', () => {
  const scale = Math.max(...REFERENCE.expected.fitted.map(Math.abs));
  const tolerance = REFERENCE.tolerance.relative * scale;
  const fromObjects = curve_fit.fit(referenceSpec(), referenceTable());
  const fromText = curve_fit.fit(JSON.stringify(referenceSpec()), JSON.stringify(referenceTable()));
  try {
    assert.ok(fromObjects instanceof curve_fit.FittedModel);
    const predicted = fromObjects.predict(referenceTable());
    assert.ok(predicted instanceof Float64Array);
    assert.equal(predicted.length, REFERENCE.expected.fitted.length);
    predicted.forEach((value, index) => {
      assert.ok(Math.abs(value - REFERENCE.expected.fitted[index]) <= tolerance, `row ${index}`);
    });
    assert.deepEqual(fromText.predict(JSON.stringify(referenceTable())), predicted);
    // predict needs neither the response nor the weights.
    const rows = referenceTable();
    rows.columns = rows.columns.filter((column) => ['x', 'level'].includes(column.name));
    assert.deepEqual(fromObjects.predict(rows), predicted);
  } finally {
    fromObjects.free();
    fromText.free();
  }
});

test('a joint fit equals the reference and counts its shared term once', () => {
  const { inputs, expected } = JOINT;
  const spec = referenceSpec();
  spec.cohort = { mode: 'joint', column: 'rating', levels: inputs.cohorts };
  spec.terms[0].knots.values = inputs.knots;
  Object.assign(spec.terms[1], { scope: 'shared', unseen: 'error' });
  spec.search.values = {
    lambda: { per_cohort: inputs.lambda_spline },
    ridge: { scalar: inputs.lambda_ridge },
  };
  Object.assign(spec.control, {
    tolerance: inputs.tolerance,
    max_iterations: inputs.max_iterations,
  });
  const table = (response) => ({
    row_count: inputs.x.length,
    columns: [
      strings('rating', inputs.cohort),
      floats('x', inputs.x),
      floats('y', response),
      floats('w', inputs.weight),
      strings('level', inputs.level),
    ],
  });
  const relative = JOINT.tolerance.relative;
  const size = Math.max(...expected.fitted.map(Math.abs));
  const model = curve_fit.fit(spec, table(inputs.y));
  try {
    withinRelative(model.predict(table(inputs.y)), expected.fitted, relative, 'joint predictions');

    // The degrees of freedom are split: each cohort's own, and the shared
    // term's once, beside them.
    const diagnostics = model.getDiagnostics();
    const edf = expected.degrees_of_freedom;
    for (const cohort of diagnostics.cohorts) {
      assert.deepEqual(cohort.outcome, { status: 'converged' });
      withinRelative([cohort.degrees_of_freedom], [edf[cohort.cohort]], relative, cohort.cohort);
    }
    withinRelative([diagnostics.shared_degrees_of_freedom], [edf.shared], relative, 'shared');

    // Every cohort publishes the one set of effects, and the curve carries
    // the shared number through its stored form.
    const curve = model.publish(AS_OF);
    try {
      const [first, second] = curve.cohorts.map((cohort) => cohort.curve.effects);
      assert.deepEqual(first, second);
      assert.deepEqual(
        first.map((effect) => effect.level),
        expected.levels
      );
      first.forEach((effect, index) => {
        assert.ok(
          Math.abs(effect.value - expected.effects[index]) <= relative * size,
          effect.level
        );
      });
      assert.equal(curve.sharedDegreesOfFreedom, diagnostics.shared_degrees_of_freedom);
      const stored = curve_fit.PublishedCurve.fromJson(curve.toJson());
      try {
        assert.equal(stored.sharedDegreesOfFreedom, curve.sharedDegreesOfFreedom);
      } finally {
        stored.free();
      }
    } finally {
      curve.free();
    }
  } finally {
    model.free();
  }
});

test('value equals predict past the range on both sides, for an object and for text', () => {
  const model = curve_fit.fit(referenceSpec(), referenceTable());
  const curve = model.publish(AS_OF);
  try {
    assert.ok(curve instanceof curve_fit.PublishedCurve);
    // SciPy CubicSpline with natural boundaries on the independently fitted
    // R nodes from serving_curve.json. Hold the end nodes flat beyond support.
    // Columns are x, EUR, GBP, USD and the base curve for unobserved JPY.
    const reference = [
      [-1.07239051025, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.903721466395, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.735052422541, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.566383378686, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.397714334831, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.229045290977, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.060376247122, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.108292796733, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.276961840588, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.445630884442, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.614299928297, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.782968972152, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.951638016006, 64.32973536699, 77.069764472307, 69.206012208982, 68.936183434602],
      [1.120307059861, 64.909535824934, 77.649564930252, 69.785812666926, 69.515983892546],
      [1.288976103716, 65.487542284318, 78.227571389636, 70.36381912631, 70.09399035193],
      [1.45764514757, 66.061263185981, 78.801292291299, 70.937540027974, 70.667711253594],
      [1.626314191425, 66.628197143429, 79.368226248747, 71.504473985422, 71.234645211042],
      [1.79498323528, 67.185842770167, 79.925871875485, 72.06211961216, 71.79229083778],
      [1.963652279134, 67.731698679701, 80.471727785018, 72.607975521693, 72.338146747313],
      [2.132321322989, 68.263263485534, 81.003292590852, 73.139540327527, 72.869711553147],
      [2.300990366844, 68.778035801174, 81.518064906492, 73.654312643166, 73.384483868786],
      [2.469659410698, 69.273514240125, 82.013543345442, 74.149791082117, 73.879962307737],
      [2.638328454553, 69.747197415892, 82.48722652121, 74.623474257884, 74.353645483504],
      [2.806997498408, 70.196583941981, 82.936613047298, 75.072860783973, 74.803032009593],
      [2.975666542263, 70.619172431897, 83.359201537214, 75.495449273889, 75.225620499509],
      [3.144335586117, 71.012986563622, 83.75301566894, 75.889263405615, 75.619434631235],
      [3.313004629972, 71.379304574585, 84.119333679903, 76.255581416578, 75.985752642198],
      [3.481673673827, 71.720650035674, 84.460679140991, 76.596926877666, 76.327098103286],
      [3.650342717681, 72.039549033737, 84.779578139055, 76.915825875729, 76.645997101349],
      [3.819011761536, 72.338527655624, 85.078556760942, 77.214804497617, 76.944975723237],
      [3.987680805391, 72.620111988185, 85.360141093502, 77.496388830177, 77.226560055797],
      [4.156349849245, 72.886828118267, 85.626857223585, 77.76310496026, 77.49327618588],
      [4.3250188931, 73.141202132721, 85.881231238039, 78.017478974713, 77.747650200333],
      [4.493687936955, 73.385760118395, 86.125789223713, 78.262036960388, 77.992208186008],
      [4.662356980809, 73.623028162139, 86.363057267457, 78.499305004132, 78.229476229752],
      [4.831026024664, 73.855532350802, 86.59556145612, 78.731809192794, 78.461980418414],
      [4.999695068519, 74.085798771232, 86.82582787655, 78.962075613225, 78.692246838845],
      [5.168364112373, 74.315933137321, 87.055962242638, 79.192209979313, 78.922381204933],
      [5.337033156228, 74.546350526577, 87.286379631894, 79.422627368569, 79.152798594189],
      [5.505702200083, 74.777041058862, 87.517070164179, 79.653317900854, 79.383489126474],
      [5.674371243938, 75.007994854034, 87.748023959351, 79.884271696026, 79.614442921646],
      [5.843040287792, 75.239202031951, 87.979231137268, 80.115478873943, 79.845650099563],
      [6.011709331647, 75.470652712471, 88.210681817789, 80.346929554464, 80.077100780084],
      [6.180378375502, 75.702337015453, 88.442366120771, 80.578613857446, 80.308785083066],
      [6.349047419356, 75.934245060755, 88.674274166073, 80.810521902748, 80.540693128368],
      [6.517716463211, 76.166366968235, 88.906396073553, 81.042643810228, 80.772815035848],
      [6.686385507066, 76.398692857752, 89.13872196307, 81.274969699744, 81.005140925364],
      [6.85505455092, 76.631212849163, 89.371241954481, 81.507489691155, 81.237660916775],
      [7.023723594775, 76.863917062327, 89.603946167644, 81.740193904319, 81.470365129939],
      [7.19239263863, 77.096795617102, 89.836824722419, 81.973072459094, 81.703243684714],
      [7.361061682484, 77.329838633346, 90.069867738663, 82.206115475338, 81.936286700958],
      [7.529730726339, 77.563036230917, 90.303065336235, 82.439313072909, 82.16948429853],
      [7.698399770194, 77.796378529674, 90.536407634992, 82.672655371667, 82.402826597287],
      [7.867068814048, 78.029855649475, 90.769884754793, 82.906132491468, 82.636303717088],
      [8.035737857903, 78.263457710179, 91.003486815496, 83.139734552171, 82.869905777791],
      [8.204406901758, 78.497174831642, 91.23720393696, 83.373451673635, 83.103622899255],
      [8.373075945613, 78.730997133725, 91.471026239042, 83.607273975717, 83.337445201337],
      [8.541744989467, 78.964914736284, 91.704943841602, 83.841191578276, 83.571362803896],
      [8.710414033322, 79.198917759178, 91.938946864496, 84.075194601171, 83.805365826791],
      [8.879083077177, 79.432996322266, 92.173025427583, 84.309273164258, 84.039444389878],
      [9.047752121031, 79.667140545405, 92.407169650722, 84.543417387397, 84.273588613017],
      [9.216421164886, 79.901340548454, 92.641369653771, 84.777617390446, 84.507788616066],
      [9.385090208741, 80.13558645127, 92.875615556588, 85.011863293263, 84.742034518883],
      [9.553759252595, 80.369868373714, 93.109897479031, 85.246145215706, 84.976316441326],
      [9.72242829645, 80.604176435641, 93.344205540959, 85.480453277633, 85.210624503253],
      [9.891097340305, 80.838500756911, 93.578529862229, 85.714777598904, 85.444948824524],
      [10.059766384159, 81.072831530644, 93.812860635962, 85.949108372636, 85.679279598256],
      [10.228435428014, 81.307162747599, 94.047191852916, 86.183439589591, 85.913610815211],
      [10.397104471869, 81.541493964553, 94.281523069871, 86.417770806546, 86.147942032166],
      [10.565773515723, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [10.734442559578, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [10.903111603433, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.071780647288, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.240449691142, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.409118734997, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.577787778852, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.746456822706, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.915125866561, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [12.083794910416, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [12.25246395427, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [12.421132998125, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [0.927609489750007, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [10.421132998125051, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
    ];
    const grid = reference.map(([x]) => x);
    const tolerance = SERVING.tolerance.fit_relative;
    for (const [level, column] of [
      ['EUR', 1],
      ['GBP', 2],
      ['USD', 3],
      ['JPY', 4],
    ]) {
      const expected = reference.map((row) => row[column]);
      const predicted = model.predict({
        row_count: grid.length,
        columns: [
          floats('x', grid),
          strings(
            'level',
            grid.map(() => level)
          ),
        ],
      });
      const served = grid.map((x) => curve.value(query('ALL', x, level)));
      withinRelative(predicted, expected, tolerance, level);
      withinRelative(served, expected, tolerance, level);
      // Published interpolation and the evaluator must also agree more
      // tightly than the external fit tolerance permits.
      withinRelative(served, Array.from(predicted), 1e-13, level);
      assert.deepEqual(
        grid.map((x) => curve.value(JSON.stringify(query('ALL', x, level)))),
        served
      );
    }
    // The first and last R nodes anchor the tails even far beyond support.
    withinRelative(
      [curve.value(query('ALL', -49.07239051024999)), curve.value(query('ALL', 60.42113299812505))],
      [68.8535637352695, 86.18132476601281],
      tolerance,
      'flat tails'
    );
    // Flat extrapolation holds the endpoint exactly.
    assert.equal(
      curve.value(query('ALL', -49.07239051024999)),
      curve.value(query('ALL', SERVING.expected.x_min))
    );
    assert.equal(
      curve.value(query('ALL', 60.42113299812505)),
      curve.value(query('ALL', SERVING.expected.x_max))
    );
  } finally {
    curve.free();
    model.free();
  }
});

test('value equals an independent interpolation of the reference fit', () => {
  for (const key of ['x', 'y', 'weight', 'level', 'knots', 'lambda_spline', 'lambda_ridge']) {
    assert.deepEqual(SERVING.inputs[key], REFERENCE.inputs[key], key);
  }
  const model = curve_fit.fit(referenceSpec(), referenceTable());
  const curve = model.publish(AS_OF);
  try {
    const relative = SERVING.tolerance.fit_relative;
    const { query_x: queryX } = SERVING.inputs;
    withinRelative(
      queryX.map((x) => curve.value(query('ALL', x))),
      SERVING.expected.base_values,
      relative,
      'base'
    );
    for (const level of SERVING.expected.levels) {
      withinRelative(
        queryX.map((x) => curve.value(query('ALL', x, level))),
        SERVING.expected.level_values[level],
        relative,
        level
      );
    }
    const [{ curve: stored }] = curve.cohorts;
    assert.deepEqual(
      stored.nodes.map((node) => node.x),
      SERVING.expected.node_x
    );
    assert.equal(stored.x_min, SERVING.expected.x_min);
    assert.equal(stored.x_max, SERVING.expected.x_max);
    withinRelative(
      stored.nodes.map((node) => node.value),
      SERVING.expected.node_values,
      relative,
      'node'
    );
  } finally {
    curve.free();
    model.free();
  }
});

test('the table views match the independent nodes and currency effects', () => {
  const curve = publishByRating();
  try {
    const { expected, tolerance } = SERVING;
    const rows = curve.getCurveRows();
    assert.equal(rows.row_count, expected.node_x.length);
    assert.deepEqual(
      rows.columns.map((column) => [column.name, column.data.type]),
      [
        ['cohort', 'string'],
        ['x', 'float64'],
        ['value', 'float64'],
      ]
    );
    assert.deepEqual(
      rows.columns[0].data.values,
      expected.node_x.map(() => 'A')
    );
    assert.deepEqual(rows.columns[1].data.values, expected.node_x);
    withinRelative(
      rows.columns[2].data.values,
      expected.node_values,
      tolerance.fit_relative,
      'nodes'
    );

    const effects = curve.getEffectRows();
    assert.equal(effects.row_count, expected.levels.length);
    assert.deepEqual(
      effects.columns.map((column) => column.name),
      ['cohort', 'term', 'level', 'value', 'unit']
    );
    assert.deepEqual(effects.columns[0].data.values, ['A', 'A', 'A']);
    assert.deepEqual(effects.columns[1].data.values, ['ccy', 'ccy', 'ccy']);
    assert.deepEqual(effects.columns[2].data.values, expected.levels);
    withinRelative(
      effects.columns[3].data.values,
      expected.effects,
      tolerance.fit_relative,
      'effects'
    );
    assert.deepEqual(effects.columns[4].data.values, ['bp', 'bp', 'bp']);

    // Export preserves each fitted value exactly across the two views.
    const [{ curve: stored }] = curve.cohorts;
    assert.deepEqual(
      rows.columns[2].data.values,
      stored.nodes.map((node) => node.value)
    );
    assert.deepEqual(
      effects.columns[3].data.values,
      stored.effects.map((effect) => effect.value)
    );
  } finally {
    curve.free();
  }
});
