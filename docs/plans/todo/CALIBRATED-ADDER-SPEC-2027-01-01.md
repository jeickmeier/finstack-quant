# Calibrated Adders for Quoted Bonds and Loans: Specification

**Status:** Proposed. Nothing is built. This specifies slice CRV-6 of the
[credit curve integration plan](CREDIT-CURVE-INTEGRATION-2027-01-01.md).

**Written:** 1 January 2027, against `master` at `66ea480816`. This was a
review. No product code was changed, built or run. Every statement about
behaviour was read from the code at that revision.

**Revised:** 1 January 2027, three times. First after the owner added that the
adder must also be an option in portfolio valuation (section 4.3). Then after
the owner decided A1, A3, A6, A9 and A10. Then after the owner decided A12,
A14, A15 and A16 (sections 1.1 and 10.1).

**Goal:** A bond or term loan that carries a quote, on itself or as a price on
the market, is priced from its curve plus an adder. The adder is solved once, so that the curve and the adder
together reproduce the quote. In every run that moves a market it is then held
while the curve moves. A plain portfolio valuation solves the same adder
unless it is told not to, and checks that the curve and the adder reproduce
each price to within 1e-6, so that a book marked from an accounting system is
matched before any other analysis.

**Not goals:** a new pricing model; a change to the value a plain valuation
reports for a position whose market carries no price for it; a scenario that shocks the adder; the curve itself,
which is the [credit curve hand-off specification](CREDIT-CURVE-HANDOFF-SPEC-2027-01-01.md).

One thing does change for a plain valuation. Its values do not move, but it
can fail where it succeeds today (section 4.3).

All names are proposals.

## 1. Why

### 1.1 What the owner decided

| Date | The owner's words | What this specification takes from it |
|---|---|---|
| 1 January 2027 | "Bonds priced with a quoted spread should be calibrated to a curve with an adder and then the curve can be shocked keeping the adder the same." | The rule of this specification. The request for it adds: "This should be the case for bonds, and loans." |
| 1 January 2027 | "The adder should also be an option in the portfolio valuation as well, as we often take our prices from an accounting system and want to match prices exactly before applying other analysis" | Portfolio valuation gains the option, and reports how closely each price was matched (section 4.3). |
| 1 January 2027 | "Spread scenario shocks should only be par spread shocks that are then re-calibrated." | The curve moves only by a par spread shock and a recalibration. Nothing shocks the adder. |
| 1 January 2027 | "Yes", to whether the factor hierarchy, its attribution detail and factor stress extend to bonds priced from a quoted spread. | Scenario, factor stress and attribution runs are all in scope. |
| 1 January 2027 | "All", to whether all quoted bonds and loans are held or only those on a credit curve (A1). | Every quoted bond and loan is held, at its adder, its OAS or its Z-spread (section 2). |
| 1 January 2027 | "Request includes them with instrument_id and price on marketcontext", to where prices come from (A3). | A price is part of each day's market, by instrument id (section 4.11). |
| 1 January 2027 | "Ok to retire", to whether the flat instrument spread shock is retired (A6). | It is removed (section 4.4). |
| 1 January 2027 | "Value is the quotes", to what a valuation reports for a quoted position (A9). | A quoted position is reported at the value its quote gives (section 4.3). |
| 1 January 2027 | "Accounting prices are market convention prices as of date. Typically they are for settlement-date", to what date a price is for (A10). | A price is read as a quote is read today, for settlement by the instrument's convention (section 4.3). |
| 1 January 2027 | "Should be on by default", to whether the adder's solve in a valuation is a switch that is off by default (A12). | The solve and the match check run unless a valuation turns them off (section 4.3). |
| 1 January 2027 | "Prices are stored on the market context", to how a price is held on the market (A14). | The place is settled. The key and the unit are still my proposal (section 4.11). |
| 1 January 2027 | "Its own quote. Calibration should set the market plus adder to the same.", to which quote is used when an instrument carries its own and the market carries a price for it (A15). | The instrument's own quote is used, and the adder is solved to that same quote (section 4.11). |
| 1 January 2027 | "Must price to within 1e-6", to what counts as matched (A16). | The curve and the adder must reproduce the quote to within 1e-6 (section 4.3). |
| 22 December 2026 | "Oas is the whole spread that is option adjusted, market standard doesn't add a hazarad spread back to get a whole spread number." | The adder is not an OAS and is never called one. |
| 11 December 2026 | "the only valid market cs01 is the quote bumps and recalibrate." | The adder is held through the same quote bump that CS01 uses. |

Three readings are mine and are not confirmed.

- The key a price is stored under, and that it is a clean price in percent of
  par. The owner said where prices are stored, not how (A14).
- The unit of 1e-6. It is read as a price in percent of par (A16).
- "Calibration should set the market plus adder to the same" is read as: the
  adder is solved to the quote that is used, which is the instrument's own
  when it has one (A15).

### 1.2 What happens today

The adder exists. It is used only inside risk measures.

