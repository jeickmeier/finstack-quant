import { rejects, verify } from './econ_empirical.mjs';

// Quarterly decimal deviations. The notation, independent solutions and Julia controls are
// in finstack-quant/econ/tests/golden/julia/structural.md and structural_check.jl.
// Absolute error 1e-10 allows for the small generalized eigenproblems, rank reductions
// and transition solves. The likelihood maximization has separate tolerances below.
const model = {
  variables: [
    { name: 'natural', initial: 0 },
    { name: 'gap', initial: 0 },
    { name: 'inflation', initial: 0 },
    { name: 'rate', initial: 0 },
  ],
  shocks: ['demand', 'policy'],
  parameters: [{ name: 'response', value: 1.5, lower: 1.05, upper: 3 }],
  equations: [
    {
      label: 'process',
      residual: [
        { current: 'natural' },
        { lag: 'natural' },
        { constant: 0.5 },
        'mul',
        'sub',
        { shock: 'demand' },
        { constant: 0.01 },
        'mul',
        'sub',
      ],
    },
    {
      label: 'spending',
      residual: [
        { current: 'gap' },
        { lead: 'gap' },
        'sub',
        { current: 'rate' },
        'add',
        { lead: 'inflation' },
        'sub',
        { current: 'natural' },
        'sub',
      ],
    },
    {
      label: 'pricing',
      residual: [
        { current: 'inflation' },
        { lead: 'inflation' },
        { constant: 0.96 },
        'mul',
        'sub',
        { current: 'gap' },
        { constant: 0.13 },
        'mul',
        'sub',
      ],
    },
    {
      label: 'policy_rule',
      residual: [
        { current: 'rate' },
        { current: 'inflation' },
        { parameter: 'response' },
        'mul',
        'sub',
        { current: 'gap' },
        { constant: 0.25 },
        'mul',
        'sub',
        { shock: 'policy' },
        { constant: 0.0025 },
        'mul',
        'sub',
      ],
    },
  ],
};
const stronger = {
  ...model,
  parameters: [{ name: 'response', value: 2, lower: 1.05, upper: 3 }],
};

function checkRules(econ, method) {
  const fit = econ.solvePolicy({ model, method });
  verify(
    fit,
    {
      status: 'unique',
      stationary: true,
      method,
      transition: [0.5, 0, 0, 0, 0.5, 0, 0, 0, 0.125, 0, 0, 0, 0.3125, 0, 0, 0],
      impact: [
        0.01, 0, 0.01, -0.0017301038062283738, 0.0025, -0.0002249134948096886, 0.00625,
        0.0017301038062283738,
      ],
    },
    method,
    1e-10
  );
  verify(
    econ.solvePolicy({ model: stronger, method }),
    {
      status: 'unique',
      stationary: true,
      method,
      impact: [
        0.01, 0, 0.008888888888888889, -0.0016556291390728477, 0.0022222222222222222,
        -0.00021523178807947023, 0.006666666666666667, 0.0016556291390728477,
      ],
    },
    `${method} stronger rule`,
    1e-10
  );
  return fit;
}

function checkFloor(econ) {
  const floor = {
    model,
    method: 'occ_bin',
    bounds: [{ variable: 'rate', equation: 'policy_rule', lower: -0.005 }],
  };
  const bound = econ.transitionPath({
    ...floor,
    horizon: 6,
    shocks: [{ shock: 'demand', announced: 0, date: 0, value: -1 }],
  });
  verify(
    bound,
    {
      active_dates: [[0]],
      path: [
        [-0.01, -0.01125, -0.0026625, -0.005],
        [-0.005, -0.005, -0.00125, -0.003125],
        [-0.0025, -0.0025, -0.000625, -0.0015625],
        [-0.00125, -0.00125, -0.0003125, -0.00078125],
        [-0.000625, -0.000625, -0.00015625, -0.000390625],
        [-0.0003125, -0.0003125, -0.000078125, -0.0001953125],
      ],
    },
    'binding floor',
    1e-10
  );
  verify(bound.lower_multipliers[0], [0.00180625], 'impact multiplier', 1e-10);
  const path = econ.exhibit({
    title: 'Binding floor',
    source: 'Negative demand shock',
    x_label: 'Date',
    x_unit: 'period',
    variables: ['rate'],
    data: { transition: { fit: bound, units: ['decimal', 'decimal', 'decimal', 'decimal rate'] } },
  });
  verify(
    path.panels[0].series[0],
    {
      variable: 'rate',
      unit: 'decimal rate',
      x: [0, 1, 2, 3, 4, 5],
      y: [-0.005, -0.003125, -0.0015625, -0.00078125, -0.000390625, -0.0001953125],
    },
    'constrained rate',
    1e-10
  );
  const slack = econ.transitionPath({
    ...floor,
    horizon: 3,
    shocks: [{ shock: 'demand', announced: 0, date: 0, value: 1 }],
  });
  verify(
    slack,
    {
      active_dates: [[]],
      path: [
        [0.01, 0.01, 0.0025, 0.00625],
        [0.005, 0.005, 0.00125, 0.003125],
        [0.0025, 0.0025, 0.000625, 0.0015625],
      ],
    },
    'slack floor',
    1e-10
  );
  return bound;
}

