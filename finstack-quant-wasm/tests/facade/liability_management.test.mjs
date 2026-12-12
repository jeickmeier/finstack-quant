/** Liability-management facade contract: exchange offers and tender, repurchase and amendment exercises. */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { models } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const lm = models.credit.liabilityManagement;

test('an exchange offer is recommended only beyond the tender hurdle', () => {
  const hurdle = lm.tenderRecommendationHurdle();
  assert.ok(hurdle > 0);
  const clear = lm.analyzeExchangeOffer({
    old_pv: 45,
    new_pv: 80,
    consent_fee: 2,
    equity_sweetener_value: 3,
    exchange_type: 'discount',
  });
  const marginal = lm.analyzeExchangeOffer({
    old_pv: 100,
    new_pv: 100.5,
    consent_fee: 0.5,
    equity_sweetener_value: 0.25,
    exchange_type: 'par_for_par',
  });
  // 85 of consideration against 45 of hold-out value clears the hurdle;
  // 101.25 against 100 does not.
  assert.equal(clear.tender_total, 85);
  assert.equal(clear.delta_npv, 40);
  assert.equal(clear.tender_recommended, true);
  assert.equal(marginal.tender_total, 101.25);
  assert.equal(marginal.tender_recommended, false);
  assert.throws(
    () =>
      lm.analyzeExchangeOffer({
        old_pv: 45,
        new_pv: 80,
        consent_fee: -1,
        equity_sweetener_value: 0,
        exchange_type: 'uptier',
      }),
    (e) => e.kind === 'validation'
  );
});

test('a liability-management exercise reports signed fractions and rejects zero price', () => {
  const tender = lm.analyzeLme({
    lme_type: 'tender_offer',
    notional: 1000,
    purchase_price_fraction: 0.6,
    participation_fraction: 0.8,
    ebitda: 125,
  });
  // 80% of 1,000 accepted at 60 cents: 800 retired for 480.
  assert.equal(tender.notional_reduction, 800);
  assert.equal(tender.cost, 480);
  assert.equal(tender.discount_capture, 320);
  assert.equal(tender.discount_capture_fraction, 0.4);
  assert.equal(tender.leverage_impact.pre_leverage, 8);
  assert.equal(tender.leverage_impact.post_leverage, 1.6);
  assert.throws(
    () =>
      lm.analyzeLme({
        lme_type: 'open_market_repurchase',
        notional: 1000,
        purchase_price_fraction: 0,
        participation_fraction: 0.8,
        ebitda: null,
      }),
    (e) => e.kind === 'validation'
  );
});

test('issuer fractions belong to one transaction type and survive JSON round trips', () => {
  const extension = {
    lme_type: 'amend_and_extend',
    notional: 500,
    participation_fraction: 0.75,
    fee_fraction: 0.02,
  };
  const result = lm.analyzeLme(lm.lmeTerms(JSON.stringify(extension)));
  assert.equal(result.cost, 7.5);
  assert.equal(result.discount_capture_fraction, null);
  const dropdown = { lme_type: 'dropdown', asset_basis: 'IP rights', transfer_fraction: 0.35 };
  assert.equal(lm.analyzeLme(dropdown).remaining_holder_impact_fraction, 0.35);
  for (const invalid of [
    { ...extension, repurchase_price_pct: 0.6 },
    { ...extension, purchase_price_fraction: 0.6 },
    { ...extension, opt_acceptance_pct: 0.9 },
    { ...extension, fee_fraction: -0.02 },
    { ...dropdown, participation_fraction: 0.4 },
  ]) {
    assert.throws(
      () => lm.lmeTerms(invalid),
      (e) => e.kind === 'validation'
    );
    assert.throws(
      () => lm.analyzeLme(invalid),
      (e) => e.kind === 'validation'
    );
  }
});
