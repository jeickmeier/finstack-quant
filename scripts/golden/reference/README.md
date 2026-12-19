# Reference calculations for fixed test expectations

Each script here recomputes numbers that a test asserts as fixed literals or
fixture `expected` values. None imports `finstack_quant`, none writes a file,
and no test or gate calls them at runtime. Run one by hand from the repository
root when the inputs of its test change:

```sh
uv run --no-sync python -m scripts.golden.reference.<name>
```

A matching script shows that a second implementation of the stated method agrees
with the pin (using Python 3.14, NumPy, and QuantLib 1.43 without SciPy).
Where legacy regression tests intentionally pin a specific discretization or
seeded RNG stream alongside converged analytical checks, both are kept clearly
segregated and documented below.

## Scripts and what they reproduce

| Script | Reproduces | Notes / Scope |
| --- | --- | --- |
| `analytics_portfolio_reference` | 9 calculated fixtures in `analytics/tests/data/` and `portfolio/tests/fixtures/` (`4,304` checks) | Independent returns, OLS, Sortino, waterfall, and rollup checks |
| `attribution_reference` | `finstack-quant-py/tests/test_attribution_entry.py` | Weekend-only date rolling |
| `bdt_quotes_reference`, `bdt_reference` | BDT bond OAS/EOV pins in `valuations/fixed-income/tests/bond/metrics/spreads.rs` | Segregates converged 1,600-step BDT benchmarks from 42/84-step lattice pins |
| `bermudan_hw1f_greeks` | Bermudan HW1F PV/Delta/DV01/Gamma in `production_audit.rs` and `metric_reuse.rs` | Converged QuantLib 400x800 FD reference |
| `bondplots`, `dcfplots`, `fixed_ref`, `option_profile`, `plotrefs`, `py1mcplots` | `finstack-quant-py/tests/test_plots_*.py` and WASM scenario plots | Analytical / Philox path references |
| `breakeven_targets_reference` | 10 `BreakevenTarget` linear benchmarks in `valuations/tests/core/breakeven.rs` | Analytical break-even targets |
| `calibration_cds`, `calibration_credit_risk`, `calibration_tranche` | Calibration bench preflight, `reference_envelopes.rs`, `credit_calibration.rs`, doctest | Uses aligned 224-node quadrature and non-circular inputs |
| `calibration_fixtures_reference` | `credit_smiles.json` and 4 `calibration/tests/fixtures/` files | SVI / spline calendar smiles |
| `calibration_rates` | All calibration bench values in `calibration/benches/calibration.rs` | Computes direct zero-shift FRA DV01 (`246.433`) and 1Y OIS factor |
| `callable_credit_bond`, `callable_credit_reference` | Loan/bond PVs, vega, option value, and both OAS solves in `test_callable_credit_baseline.rs` | Root-finds both OAS #1 and OAS #2 (`99.0`, `-14.821 bp`) |
| `cashflows_fixtures_reference` | 35 calculated fixtures across `cashflows/benches/data/`, `builder/tests/`, `e2e_invariants/`, `performance/support/` | Schedule accruals, amortization, balances, and pool service |
| `cds_option_reference` | All 159 CDS option quadrature/diagnostic pins in `cds_option/spread_quadrature/tests.rs` | Unified quadrature with refinement convergence guards |
| `cds_oracle` | CDS, marginable CDS, dirty PV01, and CDX index pins (48 checks) | Uses `UnitedStates::FederalReserve` calendar |
| `cds_tranche_dispersed_risk` | Dispersed-pool finite tranche CS01/DV01 checks in `cds_tranche/metrics_calculator_tests.rs` | Independent pool risk calculation |
| `cmo_rmbs_reference` | `accrual_cashflows.json`, `mortgage_pool.in`, and `stochastic_tranche_pv_tests.rs` (`3,619` checks) | 360-period CMO waterfall + WAL + scenario shocks |
| `convertible_grid` | Convertible base PVs across `valuations/fixed-income/tests/convertible/` | Segregates 2,000-step CRR converged benchmarks from 200-step CRR pins |
| `convertible_reference` | `cb_*` convertible pins in `loan_facility_wire_keys.rs` | Black-Scholes & 800x800 barrier Crank-Nicolson PDE |
| `core_fixtures_reference` | 63 calculated fixtures across `core/` tests and benches | Decimal rounding (346 rows), Sobol CSV/JSON, Cholesky, OLS, monotone convex |
| `coupon_reference` | Coupon-catalogue wire-key pins, FRA, cap/floor, and CMS spread option | Uses converged 80-pt Gauss-Hermite quadrature |
| `credit_factor_attribution` | Credit-factor pins in `attribution/tests/attribution/` | Bisection-verified factor attribution |
| `exotics_equity_mc_reference` | `path_references.json`, `asian_option.json`, `commodity_asian*.json`, exotics/equity MC & analytical suites (`1,488` entries) | Exotics/equity MC paths, BLP rBergomi, QE Heston, Lewis Fourier |
| `facility_reference`, `loan_reference` | `pricing_cases.rs`, `loan_facility_wire_keys.rs`, inflation-linked bond, term loans | Includes deterministic make-whole evaluation & DDTL OID distinction |
| `fi_fixtures_reference` | All 10 fixed-income JSON fixtures in `monthly_times.json` .. `mc_oas_references.json` (`2,429` checks) | Zero-vol MBS annuity, inflation indices, LSMC/return-floor checks |
| `frn_resets_reference` | FRN reset totals and CSVs in `test_callable_floating_resets.rs` | Independent compound/floating reset schedule totals |
| `host_valuation_references` | All 12 analytical/DCF & MC audit suites in `valuations/tests/fixtures/host_valuation_references.json` | 50–52 digit `Decimal` CLO/Merton/bond/TBA/roll/convertible/CDS/quanto checks |
| `hw1f_exercise_control`, `credit_grid_reference` | All six PVs in `valuations/fixed-income/tests/bond/exercise_grid.rs` | Curve conditioned to valuation date `2025-03-17` |
| `hw1f_note_controls` | TARN, snowball, and callable range accrual pricer pins | Independent HW1F control calculation |
| `hw_base`, `hw_reference` | `embedded_option_value.rs`, `vega.rs`, and `spreads.rs` HW1F pins | Conditioned settlement OAS/Vega and `$25,000` dirty call strike |
| `lmm_consumer` | `lmm_consumer.json`, `lmm_caplet_pvs.json`, and `lmm_consumer.rs` | Includes full 4,096-path cross-path moment verification |
| `lmm_paths` | All six `models/tests/fixtures/lmm_*.json` files and `models/tests/performance/lmm.rs` | Independent Philox/LMM paths |
| `marginirs`, `recovery`, `xref` | Bilateral IRS margin, recovery, and `risk_budget_from_decomposition.json` | Portfolio margin & risk decomposition checks |
| `merton_bond_reference` | `bond/types/tests/stepup.rs` and `bond/pricing/merton_mc/pricer.rs` | Merton terminal-default & toggle checks |
| `models_fixtures_reference` | 85 calculated fixtures across `models/` (`bdt200`, `sabr_cube_quotes`, `dtsm`, `merton`, `rng`, `volatility`) | Segregates BDT upper-node clamp (`0..23`) from unconstrained nodes |
| `note_reference` | `snowball` and `tarn` in `coupon_strike_inflation_wire_keys.rs` | Seeded Philox/Box-Muller path arithmetic |
| `ois_reference` | `ois_reference.json`, `ois_performance_baseline.rs`, and `horizon_market_fixings.rs` | Log/simple factor quotients (`1e-12` bound) and all inline literals |
| `portfolio_sensitivity` | Portfolio bench preflight (`10k`) and `repricing_engine.rs` / `delta_engine.rs` (`100k`) | Documents and prints both 10k bench and 100k test notional tables |
| `py2tranche` | Portfolio tranche bench and factor-model pins | Converged 256-node quadrature |
| `py_wasm_fixtures_reference` | 16 Python/WASM reference JSONs in `finstack-quant-py/tests/{data,fixtures}/` and `finstack-quant-wasm/tests/facade/golden/` | Independent 15-suite verification |
| `rates_gh`, `rates_lmm` | LMM swaption & HW Gaussian-Hermite quadrature pins (`swaption/pricing/lmm.rs`) | Derived monotone-convex forwards (`6,001`/`12,001` nodes) + displaced Black |
| `realized_variance_reference` | `finstack-quant/core/tests/golden/data/realized_variance.json` | Exact Parkinson, Garman-Klass, Rogers-Satchell, Yang-Zhang variances |
| `regression_credit`, `regression_equity`, `regression_fx`, `regression_inflation`, `regression_ir`, `regression_loans`, `regression_structured_credit` | 27 synthetic fixtures under `regression_goldens/` (including converged AAPL SVI fit and non-circular structured-credit Z-spreads) | Exits non-zero if any expected field exceeds its fixture tolerance |
| `revolver_draw_option_reference`, `revolver_hw_moments`, `revolver_reference` | Revolver `draw_option_cost.rs`, `path_generator.rs`, `mc.rs`, `revolving_credit_parity.rs`, `test_pricing_review.rs` | Full vol/correlation sensitivity & 61-row draw-option reconciliation |
| `scenario_reference` | FRN and deposit pins + return ratios in scenarios horizon tests | Rust/Python/WASM scenario checks |
| `statements_econ_misc_reference` | 24 calculated fixtures across `margin/`, `factor/`, `curve_fit/`, `econ/` (`24,892` checks) | Independent QP, Huber/median, XVA, SIMM, econ forecast controls |
| `stmt_independent` | Statements forecast and MC pins under `finstack-quant/statements/tests/` | Fixes 4% Gaussian vs 10% lognormal variance bound + floating rows |
| `swaption_numeraire` | MC and analytical pins in `swaption/pricing/tests/numeraire.rs` | Jamshidian HW1F & displaced-Black LMM checks + Philox-7 replay |
| `swpm_cap_hw1f_reference` | `finstack-quant/valuations/tests/fixtures/usd_cap_5y_atm_black__hw1f.csv` | Independent natural cubic spline bootstrap from Curve 490 SWPM screen quotes |
| `theta_observed_fixings_reference` | `valuations/tests/metrics/theta_observed_fixings.rs` | Converged analytical/MC observed-fixing theta references |
| `tips_reference` | Five pins under `valuations/fixed-income/tests/inflation_linked_bond/` | Independent TIPS indexing & PV checks |
| `tranche_fixtures_reference` | All 5 `tranche_*.json` fixtures in `valuations/credit/tests/fixtures/` (`4,841` checks) | Finite binomial Gaussian/Student-t loss; segregates `"boundary"` 2-stage smoothing |

`scripts/golden/reference/fixtures.toml` records a verified origin for every test, bench, fixture, and golden data file across the repository recursively (`[inputs]`, `[vendor]`, `[earlier]`, `[generator.<name>]`, or `[external_generator.<name>]`), with `[unverified]` explicitly banned by `scripts/check_fixture_origins.py`.
