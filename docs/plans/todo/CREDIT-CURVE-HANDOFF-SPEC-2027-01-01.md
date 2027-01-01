# Credit Curve Hand-Off Specification

**Status:** Proposed. Nothing is built. This specifies slices CRV-1, CRV-2 and
CRV-4 of the [credit curve integration plan](CREDIT-CURVE-INTEGRATION-2027-01-01.md).

**Written:** 1 January 2027, against `master` at `66ea480816`. This was a
review. No product code was changed, built or run. Every statement about
behaviour was read from the code at that revision.

**Revised:** 1 January 2027, after the owner decided C1 (sections 2 and 4.5),
and again after the owner decided C5 (section 4.9).

**Goal:** A curve fitted by Curve Fit becomes a credit curve that pricing,
Scenarios, Attribution, Portfolio and Factor use with no special handling. The
hand-off ties no crate to `curve_fit`.

**Not goals:** a new kind of curve in the market; a new way to fit curves; the
adder that ties a quoted bond or loan to its curve, which is the
[calibrated adder specification](CALIBRATED-ADDER-SPEC-2027-01-01.md); typed
factor moves in Attribution (CRV-3); factor shocks as scenarios (CRV-5).

All names are proposals.

## 1. Why

Curve Fit can estimate a spread curve for a cohort of issuers. Nothing reads it.

