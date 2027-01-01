# FACTOR-001: Factor definitions, units, and configuration validation

**Decision status:** Accepted 2026-11-17 for ordered factor bases, typed shock coordinates and checked configuration.

**Implementation status:** Rust checks the ordered factor basis, explicit shock units, bump sizes and risk controls on configuration and risk entry paths.

**Validation status:** See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision

1. Bind factor definitions, sensitivities and covariance to the same ordered factor basis. Require unique, exact, nonblank factor IDs, matching axes and coordinates, a declared covariance horizon and one reporting currency for monetary sensitivities. Reject mismatches before computing risk. [Matrix invariants](matrix-invariants.md) · [Factor risk](factor-risk.md).
2. Require an explicit positive finite magnitude in the declared unit for every active finite-difference bump. Retire implicit one-unit defaults and the custom-factor rate fallback. Distinguish relative spot and FX moves from additive volatility moves. For example, one absolute volatility point moves sigma from 20% to 21%; a 1% relative shift moves it to 20.2%. Keep assignment-driven credit distinct from market-mapped shocks. [Portfolio shock and routing contract](../portfolio-execution/12-factor-shocks-and-routing.md#accepted-decision-for-checked-portfolio-factor-shocks-and-routing).
3. Share Rust admission checks at construction and restoration. Reject incompatible factor and mapping combinations, duplicate targets, unknown bump IDs, and invalid tenor grids or weights. Validate matcher references against the declared universe. Require an explicit risk measure and finite VaR or ES confidence strictly in `(0.5, 1)`. Keep Strict as the default. Warn can return an incomplete assignment report under the [accepted coverage rules](../portfolio-attribution/12-factor-assignment-and-credit-exposures.md#accepted-decision-for-checked-factor-assignment-and-credit-exposures).

## Current implementation and evidence

[Factor definitions](../../../../finstack-quant/factor/src/primitives/definition.rs) check mapping compatibility and target identity.
[Configuration](../../../../finstack-quant/factor/src/config.rs) validates the declared matcher universe, bump overrides and risk measure, including confidence for tail measures.
[FactorBasis](../../../../finstack-quant/factor/src/basis.rs) records reporting currency, covariance horizon and both ordered coordinate lists.
[Risk aggregation](../../../../finstack-quant/factor/src/risk/parametric.rs) checks those lists, ordered IDs and any matrix currency tag before summing exposures. The supplied covariance already reflects its horizon.

The [multi-asset control](../../../../finstack-quant/factor/tests/factor/multi_asset_config.rs) uses a quarter-year USD basis with equity percent followed by absolute volatility points. It rejects a swapped covariance basis even though both lists have length two.
One additive volatility point takes 0.20 to 0.21. A relative one-percent move on a spot of 100 takes it to 101.
[Configuration tests](../../../../finstack-quant/factor/tests/factor/config.rs) cover missing steps and [envelope tests](../../../../finstack-quant/factor/tests/factor/schema_contract.rs) exercise explicit measure, horizon and positive steps.

A direct credit curve operation uses `HazardBp` for native annual intensity. `CreditSpread` replays CDS quotes under calibration authority. `AssignmentCredit` uses issuer loadings and quote CS01. The latter two use `CreditBp`. The [portfolio controls](../../../../finstack-quant/portfolio/src/factor_model/model/tests.rs) distinguish native intensity and quote replay on the same credit exposure. The [delta engine](../../../../finstack-quant/portfolio/tests/portfolio/delta_engine.rs) rejects an assignment as a direct shock. A caller-supplied raw matrix requires a declared basis. A generated matrix must also agree with its originating coordinates.

## Historical audit

The observations, test results and open issues below describe the earlier audit. The current implementation and qualification status appear above.

**Historical implementation status:** Ordered factor IDs, matcher-universe checks and risk-confidence validation are implemented. Explicit bump coordinates, full configuration admission and checked risk-basis alignment remain pending.

**Historical validation status:** All 343 Factor Rust tests passed on 2026-11-17 against current behavior. The accepted configuration rules and host and downstream consumers still need qualification.

### Observed choice and rationale

Represent the factor universe as ordered typed definitions, an aligned covariance matrix, declarative matching, and a selected risk measure. The observed rationale is a single configuration consumed by portfolio sensitivity engines; the numerical bump execution belongs to that downstream scope.

### Input domain and conventions

A definition associates a factor ID/type with parallel curves, tenor-weighted curve buckets, equity tickers, an FX pair, or volatility surfaces. Rate/credit/inflation/custom bump defaults are in bp; equity/commodity/FX defaults are percent; volatility defaults are vol points (1 = 0.01 absolute vol). Custom types inherit the rates default. Covariance must be expressed in the same factor coordinates and horizon as sensitivities. This crate does not attach a reporting currency or automatically reconcile covariance units.

### Algorithm stages

1. Resolve a per-factor bump override before the type default; every default magnitude is 1.
2. Validate exact ordered equality of definition IDs and covariance IDs. Covariance construction separately rejects duplicate IDs.
3. Validate confidence for VaR/ES: finite and strictly between 0.5 and 1. Variance is the default measure.
4. Enumerate every declaratively emitted factor ID and reject an undeclared ID; reject duplicate credit issuer rows both inside one matcher and across cascade members.
5. A strict envelope loader decodes the exact `finstack_quant.factor_model_config/1` marker, then invokes configuration validation; ordinary configuration deserialization does not run the whole validation.

### Selection and controls

`unmatched_policy=None` selects Strict at the portfolio boundary; Warn is explicit. `bump_config=None` selects type defaults. Volatility uses the shared `Percent` bump tag even though its configured magnitude is absolute vol points; consumers must preserve the described distinction. Inflation and base-correlation dependencies are not automatically assigned to Discount/Forward/Credit: `matches_dependency_type` has explicit branches. A credit index matches Credit but not the Hazard curve-type filter; a credit curve matches both.

### Limitations, failures, and fallbacks

Configuration validation does not validate bump magnitudes, unknown override IDs, compatibility between factor type and mapping, or tenor-weight shapes. Raw in-memory configs and `FactorModelConfigEnvelope::new` can therefore carry values beyond this validator. This is a validation-scope fact, not proof that every downstream engine accepts them.

### Alternatives and tradeoffs

Typed mappings carry the unit of each financial operation. Shared admission lets pricing and risk consumers use the same configuration contract while retaining operation-specific checks on actual market targets and delivered moves.

### Implementation and evidence

- [src/config.rs](../../../../finstack-quant/factor/src/config.rs) — inspected implementation.
- [src/primitives/definition.rs](../../../../finstack-quant/factor/src/primitives/definition.rs) — inspected implementation.
- [src/primitives/factor_types.rs](../../../../finstack-quant/factor/src/primitives/factor_types.rs) — inspected implementation.
- [src/primitives/dependency.rs](../../../../finstack-quant/factor/src/primitives/dependency.rs) — inspected implementation.
- [src/envelope.rs](../../../../finstack-quant/factor/src/envelope.rs) — inspected implementation.

[tests/factor/multi_asset_config.rs](../../../../finstack-quant/factor/tests/factor/multi_asset_config.rs) covers multi-asset, exact-axis and strict-envelope behavior. [src/config.rs](../../../../finstack-quant/factor/src/config.rs) contains matcher-universe, confidence and volatility unit tests. These tests passed against the current implementation. Qualify the accepted admission rules, host parity and downstream unit consistency.

## Follow-up tracking

Implementation reconciliation and qualification are tracked in the
[scope follow-ups](../FOLLOW_UPS.md#factor-models).
