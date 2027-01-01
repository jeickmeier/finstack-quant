// Runtime qualification tests for Bermudan swaptions (Scope 2 #20) and Wave 13B synced APIs.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { calibration, core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const { instruments } = valuations;

function jamshidian1y1yBermudan(optionType, modelConfig) {
  const start = '2026-01-01';
  const end = '2027-01-01';
  const envelope = instruments.instrumentEnvelopeFromSpec('bermudan_swaption', {
    id: `HW-QUAL-${optionType.toUpperCase()}`,
    option_type: optionType,
    settlement: 'physical',
    notional: { amount: '1000000', currency: 'USD' },
    vol_surface_id: 'USD-SWPN-VOL',
    exercise_schedule: { exercise_dates: [start], lockout_end: null },
    underlying_fixed_leg: {
      discount_curve_id: 'USD-OIS',
      rate: '0.04',
      frequency: { count: 1, unit: 'years' },
      day_count: 'act_365f',
      business_day_convention: 'unadjusted',
      calendar_id: null,
      stub: 'none',
      start,
      end,
      payment_lag_days: 0,
      end_of_month: false,
    },
    underlying_float_leg: {
      index_id: 'USD_LIBOR_3M',
      discount_curve_id: 'USD-OIS',
      forward_curve_id: 'USD-OIS',
      spread_bp: '0',
      frequency: { count: 1, unit: 'years' },
      day_count: 'act_365f',
      business_day_convention: 'unadjusted',
      calendar_id: null,
      stub: 'none',
      reset_lag_days: 0,
      fixing_calendar_id: null,
      start,
      end,
      compounding: 'simple',
      payment_lag_days: 0,
      end_of_month: false,
    },
    instrument_pricing_overrides: { model_config: modelConfig },
    attributes: {},
  });
  return instruments.BermudanSwaption.fromJson(envelope);
}

function bermudanMarket(asOf, rate = 0.03, vol = 0.2) {
  const date = core.createDate(2025, 1, 1);
  const dc = core.DayCount.act365f();
  const clock = new core.VolatilityClock(date, dc);
  const surface = new core.VolSurface(
    'USD-SWPN-VOL',
    [0.001, 15.0],
    [0.001, 0.2],
    [vol, vol, vol, vol],
    {
      secondaryAxis: 'strike',
      quoteType: 'black_lognormal',
      interpolationMode: 'vol',
      expiryClock: clock,
    }
  );
  const curve = core.DiscountCurve.flat('USD-OIS', asOf, rate, 'act_365f');
  const market = new core.MarketContext().insert(curve).insert(surface);
  curve.free();
  surface.free();
  clock.free();
  dc.free();
  return market;
}

test('Bermudan HW1F qualification, ExpectedExerciseTime, and paired FD CI', () => {
  // Offline 60-digit Decimal Jamshidian closed-form references (qualification_hw_lmm.rs):
  const exactPayerUsd = 866.2410110131535;
  const exactReceiverUsd = 9855.82239012361;
  const asOf = '2025-01-01';
  const market = bermudanMarket(asOf, 0.03);
  const marketJson = market.toJson();

  try {
    const bare = jamshidian1y1yBermudan('call', {
      hw1f_mean_reversion: 0.03,
      hw1f_sigma: 0.01,
      tree_steps: 80,
      mc_paths: 4000,
    });
    assert.throws(
      () => instruments.priceInstrument(bare.toJson(), marketJson, asOf, 'discounting'),
      (err) => err.kind === 'not_found' || err.kind === 'validation'
    );
    bare.free();

    const noGrid = jamshidian1y1yBermudan('call', {
      hw1f_mean_reversion: 0.03,
      hw1f_sigma: 0.01,
    });
    assert.throws(
      () => instruments.priceInstrument(noGrid.toJson(), marketJson, asOf, 'hull_white_1f'),
      (err) => err.message.includes('tree_steps')
    );
    assert.throws(
      () =>
        instruments.priceInstrument(noGrid.toJson(), marketJson, asOf, 'monte_carlo_hull_white_1f'),
      (err) => err.message.includes('mc_paths')
    );
    noGrid.free();

    for (const [optionType, exactRef] of [
      ['call', exactPayerUsd],
      ['put', exactReceiverUsd],
    ]) {
      const swaption = jamshidian1y1yBermudan(optionType, {
        hw1f_mean_reversion: 0.03,
        hw1f_sigma: 0.01,
        tree_steps: 120,
        mc_paths: 8000,
      });
      try {
        const treeRes = instruments.priceInstrument(
          swaption.toJson(),
          marketJson,
          asOf,
          'hull_white_1f',
          ['expected_exercise_time']
        );
        const treePv = Number(treeRes.value.amount);
        assert.ok(Math.abs(treePv - exactRef) <= Math.max(5.0, exactRef * 1e-2));
        assert.ok(Math.abs(treeRes.measures.expected_exercise_time - 1.0) <= 0.05);

        const lsmcRes = instruments.priceInstrument(
          swaption.toJson(),
          marketJson,
          asOf,
          'monte_carlo_hull_white_1f',
          ['hw_sigma_vega']
        );
        const lsmcPv = Number(lsmcRes.value.amount);
        const se = lsmcRes.measures.mc_stderr;
        assert.ok(se > 0);
        assert.ok(
          lsmcRes.measures.mc_ci_95_low < lsmcPv && lsmcPv < lsmcRes.measures.mc_ci_95_high
        );
        assert.ok(Math.abs(lsmcPv - exactRef) <= 3.5 * se + 2.0);
        assert.equal(lsmcRes.measures.mc_num_paths, 4000);
        assert.ok(lsmcRes.measures.mc_num_simulated_paths >= 8000);

        // Paired FD Student-t CI for hw_sigma_vega under MonteCarloHullWhite1F.
        const vega = lsmcRes.measures.hw_sigma_vega;
        const vegaSe = lsmcRes.measures.hw_sigma_vega_mc_stderr;
        assert.ok(vega > 0 && vegaSe > 0);
        assert.ok(
          lsmcRes.measures.hw_sigma_vega_mc_ci_95_low < vega &&
            vega < lsmcRes.measures.hw_sigma_vega_mc_ci_95_high
        );
      } finally {
        swaption.free();
      }
    }
  } finally {
    market.free();
  }
});

