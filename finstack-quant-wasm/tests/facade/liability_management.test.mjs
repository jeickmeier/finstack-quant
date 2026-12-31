/** Liability-management facade contract: exchange offers and tender, repurchase and amendment exercises. */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { models } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const lm = models.credit.liabilityManagement;

const usd = (amount) => ({ amount, currency: 'USD' });
const offer = {
  position_id: 'loan-42',
  valuation_date: '2026-03-31',
  exchange_type: 'discount',
  holdout_pv: usd('60'),
  replacement_claims_pv: usd('75'),
  tender_cash_pv: usd('2'),
  equity_pv: usd('3'),
  minimum_gain: usd('20'),
  old_par: usd('50'),
};

test('exchange gains use exact currency and a strict explicit hurdle', () => {
  const at = lm.analyzeExchangeOffer(lm.exchangeOffer(JSON.stringify(offer)));
  assert.deepEqual(at.offer, offer);
  assert.deepEqual(at.pv_gain, usd('20'));
  assert.deepEqual(at.breakeven_holdout_pv, usd('80'));
  assert.equal(at.clears_hurdle, false);
  assert.equal(at.tender_pv_per_old_par, 1.6);
  const above = lm.analyzeExchangeOffer({
    ...offer,
    old_par: null,
    tender_cash_pv: usd('2.00000000000000000001'),
  });
  assert.equal(above.clears_hurdle, true);
  assert.deepEqual(above.pv_gain, usd('20.00000000000000000001'));
  assert.equal(above.tender_pv_per_old_par, null);
  for (const invalid of [
    { old_pv: 1 },
    { minimum_gain: usd('-1') },
    { old_par: usd('0') },
    { holdout_pv: { amount: '60', currency: 'CAD' } },
    { equity_pv: usd('79228162514264337593543950335') },
  ]) {
    for (const check of [lm.exchangeOffer, lm.analyzeExchangeOffer]) {
      assert.throws(
        () => check({ ...offer, ...invalid }),
        (e) => e.kind === 'validation'
      );
    }
  }
});

test('a liability-management exercise reports signed fractions and rejects zero price', () => {
  const tender = lm.analyzeLme({
    lme_type: 'tender_offer',
    notional: usd('1000'),
    purchase_price_fraction: '0.6',
    participation_fraction: '0.8',
    gross_debt: usd('1000'),
    ebitda: usd('125'),
  });
  // 80% of 1,000 accepted at 60 cents: 800 retired for 480.
  assert.deepEqual(tender.notional_reduction, usd('800'));
  assert.deepEqual(tender.cost, usd('480'));
  assert.deepEqual(tender.discount_capture, usd('320'));
  assert.equal(tender.discount_capture_fraction, '0.4');
  assert.deepEqual(tender.remaining_target_par, usd('200'));
  assert.deepEqual(tender.participating_par, usd('800'));
  assert.equal(tender.leverage_impact.pre_leverage, 8);
  assert.equal(tender.leverage_impact.post_leverage, 1.6);
  assert.throws(
    () =>
      lm.analyzeLme({
        lme_type: 'open_market_repurchase',
        notional: usd('1000'),
        purchase_price_fraction: '0',
        participation_fraction: '0.8',
        ebitda: null,
      }),
    (e) => e.kind === 'validation'
  );
});

test('issuer fractions belong to one transaction type and survive JSON round trips', () => {
  const extension = {
    lme_type: 'amend_and_extend',
    notional: usd('500'),
    participation_fraction: '0.75',
    fee_fraction: '0.02',
  };
  const result = lm.analyzeLme(lm.lmeTerms(JSON.stringify(extension)));
  assert.deepEqual(result.cost, usd('7.5'));
  assert.equal(result.discount_capture_fraction, null);
  const dropdown = {
    lme_type: 'dropdown',
    currency: 'USD',
    asset_basis: 'IP rights',
    transfer_fraction: '0.35',
  };
  assert.equal(lm.analyzeLme(dropdown).transfer_fraction, '0.35');
  for (const invalid of [
    { ...extension, gross_debt: usd('1000') },
    { ...extension, gross_debt: usd('499'), ebitda: usd('10') },
    { ...extension, fee_fraction: 0.02 },
    { ...extension, repurchase_price_pct: 0.6 },
    { ...extension, purchase_price_fraction: '0.6' },
    { ...extension, opt_acceptance_pct: 0.9 },
    { ...extension, fee_fraction: '-0.02' },
    { ...dropdown, participation_fraction: '0.4' },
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
