// The same issuer, positions and decision date drive the Node and browser checks.
export const creditFixture = new URL(
  '../../../finstack-quant/tests/fixtures/credit_review.json',
  import.meta.url
);

function equal(label, actual, expected) {
  if (actual !== expected) throw new Error(`${label}: expected ${expected}, got ${actual}`);
}

function close(label, actual, expected) {
  if (
    !Number.isFinite(actual) ||
    !Number.isFinite(expected) ||
    Math.abs(actual - expected) > 1e-10 + 1e-12 * Math.abs(expected)
  ) {
    throw new Error(`${label}: expected ${expected}, got ${actual}`);
  }
}

function rejects(label, run) {
  try {
    run();
  } catch (error) {
    equal(label, error.kind, 'validation');
    return;
  }
  throw new Error(`${label}: invalid input was accepted`);
}

// The leverage test on one borrower's filings as known on a date.
function leverageTest({ covenants, core, statements, statements_analytics }, input, name, cutoff) {
  const model = input.models[name];
  const market = new core.MarketContext();
  const evaluator = new statements.Evaluator();
  const engine = covenants.CovenantEngine.fromJson(JSON.stringify(input.engine));
  try {
    const results = evaluator.evaluateWithMarket(model, market.toJson(), cutoff, cutoff);
    const spec = { ...input.spec, observed_through: cutoff };
    const assessment = statements_analytics.assessStatementCovenants(engine, model, results, spec);
    return { assessment, results, period: '2025Q4' };
  } finally {
    engine.free();
    evaluator.free();
    market.free();
  }
}

// The restatement, the ranked follow-up list, the revised cash plan, both loans
// in the downside, and the ticket after repricing loan B.
function checkRepricedReview(facade, data) {
  const { portfolio, scenarios, statements_analytics: financials } = facade;
  const decision = data.financial_review.as_of;
  const { covenants: tests, repricing, cash_plan: plan } = data;

  const february = leverageTest(facade, tests, 'Juniper Packaging', decision);
  const restated = leverageTest(facade, tests, 'restated', tests.restated_as_of);
  const bridge = financials.covenantBridge(february, restated, tests.binding);
  // USD 400m of debt over trailing EBITDA of USD 100m, restated to USD 98m.
  close('filed leverage', bridge.before.ratio, 4);
  close('restated leverage', bridge.after.ratio, 4.081632653061225);
  close('debt effect', bridge.numerator_effect, 0);
  close('EBITDA effect', bridge.denominator_effect, 0.081632653061225);
  close('leverage headroom', bridge.after.headroom, 0.918367346938775);

  const reviews = [data.financial_review, ...data.watchlist_reviews].map(
    financials.financialReview
  );
  const watchlist = financials.creditWatchlist({
    ...tests.watchlist,
    as_of: decision,
    borrowers: reviews.map((review) => ({
      review,
      covenants: leverageTest(facade, tests, review.issuer, decision).assessment,
    })),
  });
  equal(
    'watchlist',
    watchlist.map((row) => `${row.issuer}:${row.status}`).join(),
    'Alder:low_headroom,Juniper Packaging:flagged,Spruce:clear'
  );
  // Alder: 336 / 70 = 4.8 times against 5 times.
  close('Alder headroom', watchlist[0].headroom, 0.04);

  const empty = new facade.core.MarketContext();
  const market = empty.toJson();
  empty.free();
  const cases = [
    ['february', 100_000_000, 'cash_shortfall,maturity_gap'],
    ['revised', 76_000_000, 'none'],
  ];
  for (const [name, breakEven, first] of cases) {
    const solved = financials.goalSeek(plan.model, plan[name].goal, market);
    equal(`${name} cash break-even`, Math.abs(solved.solved_value - breakEven) < 0.05, true);
    const constraint = financials.creditDownside(plan[name].downside).downside.first_constraint;
    equal(
      `${name} first constraint`,
      (constraint.constraints ?? [constraint.status]).join(),
      first
    );
  }

  const both = financials.creditDownside(data.proposed_downside);
  close('expected loss on both loans', both.base.expected_loss, 92_500);
  const [senior, second] = both.severe.recovery.claims;
  close('unpaid on A', Number(senior.shortfall.amount), 800_000);
  close('unpaid on B', Number(second.shortfall.amount), 125_000);

  const repricingInst =
    typeof repricing.instrument === 'string'
      ? JSON.parse(repricing.instrument)
      : structuredClone(repricing.instrument);
  delete repricingInst.instrument.spec.instrument_pricing_overrides.model_config.tree_steps;
  repricingInst.instrument.spec.instrument_pricing_overrides.model_config.substeps_per_day = 1;
  const repricingInstrumentJson = JSON.stringify(repricingInst);
  const horizon = (scenario) =>
    scenarios.computeHorizonReturn(repricingInstrumentJson, repricing.market, decision, scenario)
      .summary.total_return;
  const allocation = structuredClone(data.credit_allocation);
  allocation.positions[1].return_before_loss = horizon(repricing.hold);
  allocation.positions[1].stress_loss = -horizon(repricing.stress);
  const ticket = portfolio.creditAllocation(allocation);
  equal('repriced facility', ticket.position_id, 'B');
  equal('repriced limit', ticket.binding_limits.join(), 'stress_limit');
  // A separate flat-hazard discounting of the loan gives a 11.59% stress loss
  // and so USD 1,293,977 from the USD 150,000 of room, to within 0.2%. The loss
  // is per dollar of market value, so the ticket is cash spent, not principal.
  equal('repriced ticket', Math.abs(ticket.amount / 1_293_977 - 1) < 0.002, true);

  const comparison = portfolio.creditPolicies({ allocation, ...data.credit_policies });
  equal(
    'policies that fit',
    comparison.policies
      .filter((row) => row.feasible)
      .map((row) => row.policy)
      .join(),
    'no_trade,recommended'
  );
  return { repriced_facility: ticket.position_id, repriced_amount: ticket.amount };
}