function checkMeasurement(econ) {
  const signals = econ.recoverability({
    policy: { model },
    observables: ['natural', 'rate'],
    horizon: 3,
    lags: 1,
    subset_size: 1,
  });
  verify(
    signals,
    {
      recoverable: true,
      impact_rank: 2,
      order: 1,
      a: [0.5],
      d: [0.01, 0, 0.00625, 0.0017301038062283738],
      explained: [
        [1, 1],
        [1, 1],
        [1, 1],
      ],
    },
    'exact measurements',
    1e-10
  );
  const measurement = {
    model,
    observables: [
      { name: 'natural', terms: [{ variable: 'natural', shift: 0, weight: 1 }], error_sd: 0.001 },
      { name: 'rate', terms: [{ variable: 'rate', shift: 0, weight: 1 }], error_sd: 0.001 },
    ],
    data: [
      [0.01, 0.00625],
      [0.005, 0.003125],
      [0.0025, 0.0015625],
    ],
    parameters: [{ name: 'response' }],
  };
  verify(
    econ.estimateModel(measurement),
    {
      identification_rank: 1,
      values: [1.5],
      log_likelihood: 26.277231963729104,
    },
    'stationary measurement density',
    1e-10
  );
  // Independent R joint density and Brent maximization in 2026-12-30-structural.md.
  // The flat likelihood near the maximum identifies the value less precisely than the density.
  const estimated = econ.estimateModel({ ...measurement, method: 'maximum_likelihood' });
  verify(estimated.values, [2.312095222330813], 'estimated response', 1e-4);
  verify(estimated.log_likelihood, 26.33122470617059, 'maximized likelihood', 1e-8);
  return estimated;
}

export function checkMonetary(econ) {
  verify(econ.steadyState(model).levels, [0, 0, 0, 0], 'steady state', 1e-10);
  const fit = checkRules(econ, 'klein');
  checkRules(econ, 'sims');
  checkRules(econ, 'blanchard_kahn');
  const history = econ.dynamics({
    policy: { model },
    horizon: 3,
    innovations: [
      [-1, 0],
      [0, 0],
      [0, 0],
      [0, 0],
      [0, 0],
      [0, 0],
    ],
  });
  verify(
    history.simulation,
    [
      [-0.01, -0.01, -0.0025, -0.00625],
      [-0.005, -0.005, -0.00125, -0.003125],
      [-0.0025, -0.0025, -0.000625, -0.0015625],
      [-0.00125, -0.00125, -0.0003125, -0.00078125],
      [-0.000625, -0.000625, -0.00015625, -0.000390625],
      [-0.0003125, -0.0003125, -0.000078125, -0.0001953125],
    ],
    'unconstrained contraction',
    1e-10
  );
  verify(
    history.shares.slice(16),
    [
      1, 0, 0.9777027226647923, 0.02229727733520779, 0.9938711108668218, 0.006128889133178108,
      0.9448377210868046, 0.05516227891319535,
    ],
    'three-quarter variance shares',
    1e-10
  );

  // Only the impact gap responds to a one-off policy innovation. Cancelling its 1% shortfall
  // requires -5.78 shock units. The remaining five gaps determine the squared loss.
  const intervention = {
    decision: 0,
    vintage: 0,
    dates: [1, 2, 3, 4, 5, 6],
    outcomes: ['gap'],
    instruments: ['surprise'],
    units: ['policy shock units'],
    baseline: history.simulation.map((row) => row[1]),
    source: { policy: { fit, shocks: ['policy'] } },
  };
  const projection = econ.counterfactual(intervention);
  verify(
    projection,
    {
      rank: 1,
      shifts: [-5.78],
      path: [0, -0.005, -0.0025, -0.00125, -0.000625, -0.0003125],
      loss: 0.00003330078125,
    },
    'policy intervention',
    1e-10
  );
  const shifts = econ.exhibit({
    title: 'Impact gap intervention',
    source: 'One-off policy innovation',
    x_label: 'Decision',
    x_unit: 'period',
    data: { policy_shifts: projection },
  });
  verify(
    shifts.panels[0].series[0],
    {
      variable: 'surprise',
      unit: 'policy shock units',
      x: [0],
      y: [-5.78],
    },
    'policy shock',
    1e-10
  );
  rejects('validation', () =>
    econ.counterfactual({ ...intervention, source: { policy: { fit, shocks: ['missing'] } } })
  );
  const floor = checkFloor(econ);
  const estimate = checkMeasurement(econ);
  return {
    impact: fit.impact,
    path: floor.path,
    values: estimate.values,
    likelihood: estimate.log_likelihood,
    shifts: projection.shifts,
  };
}

// Both worker runtimes transfer raw summaries for exact scheduling checks. Exercise a seeded
// stochastic fit as well as deterministic solutions before probing the workspace limit.
export function checkStructuralWorker(econ, memory) {
  const monetary = checkMonetary(econ);
  const spec = econ.schema.get('particle_spec.schema.json').examples[0];
  const particles = econ.particleFilter(spec);
  verify(particles, { posterior: [1], prior_overlap: 1 }, 'single calibration', 1e-12);
  const before = memory.buffer.byteLength;
  rejects(
    'validation',
    () => econ.dynamics({ policy: { model }, horizon: 100_000_000, innovations: [] }),
    /workspace/
  );
  if (memory.buffer.byteLength !== before) throw new Error('Oversized dynamics grew WASM memory');
  return { monetary, particles };
}
