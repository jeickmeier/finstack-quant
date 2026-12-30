// Synthetic policy studies for the TypeScript/WASM API.
// Run with Node 24+ via run-econ-policy-studies.mjs. Causal meaning needs the assumptions
// stated in the Python notebook at ../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/policy_effects.ipynb.
import init, { econ, type DidSpec, type IvSpec, type RdSpec } from '../index.js';

await init();
const close = (actual: number | null | undefined, expected: number) => {
  if (typeof actual !== 'number' || !Number.isFinite(actual) || Math.abs(actual - expected) >= 1e-9)
    throw new Error(`${actual} != ${expected}`);
};

// Panel IV: relevance is testable; exclusion is an economic assumption.
const q = [-1, 0, 1];
const unitZ = [1, 1, -1, -1];
const unitU = [1, -1, 1, -1];
const unitEffect = [1, -2, 3, 0];
const periodEffect = [0, 0.5, 1];
const entities: number[] = [];
const periods: number[] = [];
const z: number[] = [];
const d: number[] = [];
const y: number[] = [];
for (let unit = 0; unit < 4; unit++) {
  for (let period = 0; period < 3; period++) {
    const zi = unitZ[unit] * q[period];
    const ui = unitU[unit] * q[period];
    const treatment = zi + ui;
    entities.push(unit);
    periods.push(period + 1);
    z.push(zi);
    d.push(treatment);
    y.push(3 * treatment + 2 * ui + unitEffect[unit] + periodEffect[period]);
  }
}
const panel = { entities, periods, time_effects: true };
const ivSpec: IvSpec = {
  controls: [],
  instruments: ['z'],
  treatment: 'd',
  intercept: false,
  covariance: 'cr1',
  level: 0.95,
  panel,
};
const ivFit = econ.iv([], y, d, z, ivSpec);
const ar = econ.andersonRubin([], y, d, z, ivSpec, 3);
close(ivFit.fit.coefficients[0], 3);
close(ivFit.partial_r_squared, 0.5);

// Staggered DiD: no anticipation and parallel untreated trends are required.
const adoption: Array<number | null> = [2, 3, null];
const entityLevel = [10, 20, 30];
const periodLevel = [0, 1, 2, 3];
const effects = [
  [2, 4, 6],
  [10, 12],
];
const didEntities: number[] = [];
const didPeriods: number[] = [];
const treated: boolean[] = [];
const didY: number[] = [];
for (let group = 0; group < 3; group++) {
  for (let period = 1; period <= 4; period++) {
    const first = adoption[group];
    const exposed = first !== null && period >= first;
    const effect = exposed ? effects[first - 2][period - first] : 0;
    didEntities.push(group);
    didPeriods.push(period);
    treated.push(exposed);
    didY.push(entityLevel[group] + periodLevel[period - 1] + effect);
  }
}
const didSpec: DidSpec = { entities: didEntities, periods: didPeriods, level: 0.95 };
const didFit = econ.did(didY, treated, didSpec);
const events = Object.fromEntries(
  didFit.events.filter((e) => e.event_time >= 0).map((e) => [e.event_time, e.effect.estimate])
);
close(didFit.simple.estimate, 6.8);
if (didFit.simple.std_error !== null || !didFit.simple.unavailable) {
  throw new Error('A single control cannot support a DiD interval');
}
close(events[0], 6);
close(events[1], 8);
close(events[2], 6);

// RD: ties go right; continuity supports the sharp and fuzzy interpretations.
const score: number[] = [];
const takeup: number[] = [];
const sharpY: number[] = [];
const fuzzyY: number[] = [];
for (let x = -4; x <= 4; x++) {
  for (let rep = 0; rep < 4; rep++) {
    const treatment = x < 0 ? Number(rep === 0) : Number(rep > 0);
    score.push(x);
    takeup.push(treatment);
    sharpY.push(1 + 2 * x + 5 * Number(x >= 0));
    fuzzyY.push(1 + 2 * x + 4 * treatment);
  }
}
const rdSpec: RdSpec = { cutoff: 0, bandwidth: 5, bias_bandwidth: 5, level: 0.95 };
const sharp = econ.rd(score, sharpY, null, rdSpec);
const fuzzy = econ.rd(score, fuzzyY, takeup, rdSpec);
close(sharp.estimate, 5);
close(fuzzy.outcome_jump, 2);
close(fuzzy.treatment_jump, 0.5);
close(fuzzy.estimate, 4);

/** Estimates and diagnostics for the three synthetic policy studies. */
export const results = {
  panelIv: {
    coefficients: ivFit.fit.coefficients,
    partialRSquared: ivFit.partial_r_squared,
    andersonRubin: ar,
  },
  staggeredDid: { events, simple: didFit.simple },
  regressionDiscontinuity: { sharp, fuzzy },
};
