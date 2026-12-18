# Reference calculations for fixed test expectations

Each script here recomputes numbers that a test asserts as fixed literals or
fixture `expected` values. None imports `finstack_quant`, none writes a file,
and no test or gate calls them. Run one by hand from the repository root when
the inputs of its test change:

```sh
uv run --no-sync python -m scripts.golden.reference.<name>
```

Most scripts were written on 2026-12-17 from worksheets prepared outside the
repository during the December 2026 test rewrite. Each rewrite printed values
identical to its worksheet (Python 3.14.8, QuantLib 1.43, NumPy 2.5.1, macOS
arm64). `lmm_paths`, `lmm_consumer`, `ois_reference` and `swaption_numeraire`
had no worksheet: they follow the Rust reference code the rewrite deleted,
and print a pass or fail per fixture field. A script's module docstring lists
the pins it reproduces, the pins it does not, and what it hard-codes.

A matching script shows that a second implementation of the stated method
agrees with the pin. It does not show that the method is right, and several
scripts mirror production choices. Those limits are listed below.

## Scripts and what they reproduce

| Script | Reproduces | Limits |
| --- | --- | --- |
| `coupon_reference` | Nine `PINNED_PV` entries and the rescaled CMS swap in `valuations/tests/instruments/coupon_strike_inflation_wire_keys.rs` | The CMS spread option pin equals the 20-point Gauss-Hermite value, which is production's quadrature order. Higher orders differ by 1.35e-7 against a 1e-7 tolerance. |
| `facility_reference` | `FACILITY` and `SENIOR_NOTE` in `pricing_cases.rs`, nine facility and revolver pins in `loan_facility_wire_keys.rs`, the inflation-linked bond and floored senior note in `coupon_strike_inflation_wire_keys.rs` | The revolver legs ignore the declared two-day reset lag and use QuantLib's US settlement calendar where the instrument names `usny`. The `abf_draws` draw dated 2024-06-15 is carried for its whole quarter. The bond's deflation floor is not modelled. |
| `loan_reference` | Ten `tl_*` pins and `lre_base` in `loan_facility_wire_keys.rs` | `makewhole` equals `base` by construction: the script has no make-whole logic. It ignores the declared two settlement days, and codes the two delayed-draw OID policies identically. That it still matches the pricer is a question for the pricer, not evidence for the pin. |
| `note_reference` | `snowball` and `tarn` in `coupon_strike_inflation_wire_keys.rs` | Reuses the pricer's 32 seeded antithetic draws through its own Philox, seed and Box-Muller code. It checks path arithmetic at that seed, not sampling accuracy. |
| `convertible_reference` | Six `cb_*` pins in `loan_facility_wire_keys.rs` | The triggered and call-protected values rest on smoothing terms that follow a lattice's behaviour, and the trigger is node by node where the instrument specifies 20-of-20 days. Treat these six as a reconstruction of the pricer's output. |
| `regression_ir` | 17 fields of 4 fixtures under `regression_goldens/` (rate futures, bond future, IRS) | Two convexity adjustments and the conversion factor are fixture inputs echoed back. |
| `regression_loans` | 11 fields of 3 fixtures (two convertibles, term loan) | The conversion option is never exercised: lattice and plain risky DCF agree to 1e-9. Term-loan NPV is the quoted price plus accrued. |
| `regression_structured_credit` | 10 fields of 2 fixtures | One hand-built ledger serves both deals and its terms are constants. `z_spread` is circular: the quote is the cashflow PV at 1,000 bp. |
| `regression_credit` | 8 fields of 2 fixtures (CDS, CDX tranche) | The five tranche fields pass on the relative tolerance only. Correlations, LGD and name count are constants. |
| `regression_equity` | 38 fields of 8 fixtures | The five AAPL SVI fields match only through a fit stopped at production's 300-iteration cap. The converged fit gives NPV 2068.3948 against the pinned 2068.3540 on a 1e-6 tolerance. |
| `regression_fx` | 29 fields of 5 fixtures | Five fields pass on the relative tolerance only. |
| `regression_inflation` | 12 fields of 3 fixtures | |
| `lmm_paths` | The six `models/tests/fixtures/lmm_*.json` files and three literals in `models/tests/performance/lmm.rs` | Regenerates the seeded draws with its own Philox and Box-Muller code. Path values agree to about 10 ulp, not bit for bit. |
| `lmm_consumer` | `lmm_consumer.json`, `lmm_caplet_pvs.json` and the caplet moments in `valuations/rates/tests/performance/lmm_consumer.rs` | Mirrors production's tenor model, exercise-aligned grid rule and regression threshold, read from production source. |
| `ois_reference` | Every entry of `valuations/rates/tests/irs/validation/ois_reference.json` and three literals in `tests/irs/horizon_market_fixings.rs` | Mirrors production's bump form, curve conditioning and `log1p` rate arithmetic; a 1e-13 bound there sits at rounding noise. Takes `usny` to be QuantLib's Federal Reserve calendar. Other literals in the two validation tests are not produced. |
| `swaption_numeraire` | The 11 Monte Carlo pins in `valuations/rates/src/swaption/pricing/tests/numeraire.rs` | Pins a seeded path, grid and regression rule. It checks arithmetic, not the Monte Carlo method. |
| `attribution_reference` | `finstack-quant-py/tests/test_attribution_entry.py` | Weekend-only date rolling. Two literals are one ulp from the script's value. |
| `bdt_reference`, `bdt_quotes_reference` | Seven pins in `valuations/fixed-income/tests/bond/metrics/spreads.rs` | Ten fixed Newton steps, a two-node smoothing correction, and a call step that sits off the call date so the strike is grown, not discounted. A reconstruction of lattice behaviour. |
| `hw_reference`, `hw_base` | Pins in `src/bond/metrics/price_yield_spread/embedded_option_value.rs` and three in `spreads.rs` | Three-node lattice with a hard-coded USD 25,000 strike add-on. `hw_base` backs one pin; its closed-form lines are unpinned and do not match the lattice pins. |
| `callable_credit_reference`, `callable_credit_bond` | Loan and bond PVs, vega and option value in `valuations/tests/instruments/common/test_callable_credit_baseline.rs` | No OAS is solved: the first OAS pin is only revalued at a hard-coded OAS and the second (99.0, -14.82 bp) is not produced. The loan lattice (100 steps, coupon placement, every-step call test) follows the pricer. |
| `credit_grid_reference`, `hw1f_exercise_control` | The six PVs in `valuations/fixed-income/tests/bond/exercise_grid.rs` | Three literals differ from the script in the last digit (tolerance 0.01). Daily discount ratios are taken from the curve base date while other terms use the valuation date. |
| `merton_bond_reference` | `bond/types/tests/stepup.rs`, `bond/pricing/merton_mc/pricer.rs` | |
| `tips_reference` | Five pins under `valuations/fixed-income/tests/inflation_linked_bond/` | |
| `convertible_grid` | Convertible base PVs across `valuations/fixed-income/tests/convertible/` | Ported from JavaScript. One literal is 9e-13 from the printed value. Greeks and credit-adjusted values are not produced. |
| `cds_option_reference` | 140 literals in `valuations/credit/src/cds_option/spread_quadrature/tests.rs`, one in `test_plots_theta.py` | 19 literals there are not produced. Node counts and iteration caps are worksheet choices, not checked against production. |
| `cds_oracle` | Seven pins in `valuations/credit/src/cds/pricing/tests.rs` and `cds/marginable.rs` | Uses QuantLib's Federal Reserve calendar. The worksheet used the settlement calendar and missed the two 20-day-delay pins by USD 11.8. Dirty PV01 is not produced. |
| `hw1f_note_controls` | TARN, snowball and callable range accrual pricer pins under `valuations/exotics/src/exotics/` | One snowball literal only to 8e-10. |
| `revolver_hw_moments`, `revolver_reference` | Three moments in `revolving_credit/pricing/path_generator.rs`; `revolving_credit_parity.rs` and `test_pricing_review.rs` | Forward knots are copied from the test setups. CIR parameters are hard-coded. |
| `scenario_reference` | FRN and deposit pins in the scenarios horizon tests (Rust, Python, WASM) | Return ratios are not produced. |
| `rates_lmm`, `rates_gh` | Inline LMM pins in `valuations/rates/src/swaption/pricing/`; three two-decimal Hull-White pins | Five forwards and a terminal discount factor are hard-coded. The Hull-White grid still moves by 0.01 to 0.12 USD between 3,001 and 6,001 nodes. |
| `bondplots`, `dcfplots`, `fixed_ref`, `option_profile`, `plotrefs`, `py1mcplots` | `finstack-quant-py/tests/test_plots_*.py` and one WASM scenario pin | `py1mcplots` re-implements the Philox stream and the capture-ranking hash. Many printed values have no pin. |
| `stmt_independent` | Statements forecast and Monte Carlo pins under `finstack-quant/statements/tests/` | Mirrors the documented seed protocol, so it cannot catch an error in the protocol. Its lognormal variance tolerance (4% of variance) is not the 10% the test pins. |
| `marginirs`, `recovery`, `xref` | Bilateral IRS margin, recovery and risk-budget pins | SIMM weights and correlations are constants, not checked against ISDA. |
| `py2tranche` | Portfolio tranche bench and factor-model pins | Matches only at 256 quadrature nodes, to 15 digits. |
| `calibration_cds`, `calibration_credit_risk`, `calibration_tranche` | Calibration bench preflight values, `reference_envelopes.rs` and the crate doctest value | The base-correlation pins are a round trip: the tranche quotes were generated by pricing at known correlations. |
| `calibration_rates` | Calibration bench values in `calibration/benches/calibration.rs` | Does not reproduce the FRA DV01 pin (see below). |
| `credit_factor_attribution` | Credit-factor pins in `attribution/tests/attribution/` | Re-quotes opening contracts on the closing date. Carry weights and step moves are constants. |
| `portfolio_sensitivity` | Portfolio bench preflight pins | The portfolio test pins are exactly ten times its numbers (USD 97,000 against 9,700). Nothing is rescaled. |