**Risk measures hold it.** A bond or loan with a quote is copied, its quote is
cleared, and the spread that reproduces the quote is set on the copy. The
measure bumps a curve and reprices the copy. See the bond's
[`resolve_pinned_bond`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/risk_view.rs#L98)
and the loan's
[`pinned_loan`](../../../finstack-quant/valuations/fixed-income/src/term_loan/metrics/risk_view.rs#L97).
The accepted records require it:
[VALUATIONS-BONDS-12](../../decisions/financial/valuations-bonds/12-spread-quotes.md)
as amended on 22 December 2026,
[VALUATIONS-BONDS-15](../../decisions/financial/valuations-bonds/15-curve-risk.md)
item 2, and the term loan record
[08](../../decisions/financial/valuations-other-fixed-income/08-term-loan-pricing.md)
item 8.

**Ordinary pricing reads the quote, and what it does depends on the quote.**
The bond's rule is one chain
([`compute.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/pricing/quote_conversions/compute.rs#L349),
[`pricing.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/types/pricing.rs#L245)).

| Quote on a bond | Ordinary pricing | When rates move | When the credit curve moves |
|---|---|---|---|
| A price or a yield. | A fixed settlement amount. | The value does not move. | The value does not move. |
| A spread: Z-spread, OAS, discount margin, I-spread or asset swap spread. | The bond is repriced at the quoted spread on the curves it is given. | The value moves. | The value does not move. The hazard curve is not read. |

A fixed settlement amount is still carried from settlement to the valuation
date on the curves
([`quote_dirty_at_as_of_for_model`](../../../finstack-quant/valuations/fixed-income/src/bond/pricing/settlement.rs#L618)),
so it moves a little when there are days between the two. A loan with a quoted
clean price is fixed in the same way, and a loan with a quoted OAS is priced on
the tree at that spread
([`price_callable`](../../../finstack-quant/valuations/fixed-income/src/term_loan/pricing/tree_engine.rs#L1049)).

**Runs use ordinary pricing.** Portfolio valuation prices each position through
[`price_with_metrics`](../../../finstack-quant/portfolio/src/evaluation/executor.rs#L327).
Scenario revaluation goes through the same call. Factor stress and the factor
sensitivity engines price through a second function,
[`raw_pv_in_base`](../../../finstack-quant/portfolio/src/fx.rs#L277).
Attribution prices the request's instrument directly. All of it is ordinary
pricing. The second function was traced for a bond and a loan, and it reaches
the same quote rule as the first
([bond](../../../finstack-quant/valuations/fixed-income/src/bond/types/traits.rs#L289),
[loan](../../../finstack-quant/valuations/fixed-income/src/term_loan/types.rs#L1156)).
No file in `attribution`, `scenarios`, `portfolio`, `factor` or `calibration`
names the adder or the risk view.

So a quoted bond or loan has a CS01, and no run moves its value when its credit
curve moves. One quoted by a price or a yield does not move under a rates shock
either. The owner's case, a bond priced with a quoted spread, moves with rates
and ignores its credit curve. The risk report and the run disagree about the
same position. The portfolio's factor sensitivities disagree with it too
(section 4.6).

### 1.3 Two adders, two names

The factor model already has an adder. It is an issuer's spread that the factor
levels do not explain
([`LevelsAtDate.adder`](../../../finstack-quant/factor/src/credit/decomposition.rs#L90),
[`CreditStepKind::Adder`](../../../finstack-quant/attribution/src/credit_cascade.rs#L141)).

This specification is about a different thing: one instrument's spread over its
own curve. To keep them apart:

| Name here | What it is | Where it lives today |
|---|---|---|
| **Issuer adder** | An issuer's curve less what the factor levels explain. | The factor model and Attribution's credit detail. |
| **Instrument adder** | What one bond's or loan's quote pays beyond its curve's default losses. | The field `curve_fit_spread` on [`Bond`](../../../finstack-quant/valuations/fixed-income/src/bond/types/definitions.rs#L205) and [`TermLoan`](../../../finstack-quant/valuations/fixed-income/src/term_loan/types.rs#L264). |

The field name `curve_fit_spread` has nothing to do with the `curve_fit` crate.
Section 10 proposes a new name (A8).

## 2. What is held, for which instrument

The instrument adder is one of three things a quoted instrument can be held at.
Which one depends on whether the model reads a hazard curve. Each row below was
taken from the code. The owner decided that every quoted bond and loan is held
(A1). A quote is the instrument's own, or else a price on the market for its
id (section 4.11).

### 2.1 Bonds

The model is the one the run selects, else the bond's default
([`default_pricing_model`](../../../finstack-quant/valuations/fixed-income/src/bond/types/pricing.rs#L75)).
A bond with a `credit_curve_id` defaults to `hazard_rate`, or to `rates_credit`
when it has exercise rights or rates-credit inputs.

| Bond | Quote | Held at | Source |
|---|---|---|---|
| The model reads a hazard curve (`hazard_rate` or `rates_credit`). | Any price-driving quote. | **The instrument adder** over the hazard curve. | [`risk_view.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/risk_view.rs#L110) |
| The model does not read a hazard curve (`discounting` or `tree`). | Any price-driving quote. | Its OAS, the whole spread over the risk-free curve. | [`risk_view.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/risk_view.rs#L113) |
| Any model. | None. | Nothing. It is priced on its curves. | [`risk_view.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/risk_view.rs#L107) |

The price-driving quotes are a dirty price, a clean price, a yield to maturity
or to worst, a Z-spread, an OAS, a discount margin, an I-spread, an asset swap
spread and a Japanese simple yield. Each is turned into one settlement amount
([`settlement_dirty_from_quote_overrides`](../../../finstack-quant/valuations/fixed-income/src/bond/pricing/quote_conversions/compute.rs#L335)),
and the adder is solved to that amount
([`curve_fit_spread`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/price_yield_spread/oas.rs#L60)).
A bond quoted by its OAS is converted too, because an OAS already contains the
default risk that a credit shock moves.

### 2.2 Term loans

The model is the one the run selects, else the loan's default
([`default_model`](../../../finstack-quant/valuations/fixed-income/src/term_loan/types.rs#L1120)).
A loan with a `credit_curve_id` defaults to the tree.

| Loan | Quote | Held at | Source |
|---|---|---|---|
| Tree, with a `credit_curve_id`. | A clean price or an OAS. | **The instrument adder** over the hazard curve. | [`tree_pinned_loan`](../../../finstack-quant/valuations/fixed-income/src/term_loan/metrics/risk_view.rs#L52), [`curve_fit_spread`](../../../finstack-quant/valuations/fixed-income/src/term_loan/pricing/tree_engine.rs#L1186) |
| Tree, with a `credit_curve_id`. | Any other quote. | An error: the tree needs a clean price or an OAS. | [`tree_engine.rs`](../../../finstack-quant/valuations/fixed-income/src/term_loan/pricing/tree_engine.rs#L1222) |
| Tree, no credit curve. | A clean price or an OAS. | Its OAS. | [`oas_pinned_loan`](../../../finstack-quant/valuations/fixed-income/src/term_loan/metrics/risk_view.rs#L31) |
| Discounting. | A clean price or a Z-spread. | Its Z-spread. | [`discounting_pinned_loan`](../../../finstack-quant/valuations/fixed-income/src/term_loan/metrics/risk_view.rs#L72) |
| Discounting. | An OAS. | An error: an OAS needs the tree. | [`pinned_loan`](../../../finstack-quant/valuations/fixed-income/src/term_loan/metrics/risk_view.rs#L97) |
| Any model. | None. | Nothing. | [`pinned_loan`](../../../finstack-quant/valuations/fixed-income/src/term_loan/metrics/risk_view.rs#L97) |

A callable loan decides its calls at the adder
([`outcomes`](../../../finstack-quant/valuations/fixed-income/src/term_loan/pricing/tree_engine.rs#L965)).
So in a run the chance of a call responds to a curve shock while the adder is
held.

### 2.3 What rides a credit curve

Only the first row of each table rides a credit curve. A bond or loan with no
`credit_curve_id` has no credit curve, and a credit shock cannot reach it.

The owner's rule is that a quoted bond is calibrated to a curve. This
specification reads that as follows, and puts it to the owner as A2.

- A quoted bond or loan takes part in credit runs when its definition names a
  credit curve. The curve can be the issuer's own, or a curve derived from a
  fitted cohort curve by the hand-off specification.
- No run assigns a curve to an instrument.
- A run lists each quoted position that names no credit curve, so that the gap
  is visible.

With the flat spread shock removed (section 4.4), a bond or loan that names no
credit curve takes no spread shock in any run. It moves with rates and with
time only.

Naming a credit curve changes two things on a bond today, and both are
intended. Its default model becomes one that reads the curve. It also stops
accepting the flat instrument spread shock
([`scenario_spread_shock_supported`](../../../finstack-quant/valuations/fixed-income/src/bond/types/traits.rs#L364)).

## 3. Where it lives

### 3.1 What decides the placement

- The field and both solves are private to `valuations/fixed-income`.
- Valuation and runs live in `portfolio`, `attribution` and `scenarios`. They
  hold each instrument as a shared `dyn Instrument` and do not know its type.
- The one crate below all of them is `valuations/core`, which owns the
  [`Instrument`](../../../finstack-quant/valuations/core/src/instruments/traits/instrument.rs#L197)
  trait.
- The adder must be solved on the opening market. A solve on a shocked market
  would reproduce the quote again and cancel the shock.

### 3.2 Candidates

| Candidate | Result |
|---|---|
| **A. One method on `Instrument` that returns the held copy.** Bonds and loans provide it with the code their risk measures use now. A valuation or a run calls it once. | One solver. Callers stay unaware of instrument types. |
| B. Each caller recognises bonds and loans and holds them itself. | Three crates learn fixed-income types, and the rule is written three times. |
| C. Ordinary pricing holds the adder whenever a quote is present. | It would solve on whatever market it is given, so a shocked market would pin the quote again. |
| D. The adder becomes a field the author supplies. | The author cannot know it. The records say risk calculations set it. |

### 3.3 Decision

Candidate A.

## 4. Design

### 4.1 The held copy

```rust
/// This instrument with its quote replaced by the spread that reproduces it.
///
/// `None` when the instrument carries no quote.
fn held_at_quote(
    &self,
    market: &MarketContext,
    as_of: Date,
    options: &PricingOptions,
) -> Result<Option<Arc<dyn Instrument>>>;
```

- The default returns `None`. `Bond` and `TermLoan` return the copy that
  section 2 describes.
- It is solved on the market, the date, the model and the pricer registry it is
  given. A caller that prices with no options passes the defaults, which select
  the instrument's default model.
- The quote it solves to is the instrument's own, or else the price on the
  market it is given (section 4.11).
- Risk measures call the same method, so there is one solver.
- A copy held at an adder carries no quote. A risk measure run on it finds no
  quote, solves nothing, and uses the adder already on it
  ([`cs01.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/cs01.rs#L170)).
  So one solve serves a whole run.
- A copy can be handed on safely. Called on a copy held at an adder, the method
  returns `None`. Called on a copy held at an OAS, it solves nothing, because a
  quoted OAS is used as given. Neither reads a price from the market, because
  a held copy's own spread comes first (section 4.11).

**The solve's inputs are narrowed.** The bond's solve takes a metric request
today. It reads the model, the pricer dispatch, an OAS the request has already
computed, and the request's caches
([`spread_from_quote`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/price_yield_spread/oas.rs#L103)).
The method is given a market, a date and
[`PricingOptions`](../../../finstack-quant/valuations/core/src/instruments/traits/pricing_options.rs#L22),
which carry the model and the pricer registry. The solve is rewritten to take
those. Layer 1 is complete only when every risk measure returns the same number
through the method as it did before.

**The copy is never serialised.** The field is skipped on the wire by design
([guard](../../../finstack-quant/valuations/tests/instruments/serde_skip_guard.rs#L15)).
A held copy written to JSON and read back has no quote and no adder. It would
then be priced on its curves alone, with no error. Two places turn an
instrument to JSON inside a run.

- Attribution's envelope entry parses its instrument from JSON before it runs
  ([`execution.rs`](../../../finstack-quant/attribution/src/execution.rs#L103)).
  That is safe. The copy is made after the parse.
- A scenario shock on a leg of a composite writes the leg back as JSON
  ([`instruments.rs`](../../../finstack-quant/scenarios/src/adapters/instruments.rs#L184)).
  A held leg would lose its adder there. A quoted bond or loan inside a
  composite is out of the first layers (section 9).

Results and returned portfolios carry the original instruments.

### 4.2 The rule for runs

A run prices a position on an opening market and on at least one other market
or date. Every run first replaces each instrument with its held copy, on the
run's opening market and date. Every price in the run, the opening one
included, uses the copy. A run has no option to skip this.

There is one exception. Attribution of a recorded close that has a closing
price takes its closing value at the closing adder (section 4.5). For a
portfolio, the step that prices both ends
([`prepare_endpoints`](../../../finstack-quant/portfolio/src/attribution/engine.rs#L342))
makes that second solve. Otherwise the total would leave out the instrument's
own part, and would not equal the change in the marks.

**Where the step sits.** In `portfolio` a position is priced by two functions.
Valuations, scenarios and attribution go through the executor's
[`price_with_metrics`](../../../finstack-quant/portfolio/src/evaluation/executor.rs#L327)
call. Factor stress and the factor sensitivity engines go through
[`raw_pv_in_base`](../../../finstack-quant/portfolio/src/fx.rs#L277). Neither
knows which market is the opening one, so the step cannot sit inside either.
It is one function in `portfolio` that takes a position, an opening market and
a date, and returns the held instrument, or the original when the method
returns `None`. Each entry below calls it before it prices anything.
`attribution` and `scenarios` call the instrument's method directly.

**The entries.** They come from two searches of `portfolio`, `scenarios`,
`attribution` and `factor`, outside tests. The first was for code that
registers a market with the evaluation plan, or calls `price_with_metrics`,
`raw_pv_in_base` or `value_raw_with_currency`. The second was for
Attribution's direct `value` calls. The table is what those patterns find. It
is not a proof that nothing else prices. "Read" means the function was read.
"Search" means it was found and not read. Its row is then the rule applied to
what its name and signature show, and it is read before its layer starts.

| Entry | What it is | Opening market | Layer | Basis |
|---|---|---|---|---|
| [`apply_scenario_and_revalue`](../../../finstack-quant/portfolio/src/scenarios.rs#L262), [`attribute_scenario_pnl`](../../../finstack-quant/portfolio/src/scenarios.rs#L498), [`scenario_pnl`](../../../finstack-quant/portfolio/src/scenarios.rs#L672) | A scenario on a portfolio. | The market before any operation. | 4 | Read |
| [`stress_pnl_and_market`](../../../finstack-quant/portfolio/src/factor_model/whatif.rs#L362) | A factor stress. | The market before the stress. | 4 | Read |
| [`compute_sensitivities`](../../../finstack-quant/portfolio/src/sensitivity/delta_engine.rs#L111) | Factor sensitivities, by bumping a market and repricing. | The market it is given. | 4 | Read |
| [`compute_pnl_profiles`](../../../finstack-quant/portfolio/src/sensitivity/repricing_engine.rs#L294), [`exposure`](../../../finstack-quant/portfolio/src/factor_model/model/engine.rs#L933) | The other two sensitivity sites that call `raw_pv_in_base` on a bumped market. | The market each is given. | 4 | Search |
| [`price_for_carry`](../../../finstack-quant/scenarios/src/adapters/time_roll.rs#L269) | The carry of a roll in time, inside a scenario. | It prices the instruments the scenario was given, so it follows the entry that called the scenario. | 4 | Search |
| [`attribute_portfolio_pnl`](../../../finstack-quant/portfolio/src/attribution/engine.rs#L731) | Attribution of a portfolio. It prices both ends itself ([`prepare_endpoints`](../../../finstack-quant/portfolio/src/attribution/engine.rs#L342)) and hands them to each request. | The opening market and date. | 5 | Read |
| [`AttributionRequest`](../../../finstack-quant/attribution/src/api.rs#L50) | Attribution of one instrument, by any of its four methods. Each prices the request's instrument. | The opening market and date. | 5 | Read for the request and its end values. Search for the four methods. |
| [`compute_horizon_return`](../../../finstack-quant/scenarios/src/horizon.rs#L96) | A horizon return. | The opening market and date. | 5 | Read |
| [`girr_quote_delta`](../../../finstack-quant/portfolio/src/frtb/girr_quotes.rs#L240), [`csr_quote_delta`](../../../finstack-quant/portfolio/src/frtb/csr_quotes.rs#L314) | FRTB sensitivities to rates and credit quotes, each by a quote shock and a repricing. | The centre market. | 7 | Search |
| [`portfolio_exposure_profile`](../../../finstack-quant/portfolio/src/exposure.rs#L568) | Exposure over simulated future dates. | The market on the portfolio's date. | 7 | Search |

Whether the layer 7 entries hold is A13.

**What is not a run.**

- [`revalue_affected`](../../../finstack-quant/portfolio/src/valuation.rs#L518)
  reprices, on a new market, the positions of an earlier valuation that a
  change reaches. Its contract is that the result equals a full valuation on
  the new market, and it falls back to a full valuation when the earlier one
  kept no market. It is a plain valuation done in part. It holds nothing from
  the earlier market and follows the valuation option (section 4.3). A caller
  who wants the adder held between the two markets uses a scenario entry.
- Replay
  ([`evaluate_snapshots`](../../../finstack-quant/portfolio/src/replay.rs#L297),
  found by search) values one portfolio on each of a series of dated markets.
  Each date is a plain valuation on that date's market, which can carry that
  date's prices (section 4.11). Holding an adder from one date to the next is
  the backtesting engine's rule (section 9).
- [`value_portfolio_at`](../../../finstack-quant/portfolio/src/valuation.rs#L461),
  [`primitive_exposures`](../../../finstack-quant/portfolio/src/primitive.rs#L80)
  and [`optimize`](../../../finstack-quant/portfolio/src/optimization/lp_solver.rs#L1350)
  each register one market. The last two were found by search.
- An instrument's own risk measures already hold.

Three consequences follow.

- **No shock, no profit or loss.** Both legs price the same copy, so a run
  that moves nothing reports exactly zero for every position. Factor stress
  reuses opening values for positions a stress does not touch. That is only
  right if the opening leg used the copy too.
- **The opening value is the copy's value.** It can differ from the value a
  plain valuation reports by the match difference of section 4.3. A run's
  profit or loss is the difference of two copy values, so it does not carry
  that difference.
- **The run and the risk report agree.** A par spread shock in a scenario moves
  a quoted bond by what its CS01 measures, because both hold the same adder on
  the same recalibrated curve.

The backtesting engine is planned, not built. The same rule fits it: hold the
adder from the day of the last quote, and solve again when a new quote arrives.
That belongs to its plan.

### 4.3 Portfolio valuation: matching prices

The owner marks books from an accounting system and wants those prices matched
before other analysis. A plain valuation moves no market, so holding is an
option there and not the rule.

**What a valuation does today.** A position quoted by a price is already worth
that price, because ordinary pricing returns the quoted amount (section 1.2).
Its risk measures already hold the adder. Three things are missing: the adder
itself, a check that the curve and the adder reproduce the price, and a report
of the positions where they do not.

**The option.**
[`PortfolioValuationOptions`](../../../finstack-quant/portfolio/src/valuation.rs#L323)
gains one switch. The owner decided that it is on by default (A12). With it
off, a valuation does what it does today for a position whose market carries
no price. A price on the market is read whatever the switch says
(section 4.11).

On by default has two effects on every valuation of a book that holds quoted
bonds or loans. It makes one more solve for each of them (section 4.10). And a
solve that fails, or a match outside the bound, fails the valuation, because
`strict_risk` is on by default too.

**A valuation that succeeds today can fail.** Three defaults meet: the solve
is on, the bound is 1e-6, and `strict_risk` is on. So any quoted bond or loan
whose curve and adder do not reproduce the value its quote gives fails a plain
valuation that succeeds today. One such case is known from reading: a bond on
`discounting` with a payment between the valuation date and settlement
(below). Three were not read: a bond on `rates_credit`, a loan, and a bond on
a credit curve quoted by a spread.

The owner's words make the match a requirement: "Calibration should set the
market plus adder to the same." So layer 3 is complete only when every row of
section 2 meets the bound. Where a row does not, its solve is changed to aim
at the value ordinary pricing reports, so that the two agree by construction.

**The switch inside a run.** A run does not use the switch. Its holding step
has already made the solve (section 4.2), and a run makes no match report. So
every run values with the switch off. That includes
`apply_scenario_and_revalue`, which takes the caller's options.

Five places outside tests build the options by hand, so each must state the
new field:
[`scenario_pnl`](../../../finstack-quant/portfolio/src/scenarios.rs#L682),
the [exposure profile](../../../finstack-quant/portfolio/src/exposure.rs#L635),
the [FRTB rates centre](../../../finstack-quant/portfolio/src/frtb/girr_quotes.rs#L306),
[Attribution's end values](../../../finstack-quant/portfolio/src/attribution/engine.rs#L328)
and the [optimiser](../../../finstack-quant/portfolio/src/optimization/lp_solver.rs#L1384).
The first four are runs and state it off. Off also leaves layers 5 and 7 as
they are today until they are built. The optimiser values one market and
reports no valuation, and its values are the same either way (A9). It states
it off too. That is my proposal.

**What it does.** For each quoted bond and loan, the held copy is solved on the
valuation market and date and priced once.

- The position's value is the value its quote gives. The owner decided this:
  "Value is the quotes" (A9). The solve cannot move the book off its marks.
- Requested measures are computed as today, on the original instrument. They
  already hold the adder. The default request is the value and `dv01`
  ([`RequestedMetrics`](../../../finstack-quant/portfolio/src/valuation.rs#L217)).
- The held copy supplies the match report.

**What it reports.** One row for each quoted position: the value its quote
gives, the value of the held copy, the match difference between the two in
currency and as a price per 100 of face, and
what was held (the instrument adder, the OAS or the Z-spread). The row says
whether the quote is the instrument's own or a price on the market, and which
date it was read for, settlement or valuation. A quoted position with no
credit curve is marked as such.

**What "matched" means.** The match difference is the held copy's value less
the value the quote gives, for the same position on the same market and date.
Both are outputs of production pricing. The difference is taken on unrounded
values, and production code states it as a price per 100 of face, so that a
check against the bound reads an output and divides nothing.

The owner set the bound: "Must price to within 1e-6" (A16). This
specification reads it as a price in percent of par. The match difference,
stated per 100 of face, must be smaller than 1e-6 in size. On a position of
100 million that is one unit of currency. The unit is my reading.

The solve as it stands should meet the bound. The spread is solved to one
millionth of a basis point
([`oas_solve.rs`](../../../finstack-quant/valuations/fixed-income/src/oas_solve.rs#L14)).
A price moves by about its duration times an error in the spread. So at a
duration of 7 the price differs by about 7e-8 per 100, and the bound is
reached only at a duration near 100. That is my arithmetic. Nothing was run.

The solve's own guard is much looser. It rejects a solve only when the
repriced value misses the target by more than five parts in ten thousand
([`oas_solve.rs`](../../../finstack-quant/valuations/fixed-income/src/oas_solve.rs#L30)).
So the valuation makes its own check against 1e-6. The bound is one figure for
every model. Whether a model priced by simulation can meet it was not
established (section 11).

**When a position does not match.** The solve and the match sit beside the
position's value, as a requested risk measure does, so they follow the same
existing switch
([`strict_risk`](../../../finstack-quant/portfolio/src/valuation.rs#L337)).
With it set, which is the default, a solve that fails or a match difference
outside the tolerance fails the valuation. With it not set, the position keeps
its value, its row carries the failure, and it is listed with the other
degraded positions.

One case was read to the end. For a bond on `hazard_rate` or `tree`, ordinary
pricing finds the quoted value by solving a spread on the buyer's claim to the
quoted amount, and the held copy's spread is solved on the same claim to the
same amount. The two values then differ by no more than the solve's error. On
`discounting`, ordinary pricing carries the quote from settlement by a fixed
rule, and the held copy is priced at its OAS. The two can differ by more when a
payment falls between the valuation date and settlement. `rates_credit` and
loans were not read to this depth (section 11).

**Where the prices come from.** The owner decided A3: the request includes
them on the market, by instrument id. Section 4.11 specifies it. Reading a
price from the market does not depend on the switch. A position is worth its
price whether the switch is on or off. The switch adds the adder's solve and
the match report.

**What date a price is for.** The owner decided A10: an accounting price is a
market convention price as of the date, and is typically for the settlement
date. That is how a quote is read today: for the settlement date when the
instrument has a settlement convention, and for the valuation date when it has
none
([`market_quotes.rs`](../../../finstack-quant/valuations/core/src/instruments/pricing_overrides/market_quotes.rs#L193)).
So no new form of price is added.

**Later analysis.** Every run holds on its own opening market (section 4.2). A
scenario, a stress or an attribution started from the same market and date
solves the same adders. Its opening values are the held copies' values, which
the bound keeps within 1e-6 in price of the valuation's. Passing a
held book from one call to the next, to save the second solve, is A11.

### 4.4 What moves, and what is held

- The credit curve moves by a par spread shock and a recalibration, from any
  of the three places that do it today.
- The adder is held through a credit shock, a rates shock, a recovery shock and
  a roll in time. The recovery rule of 11 December 2026 is unchanged: hold the
  quotes, shock recovery, recalibrate.
- No scenario operation, factor or stress moves an instrument adder.

**The flat instrument spread shock is removed.** The owner decided A6, which
is D14 of the plan. The shock adds basis points to a bond's Z-spread, and it
is defined only for a bond with no options, no credit curve and no quote other
than a Z-spread
([`pricing.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/types/pricing.rs#L214)).
A held copy of such a bond carries an OAS, so once bonds are held the shock
would reach only bonds with no quote at all.

A search finds what goes with it.

- The two scenario operations, by attribute and by type
  ([`operations.rs`](../../../finstack-quant/scenarios/src/spec/operations.rs#L449)),
  with their validation, adapter and engine code.
- The field `scenario_spread_shock_bp`
  ([`ScenarioPricingOverrides`](../../../finstack-quant/valuations/core/src/instruments/pricing_overrides/metric_overrides.rs#L331)).
  It is part of every instrument's wire shape, so every instrument's schema,
  stub and generated type changes.
- The trait method
  [`scenario_spread_shock_supported`](../../../finstack-quant/valuations/core/src/instruments/traits/instrument.rs#L369)
  and the bond's code behind it.
- Their bindings, tests and benchmarks.

The `svb_2023` template uses the shock to widen one sector by 150 basis points
([template](../../../finstack-quant/scenarios/data/templates/svb_2023.json#L65)).
It selects instruments by an attribute. Its replacement is the existing
hierarchy curve shock with the par CDS kind
([`HierarchyCurveParallelBp`](../../../finstack-quant/scenarios/src/spec/operations.rs#L575)),
which selects credit curves through the market's hierarchy. So the template
then needs a market whose hierarchy places the sector's credit curves, and
bonds that name those curves.

### 4.5 Attribution between two dates

Attribution prices one instrument on an opening and a closing market. A quote
sits on the instrument and has no date. So there is one quote today, and it is
used at both ends.

A bond or loan is the same instrument at both ends. Attribution can price a
different opening version of an instrument, but only for opening model
parameters, which exist for structured credit and convertibles
([`ModelParamsSnapshot`](../../../finstack-quant/attribution/src/model_params.rs#L19)),
and for dated records, which variance swaps and Asian options carry
([`recorded_at`](../../../finstack-quant/valuations/core/src/instruments/traits/instrument.rs#L1004)).
So one held copy serves both ends.

**With one quote.** The adder is solved at the opening date and held. The
closing value is the model's value on the closing market. The move in value is
explained by the curves, carry and time. The instrument's own part is zero.
This is every simulated close, such as a horizon or a scenario roll, and every
run with no closing quote.

**With two quotes.** The opening quote is the price on the opening market, and
the closing quote is the price on the closing market (section 4.11). A second
adder is solved at the closing date, on the closing market, from the closing
quote. The instrument's own part is the value at the closing adder less the
value at the opening adder, both on the closing market. It is taken after the
curve moves, so the parts the curves explain do not change.

**What makes a close real.** A market made from the opening one keeps its
prices. So a simulated closing market still carries the opening price. Read as
a closing quote, that price would pull the closing value back to the opening
mark, and the instrument's own part would cancel the whole move of the curves.
So a closing price is read only for a recorded close. The request already says
which it is
([`simulated_closing`](../../../finstack-quant/attribution/src/api.rs#L99)).
The horizon return sets it
([`horizon.rs`](../../../finstack-quant/scenarios/src/horizon.rs#L473)),
and so does the portfolio's attribution of a scenario
([`scenarios.rs`](../../../finstack-quant/portfolio/src/scenarios.rs#L559)).
The portfolio's attribution between two markets does not
([`engine.rs`](../../../finstack-quant/portfolio/src/attribution/engine.rs#L750)),
so it is a recorded close. A simulated close has one quote, whatever its
market holds.

A recorded close whose market was copied from the opening one, with no new
price, reports a price that did not change. That is what its inputs say.

An instrument that carries its own quote has one quote, used at both ends
(A15).

How the own part is shown is A4.

**With a factor model.** The credit detail explains the curve's move in order:
the generic level, each hierarchy level, the issuer adder, then the curve's
shape
([`credit_cascade.rs`](../../../finstack-quant/attribution/src/credit_cascade.rs#L133)).
The instrument adder's part comes after all of them. Every step before it is
still a par spread move, as the rule of 11 December 2026 requires.

### 4.6 Factor stress and factor sensitivities

The portfolio does not take a position's factor sensitivity from its CS01. It
bumps a market up and down and reprices the position on each
([`compute_factor_column`](../../../finstack-quant/portfolio/src/sensitivity/delta_engine.rs#L37)).
A credit factor's bump moves the credit curves
([`bump_factor_market`](../../../finstack-quant/portfolio/src/sensitivity/delta_engine.rs#L174)).
The repricing is ordinary pricing.

So today, as read and not run:

- A position quoted by a price or a yield is worth nearly the same on both
  bumped markets. It shows almost no sensitivity to any rates or credit factor.
- A position quoted by a spread shows a rates sensitivity and no credit
  sensitivity.

The sensitivity engines therefore hold too. They are entries in section 4.2.
With held copies a credit factor sensitivity holds the adder while the credit
curve moves, as CS01 does, and a factor stress loss agrees with the
sensitivities that explain it.

### 4.7 Term loans

The rule is the same. Three points are specific to loans.

- **Quotes.** On the tree a loan is held from a clean price or an OAS. Any
  other quote on a loan with a credit curve is an error today. That stays.
- **Calls.** Calls are decided at the adder, as section 2.2 says.
- **Curve and recovery.** A loan takes its recovery from its hazard curve
  ([`tree_engine.rs`](../../../finstack-quant/valuations/fixed-income/src/term_loan/pricing/tree_engine.rs#L891)).
  A curve derived from an issuer's bonds carries a bond's recovery. A secured
  loan of the same issuer usually recovers more. The adder absorbs the
  difference on the opening date, and the loan then moves too much under a
  shock. Which curve a loan should name is A5.

### 4.8 The basis of the adder

The bond's adder is documented as continuously compounded. The loan's is
applied on the tree with the loan's spread compounding
([`lattice_spread`](../../../finstack-quant/valuations/fixed-income/src/term_loan/pricing/tree_engine.rs#L595)).
The two are not on one basis. That has no effect on any value, because each is
used only by the model that solved it. It matters only if the adder is shown
(A7). The spread basis helper of the hand-off specification (its section 4.9)
would then put the two on one basis.

### 4.9 Errors and reports

| Condition | Result |
|---|---|
| The adder has no solution. | The error the risk measure gives today. A valuation or run treats it as it treats any position it cannot price. |
| A loan on the tree with a credit curve and a quote other than a clean price or an OAS. | The existing error. |
| A match difference is outside the bound of 1e-6, in a valuation. | Under `strict_risk`, an error that names the position and the difference. Otherwise the position keeps its value and its row carries the failure (section 4.3). |
| A quoted position names no credit curve. | Not an error. It is held at its OAS or Z-spread and listed in the report. |
| A quoted bond or loan is a leg of a composite. | Not held in the first layers. Listed in the report. |
| A price on the market is not a finite positive number. | An error that names the instrument. |
| An instrument carries its own quote and the market carries a price for it. | Not an error. The instrument's own quote is used, and the position is listed (A15). |
| The market carries a price for an instrument that is not a bond or a loan. | Not used. Listed in the valuation. |
| A scalar shock names the key of a price. | An error, as for a fixing. |

### 4.10 Cost

A run makes one solve for each quoted bond or loan, and every price and measure
in the run reuses it. A solve on a tree reprices a prepared tree many times,
and a bond on the rates and credit model is the costliest.

A valuation makes one solve for each quoted bond or loan, for the held copy,
unless the option is turned off. A requested measure that holds the adder
makes its own solve on the original instrument, as it does today. So such a
position is solved twice, and with the option on by default that is the cost
of every valuation. One way to share the solve is to take the held copy's
value from the same measure request that computes the risk measures, which
already solves for them. It was not designed (section 11).

Nothing is stored between calls unless A11 is accepted.

### 4.11 Prices on the market

The owner decided A3: "Request includes them with instrument_id and price on
marketcontext". A price for an instrument is part of that day's market.

**What exists.** The market already holds scalars by id
([`insert_price`](../../../finstack-quant/core/src/market_data/context/insert.rs#L294),
[`get_price`](../../../finstack-quant/core/src/market_data/context/getters.rs#L318)).
Equity spots and other levels live there. Fixings are kept under a reserved
prefix ([`fixings.rs`](../../../finstack-quant/core/src/market_data/fixings.rs#L16)).

**Storage.** A price is a scalar in that store, under a reserved key built
from the instrument's id, in the way a fixing's key is built. Its value is a
clean price in percent of par, which is the unit of the existing quote field
([`quoted_clean_price_pct`](../../../finstack-quant/valuations/core/src/instruments/pricing_overrides/market_quotes.rs#L33)).
The owner confirmed the place: "Prices are stored on the market context"
(A14). The key and the unit are still my proposal. The reserved key keeps a
price
apart from a spot with the same id, and lets a scalar shock refuse it as it
refuses a fixing
([`ops_bump.rs`](../../../finstack-quant/core/src/market_data/context/ops_bump.rs#L75)).

**The quote rule.** Ordinary pricing of a bond or a loan finds its quote in
this order.

1. Its own held spread or its own quote, when it has one.
2. Else the price on the market for its id, read as a clean price quote.
3. Else none. It is priced on its curves.

The rule does not depend on the valuation switch of section 4.3.

**Why the instrument comes first.** A market made from another keeps its
prices
([`market_context.rs`](../../../finstack-quant/core/src/market_data/context/market_context.rs#L474)).
Scenario, stress and bump code change the market they are given and do not
start a new one, as far as a search shows. So a shocked market still carries
the opening price. A held copy must not read it, or it would return to its
mark and cancel the shock. All three held forms carry their own spread: the
adder, a quoted OAS, or for a loan on discounting a quoted Z-spread. With the
instrument first, none of them reads the market's price.

The owner decided the order (A15): "Its own quote. Calibration should set the
market plus adder to the same." So the adder is solved to the quote that is
used: the instrument's own when it has one, else the price on the market. A
position that has both is listed.

**What date it is for.** Section 4.3 (A10).

**Other instruments.** An accounting feed covers a whole book. A price for an
instrument that is not a bond or a loan is not used in the first layers
(section 9). A valuation lists each such price, so that none is dropped
without a word.

**What a position depends on.** A bond or loan names the key of its price
among the scalars it depends on
([`market_scalar_ids`](../../../finstack-quant/valuations/core/src/instruments/dependencies.rs#L201)).
A changed price then marks the position for repricing, and `revalue_affected`
keeps its contract.

**Where the read goes.** One function in `valuations/core` returns an
instrument's quote under the rule, and the bond and loan code that reads a
quote calls it. A search finds the quote fields, and the two checks for a
price-driving quote, on 82 lines in 22 bond files and on 24 lines in 8 loan
files, outside tests. They were not read one by one. Some of them have no
market in hand (section 11).

## 5. Reuse or new

| Piece | Reuse or new |
|---|---|
| The adder and its solve, for bonds and loans | Reuse. The bond solve's inputs are narrowed (section 4.1). |
| The rule that picks the adder, the OAS or the Z-spread | Reuse, unchanged. |
| A public way to get the held copy | New: one method on `Instrument`. |
| The valuation option and its match report | New, in `portfolio`. |
| Holding positions at the start of a run | New: one function in `portfolio` that every entry in section 4.2 calls, and the method called directly in `attribution` and `scenarios`. |
| Par spread shocks and recalibration | Reuse, unchanged. |
| Prices by instrument id | Reuse the market's scalar store. New: the reserved key, the quote rule, the dependency and the guard on scalar shocks (section 4.11). |
| The flat instrument spread shock | Removed (section 4.4). |
| The instrument's own part in Attribution | New output (A4). |

## 6. Bindings

- Portfolio valuation gains the option and the match report, in Python and
  WASM.
- Scenario, factor stress, factor sensitivity and horizon calls keep their
  signatures. Their results change for quoted bonds and loans.
- The market context gains a way to set and read a price by instrument id.
- Attribution's inputs do not change for prices, which are on its two
  markets. Its results gain the instrument's own part.
- The two flat spread shock operations and the override field leave every
  binding.
- The held copy is not bound.
- Each layer carries its own binding, stub, facade and parity ledger changes.

## 7. Testing

These follow ADR 0039. A test may not price on its own side.

- **A fixed reference.** A quoted bond on a hazard curve, and a quoted loan on
  the tree, each repriced after a par spread shock with the adder held. The
  expected values are prepared outside the test. This needs a reference that
  does not exist yet.
- **Checks on production output only**, which the owner's ruling of
  17 December 2026 allows:
  - Each quoted position's match difference is smaller than 1e-6 per 100 of
    face, for each model in section 2. The test reads the figure from the
    match row. It does not divide by face.
  - Each position's value and measures are the same with the option on and
    with it off.
  - With the option off and no price on the market, a valuation returns what
    it returns today.
  - A scenario with no operation reports exactly zero for every position.
  - A factor stress of zero reports exactly zero.
  - A quoted position's factor sensitivities equal those of its held copy,
    taken from the public method and passed in directly.
  - A bond with a price on the market and no quote of its own has the value
    of the same bond with that clean price as its own quote.
  - A held copy has the same value on a market that carries its price as on
    the same market without it.
  - With a simulated close, Attribution's own part is zero when the closing
    market carries a price.
  - A scenario that moves the par quotes up and down by the CS01 bump gives the
    two values whose central difference is the CS01 measure.
  - With one quote, Attribution's own part is zero.
  - Every risk measure returns the same number through the new method as
    before it.
- **Refusals.** A loan on the tree quoted by a Z-spread fails. A match
  difference outside the tolerance fails under `strict_risk`, and is reported
  on its row without it. A quoted leg of a composite is listed and not held.
  A scalar shock that names the key of a price fails.
- **Wire.** A held copy does not appear in any result or returned portfolio.

## 8. Sites the change touches

- `core`: the reserved key for a price, beside the fixing key, and the guard
  on scalar shocks.
- `valuations/core`: the method on `Instrument`; the function that returns an
  instrument's quote; the flat spread shock's field and trait method go.
- `valuations/fixed-income`: the bond and loan provide the method. Their risk
  views call it. The bond solve takes narrower inputs. Both read their quote
  through the new function and name their price among their dependencies. The
  field is renamed if A8 is accepted.
- `portfolio`: the valuation option and match report; the list of prices not
  used; the holding function and its calls in scenario revaluation, factor
  stress, the three sensitivity sites and attribution; then the FRTB quote
  sensitivities and the exposure profile if A13 is accepted.
- `attribution`: the method call on the request's instrument, the closing
  price read for a recorded close, and the own part.
- `scenarios`: the method call in the horizon return; the flat spread shock's
  two operations go, and its template is rewritten.
- Bindings, stubs, facade, parity ledger, with each layer.
- Decision records: amendments to VALUATIONS-BONDS-12 and -15, term loan
  record 08, SCENARIOS-011, and the portfolio and attribution records, each
  stating where the held copy is the rule and where it is an option. A record
  for prices on the market: the key, the unit, the quote rule and the date.

## 9. Delivery layers

Each layer works end to end before the next is started.

| Layer | What it delivers |
|---|---|
| 1 | The public method. Bond and loan risk measures call it. No result changes. |
| 2 | Prices on the market: the reserved key, the quote rule, the dependency and the guard on scalar shocks. A book valued on a market that carries its accounting prices is worth those prices. |
| 3 | The adder's solve and the match report in a valuation, on by default and checked to 1e-6. Complete only when every row of section 2 meets the bound. |
| 4 | Scenario revaluation, factor stress and factor sensitivities hold positions. A par spread shock moves a quoted bond and a quoted loan. The flat spread shock is then removed. |
| 5 | Attribution with one quote, for one instrument and for a portfolio, and the horizon return. |
| 6 | Attribution with two quotes for a recorded close, and the instrument's own part. |
| 7 | The FRTB quote sensitivities and the exposure profile, each after it is read (A13). |
| 8 | Notebooks and documents. |

Each layer carries its own bindings (section 6).

Out of the first layers, with the reason:

- **A quoted bond or loan inside a composite.** Its legs are stored as JSON,
  which cannot carry the adder. It needs its own design.
- **Other quoted instruments.** Convertibles and structured notes also carry
  quotes. The owner asked for bonds and loans.
- **Prices for other instruments.** The owner asked for bonds and loans. A
  price for any other instrument is listed and not used.
- **The backtesting engine and replay.** The engine is not built, and its plan
  can adopt the rule. Replay values each date on that date's market, which can
  now carry that date's prices.

## 10. Decisions

### 10.1 Decided by the owner on 1 January 2027

| ID | Question | The owner's words | What this specification takes from it |
|---|---|---|---|
| A1 | Are all quoted bonds and loans held, or only those on a credit curve? | "All" | The same method returns the adder, the OAS or the Z-spread, and a run holds what the risk measures hold. One effect to know: a bond with no credit curve quoted by a Z-spread moves today at that Z-spread, and is held at its OAS. |
| A3 | Where do prices come from, for a valuation and for the two dates of Attribution? | "Request includes them with instrument_id and price on marketcontext" | Section 4.11. The opening price is on the opening market and the closing price on the closing market. The separate input of prices that this specification had proposed is dropped, and so is a closing prices parameter on Attribution. |
| A6 | Is the flat instrument spread shock retired? This is D14 of the plan. | "Ok to retire" | Section 4.4. It goes after layer 4, with an amendment to SCENARIOS-011 item 3 and a rewritten `svb_2023` template. |
| A9 | What value does a valuation report for a quoted position? | "Value is the quotes" | The value its quote gives. The held copy's value is reported beside it. The bound on the difference is A16. |
| A10 | What date is an accounting price for? | "Accounting prices are market convention prices as of date. Typically they are for settlement-date" | A price is read as a quote is read today: for settlement when the instrument has a settlement convention, else for the valuation date. No new form of price is added. |
| A12 | Is the adder's solve in a valuation a switch that is off by default? | "Should be on by default" | It is on unless a valuation turns it off. This specification had recommended off. Section 4.3 states what that means for cost and for failures. |
| A14 | How is a price held on the market? | "Prices are stored on the market context" | The place is settled. This specification keeps its proposal for the rest: the market's existing scalar store, a reserved key built from the instrument's id, and a clean price in percent of par. |
| A15 | Which quote is used when an instrument carries its own and the market carries a price for it? | "Its own quote. Calibration should set the market plus adder to the same." | The instrument's own quote, and the adder is solved to it. The position is listed. |
| A16 | What counts as matched? | "Must price to within 1e-6" | The match difference must be smaller than 1e-6. It is read as a price in percent of par, and it is one figure for every model. |

### 10.2 Open

| ID | Decision | Recommendation | Alternative |
|---|---|---|---|
| A2 | How is a quoted position tied to a credit curve? | By the `credit_curve_id` in its definition. A valuation or run lists quoted positions that name none. | A run finds the curve from the position's issuer tag. |
| A4 | How is the instrument's own part shown in Attribution? | As its own bucket. It also covers a bond held at its OAS, which has no credit curve. | Inside the credit curves bucket, as a line in the credit detail. |
| A5 | Which curve does a loan name? | Its own loan curve, with a loan's recovery, derived from a fitted loan cohort. | The issuer's bond curve with a recovery set on the loan, which needs a new field and a record. |
| A7 | Is the adder's level shown? | No. Show the match and the profit and loss. The bond and loan records say the adder is never reported, and they stand. | Show it in basis points under its own name, on the instrument's quote compounding. That amends both records and puts bonds and loans on one basis. |
| A8 | Is the field renamed? | Yes, to `instrument_adder`. The present name suggests the `curve_fit` crate, which it has nothing to do with. | Keep `curve_fit_spread`. |
| A11 | Can a held book be passed from one call to the next? | Not in the first layers. Each valuation and run solves on its own opening market, and gets the same adders. | Return the held book from the valuation, in memory only, and let runs accept it. |
| A13 | Do the FRTB quote sensitivities and the exposure profile hold? | Yes, by the same rule, as layer 7, after each is read. Both were found by search only. | Leave them on ordinary pricing and say so in their documents. |

## 11. Not established

- What a quoted bond or loan reports in a scenario today. Section 1.2 was read
  from the pricing rule. No scenario was run.
- How large the match difference is under each model. It was read for a bond
  on `hazard_rate` and `tree`, and the figure of 7 cents is arithmetic, not a
  run. It was not established for `discounting` when a payment falls between
  the valuation date and settlement, for `rates_credit`, which is priced by
  simulation, or for loans. A bond on a credit curve quoted by a spread was
  not read either. So whether each of them meets the owner's bound of 1e-6 is
  not established. Section 4.3 makes meeting it the exit condition of
  layer 3.
- What a spread or yield measure returns in a run, where it is requested on a
  held copy that carries no quote. BONDS-15 item 2 says to keep the quote as
  provenance. The code clears it. In a plain valuation the question does not
  arise, because measures are computed on the original instrument
  (section 4.3).
- Whether a valuation can share one solve between the held copy and the
  measures (section 4.10). With the option on by default this is the cost of
  every valuation of a quoted bond or loan.
- The entries marked "Search" in section 4.2. Each row is the rule applied to
  a function that was found and not read.
- How an instrument-level scenario operation acts on a held copy. The flat
  spread shock was read (section 4.4). The price shock is documented as a
  multiplier on the price
  ([`ScenarioPricingOverrides`](../../../finstack-quant/valuations/core/src/instruments/pricing_overrides/metric_overrides.rs#L309)).
  The code that applies it was not read.
- Whether any other place writes an instrument to JSON and reads it back
  inside a run. Two were found by search.
- Whether every way of making a market keeps its prices. The copy was read.
  The scenario engine and the bump code were searched for a fresh market, and
  none was found outside tests.
- Whether the dependency checks accept a scalar that the market may not hold.
  A price is optional.
- The quote-reading sites of section 4.11. They were counted by search. The
  check for a price-driving quote is called at 15 places, and some are in
  code that is given no market, such as
  [`uses_oas_risk_view`](../../../finstack-quant/valuations/fixed-income/src/bond/types/traits.rs#L19).
  If the read cannot reach them, the other placement is to resolve the price
  once where pricing starts, and hand down a copy with the quote set.
- The rewritten `svb_2023` template. The hierarchy curve shock was read as a
  definition. No market hierarchy was built for it.
- The cost of holding a large book on the rates and credit model.
- Whether a recalibrated single-name curve reaches index and tranche pricing.

## 12. Stale text found

- The header of the bond's risk view lists three routes, the third a Z-spread
  for a plain bond
  ([`risk_view.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/risk_view.rs#L10)).
  The code has two. Every quoted bond with no hazard model is held at its OAS
  ([`risk_view.rs`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/risk_view.rs#L113)),
  and [`plain_rate_quote_requires_z_spread`](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/risk_view.rs#L57)
  always returns false.

## 13. References

- Plan: [credit curve integration](CREDIT-CURVE-INTEGRATION-2027-01-01.md),
  slice CRV-6 and decisions D11 and D14.
- Companion: [credit curve hand-off specification](CREDIT-CURVE-HANDOFF-SPEC-2027-01-01.md).
- Bonds: records [VALUATIONS-BONDS-12](../../decisions/financial/valuations-bonds/12-spread-quotes.md),
  [VALUATIONS-BONDS-15](../../decisions/financial/valuations-bonds/15-curve-risk.md)
  and [VALUATIONS-BONDS-16](../../decisions/financial/valuations-bonds/16-spread-credit-risk.md).
- Loans: record [VALUATIONS-OTHER-FIXED-INCOME-08](../../decisions/financial/valuations-other-fixed-income/08-term-loan-pricing.md).
- Scenarios: records [SCENARIOS-007](../../decisions/financial/scenarios/07-hazard-quote-shocks.md)
  and [SCENARIOS-011](../../decisions/financial/scenarios/11-instrument-overrides.md).
- Tests: [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md).