test('Bermudan LMM calibration and pricing with explicit model_config.lmm_bermudan', () => {
  const asOf = '2025-01-01';
  const market = bermudanMarket(asOf, 0.03, 0.2);
  const marketJson = market.toJson();
  const lmmCfg = {
    displacement: 0.01,
    loading_profile: 'linear_two_factor_v1',
    train_groups: 256,
    price_groups: 512,
    seed: '20260405',
    antithetic: true,
    min_steps_between_events: 2,
    basis_degree: 2,
    oos_lsmc: true,
  };
  const uncalibrated = jamshidian1y1yBermudan('call', { lmm_bermudan: lmmCfg });
  try {
    const baseVol = calibration.calibrateBermudanLmmBaseVol(uncalibrated.toJson(), market, asOf);
    const baseVolDirect = calibration.calibrateBermudanLmmBaseVolWithConfig(
      uncalibrated.toJson(),
      market,
      asOf,
      0.01,
      'linear_two_factor_v1'
    );
    assert.ok(baseVol > 0);
    assert.ok(Math.abs(baseVol - baseVolDirect) < 1e-14);

    const swaption = jamshidian1y1yBermudan('call', {
      lmm_base_vol: baseVol,
      lmm_bermudan: lmmCfg,
    });
    try {
      const res = instruments.priceInstrument(
        swaption.toJson(),
        marketJson,
        asOf,
        'lmm_monte_carlo',
        []
      );
      const pv = Number(res.value.amount);
      assert.ok(pv > 0);
      assert.equal(res.measures.lmm_train_groups, 256);
      assert.equal(res.measures.lmm_price_groups, 512);
      assert.ok(res.measures.mc_stderr > 0);
      assert.ok(res.measures.mc_ci_95_low < pv && pv < res.measures.mc_ci_95_high);
    } finally {
      swaption.free();
    }
  } finally {
    uncalibrated.free();
    market.free();
  }
});