The `regression_*` scripts print one row per expected field and exit non-zero
on any failure, using the golden runner's rule (absolute or relative
tolerance).

## Not reproduced

| Item | Result |
| --- | --- |
| FRA DV01 in `calibration/benches/calibration.rs` | `calibration_rates` gives 243.327 against the pinned 246.433 (tolerance 0.10). No calculation of the pinned value was found. |
| Portfolio test pins in `repricing_engine.rs` and `delta_engine.rs` | Ten times `portfolio_sensitivity`'s numbers. |
| Second OAS pin in `test_callable_credit_baseline.rs` | No calculation found. |
| `curves_reference` worksheet | Not run and not checked in: it needs SciPy, which the project environment does not carry. |

## Pins with no calculation found

No script or worksheet produces these. They are unverified pins.

- `cap_floor`, `forward_rate_agreement` and the 15 bp cap in
  `coupon_strike_inflation_wire_keys.rs`.
- `usd_cap_5y_atm_black__hw1f.csv` (method described in its
  `RECONCILIATION.md`; it uses the engine's calibrated discount factors).
- The FRN totals in `test_callable_floating_resets.rs` (two CSVs of
  components exist; nothing generates them).
- The Bermudan grid regressions in
  `valuations/tests/valuations/production_audit.rs`, recorded from the pricer.
- The tranche reference fixtures added under
  `valuations/credit/tests/fixtures/` (`tranche_*_reference.json`,
  `tranche_distribution.json`).

`fixtures.toml` records the origin of every test data file the rewrite added;
`scripts/check_fixture_origins.py` keeps it complete.
