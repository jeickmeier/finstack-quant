import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const WASM_BG = join(__dirname, '..', '..', 'pkg', 'finstack_quant_wasm_bg.wasm');

const facade = await import('../../index.js');
const init = facade.default;
const { core, margin, valuations } = facade;
const { instruments, market } = valuations;

await init({ module_or_path: readFileSync(WASM_BG) });

test('retired Bond convenience constructors and RealEstateAsset.terminalGrowthRate are absent', () => {
  for (const retired of ['fixed', 'floating', 'withConvention', 'fromCashflows']) {
    assert.equal(instruments.Bond[retired], undefined, `Bond.${retired} must be retired`);
  }
  const re = instruments.RealEstateAsset.example();
  try {
    assert.equal('terminalGrowthRate' in re, false);
  } finally {
    re.free();
  }
});

test('dated ConventionRegistry lookups return dated conventions and reject missing keys', () => {
  const reg = new market.ConventionRegistry();
  try {
    const rate = reg.requireRateIndexOn('USD-SOFR-3M', '2025-01-15');
    assert.ok(rate && typeof rate === 'object');
    assert.ok('value' in rate || 'effective_from' in rate || Object.keys(rate).length > 0);
    const cds = reg.resolveCdsOn('USD', 'xr14', '2025-01-15');
    assert.ok(cds && typeof cds === 'object');
    assert.throws(
      () => reg.requireRateIndexOn('NO-SUCH-INDEX', '2025-01-15'),
      (e) => e.kind === 'not_found'
    );
  } finally {
    reg.free();
  }
});

test('margin exposes cleared-partitioned constructors and calculateSimmWithModel', () => {
  const ns = margin.nettingSetIdClearedPartitioned('LCH', 'ACCOUNT-1');
  assert.equal(typeof ns, 'object');
  const status = margin.clearingStatusClearedPartitioned('LCH', 'ACCOUNT-1');
  assert.equal(typeof status, 'object');
  assert.equal(typeof valuations.calculateSimmWithModel, 'function');
  assert.equal(typeof valuations.valuationResultMetricConventions, 'function');
});

test('MarketContext round-trips stochastic vol models programmatically', () => {
  const ctx = new core.MarketContext();
  try {
    assert.throws(
      () => ctx.getStochasticVolModel('heston', 'SPX'),
      (e) => e.kind === 'not_found'
    );
    const model = {
      underlying: 'SPX',
      base_date: '2025-01-15',
      day_count: 'act_365f',
      parameters: {
        type: 'heston',
        v0: 0.04,
        kappa: 2.0,
        theta: 0.04,
        vol_of_vol: 0.3,
        rho: -0.7,
      },
    };
    const chained = ctx.insertStochasticVolModel(model);
    assert.equal(chained, ctx);
    const loaded = ctx.getStochasticVolModel('heston', 'SPX');
    assert.equal(loaded.underlying, 'SPX');
    assert.equal(loaded.parameters.type, 'heston');
  } finally {
    ctx.free();
  }
});

test('EquityOption.impliedVol rejects American exercise style', () => {
  const american = instruments.EquityOption.example().toBuilder().exerciseStyle('american').build();
  const ctx = new core.MarketContext();
  ctx.insert(core.DiscountCurve.flat('USD-OIS', '2025-01-15', 0.04, 'act_365f'));
  ctx.insertPrice(american.spotId, 150, 'USD');
  try {
    assert.throws(
      () =>
        american.impliedVol(ctx.toJson(), '2025-01-15', 10.0, {
          max_vol: 5.0,
          vol_tol: 1e-12,
          max_iterations: 100,
          price_abs_tol: 1e-8,
          price_rel_tol: 1e-12,
        }),
      (e) => e.kind === 'validation' && /European/i.test(e.message)
    );
  } finally {
    american.free();
    ctx.free();
  }
});

test('Equity.forwardPricePerShare and VolatilityIndexFuture.discountCurveId work', () => {
  const eq = instruments.Equity.example();
  const ctx = new core.MarketContext();
  ctx.insert(core.DiscountCurve.flat(eq.discountCurveId, '2025-01-15', 0.04, 'act_365f'));
  ctx.insertPrice(eq.spotId ?? eq.priceId ?? eq.ticker, 100, eq.currency.code);
  if (eq.divYieldId) {
    ctx.insertPrice(eq.divYieldId, 0.005);
  }
  try {
    const fwd = eq.forwardPricePerShare(ctx.toJson(), '2025-01-15', '2026-01-15');
    try {
      assert.ok(Number.isFinite(fwd.amount) && fwd.amount > 100);
    } finally {
      fwd.free();
    }
  } finally {
    eq.free();
    ctx.free();
  }

  const vix = instruments.VolatilityIndexFuture.example();
  try {
    const updated = vix.toBuilder().discountCurveId('USD-SOFR').build();
    try {
      assert.equal(updated.discountCurveId, 'USD-SOFR');
    } finally {
      updated.free();
    }
  } finally {
    vix.free();
  }
});