test('Wave 13B Equity.quantity, FX quote amounts, Bond fields, and promoted Bond APIs', () => {
  const eq = instruments.Equity.builder()
    .id('EQ-SHORT')
    .ticker('AAPL')
    .currency('USD')
    .quantity(-12.5)
    .quotedSpot(200.0)
    .discountCurveId('USD-OIS')
    .build();
  assert.equal(eq.quantity, -12.5);
  eq.free();

  const fwd = instruments.FxForward.example()
    .toBuilder()
    .quoteAmount({ amount: '1120005', currency: 'USD' })
    .build();
  assert.equal(fwd.quoteAmount.amount, '1120005');
  fwd.free();

  const swap = instruments.FxSwap.example()
    .toBuilder()
    .nearQuoteAmount({ amount: '1100005', currency: 'USD' })
    .farQuoteAmount({ amount: '1110005', currency: 'USD' })
    .build();
  assert.equal(swap.nearQuoteAmount.amount, '1100005');
  assert.equal(swap.farQuoteAmount.amount, '1110005');
  swap.free();

  const asOf = '2024-06-30';
  const bond = instruments.Bond.example()
    .toBuilder()
    .issuePrice('par')
    .settledHistory({ through_date: asOf, flows: [] })
    .yieldRiskCompounding('street')
    .treeGridPolicy('exact_nodes')
    .instrumentPricingOverrides({
      model_config: {
        asw_forward_curve_id: 'USD-SOFR-3M',
        asw_index_id: 'USD-SOFR-3M',
      },
    })
    .build();
  assert.equal(bond.issuePrice, 'par');
  assert.deepEqual(bond.settledHistory, { through_date: asOf, flows: [] });
  assert.equal(bond.yieldRiskCompounding, 'street');
  assert.equal(bond.treeGridPolicy, 'exact_nodes');

  const dc = core.DiscountCurve.flat('USD-OIS', asOf, 0.04, 'act_365f');
  const dcTr = core.DiscountCurve.flat('USD-TREASURY', asOf, 0.04, 'act_365f');
  const fc = core.ForwardCurve.flat('USD-SOFR-3M', asOf, 0.041, 'act_365f');
  const market = new core.MarketContext().insert(dc).insert(dcTr).insert(fc);
  const marketJson = market.toJson();

  const spec = {
    swap_discount_curve_id: 'USD-OIS',
    float_forward_curve_id: 'USD-SOFR-3M',
    float_index_id: 'USD-SOFR-3M',
    float_spread_bp: 0.0,
  };
  const parSpec = instruments.aswParWithSpec(bond, marketJson, asOf, 1_000_000.0, spec);
  const mktSpec = instruments.aswMarketWithSpec(bond, marketJson, asOf, 980_000.0, spec);
  const parFwd = instruments.aswParWithForward(
    bond,
    marketJson,
    asOf,
    'USD-SOFR-3M',
    0.0,
    1_000_000.0
  );
  const parAtP = instruments.aswParAtPriceWithForward(
    bond,
    marketJson,
    asOf,
    'USD-SOFR-3M',
    0.0,
    980_000.0
  );
  assert.ok(Math.abs(parSpec - parFwd) < 1e-12);
  assert.equal(typeof mktSpec, 'number');
  assert.equal(typeof parAtP, 'number');

  const risk = instruments.bondYieldRisk(bond, marketJson, asOf, 'street');
  assert.ok(risk.duration_mod > 0 && risk.yield_dv01 < 0);

  const hz = instruments.horizonConstantYieldValue(
    bond,
    marketJson,
    '2025-06-30',
    risk.yield_rate,
    'street'
  );
  assert.ok(hz > 0);

  const moic = instruments.moicWithIssueBasis(bond, marketJson, '2024-01-15', 'par');
  const moicWorst = instruments.moicToWorstWithIssueBasis(bond, marketJson, '2024-01-15', 'par');
  assert.ok(Math.abs(moic - moicWorst) < 1e-12 && moic > 1.0);

  const flows = [
    ['2024-07-15', { amount: '21250', currency: 'USD' }],
    ['2025-01-15', { amount: '1021250', currency: 'USD' }],
  ];
  assert.ok(instruments.priceFromMoosmullerYtm(bond, flows, '2024-01-15', 0.0425) > 0);

  const dcIssue = core.DiscountCurve.flat('USD-OIS', '2024-01-15', 0.04, 'act_365f');
  const dcTrIssue = core.DiscountCurve.flat('USD-TREASURY', '2024-01-15', 0.04, 'act_365f');
  const fcIssue = core.ForwardCurve.flat('USD-SOFR-3M', '2024-01-15', 0.04, 'act_365f');
  const marketIssue = new core.MarketContext().insert(dcIssue).insert(dcTrIssue).insert(fcIssue);
  assert.ok(
    instruments.priceFromISpreadOnPath(
      bond,
      marketIssue.toJson(),
      '2024-01-15',
      flows,
      '2025-01-15',
      0.01
    ) > 0
  );
  assert.equal(
    instruments.resolveSettlementDateStrict(1, 'usny', 'following', '2024-01-15', '2024-06-28'),
    '2024-07-01'
  );

  marketIssue.free();
  fcIssue.free();
  dcTrIssue.free();
  dcIssue.free();
  market.free();
  fc.free();
  dcTr.free();
  dc.free();
  bond.free();
});