| What exists | Why it is not enough |
|---|---|
| [`PublishedCurve::value`](../../../finstack-quant/curve_fit/src/publish.rs#L362) reads one point of a fitted curve. | No crate other than the umbrella and the bindings depends on `curve_fit` ([README](../../../finstack-quant/curve_fit/README.md#L11)). A search of `factor`, `attribution`, `scenarios`, `portfolio`, `calibration` and `core` for `curve_fit` or `PublishedCurve` finds no file. |
| The only credit curve the market holds is `HazardCurve`, with an optional [`HazardCalibrationRecipe`](../../../finstack-quant/core/src/market_data/term_structures/hazard_calibration.rs#L43). | A fitted spread curve is not a hazard curve. Pricing cannot read it. |
| Every credit shock goes through [`rebuild_hazard_curve`](../../../finstack-quant/calibration/src/recalibration/hazard.rs#L128), which calls [`validate_replay_source`](../../../finstack-quant/calibration/src/recalibration/hazard.rs#L629) for every request. | The check needs a curve fitted from quotes, with its recipe. A hazard curve built by hand from a fitted spread cannot be shocked. |
| Factor's [`HistoryPanel`](../../../finstack-quant/factor/src/credit/calibration/inputs.rs#L22) takes spreads by issuer and date. | Nothing fills it from a fitted curve, and nothing records which spread it holds. |

So the hand-off has one job. It turns a fitted spread curve into the quotes the
existing hazard step is calibrated from. Everything after that step already
works.

## 2. What the owner decided

The owner gave these answers on 1 January 2027.

| Subject | The owner's words | What this specification takes from it |
|---|---|---|
| What the production curves hold | "Holds par spreads against tenor or duration. Should support both be agnostic to X axis or spread type." | The axis and the spread type are declared by the caller. The hand-off assumes neither. |
| Which crate hosts the bridge | "Calibration would just be given a curve from curve_fit in the right format. We shouldn't necessarily tie them." | `calibration` does not depend on `curve_fit`. It is given a curve it can read. |
| Shocks | "Spread scenario shocks should only be par spread shocks that are then re-calibrated." | The derived hazard curve must carry a recipe that replays. |
| A curve against duration | "Could we convert a duration curve into tenor assuming par curve?" | This was a question. The answer given was yes. Section 4.4 specifies it. It is still open as C2. |
| C1: whether a curve that is not a par spread may build a hazard curve | "Yes its ok. Slight convention difference but often happens in markets" | A Z-spread or OAS curve is accepted on the hazard path and used as given (section 4.5). This specification had recommended refusing it. |
| C5: whether a spread is restated before it becomes a par spread quote | "We should have a helper to convert back and forth from different spread bases" | A helper in `core` converts a spread from one basis to another, both ways. The hand-off uses it to restate the curve's spread on the CDS premium basis (section 4.9). |

Four readings are mine and are not confirmed. The "right format" is read as
a curve that `calibration` reads through an interface in `core`. The par
conversion is read as a solve at each tenor. The answer to C1 is read as using
the number as it stands, with no model to convert it. In the answer to C5,
"spread bases" is read as the compounding and the day count a spread is stated
on, not the kind of spread.

## 3. Where it lives

### 3.1 What decides the placement

- `curve_fit` depends on `core` only. `calibration` and `factor` do not depend
  on `curve_fit`, and the owner does not want them tied.
- The par conversion of section 4.4 reads the curve at trial durations. A fixed
  list of points cannot serve it.
- A published curve adds the effect of categorical levels, such as rating or
  sector, to a cohort's base curve ([`CurveQuery`](../../../finstack-quant/curve_fit/src/publish.rs#L178)).
  The reader must be able to name them.
- Shared pieces belong in `core` (owner, 13 December 2026).
- A crate is split off only with a reason (owner, 1 January 2027).
- Bindings convert types. They hold no logic.

### 3.2 Candidates

| Candidate | Result |
|---|---|
| **A. A reading interface in `core`.** `curve_fit` provides it for `PublishedCurve`. `calibration` and `factor` take any curve that provides it. | No crate gains a dependency. The conversion can read any point. The binding passes its wrapped curve straight through. |
| B. `calibration` depends on `curve_fit`. | Ruled out by the owner's answer. |
| C. Hand over a table of points from [`get_curve_rows`](../../../finstack-quant/curve_fit/src/publish.rs#L426). | No dependency, but the duration conversion cannot read between trial points and the level effects are lost. |
| D. A new crate that depends on both. | Adds a crate for one function. Nothing is gained over A. |
| E. The bindings read the curve and build the quotes. | Puts financial logic in the bindings. |

### 3.3 Decision

Candidate A. The interface and the declaration go in `core`, beside the
existing reading trait [`Discounting`](../../../finstack-quant/core/src/market_data/traits.rs#L51).
The function that builds quotes goes in `calibration`. The panel builder goes
in `factor`. The only change to `curve_fit` is that `PublishedCurve` provides
the interface.

## 4. Design

### 4.1 The reading interface

```rust
/// A fitted curve that can be read at one point.
pub trait FittedCurve: Send + Sync {
    /// Date of the data the curve was fitted on.
    fn as_of(&self) -> Date;
    /// Range of `x` the cohort's curve was fitted on.
    fn range(&self, cohort: &str) -> Result<(f64, f64)>;
    /// Value at `x` for one cohort, with the effect of each named level added.
    fn value(&self, cohort: &str, x: f64, levels: &BTreeMap<String, String>) -> Result<CurveRead>;
}

/// One read of a fitted curve.
pub struct CurveRead {
    /// The curve's value, in the unit the declaration states.
    pub value: f64,
    /// Whether `x` was outside the fitted range and was moved to its end.
    pub clamped: bool,
}
```

`PublishedCurve` provides it from what it already has: its date, each cohort's
`x_min` and `x_max` ([`CohortCurve`](../../../finstack-quant/curve_fit/src/publish.rs#L128)),
and `value`. The published curve moves an `x` outside the range to its end
without saying so. The interface reports it, because a quote read beyond the
fitted range must be visible to the caller.

The interface has no unit and no meaning. Curve Fit's unit is a free label
([`ResponseSpec.unit`](../../../finstack-quant/curve_fit/src/spec.rs#L111)),
and its date is a label on which it does no arithmetic
([`PublishedCurve`](../../../finstack-quant/curve_fit/src/publish.rs#L64)).
Curve Fit has no financial type, and this keeps it so.

There is no batch read and no prepared reader. The Curve Fit documents say none
was built, and this specification does not add one.

### 4.2 The declaration

The caller states what the curve is. This is the owner's "agnostic to X axis or
spread type".

```rust
/// What a fitted spread curve holds.
pub struct SpreadCurveDeclaration {
    /// Which spread the curve's value is.
    pub spread: SpreadKind,        // Par, ZSpread, Oas
    /// Compounding and day count the spread is stated on.
    pub basis: SpreadBasis,
    /// Unit of the value: a decimal or basis points.
    pub unit: QuantityUnit,
    /// What `x` is.
    pub axis: CurveAxis,           // TenorYears, ModifiedDuration
}
```

- `SpreadKind` is new. No type in the workspace names the kind of a spread
  today.
- `SpreadBasis` is new. It holds the existing `Compounding` and the existing
  `DayCount`, and it is what the helper of section 4.9 converts between. Every
  quoted spread has a stated market compounding (owner, 22 December 2026).
- `QuantityUnit` is the unit type that slice U1a of the UI contract plan moves
  into `core`. This specification waits for it and does not add a second unit
  type.
- `CurveAxis` has two members in the first layer. Other duration measures are
  refused until a record defines them.

### 4.3 From a spread curve to a hazard curve

`calibration` gains one function. It takes a curve, its declaration, a request
and the market, and returns quotes and hazard steps.

```rust
pub fn par_spread_quotes(
    curve: &dyn FittedCurve,
    declaration: &SpreadCurveDeclaration,
    request: &ParSpreadQuoteRequest,
    market: &MarketContext,
) -> Result<ParSpreadQuotes>
```

The request lists the tenors and one entry for each hazard curve to derive. The
published curve holds none of the fields a CDS quote and a hazard step need
beyond the spread, so the entry carries them.

| Field of the quote or step | Where it comes from |
|---|---|
| [`CdsParSpread.id`](../../../finstack-quant/calibration/src/quotes/cds.rs#L85) | Built from the derived curve's id and the tenor. It is the same on every date. |
| `entity` | The request entry. |
| `convention` (currency and documentation clause) | The request entry. |
| `pillar` | The request's tenor, as a tenor pillar. |
| `spread_bp` | The curve read at that tenor, restated in basis points on the CDS premium basis by the helper of section 4.9. |
| `recovery_rate` | The request entry. |
| [`HazardCurveParams.curve_id`](../../../finstack-quant/calibration/src/api/schema/steps.rs#L278) | The request entry. |
| `entity`, `seniority`, `currency`, `recovery_rate`, `doc_clause`, `discount_curve_id` | The request entry. |
| `base_date` | The request. It must equal the curve's date, or the call is an error. |
| `notional`, `method`, `cds_valuation_convention` | The step's own defaults. |

The request entry also names the cohort and the levels to read, for example the
cohort `BB` and the level `sector = energy`.

The function returns three things.

- The quotes, built with the existing
  [`CdsQuote::par_spread`](../../../finstack-quant/calibration/src/api/authoring.rs#L276).
- One hazard step for each derived curve.
- One row for each read: the curve, the tenor, the `x` read, the value, the
  declared spread type, and whether it was clamped.

The caller runs the existing calibration with those quotes and steps. Nothing
in the hazard step changes.

It is a function and not a new kind of step. A calibration plan is a JSON
document, and `calibration` cannot name Curve Fit's type to parse one from it.

**Acceptance.** The hazard curve that results carries a recipe of origin `Fit`
([`HazardCalibrationOrigin`](../../../finstack-quant/core/src/market_data/term_structures/hazard_calibration.rs#L11))
that passes `validate_replay_source`. Then the three places that shock credit
work with no change: Scenarios
([`par_cds_effects`](../../../finstack-quant/scenarios/src/adapters/curves.rs#L397)),
Attribution
([`shift_credit_curves_par_spread`](../../../finstack-quant/attribution/src/credit_cascade.rs#L571))
and Portfolio
([`bump_credit_spreads`](../../../finstack-quant/portfolio/src/sensitivity/credit.rs#L31)).

**Quote names must not change between dates.** One path in Attribution pairs
an opening quote with the closing quote of the same pillar date and the same
id, and fails when there is none
([`shifts.rs`](../../../finstack-quant/attribution/src/metrics_based/shifts.rs#L515)).
Derived curves therefore build their ids as above, the same way on every date.
How a tenor pillar becomes a date on two different days was not read, so
whether two dates pair correctly is not established (section 11).

### 4.4 A curve against duration

A hazard step needs a spread at each tenor. A curve fitted against duration
gives a spread at each duration. The conversion assumes that each point of the
curve is a bond priced at par.

For a tenor `T` in years, a coupon frequency `m`, the risk-free par rate `r(T)`
from the discount curve, and the fitted curve `s(D)`:

```text
y(D)      = r(T) + s(D)                        yield of the par bond
Dpar(T,y) = (1 - (1 + y/m)^(-m T)) / y         its modified duration
solve D*  :  D* = Dpar(T, r(T) + s(D*))
par spread at T = s(D*)
```

The duration of a par bond falls as its yield rises, so the unknown is on both
sides. The solve runs once for each tenor and each derived curve.

Three properties set the rules.

- **A ceiling.** `Dpar` never exceeds `1 / y`. At a 10% yield paid twice a year
  a 10-year par bond has a duration of 6.231, a 30-year par bond 9.465, and no
  par bond exceeds 10. At 5% a 30-year par bond has 15.454. Points of the
  fitted curve above the ceiling belong to bonds below par. No tenor reads
  them.
- **One root when the curve does not fall.** If `s` does not fall as `D` rises,
  `D - Dpar(T, r(T) + s(D))` rises throughout and has one root between zero and
  `T`. A curve that falls steeply can have several. The function then fails and
  names the curve and the tenor (C4).
- **Reads outside the fitted range.** A root outside the cohort's range is read
  at the end of the range and reported as clamped.

The conversion is defined for modified duration of a fixed-rate bond. Its two
pieces stand differently.

- **The par rate exists, out of reach.** The bond code has
  [`par_rate_and_annuity_from_discount`](../../../finstack-quant/valuations/fixed-income/src/bond/pricing/quote_conversions/annuity.rs#L121).
  The library of `calibration` depends on `valuations/core`, `valuations/rates`
  and `valuations/credit`, and not on the bond crate
  ([`Cargo.toml`](../../../finstack-quant/calibration/Cargo.toml#L12)). The
  helper moves down to a crate both can reach, and is not written a second
  time. That is my application of the owner's rule of 13 December 2026 to
  this case. The owner has not ruled on it.
- **The par bond's duration is new.** It needs a financial record (C3).

A term loan pays a floating rate. Its modified duration is short and says
little about its spread. The first layer fits loans against tenor and refuses a
duration axis for them (C6).

### 4.5 Other spread types

The owner decided C1: a curve declared as a Z-spread or an OAS is accepted on
the hazard path. "Slight convention difference but often happens in markets."

- **The number is used as given.** The curve's value at a tenor becomes the
  par spread quote at that tenor. No model converts a Z-spread or an OAS into
  a par spread. Only the basis restatement of section 4.9 applies.
- **The assumption is visible.** Each row of the result states the declared
  spread type. So does the result as a whole. A report can then show that a
  hazard curve was built from a Z-spread or an OAS.
- **A shock moves the declared spread.** The quotes that a par spread shock
  bumps and recalibrates are the numbers the curve was read at. On such a
  curve a shock of 50 basis points is 50 basis points of Z-spread or OAS.
- **A curve against duration converts the same way.** Section 4.4 assumes a
  par bond. Applying it to a Z-spread or OAS curve is part of the same
  accepted difference. That reading is mine.

The owner's rule of 22 December 2026 stands: an OAS is the whole spread, and
nothing is added back to it. Here an OAS curve is not added to a hazard curve.
It is the input the hazard curve is calibrated from.

A Z-spread or OAS curve keeps its two other uses. Factor can read it
(section 4.6). A bond definition can take a value from it as `quoted_z_spread`
or `quoted_oas`.

### 4.6 Factor inputs

`factor` gains a builder that fills a `HistoryPanel`. It takes one fitted curve
for each date, the declaration, and for each issuer a cohort, levels and a
reference point. It reads through the same interface and writes decimals, as
the panel holds today.

The factor model records the declaration and the reference point, so that
Attribution can tell which spread the factor levels are in. That record and its
use are slice CRV-3 of the plan. The plan's open decisions D7, D8 and D9 on
stand-ins, reference points and level effects are not repeated here.

### 4.7 Errors and reports

| Condition | Result |
|---|---|
| The declared spread is a Z-spread or an OAS, on the hazard path. | Not an error. Each row, and the result, state the declared type. |
| The curve's date differs from the base date. | Error naming both dates. |
| The cohort is absent, or has no curve. | The published curve's own error. |
| The axis is duration and the measure is not modified duration. | Error. |
| The duration solve has no single root. | Error naming the curve and the tenor. |
| A read was outside the fitted range. | Not an error. The row says so. |
| A spread is not positive after restatement. | The quote's own validation error. |

### 4.8 Determinism

Quotes come out in the order of the request's curves, then its tenors. Ids are
built from the request. Nothing is ordered by a hash.

### 4.9 The spread basis helper

The owner decided C5: "We should have a helper to convert back and forth from
different spread bases". A basis here is the compounding and the day count a
spread is stated on.

**What exists.** `core` converts a rate between compoundings, both ways
([`convert_rate`](../../../finstack-quant/core/src/math/compounding.rs#L396)). It converts
a spread one way only: from its quoted compounding to a continuous shift, at a
given level of the base rate
([`continuous_spread_shift`](../../../finstack-quant/core/src/math/compounding.rs#L320)).
Nothing converts a spread back from a continuous shift, or from one periodic
basis to another. Nothing converts a spread's day count.

**Why a spread needs the level.** A spread is the difference of two rates.
Restated on another compounding, it depends on the rate it is added to. The
existing function takes that rate, and the helper does too.

**The helper.** One function in `core`, beside `Compounding`.

```rust
/// A spread restated from one basis to another, at one level of the base rate.
pub fn convert_spread(
    spread: f64,
    base_rate: f64,
    from: &SpreadBasis,
    to: &SpreadBasis,
) -> Result<f64>
```

- `spread` is a decimal on the `from` basis. `base_rate` is the base rate it
  is added to, continuously compounded, as the existing function takes it.
- The compounding part goes through the continuous shift: the existing
  function one way, and its inverse, which is new, the other way.
- Converting from one basis to another and back returns the input.
- The day count part is new, and its rule is C7.

**Who uses it.**

- The hand-off, from the basis the curve declares to the CDS premium basis.
  It converts at the discount curve's rate for the tenor.
- Any report that shows a bond's and a loan's spread side by side. The
  calibrated adder specification names one such case.

## 5. Reuse or new

| Piece | Reuse or new |
|---|---|
| Reading a fitted curve | Reuse `PublishedCurve::value`. New: the trait in `core`. |
| Compounding | Reuse `core`'s `Compounding`. |
| Spread basis conversion | Reuse `convert_rate` and `continuous_spread_shift`. New: `SpreadBasis`, the inverse, the day count part and the two-way helper, in `core`. |
| Unit | Reuse `QuantityUnit` once U1a delivers it. |
| Spread kind, axis, declaration | New, in `core`. |
| CDS par spread quote | Reuse `CdsQuote::par_spread`. |
| Hazard calibration and its recipe | Reuse, unchanged. |
| Shocks | Reuse `rebuild_hazard_curve`, unchanged. |
| Par rate from a discount curve | Reuse the bond code's helper, moved to where `calibration` can reach it. |
| Par bond duration and the solve | New, in `calibration`, with a record. |
| Factor panel | Reuse `HistoryPanel`. New: the builder. |

## 6. Bindings

- Python gains `par_spread_quotes` in `calibration`. WASM gains
  `parSpreadQuotes`. Each takes the published curve object, a declaration and a
  request object.
- The binding passes its wrapped `PublishedCurve` as the curve. It does no
  reading and no arithmetic.
- The declaration and the request are data types. Their WASM twins are the
  schema-generated types.
- The factor panel builder is bound the same way.
- The helper is bound as `convert_spread` in Python and `convertSpread` in
  WASM.
- The parity ledger, the stubs and the facade are updated in the same slice.

## 7. Testing

These follow ADR 0039.

- **The par conversion** is checked against fixed cases prepared outside the
  test, including the three durations in section 4.4 and a tenor whose root
  lies outside the fitted range.
- **The spread basis helper** is checked against fixed cases prepared outside
  the test, including the semiannual case the existing function documents. A
  conversion there and back returns the input, which is a check on production
  output only.
- **A stored-value curve** that provides the trait is an input fixture. The
  owner's ruling of 17 December 2026 allows test-side implementations of public
  caller traits as fixtures.
- **The hazard curve reprices its quotes.** The par spread of a CDS at each
  pillar, from production code, equals the quote the curve was read at.
- **The recipe replays.** A par spread shock from Scenarios on a derived curve
  succeeds, and the curve moves.
- **Other spread types.** The same curve declared as a Z-spread gives the same
  quotes as it does declared as a par spread, and every row states the
  declared type. Both sides are production outputs.
- **Refusals.** A date mismatch and a falling curve each fail with the stated
  error.
- **Published curve.** Its provided trait returns the same value as `value`,
  and reports a clamped read at each end of the range.

## 8. Sites the change touches

- `core`: the trait, the declaration and its two enums, `SpreadBasis` and the
  helper, and their schema entries.
- `curve_fit`: one implementation of the trait, and its README line that no
  domain crate reads it.
- `calibration`: the function, the request and result types, the par bond
  duration and its solve.
- The bond crate and the crate the par rate helper moves to.
- `factor`: the panel builder.
- Python and WASM bindings, stubs, facade, parity ledger.
- Decision records: the hazard calibration record for C1, and those of
  section 10. One notebook (CRV-7 of the plan).

## 9. Delivery layers

Each layer works end to end before the next is started.

| Layer | What it delivers | Plan slice |
|---|---|---|
| 1 | The trait, the declaration, the spread basis helper, and `PublishedCurve` providing the trait. | CRV-1 |
| 2 | Quotes and hazard curves from a curve against tenor. A scenario shocks the result. | CRV-2 |
| 3 | The duration conversion. | CRV-2 |
| 4 | The factor panel builder. | CRV-4 |
| 5 | Bindings, the notebook and the documents. | CRV-7 |

Layer 1 needs slice U1a of the UI contract plan for the unit type.

## 10. Decisions for the owner

C1 and C5 are decided (section 2). C1 is D5 of the plan, and the hazard
calibration record needs an amendment that states the assumption. C5 needs a
record for the helper: the day count part, which is C7, and the rate the
hand-off converts at.

| ID | Decision | Recommendation | Alternative |
|---|---|---|---|
| C2 | How is a curve against duration used? This is D6 of the plan. | Solve at each tenor under the par assumption, when the curve is read. | Convert each bond's duration to a tenor before the fit, so the curve is fitted against tenor. |
| C3 | Which duration and which par bond does the conversion use? | Modified duration of a fixed-rate par bond at the declared coupon frequency, by the closed form in section 4.4, with a record. | Build a production bond at par and read its duration measure at each trial. |
| C4 | What happens when the solve has several roots? | Fail, naming the curve and the tenor. | Take the smallest root and report it. |
| C7 | How does the spread basis helper convert a day count? | It takes the period the spread accrues over, and keeps the accrued amount the same on both day counts, using the existing year fractions. For the hand-off the period runs from the base date to the tenor's date. | The ratio of year lengths, for day counts whose year length is fixed. Any other day count is refused by name. |
| C6 | Does a loan curve against duration convert to tenors? | Not in the first layer. Fit loans against tenor. | Define the conversion for a floating-rate loan's spread duration, with a record. |

## 11. Not established

- Whether a derived curve's quotes on two dates pair correctly in Attribution.
  That depends on how a tenor pillar becomes a date, which was not read.
  Attribution also has a second way of measuring a curve's move, which prices
  the opening contracts on both markets and does not pair by id.
- Which crate the par rate helper should move to. It was found in the bond
  code. Its other callers were not traced.
- How a fit behaves on real cohorts: how often a curve falls, and how far
  tenors read beyond the fitted range.
- Whether a hazard step calibrates cleanly to par spreads read from a smooth
  fitted curve at every standard tenor.
- How the helper converts a day count, until C7 is decided. Its compounding
  part rests on existing code. Its day count part does not.
- Which rate the hand-off converts at. The discount curve's rate for the tenor
  is my choice.
- How far a hazard curve built from a Z-spread or an OAS differs from one
  built from par spreads of the same issuers. The owner called the difference
  slight. No figure was computed.

## 12. References

- Plan: [credit curve integration](CREDIT-CURVE-INTEGRATION-2027-01-01.md).
- Companion: [calibrated adder specification](CALIBRATED-ADDER-SPEC-2027-01-01.md).
- Curve Fit: [toolkit specification](../partial/CURVE-FITTING-TOOLKIT-SPEC.md)
  and record [CURVE-FIT-006](../../decisions/financial/curve-fit/06-tabulation-node-merge-and-serving.md).
- Hazard calibration: records
  [CALIBRATION-TARGETS-005](../../decisions/financial/calibration-targets/05-hazard-calibration.md)
  and [CALIBRATION-TARGETS-017](../../decisions/financial/calibration-targets/17-calibration-replay.md).
- Shocks: record [SCENARIOS-007](../../decisions/financial/scenarios/07-hazard-quote-shocks.md).
- Units: [UI contract layer plan](UI-CONTRACT-LAYER-2026-12-31.md), slice U1a.
- Tests: [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md).