export function checkCreditReview(facade, data) {
  const { econ, statements_analytics: financials, portfolio } = facade;
  const review = financials.financialReview(data.financial_review);
  const sample = econ.sample(data.sample);
  equal('issuer', review.issuer, 'Juniper Packaging');
  equal('decision date', review.as_of, '2026-02-15');
  equal('quarters', review.quarters.length, 4);
  equal('sample rows', sample.rows.length, 4);
  equal(
    'March restatement',
    sample.exclusions.find((e) => e.source_row === 4)?.reason,
    'not_released'
  );
  // Page 4 management accounts available by February 15, before restatement.
  const quarters = ['2025Q1', '2025Q2', '2025Q3', '2025Q4'];
  const ebitda = [20_000_000, 24_000_000, 26_000_000, 30_000_000];
  for (const [i, quarter] of review.quarters.entries()) {
    equal('quarter', quarter.period, quarters[i]);
    equal('filing source', quarter.observation.source, sample.rows[i].id);
    equal('balance sheet', quarter.balance_gap, 0);
    equal('cash movement', quarter.cash_gap, 0);
    equal('free cash flow', quarter.free_cash_flow_gap, 0);
    equal(
      'cash roll-forward',
      quarter.flags.some((flag) => flag.startsWith('check:cash_reconciliation:')),
      false
    );
    close('quarterly EBITDA', quarter.reported_ebitda, ebitda[i]);
    close('sample EBITDA', sample.rows[i].values[1], ebitda[i]);
  }
  const q4 = review.quarters[3];
  close('trailing EBITDA', q4.ttm.contractual_ebitda, 100_000_000);
  close('Q4 cash flow', q4.observation.free_cash_flow, 4_000_000);

  const forecast = econ.evaluateForecasts(data.evaluate_forecasts);
  equal('matched forecasts', forecast.matched, 1);
  equal('review cutoff', forecast.as_of, 20499);
  equal('September forecast', forecast.rows[0].schedule.id, 'juniper-fcf-sep');
  equal('first available actual', forecast.rows[0].actual_available, 20494);
  const { challenger, management } = forecast.summaries[0].scores;
  close('challenger MAE', challenger.mae, 2_000_000);
  close('management MAE', management.mae, 6_000_000);
  const events = econ.evaluateEvents(data.evaluate_events);
  equal('review capacity', events.capacity, 1);
  equal('observed events', events.overall.observed, 1);
  equal('model reviews', events.overall.model.reviewed, 1);
  equal('model hits', events.overall.model.hits, 1);
  equal('policy hits', events.overall.policy.hits, 0);
  equal('Juniper selected', events.decisions[0].model, true);

  const risk = financials.creditDownside(data.credit_downside);
  equal('obligor', risk.obligor_id, 'Juniper Packaging');
  equal('exposure date', risk.as_of, '2026-02-15');
  close('base EBITDA', risk.base.periods[0].observation.ebitda, 100_000_000);
  close('base leverage', risk.base.periods[0].leverage, 4);
  close('downside leverage', risk.downside.periods[0].leverage, 5);
  equal('inclusive limit', risk.downside.periods[0].breach, false);
  equal('downside breach date', risk.downside.first_breach, null);
  equal('severe breach date', risk.severe.first_breach, '2026-03-31');
  close('exposure', risk.ead, 8_000_000);
  // USD 8m exposure, 1% base expected loss and 90% severe recovery.
  close('base expected loss', risk.base.expected_loss, 80_000);
  close('severe distributions', Number(risk.severe.recovery.total_recovered.amount), 7_200_000);

  const book = data.credit_allocation;
  const trade = portfolio.creditAllocation(book);
  equal('allocation date', trade.as_of, '2026-02-15');
  close('opening expected loss', trade.before.expected_loss, 80_000);
  close('opening stress loss', trade.before.stress_loss, 800_000);
  equal('selected facility', trade.position_id, 'B');
  equal('action', trade.action, 'buy');
  close('purchase', trade.amount, 1_500_000);
  close('net uplift', trade.incremental_return, 73_500);
  // Opening cash earns USD 1.84m, facility A earns USD 560k net.
  // Buying B adds USD 75k before the USD 1,500 transaction cost.
  close('opening return', trade.before.net_return, 2_400_000);
  close('closing return', trade.after.net_return, 2_473_500);
  close('stress limit', trade.after.stress_loss, 950_000);
  const largerTicket = structuredClone(book);
  largerTicket.positions[1].minimum_ticket = 2_000_000;
  equal('alternative facility', portfolio.creditAllocation(largerTicket).position_id, 'C');

  for (const tag of ['parent', 'sector', 'rating']) {
    const incomplete = structuredClone(book);
    delete incomplete.positions[1][tag];
    rejects(`missing ${tag}`, () => portfolio.creditAllocation(incomplete));
  }
  const stale = structuredClone(book);
  stale.positions[1].as_of = '2026-02-14';
  rejects('stale position', () => portfolio.creditAllocation(stale));
  const mismatched = structuredClone(data.credit_downside);
  mismatched.severe.periods[0].date = '2026-04-01';
  rejects('misaligned test date', () => financials.creditDownside(mismatched));
  const wrongQuarter = structuredClone(data.financial_review);
  wrongQuarter.observations[3].period_end = '2025-09-30';
  rejects('wrong quarter end', () => financials.financialReview(wrongQuarter));

  return {
    issuer: review.issuer,
    as_of: review.as_of,
    quarters: sample.rows.length,
    ttm_ebitda: q4.ttm.contractual_ebitda,
    management_mae: management.mae,
    challenger_mae: challenger.mae,
    watchlist_hits: events.overall.model.hits,
    severe_breach: risk.severe.first_breach,
    facility: trade.position_id,
    amount: trade.amount,
    incremental_return: trade.incremental_return,
    ...checkRepricedReview(facade, data),
  };
}