test('Wave 7A/7C/7F new functions and getters are exported and functional', () => {
  const fra = instruments.ForwardRateAgreement.example();
  try {
    const updated = fra.toBuilder().useQuoteReplay(true).indexId('USD-SOFR-3M').build();
    try {
      assert.equal(updated.useQuoteReplay, true);
      assert.equal(updated.indexId, 'USD-SOFR-3M');
    } finally {
      updated.free();
    }
  } finally {
    fra.free();
  }

  // Legal rounding helpers for ILBs
  assert.ok(Number.isFinite(instruments.roundReferenceForIssue('tips', '3M', 250.123456)));
  assert.ok(Number.isFinite(instruments.roundIndexRatioForIssue('tips', '3M', 1.1234567)));
  assert.ok(
    Number.isFinite(instruments.roundIndexRatioForIssueDated('uk', '3M', '2020-01-15', 1.1234567))
  );
  assert.ok(Number.isFinite(instruments.roundCashPer100ForIssue('tips', '3M', 101.234567)));

  // ConvertibleBond Wave 7C helpers
  const conv = instruments.ConvertibleBond.example();
  const convMkt = new core.MarketContext();
  convMkt.insert(core.DiscountCurve.flat(conv.discountCurveId, '2025-01-15', 0.04, 'act_365f'));
  if (conv.creditCurveId) {
    convMkt.insert(core.HazardCurve.flat(conv.creditCurveId, '2025-01-15', 0.015, 0.4, 'act_365f'));
  }
  convMkt.insertPrice(conv.spotId, 150, 'USD');
  if (conv.divYieldId) {
    convMkt.insertPrice(conv.divYieldId, 0.01);
  }
  if (conv.volSurfaceId) {
    convMkt.insert(core.VolSurface.flat(conv.volSurfaceId, 0.25, 'strike', 'black_lognormal'));
  }
  try {
    const lb = conv.crrDomainLowerBound(convMkt.toJson(), '2025-01-15', 'tree');
    assert.ok(Number.isFinite(lb) && lb >= 0);
    const parity = conv.parityAsOf(convMkt.toJson(), '2025-01-15');
    assert.ok(Number.isFinite(parity) && parity > 0);
    const prem = conv.conversionPremiumAsOf(convMkt.toJson(), 1000.0, '2025-01-15');
    assert.ok(Number.isFinite(prem));
  } finally {
    conv.free();
    convMkt.free();
  }

  // AgencyTba & DollarRoll physicalExchange + FiIndexTotalReturnSwap.vmMarkId
  const tba = instruments.AgencyTba.example();
  try {
    const ex = tba.physicalExchange('buy');
    assert.ok(ex && typeof ex === 'object');
  } finally {
    tba.free();
  }
  const roll = instruments.DollarRoll.example();
  try {
    const ex = roll.physicalExchange();
    assert.ok(ex && typeof ex === 'object');
  } finally {
    roll.free();
  }
  const fiTrs = instruments.FiIndexTotalReturnSwap.example();
  try {
    const updated = fiTrs.toBuilder().vmMarkId('VM-MARK-1').build();
    try {
      assert.equal(updated.vmMarkId, 'VM-MARK-1');
    } finally {
      updated.free();
    }
  } finally {
    fiTrs.free();
  }

  // Frozen-strip yield risk calculation
  const yr = instruments.calculateYieldRisk(
    [
      ['2025-07-15', { amount: '25', currency: 'USD' }],
      ['2026-01-15', { amount: '1025', currency: 'USD' }],
    ],
    '2025-01-15',
    0.05,
    2,
    'act_365f'
  );
  assert.ok(Number.isFinite(yr.macaulay_duration) && yr.macaulay_duration > 0);
  assert.ok(Number.isFinite(yr.modified_duration) && yr.modified_duration > 0);
  assert.ok(Number.isFinite(yr.convexity) && yr.convexity > 0);
  assert.ok(Number.isFinite(yr.dirty_pv) && yr.dirty_pv > 0);
  assert.ok(Number.isFinite(yr.yield_dv01) && yr.yield_dv01 < 0);

  // ValuationResult metric conventions helper
  const bond = instruments.Bond.example();
  const mkt = new core.MarketContext();
  mkt.insert(core.DiscountCurve.flat(bond.discountCurveId, '2025-01-15', 0.04, 'act_365f'));
  try {
    const res = bond.price(mkt.toJson(), '2025-01-15', 'discounting', ['dv01']);
    const convs = valuations.valuationResultMetricConventions(res);
    assert.ok(convs && typeof convs === 'object');
  } finally {
    bond.free();
    mkt.free();
  }

  assert.equal(typeof instruments.priceFromAswPar, 'function');
  assert.equal(typeof instruments.deliveryInvoice, 'function');
});
