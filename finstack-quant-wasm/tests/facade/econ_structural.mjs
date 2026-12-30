// Fixed controls from finstack-quant/econ/tests/reference, including structural_r.md,
// estimation.md and matching.md. Tolerances are absolute. Small direct systems use
// 1e-11 or tighter. Iterated systems allow for their specified stopping thresholds.
const model = {
  variables: [{ name: 'x', initial: 0 }],
  shocks: ['e'],
  parameters: [
    { name: 'rho', value: 0.8 },
    { name: 'sigma', value: 0.3 },
  ],
  equations: [
    {
      label: 'law',
      residual: [
        { current: 'x' },
        { lag: 'x' },
        { parameter: 'rho' },
        'mul',
        'sub',
        { shock: 'e' },
        { parameter: 'sigma' },
        'mul',
        'sub',
      ],
    },
  ],
};
const particles = {
  models: [{ policy: { model }, prior: 1 }],
  order: 2,
  scale: 1,
  initial: [0],
  observable: 'x',
  observations: [0.2, null, -0.1],
  measurement_std: 0.4,
  particles: 64,
  max_particles: 64,
  replicates: 1,
  resample_fraction: 0.5,
  delayed_acceptance: false,
  temperatures: [1],
  seed: 1729,
};

// R's exact finite-prior calculation in econ/tests/reference/particles.md.
// The first and third measurements carry information. The middle date only advances the state.
const mixture = {
  ...particles,
  models: [
    {
      prior: 0.6,
      policy: {
        model: {
          ...model,
          parameters: [
            { name: 'rho', value: 0.8 },
            { name: 'sigma', value: 0 },
          ],
        },
      },
    },
    {
      prior: 0.4,
      policy: {
        model: {
          ...model,
          parameters: [
            { name: 'rho', value: 0.4 },
            { name: 'sigma', value: 0 },
          ],
        },
      },
    },
  ],
  order: 1,
  initial: [1],
  replicates: 4,
  resample_fraction: 0.1,
};
const mixtureTarget = {
  log_evidence: -0.9598815675922757,
  posterior: [0.15697171347193856, 0.8430282865280614],
  prior_overlap: 0.5569717134719386,
};

