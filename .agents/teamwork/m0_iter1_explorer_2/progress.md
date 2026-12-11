# Progress — Explorer 2 (M0, Iteration 1)

## Status: COMPLETE

## Inspected Files
- `.agents/teamwork/ORIGINAL_REQUEST.md`
- `.agents/teamwork/PROJECT.md`
- `Cargo.toml` (workspace lints & build profiles)
- `scripts/check_lint_suppressions.py`, `scripts/rust_source.py`
- `finstack-quant/models/Cargo.toml`, `finstack-quant/models/src/lib.rs`, `finstack-quant/models/src/types.rs`
- `finstack-quant/models/benches/{fourier_pricing.rs,liquidity.rs,mc_hot_paths.rs,README.md,support/fixtures.rs,support/validity.rs}`
- `finstack-quant/models/src/fourier/{mod.rs,cos.rs,law.rs}`
- `finstack-quant/models/src/volatility/{mod.rs,sabr/mod.rs,sabr/parameters.rs,sabr/expansion.rs,sabr/smile.rs,sabr/calibration/{calibrator.rs,multi_start.rs,shift.rs,tests.rs},svi.rs,implied.rs,local_vol.rs,local_vol_calibration.rs,rough_heston.rs,arbitrage/{mod.rs,engine.rs,types.rs},fx.rs,variance_replication.rs}`
- `finstack-quant/models/src/monte_carlo/{traits.rs,process/local_vol.rs}`
- `finstack-quant/models/src/closed_form/{mod.rs,vanilla.rs,black.rs,bachelier.rs,forward.rs,implied_vol.rs,asian.rs,barrier/pricing.rs,lookback.rs,quanto.rs}`
- `finstack-quant/models/src/rates/{mod.rs,clock.rs,hull_white.rs,hw1f/{mod.rs,config.rs,coupon_event.rs,curve.rs,exercise.rs,fitted.rs,lsmc.rs,mc.rs},dtsm/{mod.rs,types.rs,diebold_li.rs,pca.rs}}`
- `finstack-quant/models/tests/{fx_delta_vol_tests.rs,sabr_golden.rs,vol_models_quantlib_tests.rs,vol_surface_tests.rs}`

## Key Discoveries & Pitfalls Resolved
1. **No Jamshidian swaption in `finstack-quant-models`**: Verified via workspace search across `models/src/`. Replaced `jamshidian_swaption_20y` with canonical `hw1f_cap_floor_price` (`cap_floor_20y_80q` using `HullWhiteParams::piecewise` + `ModelDiscountCurve`).
2. **`RoughHestonFourierParams::price_european` cost & visibility**: `FractionalRiccatiSolver` is private and `char_func` is `#[cfg(test)]`. Shorter maturities (`1m`) are actually **slower** (larger Lewis cutoff & panel doublings) than `1y`. Documented exact first-pass `1y` parameters, exact unit-ATM reference `0.075750688498`, and `sample_size(10)`.
3. **`LocalVolSurface::calibrate` vs `from_implied_vol`**: `calibrate` on a skewed `10x25` surface would run ~1,300+ PDE solves (>1s/iter). Split cleanly into `local_vol_extract/10x25` (`from_implied_vol` with analytic SSVI Dupire ref) and `local_vol_calibration/2x5` (`calibrate` with nonzero carry so `Bucket::is_time_homogeneous() == false` and M3 Feature #18's `Bucket::convection` is exercised in ~25-40 ms/iter).
4. **Clippy & workspace lints in benches**: No `#![allow(clippy::expect_used)]` needed in benches (`expect_used`/`unwrap_used` are `src/lib.rs`-only). Keep bench helpers private (`missing_docs = "deny"`), <= 7 args (`too_many_arguments = "deny"`), no `unsafe`, no `redundant_clone`/`needless_borrow`.
5. **Exact stale doc drift in `fourier_pricing.rs` & `benches/README.md`**: Mapped exact line numbers and preserved all 7 existing Criterion IDs verbatim.

## Deliverables
- Written complete blueprint to `.agents/teamwork/m0_iter1_explorer_2/handoff.md`.
