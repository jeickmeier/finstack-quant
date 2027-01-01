# Credit curves from Curve Fit into Factor, Attribution and Scenarios

**Status:** Proposed. Not yet in the master roadmap: it needs a prefix, an index
row and wave slots ([D13](#open-decisions)). Written on 1 January 2027 against
`master` at `54cce58c98`. The owner decided D1 to D5, D11 and D14 the same day. This
was a review only. No code was changed, built or run, so every finding below
comes from reading the source and the records.

The goal is that one fitted credit curve can be used everywhere without hand
conversion: to price an issuer or bond that has no quote, to feed the credit
factor model, to split credit P&L, and to be shocked in a scenario. The same
curve, the same units and the same names should reach all four.

[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Architecture](../../../ARCHITECTURE.md) ·
[Methodology follow-ups](../../decisions/financial/FOLLOW_UPS.md) ·
[Curve Fit specification](../partial/CURVE-FITTING-TOOLKIT-SPEC.md) ·
[Curve hand-off specification](CREDIT-CURVE-HANDOFF-SPEC-2027-01-01.md) ·
[Calibrated adder specification](CALIBRATED-ADDER-SPEC-2027-01-01.md)

`master` moved to `66ea480816` later the same day. Four linked line
references that had moved were corrected. Line numbers written without a
link, and the follow-up counts, were not rechecked. The two specifications
were written against the new revision, and where they differ from this plan
they are the later reading. The owner also asked for the adder as an option
in portfolio valuation. That is in the adder specification.

Later again the same day the owner answered D5 and D14, which are in the table
below. D5 went against this plan's recommendation. The owner also answered
decisions of the two specifications, in two rounds. Those are recorded in the
specifications.

## Decided by the owner on 1 January 2027

| ID | Question | The owner's words | What this plan takes from it |
| --- | --- | --- | --- |
| D1 | Which spread and which `x` the production curves hold | "Holds par spreads against tenor or duration. Should support both be agnostic to X axis or spread type." | Production curves are par spreads. The axis is tenor or duration. The hand-off states the spread type and the axis as data and treats every value of them alike. |
| D2 | Whether the factor hierarchy, its attribution detail and factor stress extend to bonds priced from a quoted spread | "Yes" | Slice `CRV-6`, in the way D11 sets |
| D3 | Which crate hosts the bridge from Curve Fit to calibration | "Calibration would just be given a curve from curve_fit in the right format. We shouldn't necessarily tie them." | No dependency between `calibration` and `curve_fit`. Calibration is given the curve and reads it through an interface in `core`. |
| D4 | Whether a scenario may shock hazard intensity directly | "Spread scenario shocks should only be par spread shocks that are then re-calibrated." | SCENARIOS-007 is amended. This plan adds no spread shock of any other kind. |
| D11 | How a bond priced from a quoted spread is shocked | "Bonds priced with a quoted spread should be calibrated to a curve with an adder and then the curve can be shocked keeping the adder the same." | The bond is tied to a hazard curve. Its adder is solved to reproduce its quote. Shocks move the curve and hold the adder. |
| D5 | Whether a curve that is not a par spread may become a hazard curve | "Yes its ok. Slight convention difference but often happens in markets" | A Z-spread or OAS curve is accepted on the hazard path and used as given. Each result states the curve's declared spread type. This plan had recommended refusing it. |
| D14 | What becomes of the flat Z-spread shock on a bond | "Ok to retire" | It is retired after `CRV-6`, by amending SCENARIOS-011 item 3. The `svb_2023` template is rewritten on curves. |

On the duration axis the owner asked: "Could we convert a duration curve into
tenor assuming par curve?" The answer is yes, and this plan adopts it as the
proposed rule ([D6](#open-decisions)).

Two readings in the last column are this plan's and are not yet the owner's:

1. **D3.** "A curve in the right format" is read as the published curve
   itself, which a consumer reads through a small interface in `core`. A fixed
   table of points is not enough, because the duration conversion must read
   the curve at trial points.
2. **D4 and D11 together.** Every spread shock then goes through a hazard
   curve. Bonds also have a flat Z-spread shock, under an accepted record. The
   owner has since agreed to retire it (D14).

## Summary

- **Curve Fit is not connected to anything.** No crate reads a published curve.
  A fitted curve cannot price, feed the factor model, appear in attribution or
  be shocked.
- **The production road is short.** Factor, Attribution and Scenarios all
  accept a hazard curve calibrated from CDS par spread quotes. The production
  curves hold par spreads (D1), so a fitted curve reaches all three by
  supplying such quotes, with no change to them.
- **The hand-off is the curve, not a dependency** (D3). Calibration, Factor and
  the bond pricers read a published curve through an interface in `core`. A
  short declaration says what spread and what axis the curve holds.
- **A duration curve converts to tenors under the par assumption** (D6). A par
  instrument's duration follows from its tenor and yield, so each tenor has one
  unknown.
- **A quoted bond rides its curve with an adder** (D11). The engine already
  does this inside a bond's risk measures. Scenarios, factor stress and
  attribution do not. Extending it keeps the whole chain on one spread basis.
- **Factor, Attribution and Scenarios are joined to each other by hand.**
  Attribution reads factor moves from market scalars that the user places by
  factor name, with no unit. Portfolio attribution never passes the factor
  model down. Scenarios does not know the factor model exists.
- **Much of the work is reconciliation.** Accepted records for attribution and
  the factor model already describe the contracts. The code has not caught up.

## What the review found

### 1. Nothing reads a fitted curve

`PublishedCurve` and `curve_fit` are named in no file of `factor`,
`attribution`, `scenarios`, `portfolio`, `calibration` or `core`. The only
readers are the umbrella crate, the Python and WASM bindings and the goldens.
This is by design: the crate is a leaf on `core`
([README](../../../finstack-quant/curve_fit/README.md), lines 12–13), and its
[specification](../partial/CURVE-FITTING-TOOLKIT-SPEC.md) lists pricing from
the curve and unit conversion as non-goals (lines 32–34) and leaves market data
to a future consumer (lines 161–163).

A published curve therefore says less than a credit curve must:

| A credit curve must state | What a published curve holds |
| --- | --- |
| The unit of the spread | A free text label. The crate never converts units ([spec.rs](../../../finstack-quant/curve_fit/src/spec.rs), `ResponseSpec.unit`). |
| What `x` is: tenor, maturity or duration | A number with no meaning attached |
| The quote: CDS par spread, Z-spread or OAS, and its compounding | Nothing |
| Which issuers it covers | Cohort and level names as free text ([publish.rs:178](../../../finstack-quant/curve_fit/src/publish.rs#L178), `CurveQuery`) |
| Its date | `as_of`, a label that takes no part in any calculation |
| Whether the fit succeeded | An outcome per cohort. A cohort that failed has no curve, and no consumer has a place for that. |

### 2. Every consumer needs the same kind of hazard curve

The engine has one credit curve, `HazardCurve`. All three consumers shock it
through one shared function in `calibration`: bump the CDS par spread quotes
the curve was calibrated from, then calibrate again. None shifts the hazard
rates directly.

| Consumer | Where | What it needs |
| --- | --- | --- |
| Scenarios, `par_cds` operations | [curves.rs:397–427](../../../finstack-quant/scenarios/src/adapters/curves.rs#L397) | The curve's calibration recipe, and a discount curve named on the operation |
| Attribution, credit cascade | [credit_cascade.rs:571](../../../finstack-quant/attribution/src/credit_cascade.rs#L571), [shifts.rs:515](../../../finstack-quant/attribution/src/metrics_based/shifts.rs#L515) | The recipe's par quotes on both dates, paired by quote name and pillar date, and the instrument's discount curve |
| Portfolio, factor sensitivities and stress | [credit.rs:31–56](../../../finstack-quant/portfolio/src/sensitivity/credit.rs#L31) | The recipe. Without it the error reads "a curve built from hazard knots has none to move". |
| The shared function | [hazard.rs:629–660](../../../finstack-quant/calibration/src/recalibration/hazard.rs#L629) | A recipe from an accepted fit, and a discount curve equal to the one the curve was calibrated with. Every request is checked. |

So the place where a fitted curve must arrive is fixed: as `CdsQuote` par
spreads that go through the normal hazard calibration step. A hazard curve
built any other way cannot be shocked by any of the three.

The three name the discount curve differently. Scenarios requires it on the
operation, a deliberate change of 21 December 2026. Attribution takes it from
the instrument, and Portfolio reads it from the recipe. The shared check turns
any disagreement into an error, so this is a difference in input, not in
result.

### 3. The only fitted curve in the repository is a bond spread curve

The [curve fitting notebook](../../../finstack-quant-py/examples/notebooks/03_analytics/curve_fitting.ipynb)
and the crate README fit spread in basis points against duration, by rating,
with a sector effect, on made-up data. A spread that is not tied to a hazard
curve reaches very little today:

- **Scenarios** can shock it only as one flat number per instrument, and only
  for a bond with no call or put, no credit curve and no other price quote
  ([traits.rs:364–374](../../../finstack-quant/valuations/fixed-income/src/bond/types/traits.rs#L364)).
  Other instruments get a warning and do not move.
- **Attribution** gives no credit factor detail to an instrument without a
  hazard curve ([credit_cascade.rs:389](../../../finstack-quant/attribution/src/credit_cascade.rs#L389)).
  Its accepted record keeps the bond Z-spread on a basis of its own
  ([ATTRIBUTION-011](../../decisions/financial/attribution/11-credit-factor-hierarchy.md),
  item 1).
- **Factor** does not record what kind of spread a model's panel held. The
  crate's only mention of a spread kind is its default credit bump, in CDS par
  spread basis points
  ([config.rs:182](../../../finstack-quant/factor/src/config.rs#L182)).

### 4. Factor and Attribution are joined by hand-placed scalars

Attribution never calls the factor crate's own decomposition. It reads each
factor's move as the difference of a market scalar stored under the factor's
name ([credit_cascade.rs:551](../../../finstack-quant/attribution/src/credit_cascade.rs#L551)):

- **The difference is used as basis points, whatever the scalar holds.** The
  only guard is a warning when a factor moved at least 99 times less than the
  issuer ([credit_cascade.rs:129](../../../finstack-quant/attribution/src/credit_cascade.rs#L129),
  [436–471](../../../finstack-quant/attribution/src/credit_cascade.rs#L436)).
- **A missing scalar is not an error.** That factor explains nothing and the
  issuer's own part absorbs the move. The
  [credit factor notebook](../../../finstack-quant-py/examples/notebooks/05_portfolio/credit_factor_hierarchy.ipynb)
  shows it: it places only the index level, so its rating and region parts are
  zero.
- **Units change between the two crates.** The factor panel takes decimals
  (`0.01` is 100 bp,
  [inputs.rs](../../../finstack-quant/factor/src/credit/calibration/inputs.rs)),
  the decomposition returns basis points
  ([decomposition.rs](../../../finstack-quant/factor/src/credit/decomposition.rs)),
  and CDS quotes are in basis points. The notebook divides by 10,000 by hand.
- **An issuer outside the model gets no detail**
  ([credit_cascade.rs:377](../../../finstack-quant/attribution/src/credit_cascade.rs#L377)).
  Attribution has no proxy path.

The accepted record ATTRIBUTION-011, item 2, already asks for the fix: one
model-qualified reference for the issuer's move, a qualified factor move for
the exact interval, no fallback on the generic factor's name, no 99× warning,
and failure when an active observation is missing. Its follow-up is open.

### 5. Portfolio attribution drops the factor model

`attribute_portfolio_pnl`
([engine.rs:731](../../../finstack-quant/portfolio/src/attribution/engine.rs#L731))
has no model input and builds every request without one. The model can be given
only for one instrument at a time, and no credit factor detail is added up
across a book. `credit_factor_model` appears nowhere in the portfolio crate
outside a test fixture.

### 6. Factor and Scenarios are not joined

- `scenarios` does not depend on `factor` and names no factor type.
- A factor stress
  ([whatif.rs:160, 476](../../../finstack-quant/portfolio/src/factor_model/whatif.rs#L160))
  and a `ScenarioSpec` are separate operations. The accepted records keep them
  so: a factor stress is one simultaneous move, and the scenario engine is
  ordered
  ([PA-014](../../decisions/financial/portfolio-attribution/14-factor-stress-and-position-what-if.md),
  item 1). Nothing turns one into the other, so the reporting notebooks retype
  factor moves as scenario operations.
- A horizon return cannot carry the model. `compute_horizon_return`
  ([horizon.rs:96](../../../finstack-quant/scenarios/src/horizon.rs#L96))
  already takes seven inputs, the lint limit, and its attribution request sets
  no model ([horizon.rs:474](../../../finstack-quant/scenarios/src/horizon.rs#L474)).
- A cohort shock exists only as one uniform parallel move over the hazard
  curves matched by a market hierarchy
  ([hierarchy.rs:156](../../../finstack-quant/scenarios/src/engine/hierarchy.rs#L156)).
  There is no tenor-shaped version, and the report records which curves moved
  but not which cohort or factor asked for it.

### 7. Six sets of tags describe the same issuers

An issuer's rating or sector can be written in six places that do not refer to
each other: the factor model's issuer tags, an instrument's attributes, the
market data hierarchy, a position's attributes, an entity's tags, and a Curve
Fit cohort or level. They also differ in matching. The market hierarchy
compares tags exactly
([resolution.rs:114](../../../finstack-quant/core/src/market_data/hierarchy/resolution.rs#L114)),
and the scenario attribute filter ignores case
([instruments.rs:297](../../../finstack-quant/scenarios/src/adapters/instruments.rs#L297)).

### 8. The accepted records are ahead of the code

The five scopes have 93 open follow-ups: Factor 22, Attribution 19, Portfolio
attribution 19, Scenarios 17 and Curve Fit 16. Most of those that matter here
are accepted contracts waiting for reconciliation. The roadmap's second rule
says to close or postpone them before extending an area, so each slice below
names the entries it closes or needs.

### 9. A quoted bond already has an adder, inside its risk measures only

- **Pricing pins the quote.** A bond with a price, yield or spread quote is
  valued at that quote whatever model or curve is selected
  ([pricing.rs:251–260](../../../finstack-quant/valuations/fixed-income/src/bond/types/pricing.rs#L251)).
  By that rule, a scenario that moves the bond's hazard curve does not move a
  bond quoted by price.
- **Risk measures replace the quote with a held spread.** For a bond on a
  hazard curve they solve the spread over that curve at which the model
  reproduces the quote, and hold it while curves move
  ([risk_view.rs:110–112](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/risk_view.rs#L110),
  [oas.rs:53–67](../../../finstack-quant/valuations/fixed-income/src/bond/metrics/price_yield_spread/oas.rs#L53)).
  This is the adder of D11.
- **The adder is internal.** It is the field `curve_fit_spread` on `Bond`
  ([definitions.rs:197–205](../../../finstack-quant/valuations/fixed-income/src/bond/types/definitions.rs#L197))
  and on `TermLoan`. It is continuously compounded, never serialized and never
  reported. Its name is unrelated to the Curve Fit crate.
- **Nothing outside the bond's measures uses it.** Scenarios, Attribution and
  Portfolio do not name it.

## Rules this plan keeps

Decided by the owner before this plan:

- **The only valid market CS01 bumps quotes and recalibrates. A hazard bump is
  for testing** (11 December 2026). Credit attribution is in quote space only.
  D4 now says the same of scenario shocks.
- **OAS is the whole spread** (22 December 2026). It is never a remainder on
  top of a hazard curve. The adder is such a remainder, and it is not an OAS.
- **Every quoted spread states its compounding** (22 December 2026).
- **`curve_fit` is a leaf crate on `core`** (10 December 2026). Its accepted
  scope has no financial type in it (13 December 2026).
- **A published curve has no prepared or batch reader** (13 December 2026).
  `PublishedCurve::value` stays the only reader.
- **A served value is the fitted curve, clamped to the training range**
  ([INVARIANTS.md](../../../INVARIANTS.md) §1.95). Nothing rebuilds or
  re-interpolates a curve from its rows.
- **Reuse and extend `core` before writing a crate's own copy**
  (13 December 2026).
- **Crate splits are minimal unless justified** (1 January 2027).
- **Notebooks only fill in definitions. Every calculation is in Rust**
  (20 December 2026).

Already in the architecture and the accepted records:

- `factor` depends on `core` alone.
- Native intensity, credit-role zero rates and bond Z-spread each keep their
  own basis in attribution (ATTRIBUTION-011, item 1).
- A factor stress is a simultaneous move. Ordered actions use the scenario
  engine (PA-014, item 1).

Everything else in this file is a proposal.

## Design

### The hand-off

Calibration is given the published curve and reads it. Neither crate names the
other (D3). Two small things in `core` make that possible:

**An interface for reading a curve.** It has one operation: the value for a
cohort, a set of levels and an `x`, with whether `x` was clamped. It also
gives the curve's date and unit label. `curve_fit` provides it for
`PublishedCurve` by calling `value`, which stays the only reader. A consumer
takes anything that provides the interface.

**A declaration of what the curve holds.** The caller states it:

| Field | Content |
| --- | --- |
| Spread type | Par spread, Z-spread or OAS, with the compounding for the last two |
| Unit | Basis points or decimal, as the workspace's one unit type. It must match the curve's unit label. |
| Axis | What `x` is: tenor in years, years to maturity, or a named duration |
| Tags | Which issuer tag selects the cohort and which supplies each level |

The hand-off treats every spread type and axis alike (D1). Each consumer says
which it accepts and refuses the rest by name. A read fails, naming the cause,
on an unknown cohort or level, a missing tag, or a cohort whose fit produced no
curve. It never fills a gap. Curve Fit never sees the declaration, so it stays
generic.

### A par spread curve becomes quotes, then a hazard curve

This is the production road.

1. `calibration` reads the curve at each standard tenor for the issuer's tags.
   An issuer record is an id and its tags.
2. It emits `CdsQuote` par spread quotes
   ([cds.rs](../../../finstack-quant/calibration/src/quotes/cds.rs)).
3. The existing hazard calibration step runs
   ([steps.rs](../../../finstack-quant/calibration/src/api/schema/steps.rs),
   `HazardCurveParams`). The caller supplies recovery, seniority, currency and
   the discount curve as for any issuer.

The result is an ordinary hazard curve with a fitted recipe. Pricing, CS01,
`par_cds` scenario operations and curve-mapped portfolio credit factors then
accept it with no change to them. Every shock to it is a par spread shock
followed by recalibration, as D4 requires.

Four details matter:

- **Quote names must be the same on every date.** Attribution pairs opening and
  closing quotes by name and pillar date. A derived quote is named from the
  issuer and tenor. Which curve it came from is recorded beside it.
- **A clamped tenor is reported.** A ten-year quote read from a curve trained
  to seven years is the seven-year value. The result lists such pillars.
- **Derived curves get hierarchy tags.** The function returns each derived
  curve's tags in the form the market hierarchy takes, so the existing cohort
  operation can move every curve of a rating or sector.
- **A proxy issuer needs a row in the factor model.** Without one it gets no
  credit factor detail and no assignment-driven factor exposure. The row comes
  from calibrating the model on a panel that includes the issuer, which is what
  [fitted curves as factor inputs](#fitted-curves-as-factor-model-inputs)
  provides.

### A duration curve converts to tenors under the par assumption

A hazard curve is calibrated at tenors. A curve against duration converts to
tenors if every point on it is taken to be a par instrument: one priced at par,
whose coupon equals its yield ([D6](#open-decisions)).

- **Why it works.** A par instrument's duration is fixed by its tenor and its
  yield. Its yield is the risk-free par rate for that tenor plus the curve's
  spread.
- **The conversion.** For each standard tenor, find the duration at which the
  par instrument of that tenor, paying the curve's spread at that duration, has
  that duration. Read the spread there. It is one unknown per tenor. The solve
  is short, because a par instrument's duration moves little with its spread.
- **Where it runs.** In `calibration`, which reads the curve at each trial
  duration through the `core` interface. The pillars are the standard tenors,
  so quotes pair across dates.

The financial record must settle four things:

1. **The duration measure.** It must be the one the fit's `x` column holds.
2. **The par instrument.** A par bond with a stated coupon frequency, or a par
   CDS with its risky annuity.
3. **The ceiling.** A par bond's duration cannot exceed one over its yield. At
   a 10% yield a 30-year par bond has a duration of about 9.5, and no par bond
   reaches 10. Long tenors of a high-yield cohort are therefore read from
   nearly the same point of the curve.
4. **Failure.** A tenor whose duration lies outside the fitted range is
   clamped and reported. A tenor with no solution is an error that names it.

### Spread types other than par

The hand-off carries a Z-spread or OAS curve as readily as a par spread curve.
What each consumer does with one:

- **Hazard calibration takes it as given.** The owner accepted the difference
  in convention (D5). The basis between bonds and CDS is then zero by
  assumption, and each result states the curve's declared spread type so that
  the assumption is visible.
- **A bond takes it as its quoted spread**, in `quoted_z_spread` or
  `quoted_oas`
  ([market_quotes.rs:49–56](../../../finstack-quant/valuations/core/src/instruments/pricing_overrides/market_quotes.rs#L49)),
  after the unit is converted to decimal and the compounding is checked against
  the bond's.
- **The factor panel takes any type**, and the model records which.
- **Rich or cheap.** Observed spread minus the curve's value is the residual
  that [SHAP-P3](SHAPLEY-2026-12-30-PREDICTIONS.md) already names. This plan
  does not add a second residual.

### Fitted curves as factor model inputs

The factor model estimates its own levels from issuer spreads. A fitted curve
supplies spreads to it in two ways:

- **Issuers with no quote history.** The curve's value for the issuer's tags
  stands in, on each date that has a published curve. Every such value is
  marked as curve-implied and is used only for issuers the caller lists
  ([D7](#open-decisions)). The factor records already require proxies to be
  explicit and sourced.
- **One reference point.** Issuers are quoted at different tenors or durations.
  The curve's shape can move each observed spread to one reference `x`. This is
  a methodology choice and needs its own financial record
  ([D8](#open-decisions)).

A history is a list of curves, one per date, since Curve Fit does not fit
across dates. A date whose cohort failed is an error that names the date and
the cohort.

Because the interface is in `core`, the function that builds a panel from
curves lives in `factor`, which keeps `core` as its only dependency. It works
for any spread type and axis, and it adds a mark per issuer for observed or
curve-implied.

**Not proposed:** taking the factor model's rating or sector levels straight
from a fitted curve's effects. The two are different parameterizations. Curve
Fit's effects are additive, and the factor hierarchy peels one level at a time.
Mixing them would break the single frozen model basis that ATTRIBUTION-011 and
[FACTOR-017](../../decisions/financial/factor/credit-snapshots.md) require
([D9](#open-decisions)).

### Factor moves into Attribution, typed

Replace the scalar lookup with the factor crate's own result:

- **The model records its spread type and its reference point.**
  ATTRIBUTION-011 measures the issuer's move on one model-qualified reference.
  Nothing on the model names it today.
- **The period's factor moves come from `decompose_period`**, over two dated
  snapshots of issuer spreads and the generic level. These are the same
  observations, in the same unit and at the same reference point, that feed
  the model's panel. They cover the model's whole issuer universe, because a
  bucket's move is an average across issuers, including names the book does not
  hold. The generic level is a typed field of the snapshot. It is not a market
  scalar, and it is in no hazard curve.
- **Attribution takes that typed, dated result**, in basis points and bound to
  one model. A factor with no observation fails the detail. It is no longer a
  silent zero.
- **The issuer's own move** is still measured from the par quotes in its
  curve's recipe, now at the model's reference point.
- **Portfolio attribution accepts the model and the moves**, passes them to
  every position and adds up the detail by factor and by issuer.

### A quoted bond on a curve with an adder

The owner's rule (D11): calibrate the bond to a curve with an adder, then shock
the curve and keep the adder. The engine's risk measures already work this way
([finding 9](#9-a-quoted-bond-already-has-an-adder-inside-its-risk-measures-only)).
The change is to make it the rule everywhere a curve moves:

- **The curve.** The bond's issuer hazard curve, or the one derived from the
  fitted par spread curve for its tags.
- **The adder.** The spread over that curve at which the bond's model
  reproduces its quote, solved on the opening market.
- **Scenarios and factor stress.** The curve moves by a par spread shock and
  recalibration. The bond reprices on the moved curve with its adder held. It
  no longer stays at its quote.
- **Factor sensitivity.** The bond's sensitivity to its curve's par spreads,
  with the adder held. An earlier version of this plan said the engine already
  computed this from CS01. That was wrong. The portfolio makes a factor
  sensitivity by bumping a market and repricing under ordinary pricing, so the
  sensitivity engines must hold the adder too (adder specification,
  section 4.6).
- **Attribution.** The curve's move goes through the credit factor cascade as
  for any instrument on a hazard curve. The change in the adder between the
  two dates is the bond's own part.

Two consequences:

- **One spread basis.** The factor model, the shocks and the attribution all
  stay on par spreads. No second model on a Z-spread basis is needed, and D2 is
  met on the existing hierarchy.
- **The same rule fits term loans**, which carry the same field.

The financial record must settle what is shown. The adder is continuously
compounded and never reported today. If attribution shows it in basis points,
it needs a stated compounding under the owner's rule of 22 December 2026, and
it must not be called an OAS.

### Factor shocks as scenarios

Factor stress stays the operation the accepted records describe. What is
missing is a way to carry one into a scenario:

- A function in `portfolio`, the one crate that sees both, turns a factor
  shock into a `ScenarioSpec`. It combines the moves first, so each curve gets
  one par spread operation of the sum of loading times shock, as PA-014 item 2
  defines. It names every factor mapping it cannot express.
- A stored factor shock can then be combined with rate or volatility
  operations, used in horizon analysis and used by a backtest's stress checks.
- Horizon return and breakeven take a parameters struct, which also lets them
  carry the factor moves into their attribution.
- The cohort operation gains a tenor-shaped form. It bumps par quotes by tenor
  and recalibrates. The report records the cohort or factor that caused each
  curve move.

### One vocabulary for issuer tags

The factor records already fix the names: `credit::issuer_id` for the issuer
([credit.rs:40](../../../finstack-quant/factor/src/matching/credit.rs#L40))
and `credit::<dimension>` for a hierarchy tag
([credit matching record](../../decisions/financial/factor/credit-matching.md)).
The declaration, the derived curves' hierarchy tags and the instrument
attributes use those names. Curve Fit keeps its own column names, and the
declaration maps them.

## Crates

No crate gains a dependency. Every crate involved already depends on `core`.

| Crate | What it gains |
| --- | --- |
| `core` | The interface for reading a curve, and the declaration type |
| `curve_fit` | The interface provided for `PublishedCurve` |
| `calibration` | The function from a par spread curve to CDS quotes, with the par conversion of a duration axis |
| `factor` | The function from dated curves to a panel, and the spread type and reference point on the credit model |
| `valuations` | The adder as the rule for a quoted bond whenever its curve moves, and a bond's quoted spread from a Z-spread or OAS curve |
| `attribution`, `portfolio`, `scenarios` | The changes that do not involve Curve Fit, and the held adder |

The declaration needs the workspace's unit type in `core`. It is `MetricUnit`
in `valuations/core` today
([unit.rs](../../../finstack-quant/valuations/core/src/metrics/ids/unit.rs)),
and [UI-U1a](UI-CONTRACT-LAYER-2026-12-31.md) moves it to `core` as
`QuantityUnit`. `CRV-1` follows that slice and adds no second unit type.

## Delivery slices

Each slice leaves a working product. `CRV-3` and `CRV-5` do not need Curve Fit
and can start first. All names are proposals.

### CRV-0 · Decisions and records

No product code.

- The owner answers the [open decisions](#open-decisions).
- Amend SCENARIOS-007 to the owner's D4. List every other accepted passage
  that admits a spread shock of another kind, and put each to the owner. Two
  are known: the intensity and par quote overlap in PA-014 item 2, and the
  Z-spread route in
  [SCENARIOS-011](../../decisions/financial/scenarios/11-instrument-overrides.md)
  item 3.
- One financial record for each new financial choice:
  - the hand-off: spread type, unit, axis, clamping and the naming of derived
    quotes;
  - the par conversion of a duration axis (D6);
  - curve-implied spreads in a factor panel (D7);
  - the reference-point adjustment (D8);
  - the adder of a quoted bond under scenarios, factor stress and attribution
    (D11), including what is shown and with what compounding;
  - the tenor-shaped cohort operation.

**Done when** each later slice has the decisions and accepted records it
needs.

### CRV-1 · The hand-off

Needs `UI-U1a`.

- The reading interface and the declaration type in `core`, with the
  declaration's schema, Python and WASM twins.
- The interface provided for `PublishedCurve` in `curve_fit`.
- A check that a curve and a declaration agree on the unit and on the tags.

**Done when** a read through the interface equals `PublishedCurve::value` on
the crate's existing golden curve in the three hosts, and each failure named
above is a tested error.

### CRV-2 · A fitted par spread curve prices and is shocked

- The function in `calibration` from a curve, a declaration and issuer records
  to CDS par spread quotes, with the clamped pillars and hierarchy tags.
- The par conversion for a curve on a duration axis, once its record is
  accepted.
- One example end to end: fit, publish, derive quotes, calibrate, price a bond
  on the derived hazard curve.

**Done when** a test on production code shows that the derived curve is
accepted by CS01, by a `par_cds` scenario operation and by a curve-mapped
portfolio credit factor, with no change to those three. The attribution cascade
is tested across two dates with an issuer that has a row in the model. A proxy
issuer gets its row in `CRV-4`. A curve declared as a Z-spread or an OAS is
accepted and gives the same quotes, with its declared type on every row (D5).
The par conversion reproduces a fixed reference case prepared outside
the test, including a tenor above the duration ceiling.

### CRV-3 · Typed factor moves in Attribution

Independent of Curve Fit.

- The model records its spread type and reference point. Its wire format
  changes in place for every reader
  ([ADR 0047](../../decisions/architecture/0047-credit-factor-wire-and-validation-contract.md)).
- Attribution takes the period's factor moves as a typed input. Remove the
  scalar lookup, the fallback on the generic factor's name and the 99× warning.
- Portfolio attribution takes the model and the moves, and adds up the credit
  factor detail.
- Correct the stale text listed [below](#stale-text-found).

**Follow-ups:** closes part of "Apply the accepted credit hierarchy and
spread-replay allocation contract" (Attribution) and needs "Credit snapshot
proxy admission and period population" (Factor). Serialize edits to `factor`
with [PM2.1](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE2-FACTOR-MODELS-AND-ALPHA.md).

**Done when** the credit factor notebook needs no hand-placed scalar and no
division by 10,000, a missing factor observation is an error, and a book's
credit factor detail adds up to its credit P&L.

### CRV-4 · Factor inputs from fitted curves

Needs `CRV-1` and the model fields of `CRV-3`.

- The function in `factor` from a list of dated curves, a declaration and
  issuer records to the panel's dates, spreads and tags, with each issuer
  marked observed or curve-implied.
- The same function builds the dated snapshots that `CRV-3` consumes.
- Reference-point adjustment, only if D8 is accepted.

**Follow-ups:** needs "Require complete credit panels and the elected clock and
methods" and "Check credit issuer identity and require explicit proxies"
(Factor).

**Done when** a model calibrates from a panel that mixes observed and
curve-implied issuers, its output says which are which, a proxy issuer has a
row and receives credit factor detail, and a failed cohort on any date is an
error. The same test passes on a tenor axis and on a duration axis.

### CRV-5 · Factor shocks as scenarios

Independent of Curve Fit.

- The converter from a factor shock to a `ScenarioSpec` of par spread
  operations.
- A parameters struct for horizon return and breakeven.
- The tenor-shaped cohort operation and the origin of each move in the report.

**Follow-ups:** "Apply the accepted factor stress and position what-if
contract" (Portfolio attribution), "Typed scenario hierarchy expansion and
overlap" and "Checked scenario horizon attribution and returns" (Scenarios).
Serialize edits to `scenarios` with
[AI-S3](AI-CONTROLLABILITY-2026-12-31.md).

**Done when** one factor shock gives the same P&L through factor stress and
through the scenario it converts to, and the reporting notebooks retype no
factor as scenario operations.

### CRV-6 · A quoted bond on a curve with an adder

Needs the adder's record. Its attribution part needs `CRV-3`.

- One rule in `valuations` for a quoted bond whose curve moves: solve the
  adder on the opening market, hold it, reprice. The risk measures, scenarios
  and factor stress all use it.
- Attribution measures the adder on both dates and reports its change as the
  bond's own part.
- A bond with no curve of its own takes the curve derived in `CRV-2`.
- The same rule for term loans.

**Follow-ups:** needs "Apply the accepted metric rate and credit P&L contract"
(Attribution) and "Apply the accepted factor assignment and credit exposure
contract" (Portfolio attribution).

**Done when** a bond quoted by price moves under a par spread shock to its
curve, by the same amount whether the shock comes through its CS01, a scenario
or a factor stress. Its adder is the same before and after, its credit factor
breakdown plus its own part adds up to its credit P&L, and no new kind of
spread shock exists.

### CRV-7 · One notebook and the documents

- One notebook that fits a par spread curve, derives a hazard curve, ties a
  quoted bond to it, calibrates the factor model, attributes a book and runs a
  factor shock as a scenario. It fills in definitions only.
- Update the crate READMEs, `ARCHITECTURE.md` where it describes these crates,
  and the parity ledger.

**Done when** the notebook runs in the notebook gate and `mise run all`
passes.

## Out of scope

- Fitting across dates, choosing hyperparameters, or a prepared or batch
  reader of a published curve.
- Any spread shock that is not a par spread shock followed by recalibration
  (D4).
- A factor model on a Z-spread or OAS basis for pricing, stress or
  attribution. D11 keeps the chain on par spreads.
- Rich or cheap scores and SHAP values (`SHAP-P3`, `SHAP-P5`), the
  cross-sectional and statistical factor models (`PM2.1`, `PM2.2`), skill
  attribution (`PM3.3`), the unit type's move to `core` (`UI-U1a`), scenario
  preflight (`AI-S3`), the WASM profiles (`FLAGS`) and the backtest's use of
  `ScenarioSpec` (`BT`).
- Production knots, ladders and robust settings for the fits. Those are the
  owner's to give.
- Recovery rate stress.

## Not established by this review

Nothing was run, so these remain open:

1. What a quoted bond does today when a scenario moves its hazard curve.
   Finding 9 reads it from the pricing rule.
2. Whether any production path moves a factor's own level when that factor is
   stressed.
3. Whether recalibrating single-name curves reaches credit index and tranche
   pricing.
4. Whether a bond with no hazard curve gets any credit factor exposure in a
   portfolio. The reading suggests not.
5. How the fits behave on real cohorts. Their evidence is synthetic only
   (Curve Fit follow-ups).

## Stale text found

Not corrected here. Each is fixed by the slice that touches it.

- [credit_cascade.rs:8–13](../../../finstack-quant/attribution/src/credit_cascade.rs#L8)
  says the cascade calls `decompose_levels`. It does not.
- [credit_cascade.rs:175–179](../../../finstack-quant/attribution/src/credit_cascade.rs#L175)
  says a missing discount curve "degrades to a direct hazard-rate shift". The
  code returns an error.
- The attribution [README](../../../finstack-quant/attribution/README.md),
  line 90, lists `credit_factor.rs`, which does not exist.
- The "observed" part of
  [SCENARIOS-007](../../decisions/financial/scenarios/07-hazard-quote-shocks.md)
  describes a `FirstOrderShift` mode. No Rust file contains it. A comment
  ([changes.rs:158](../../../finstack-quant/scenarios/src/report/changes.rs#L158))
  and a test name
  ([par_cds_bump.rs:619](../../../finstack-quant/scenarios/tests/scenarios/par_cds_bump.rs#L619))
  still refer to it.

## Effect on other plans

- **Master roadmap.** Not edited. Suggested slots: `CRV-0` at once; `CRV-3` in
  Wave 2, as reconciliation; `CRV-1` and `CRV-2` in Wave 2, after `UI-U1a`;
  `CRV-4` and `CRV-5` in Wave 3; `CRV-6` in Wave 3 or 4; `CRV-7` last.
- **`UI-U1a`** is a prerequisite of `CRV-1`, for the unit type in `core`.
- **`SHAP-P3` and `SHAP-P5`** can use the declaration for units and axis
  meaning. `SHAP-C3` and `SHAP-C4` explain P&L and stress, and are simpler once
  factor moves are one typed input.
- **`PM2.1`** adds a second estimator to `factor`. The spread type and
  reference point recorded on the credit model in `CRV-3` should use one shape
  for both.
- **`FLAGS`.** No crate edge changes, so no profile changes its contents.
- **`BT`.** A backtest's stress checks take a list of `ScenarioSpec`. After
  `CRV-5` a factor shock can be one of them.

## Open decisions

D12 is withdrawn. It asked whether Curve Fit may write a table of values at
many points. The hand-off no longer needs one. D5 and D14 were decided on
1 January 2027 and are in the table at the top.

| ID | Decision | Recommendation | Alternative |
| --- | --- | --- | --- |
| D6 | How a curve on a duration axis supplies tenor pillars | Convert it under the par assumption, as the owner asked on 1 January 2027, with a record for the duration measure, the par instrument, the ceiling and failure | Convert each observation's duration to its par tenor before the fit, so that the curve is fitted against tenor and needs no conversion |
| D7 | When a curve-implied spread may stand in for an issuer | Only for issuers the caller lists. An observed quote always wins, and every output marks curve-implied values. | Read every issuer from the curve, as a smoothed panel |
| D8 | Whether observed spreads are moved to one reference `x` with the curve's shape | Yes, at one reference point per model, under a new financial record | Use each issuer's spread at its own tenor, as today |
| D9 | Whether factor levels may come straight from a fitted curve's effects | No. Curves supply spreads and the factor model estimates its own levels. | A new hierarchy mode with observed levels, under its own record |
| D10 | How a factor shock reaches the scenario engine | Add only the converter. Factor stress stays its own operation, as PA-014 and [PORTFOLIO-EXECUTION-012](../../decisions/financial/portfolio-execution/12-factor-shocks-and-routing.md) accept. | Amend those records so factor stress runs through the scenario engine, leaving one engine |
| D13 | Prefix and place in the roadmap | `CRV`, in the slots suggested above | Fold `CRV-4` into `PM` Phase 2 |