export function structuralCases(check) {
  return {
    // The scalar law has persistence 0.8 and shock loading 0.3. Its equilibrium is zero.
    // The same geometric responses and stationary variance govern the pruned linear case.
    steadyState: check(
      'steadyState',
      model,
      { levels: [0], lag: [-0.8], current: [1], lead: [0], innovation: [-0.3] },
      { variables: [] },
      1e-11
    ),
    // The positive root of x² = 4 is 2 and the derivative there is 4.
    'steadyState with a custom technology block': check(
      'steadyState',
      {
        variables: [{ name: 'x', initial: 1, lower: 0 }],
        blocks: [
          {
            name: 'technology',
            equations: [
              {
                label: 'production',
                residual: [{ current: 'x' }, { pow: 2 }, { constant: 4 }, 'sub'],
              },
            ],
          },
        ],
        solver: 'trust_region',
      },
      { levels: [2], current: [4] },
      { variables: [{ name: 'x', initial: 1, lower: 1 }] },
      1e-10
    ),
    solvePolicy: check(
      'solvePolicy',
      { model },
      { transition: [0.8], impact: [0.3], stable: 1, infinite: 1, stationary: true },
      { boundary: -1 },
      1e-11
    ),
    dynamics: check(
      'dynamics',
      { policy: { model }, horizon: 3, innovations: [[1], [0], [0]] },
      { responses: [0.3, 0.24, 0.192], covariance: [0.25] },
      { horizon: 0 },
      1e-11
    ),
    recoverability: check(
      'recoverability',
      { policy: { model }, observables: ['x'], horizon: 3, lags: 1 },
      { recoverable: true, impact_rank: 1 },
      { observables: ['unknown'] },
      1e-11
    ),
    // The MA(1) zero is outside the unit disk. Direct observation of news
    // restores recovery even if x is noisy. See dynamics.md.
    'noiseless news and a second imperfect measurement': check(
      'recoverability',
      {
        policy: {
          model: {
            variables: [
              { name: 'x', initial: 0 },
              { name: 'news', initial: 0 },
            ],
            shocks: ['e'],
            equations: [
              {
                label: 'measured',
                residual: [
                  { current: 'x' },
                  { shock: 'e' },
                  'sub',
                  { constant: 2 },
                  { lag: 'news' },
                  'mul',
                  'sub',
                ],
              },
              { label: 'unobserved', residual: [{ current: 'news' }, { shock: 'e' }, 'sub'] },
            ],
          },
        },
        observables: ['x', 'news'],
        measurement_variance: [1, 0],
        horizon: 3,
        lags: 1,
        subset_size: 1,
      },
      { recoverable: true, impact_rank: 1, explained: [[1], [1], [1]] },
      { measurement_variance: [-1, 0] },
      1e-10
    ),
    perturbation: check(
      'perturbation',
      {
        policy: { model },
        order: 3,
        scale: 1,
        impulse: [1],
        horizon: 3,
        paths: 1,
        seed: 42,
        innovations: [0, 0, 0],
      },
      { mean: [0], covariance: [[0.25]], risk: [0], response: [[0.3], [0.24], [0.192]] },
      { order: 4 },
      1e-11
    ),
    // Constant consumption makes both continuation values and the certainty equivalent one.
    recursiveUtility: check(
      'recursiveUtility',
      {
        discount: 0.98,
        risk_aversion: 2,
        elasticity: 1.5,
        mean_growth: 0,
        growth_volatility: 0,
        persistence: 0,
        news_volatility: 0,
        growth_points: 1,
        volatility: null,
        inflation: 0,
        inflation_loading: 0,
        inflation_growth: 0,
        inflation_news: 0,
        inflation_volatility: 0,
        quadrature: 5,
        periods: 2,
        annualization: 1,
        leverage: 1,
        tolerance: 1e-12,
        max_iterations: 2000,
      },
      { deterministic_value: 1, risky_value: 1, certainty_equivalents: [1], residual: 0 },
      { elasticity: 0 },
      1e-11
    ),
    // A surprise of -2 binds the floor at -1 only on impact. The multiplier absorbs one unit.
    transitionPath: check(
      'transitionPath',
      {
        model: {
          variables: [{ name: 'x', initial: 0 }],
          shocks: ['e'],
          equations: [
            {
              label: 'law',
              residual: [
                { current: 'x' },
                { lag: 'x' },
                { constant: 0.5 },
                'mul',
                'sub',
                { shock: 'e' },
                'sub',
              ],
            },
          ],
        },
        method: 'occ_bin',
        horizon: 3,
        shocks: [{ shock: 'e', date: 0, announced: 0, value: -2 }],
        bounds: [{ variable: 'x', equation: 'law', lower: -1 }],
      },
      { path: [[-1], [-0.5], [-0.25]], lower_multipliers: [[1], [0], [0]], active_dates: [[0]] },
      { horizon: 0 },
      1e-8
    ),
    // A nonnegative decision binds at zero in the quadratic centred at -2.
    constrainedMinimum: check(
      'constrainedMinimum',
      {
        variables: ['x'],
        initial: [1],
        objective: [{ current: 'x' }, { constant: 2 }, 'add', { pow: 2 }, { constant: 0.5 }, 'mul'],
        bounds: [{ variable: 'x', lower: 0 }],
      },
      { levels: [0], objective: 2, lower_multipliers: [2] },
      { bounds: [{ variable: 'x', lower: 1, upper: 0 }] },
      1e-8
    ),
    // One-period riskless redemption at 4% with no exclusion in either debt state.
    sovereignDefault: check(
      'sovereignDefault',
      {
        income: [1],
        transition: [[1]],
        default_output: [0.5],
        debt: [0, 0.1],
        discount: 0.8,
        risk_aversion: 1,
        rate: 0.04,
        maturity: 1,
        coupon: 0,
        recovery: 0,
        reentry: 0.25,
        lender_risk: 0,
        method: 'discrete',
        damping: 1,
        tolerance: 1e-10,
        max_iterations: 300,
      },
      { prices: [[0.9615384615384616, 0.9615384615384616]], default_probability: [[0, 0]] },
      { reentry: -1 },
      1e-10
    ),
    // The quadratic reward has optimal saving equal to half the state. The probe value is 5/14.
    collocation: check(
      'collocation',
      {
        states: ['capital'],
        shocks: ['innovation'],
        control: 'saving',
        bounds: [[-2, 2]],
        control_bounds: [-2, 2],
        reward: [
          { coefficient: 0.75, powers: [2, 0, 0] },
          { coefficient: 1, powers: [1, 1, 0] },
          { coefficient: -1, powers: [0, 2, 0] },
        ],
        transition: [
          [
            { coefficient: 0.5, powers: [1, 0, 0] },
            { coefficient: 0.25, powers: [0, 0, 1] },
          ],
        ],
        discount: 0.5,
        grid: 'tensor',
        orders: [2],
        quadrature: 5,
        tolerance: 1e-9,
        max_iterations: 20,
        probes: [[0.5]],
      },
      { quadrature_variance: 1, probe_values: [0.35714285714285715], probe_policy: [0.25] },
      { orders: [0] },
      1e-9
    ),
    // Independent Gaussian conditioning on three noisy readings, leaving the second date missing.
    estimateModel: check(
      'estimateModel',
      {
        model: {
          variables: [{ name: 'x', initial: 0 }],
          shocks: ['e'],
          parameters: [{ name: 'rho', value: 0.5, lower: -1, upper: 1 }],
          equations: [
            {
              label: 'law',
              residual: [
                { current: 'x' },
                { lag: 'x' },
                { parameter: 'rho' },
                'mul',
                'sub',
                { shock: 'e' },
                'sub',
              ],
            },
          ],
        },
        observables: [
          { name: 'reading', terms: [{ variable: 'x', shift: 0, weight: 1 }], error_sd: 0.1 },
        ],
        data: [[0.2], [null], [-0.1], [0.4]],
        parameters: [{ name: 'rho', prior: 'uniform' }],
        shock_scales: [{ shock: 'e', sd: 0.3 }],
      },
      {
        log_likelihood: -0.7537390281629566,
        innovation_ss: 2.40888956774095,
        smoothed_levels: [
          0.18228196120360468, 0.04563922407209408, -0.0681839010233695, 0.3565908049488315,
        ],
      },
      { shock_scales: [{ shock: 'e', sd: -0.3 }] },
      1e-11
    ),
    // The lag-one impulse pins the one free coefficient at 0.8.
    matchModel: check(
      'matchModel',
      {
        model: {
          variables: [{ name: 'x', initial: 0 }],
          shocks: ['e'],
          parameters: [
            { name: 'rho', value: 0.5 },
            { name: 'sigma', value: 0.3 },
          ],
          equations: [
            {
              label: 'law',
              residual: [
                { current: 'x' },
                { lag: 'x' },
                { parameter: 'rho' },
                'mul',
                'sub',
                { shock: 'e' },
                { parameter: 'sigma' },
                'mul',
                'sub',
              ],
            },
          ],
        },
        parameters: ['rho'],
        targets: [
          { kind: 'impulse', variable: 'x', shock: 'e', horizon: 1, scale: 1, value: 0.24 },
        ],
        weight: [[1]],
      },
      { rank: 1, estimates: [0.8], fitted: [0.24] },
      { weight: [[-1]] },
      1e-8
    ),
    // A scalar Gaussian regression with one finite prior point and one exact restriction.
    dsgeVar: check(
      'dsgeVar',
      {
        model,
        variables: ['x'],
        data: [[0], [0.3], [0.24], [0.192], [0.1536]],
        lags: 1,
        horizons: 2,
        prior: [{ strength: 1, parameters: { rho: 0.8 }, mass: 1 }, { mass: 1 }],
      },
      {
        log_evidence: 0.4480003332747201,
        map_index: 1,
        coefficients: [0.8],
        responses: [0.3, 0.24, 0.192],
      },
      { lags: 0 },
      1e-11
    ),
    // One calibration has posterior mass and overlap one under all three weighting schemes.
    particleFilter: check(
      'particleFilter',
      particles,
      { posterior: [1], prior_overlap: 1 },
      { measurement_std: 0 },
      1e-11
    ),
    // Deterministic quadratic state and R Gaussian observation density in particles.md.
    'particleFilter retains the quadratic transition': check(
      'particleFilter',
      {
        ...particles,
        models: [
          {
            prior: 1,
            policy: {
              model: {
                variables: [{ name: 'x', initial: 0 }],
                shocks: ['e'],
                equations: [
                  {
                    label: 'law',
                    residual: [
                      { current: 'x' },
                      { lag: 'x' },
                      { constant: 0.8 },
                      'mul',
                      'sub',
                      { shock: 'e' },
                      { constant: 0 },
                      'mul',
                      'sub',
                      { lag: 'x' },
                      { pow: 2 },
                      { constant: 0.1 },
                      'mul',
                      'sub',
                    ],
                  },
                ],
              },
            },
          },
        ],
        initial: [1],
        observations: [0.6],
      },
      { stages: [{ filtered: 0.9 }], log_evidence: -0.2838978013305179 },
      { replicates: 2 },
      1e-12
    ),
    // No return and equal income imply zero stationary savings. The income chain fixes the state masses.
    household: check(
      'household',
      {
        grid: [0, 1, 2, 4],
        income: [1, 1],
        transition: [
          [0.82, 0.18],
          [0.02, 0.98],
        ],
        beta: 0.9,
        risk_aversion: 1,
        rate: 0,
      },
      { assets: 0, consumption: 1, state_mass: [0.1, 0.9] },
      { grid: [0, 0, 1] },
      1e-8
    ),
    // A tiny one-step distribution change does not establish stationarity.
    // Equal rare switching intensities give equal masses (household.md).
    'rare employment transitions': check(
      'household',
      {
        grid: [0, 1],
        income: [1, 2],
        transition: [
          [0.99999999999999, 1e-14],
          [1e-14, 0.99999999999999],
        ],
        beta: 0.9,
        risk_aversion: 1,
        rate: 0,
      },
      { consumption: 1.5, state_mass: [0.5, 0.5] },
      {
        transition: [
          [1, 0],
          [0, 1],
        ],
      },
      1e-12
    ),
    // In the two-age economy survival is one half. The worker saves one unit for retirement.
    cohorts: check(
      'cohorts',
      {
        kind: 'life_cycle',
        economy: {
          discount: 1,
          risk_aversion: 1,
          survival: [0.5, 0],
          efficiency: [1],
          productivity: 6,
          capital_share: 0.5,
          depreciation: 1,
          initial_tax: 0,
          taxes: [0],
          capital_bounds: [0.3333333333333333, 1],
          tolerance: 1e-11,
          terminal_tolerance: 1e-7,
          max_iterations: 100,
        },
      },
      {
        population: [0.6666666666666666, 0.3333333333333333],
        initial: { consumption: [2, 6], saving: [1, 0] },
      },
      { kind: 'unknown' },
      1e-10
    ),
    // The two-state intensity ratio is 2:1. Saving binds at the first asset point.
    continuousEconomy: check(
      'continuousEconomy',
      {
        assets: [1, 2, 3],
        income: [1, 1],
        generator: [
          [-2, 2],
          [1, -1],
        ],
        discount: 2,
        market: {
          kind: 'production',
          productivity: 1,
          capital_share: 0.5,
          depreciation: 0,
          capital_bounds: [0.5, 1.5],
        },
        step: 1,
        tolerance: 1e-10,
        boundary_tolerance: 0.000001,
        max_iterations: 100,
      },
      {
        stationary: {
          income_mass: [0.3333333333333333, 0.6666666666666666],
          capital: 1,
          consumption_mean: 1,
          boundary_flux: 0,
        },
      },
      {
        generator: [
          [2, -2],
          [1, -1],
        ],
      },
      1e-9
    ),
    // One bit divides the scalar prior variance by four.
    information: check(
      'information',
      { method: 'gaussian', prior: [[4]], loss: [[1]], budget: { bits: 1 } },
      { posterior: [[1]], gain: [[0.75]], bits: 1 },
      { budget: { bits: -1 } },
      1e-11
    ),
    // One common rate shift centres the two gaps around zero.
    counterfactual: check(
      'counterfactual',
      {
        decision: 0,
        vintage: 0,
        dates: [1, 2],
        outcomes: ['gap'],
        instruments: ['rate'],
        units: ['pp'],
        baseline: [1, 2],
        responses: [[1], [1]],
      },
      { rank: 1, loss: 0.5, shifts: [-1.5], path: [-0.5, 0.5] },
      { vintage: 1 },
      1e-11
    ),
    smcSquared: check(
      'smcSquared',
      particles,
      { posterior: [1], prior_overlap: 1 },
      { measurement_std: 0 },
      1e-11
    ),
    temperedSmc: check(
      'temperedSmc',
      particles,
      { posterior: [1], prior_overlap: 1 },
      { measurement_std: 0 },
      1e-11
    ),
    'smcSquared updates both calibrations by date': check(
      'smcSquared',
      mixture,
      {
        ...mixtureTarget,
        stages: [{ periods: 1 }, { periods: 2, log_increment: 0 }, { periods: 3 }],
      },
      { temperatures: [0.5, 1] },
      1e-12
    ),
    'temperedSmc updates both calibrations by temperature': check(
      'temperedSmc',
      { ...mixture, temperatures: [0.25, 0.5, 0.75, 1] },
      {
        ...mixtureTarget,
        stages: [
          { temperature: 0.25 },
          { temperature: 0.5 },
          { temperature: 0.75 },
          { temperature: 1 },
        ],
      },
      { temperatures: [0.5, 0.5, 1] },
      1e-12
    ),
    // Constant capital misses only the first reference, by 100 log(2) percent.
    aggregateLaw: check(
      'aggregateLaw',
      {
        method: 'den_haan',
        initial: 2,
        reference: [4, 2],
        productivity: [0, 0],
        coefficients: [0, 1, 1],
      },
      { forecast: [2, 2], maximum: 69.31471805599453, mean: 34.657359027997266 },
      { initial: -1 },
      1e-11
    ),
    // Unit direct impact followed by a single geometric state with persistence one half.
    realize: check(
      'realize',
      {
        source: {
          responses: {
            inputs: ['shock'],
            outputs: ['output'],
            responses: [[1], [1], [0.5], [0.25], [0.125]],
          },
        },
        block_rows: 2,
        block_columns: 2,
        tolerance: 1e-10,
        order: null,
        inference: null,
      },
      { order: 1, rank: 1, transition: [0.5], direct: [1] },
      { block_rows: 0 },
      1e-11
    ),
    // The independent equilibrium in hank.md compares three dates under two monetary rules.
    hank: check(
      'hank',
      {
        household: {
          grid: [0, 0.25, 0.5, 1, 2, 4, 8],
          income: [0.4, 1.4],
          transition: [
            [0.82, 0.18],
            [0.02, 0.98],
          ],
          beta: 0.9,
          risk_aversion: 2,
          rate: 0.02,
        },
        slope: 0.1,
        bank: { leverage: 5, spread: 0.01, sensitivity: 2, duration: 2, payout: 0.25 },
        rule: { inflation: 1.5, output: 0.25, smoothing: 0.2 },
        counterfactual: { inflation: 2, output: 0.25, smoothing: 0.2 },
        shocks: [{ monetary: 0.005 }, { default: 0.001 }, {}],
      },
      {
        steady_output: 1.30873861339823,
        steady_deposits: 0.4369306699115098,
        baseline: {
          periods: [
            {
              output: 1.297658349828714,
              consumption: 1.3044946418744352,
              deposits: 0.43009437786578825,
              nominal_rate: 0.022584387656381037,
              inflation: -0.0005959416310302891,
              loans: 0.5393270453436662,
            },
            { output: 1.3136883865545128 },
            { output: 1.3073587533970696 },
          ],
        },
        counterfactual: {
          periods: [
            { output: 1.2981303077493058 },
            { output: 1.313294822212922 },
            { output: 1.3076255573889826 },
          ],
        },
      },
      { slope: -1 },
      2e-8
    ),
    // At constant unit income and zero returns the household consumes all earnings.
    householdChoices: check(
      'householdChoices',
      {
        grid: [0, 1, 2],
        illiquid: [0, 1],
        income: [1],
        transition: [[1]],
        beta: 0.5,
        risk_aversion: 1,
        rate: 0,
        illiquid_rate: 0,
        adjustment_cost: 0,
      },
      { assets: 0, illiquid_assets: 0, consumption: 1, employment: 1 },
      { adjustment_cost: -1 },
      1e-8
    ),
  };
}
