//! Alternative equity-option model pricers exercised end-to-end through the
//! standard pricer registry.
//!
//! Integration coverage previously existed only for `MonteCarloRoughBergomi`
//! (see `test_rough_bergomi.rs`). This module adds the remaining registered
//! `ModelKey`s for `EquityOption`:
//!
//! - `PdeCrankNicolson1D` — finite-difference Black-Scholes PDE
//! - `HestonFourier` — semi-analytical Heston via Fourier inversion
//! - `MonteCarloHeston` — Heston QE Monte Carlo
//! - `RoughHestonFourier` — rough Heston via fractional Riccati + Fourier
//!
//! Each model is validated against a recognised analytic limiting case rather
//! than a circular self-referential fixture: with deterministic variance the
//! Heston / rough-Heston models collapse to Black-Scholes, and the
//! Crank-Nicolson PDE must reproduce the closed-form Black-Scholes price.

use super::helpers::*;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::pricer::ModelKey;
use time::macros::date;

/// Black-Scholes reference price for the shared `create_call` contract
/// (notional / contract size = 100, Act365F day count over a leap year).
fn bs_call_reference(spot: f64, strike: f64, rate: f64, vol: f64) -> f64 {
    // 2024 is a leap year; the pricers day-count the 1Y expiry on Act365F.
    let t = 366.0 / 365.0;
    finstack_quant_models::closed_form::bs_price(
        &finstack_quant_models::types::OptionMarketParams {
            spot,
            strike,
            rate,
            dividend_yield: 0.0,
            volatility: vol,
            time_to_expiry: t,
            option_type: finstack_quant_models::types::OptionType::Call,
        },
    )
    .expect("valid Black-Scholes inputs")
        * 100.0
}

/// Inject the five required `HESTON_*` scalars onto a flat-vol market.
fn with_heston_scalars(
    market: MarketContext,
    kappa: f64,
    theta: f64,
    vol_of_vol: f64,
    rho: f64,
    v0: f64,
) -> MarketContext {
    market
        .insert_price(
            "HESTON_KAPPA",
            MarketScalar::unitless(kappa).expect("valid scalar"),
        )
        .insert_price(
            "HESTON_THETA",
            MarketScalar::unitless(theta).expect("valid scalar"),
        )
        .insert_price(
            "HESTON_SIGMA_V",
            MarketScalar::unitless(vol_of_vol).expect("valid scalar"),
        )
        .insert_price(
            "HESTON_RHO",
            MarketScalar::unitless(rho).expect("valid scalar"),
        )
        .insert_price(
            "HESTON_V0",
            MarketScalar::unitless(v0).expect("valid scalar"),
        )
}

/// Price an ATM-ish call through `model`, returning the PV in account currency.
fn price_call(
    market: &MarketContext,
    model: ModelKey,
    as_of: finstack_quant_core::dates::Date,
    expiry: finstack_quant_core::dates::Date,
    strike: f64,
) -> f64 {
    let mut call = create_call(as_of, expiry, strike);
    if model == ModelKey::RoughHestonFourier {
        call.instrument_pricing_overrides
            .model_config
            .rough_heston_fourier = Some(
            finstack_quant_models::volatility::rough_heston::RoughHestonControls::new(1e-3, 1e-3)
                .unwrap(),
        );
    }
    finstack_quant_valuations_equity::EQUITY
        .pricers()
        .price_with_metrics(&call, model, market, as_of, &[], PricingOptions::default())
        .expect("pricing should succeed")
        .value
        .amount()
}

// Crank-Nicolson 1D PDE

/// The Crank-Nicolson Black-Scholes PDE must reproduce the closed-form
/// Black-Scholes price for a European call on a flat-vol surface.
#[test]
fn pde_cn1d_matches_black_scholes() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.03);

    let market = build_standard_market(as_of, spot, vol, rate, 0.0);
    let pv = price_call(&market, ModelKey::PdeCrankNicolson1D, as_of, expiry, strike);
    let bs = bs_call_reference(spot, strike, rate, vol);

    let rel = (pv - bs).abs() / bs;
    assert!(
        rel < 1.5e-2,
        "CN1D PDE ({pv}) must match Black-Scholes ({bs}); rel err {rel}"
    );
}

/// Bump-and-revalue gamma through the European CN1D PDE must track analytic
/// Black-Scholes gamma for a SHORT-DATED ATM call.
///
/// A central second difference of PVs is exactly what the equity-option
/// metrics layer computes when it bumps the spot scalar and re-prices, and it
/// samples the PDE solution right at the payoff kink where discretization
/// error concentrates. This guards the end-to-end gamma quality of the
/// production PDE configuration (Rannacher-damped CN per Rannacher 1984;
/// Giles & Carter 2006) against grid/scheme regressions.
#[test]
fn pde_cn1d_bump_gamma_matches_analytic_for_short_dated_atm() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 01 - 19); // ~2.6 weeks
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.03);

    let pde_pv = |s: f64| {
        let market = build_standard_market(as_of, s, vol, rate, 0.0);
        price_call(&market, ModelKey::PdeCrankNicolson1D, as_of, expiry, strike)
    };

    // Central second difference with a 1%-of-spot bump (the metrics-layer
    // convention for spot bumps).
    let h = 0.01 * spot;
    let gamma_fd = (pde_pv(spot + h) - 2.0 * pde_pv(spot) + pde_pv(spot - h)) / (h * h);

    // Analytic Black-Scholes gamma, scaled by the contract size (100) used by
    // `create_call`, on the same Act/365F clock as the pricer.
    let t: f64 = 18.0 / 365.0;
    let sqrt_t = t.sqrt();
    let d1 = ((spot / strike).ln() + (rate + 0.5 * vol * vol) * t) / (vol * sqrt_t);
    let pdf_d1 = (-0.5 * d1 * d1).exp() / (2.0 * std::f64::consts::PI).sqrt();
    let gamma_bs = pdf_d1 / (spot * vol * sqrt_t) * 100.0;

    let rel = (gamma_fd - gamma_bs).abs() / gamma_bs;
    assert!(
        rel < 2e-2,
        "CN1D bump gamma ({gamma_fd}) must track analytic BS gamma ({gamma_bs}) \
         within 2% for a short-dated ATM call; rel err {rel}"
    );
}

/// The PDE solver carries no RNG: pricing the same option twice is bit-identical.
#[test]
fn pde_cn1d_is_deterministic() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let market = build_standard_market(as_of, 100.0, 0.22, 0.02, 0.0);

    let pv1 = price_call(&market, ModelKey::PdeCrankNicolson1D, as_of, expiry, 105.0);
    let pv2 = price_call(&market, ModelKey::PdeCrankNicolson1D, as_of, expiry, 105.0);
    assert_eq!(
        pv1.to_bits(),
        pv2.to_bits(),
        "CN1D PDE must be bit-identical across runs: {pv1} vs {pv2}"
    );
}

// Heston (semi-analytical Fourier)

/// With vol-of-vol `σ_v → 0` and `v0 = θ = σ²`, the Heston variance is
/// deterministic and the model collapses to Black-Scholes at lognormal vol `σ`.
/// The Fourier price must converge to the closed-form Black-Scholes price — a
/// genuine, non-circular analytic reference.
#[test]
fn heston_fourier_collapses_to_black_scholes() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.03);
    let var = vol * vol;

    // σ_v ≈ 0 ⇒ deterministic variance; ρ = 0 keeps the limit exactly BS.
    let market = with_heston_scalars(
        build_standard_market(as_of, spot, vol, rate, 0.0),
        1.0,  // kappa
        var,  // theta
        1e-4, // vol_of_vol -> 0
        0.0,  // rho
        var,  // v0
    );
    let pv = price_call(&market, ModelKey::HestonFourier, as_of, expiry, strike);
    let bs = bs_call_reference(spot, strike, rate, vol);

    let rel = (pv - bs).abs() / bs;
    assert!(
        rel < 2e-2,
        "σ_v→0 Heston Fourier ({pv}) must match Black-Scholes ({bs}); rel err {rel}"
    );
}

/// A genuine stochastic-vol Heston call (non-zero vol-of-vol) is positive and
/// in a sane range for a 1Y ATM option at ~20% vol (contract size 100).
#[test]
fn heston_fourier_atm_is_positive_and_sane() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let market = with_heston_scalars(
        build_standard_market(as_of, 100.0, 0.20, 0.0, 0.0),
        2.0,
        0.04,
        0.5,
        -0.7,
        0.04,
    );
    let pv = price_call(&market, ModelKey::HestonFourier, as_of, expiry, 100.0);
    assert!(
        pv > 0.0,
        "Heston Fourier ATM call must be positive, got {pv}"
    );
    in_range(pv, 300.0, 1500.0, "Heston Fourier ATM call PV range");
}

/// The Fourier pricer is purely analytical: pricing twice is bit-identical.
#[test]
fn heston_fourier_is_deterministic() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let market = with_heston_scalars(
        build_standard_market(as_of, 100.0, 0.20, 0.01, 0.0),
        1.5,
        0.05,
        0.4,
        -0.6,
        0.045,
    );
    let pv1 = price_call(&market, ModelKey::HestonFourier, as_of, expiry, 100.0);
    let pv2 = price_call(&market, ModelKey::HestonFourier, as_of, expiry, 100.0);
    assert_eq!(
        pv1.to_bits(),
        pv2.to_bits(),
        "Heston Fourier must be bit-identical across runs: {pv1} vs {pv2}"
    );
}

/// Missing `HESTON_*` scalars must hard-error rather than silently fall back to
/// representative defaults.
#[test]
fn heston_fourier_missing_scalars_error() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    // Standard market WITHOUT any HESTON_* scalars.
    let market = build_standard_market(as_of, 100.0, 0.20, 0.0, 0.0);
    let call = create_call(as_of, expiry, 100.0);

    let result = finstack_quant_valuations_equity::EQUITY
        .pricers()
        .price_with_metrics(
            &call,
            ModelKey::HestonFourier,
            &market,
            as_of,
            &[],
            PricingOptions::default(),
        );
    assert!(
        result.is_err(),
        "Heston Fourier must error when HESTON_* scalars are missing"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("HESTON_"),
        "error should name a missing HESTON_* scalar, got: {msg}"
    );
}

// Heston Monte Carlo (slow)

/// In the deterministic-variance limit (`σ_v → 0`, `ρ = 0`), the Heston QE
/// Monte Carlo price must converge to the same Black-Scholes reference as the
/// Fourier pricer — a cross-model parity that also exercises the MC path.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn heston_mc_collapses_to_black_scholes() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.03);
    let var = vol * vol;

    let market = with_heston_scalars(
        build_standard_market(as_of, spot, vol, rate, 0.0),
        1.0,
        var,
        1e-3,
        0.0,
        var,
    );
    let mut call = create_call(as_of, expiry, strike);
    call.instrument_pricing_overrides.model_config.mc_paths = Some(80_000);
    let pv = finstack_quant_valuations_equity::EQUITY
        .pricers()
        .price_with_metrics(
            &call,
            ModelKey::MonteCarloHeston,
            &market,
            as_of,
            &[],
            PricingOptions::default(),
        )
        .expect("Heston MC pricing should succeed")
        .value
        .amount();
    let bs = bs_call_reference(spot, strike, rate, vol);

    let rel = (pv - bs).abs() / bs;
    assert!(
        rel < 4e-2,
        "σ_v→0 Heston MC ({pv}) must converge to Black-Scholes ({bs}); rel err {rel}"
    );
}

// Heston 2D ADI PDE

/// The Heston Modified-Craig-Sneyd ADI PDE and the semi-analytical Fourier
/// pricer are two independent numerical methods for the *same* Heston model, so
/// at genuine stochastic-vol parameters they must agree to within discretization
/// tolerance. (The `σ_v → 0` Black-Scholes limit is deliberately *not* used here:
/// vanishing variance-diffusion makes the variance direction convection-dominated
/// and violates the ADI Péclet stability bound — the scheme is built for genuine
/// stochastic volatility. Feller `2κθ ≥ σ_v²` is satisfied to keep `v > 0`.)
#[test]
fn pde_adi2d_matches_heston_fourier() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.03);

    // Feller: 2·κ·θ = 2·2·0.06 = 0.24 ≥ σ_v² = 0.16.
    let market = with_heston_scalars(
        build_standard_market(as_of, spot, vol, rate, 0.0),
        2.0,  // kappa
        0.06, // theta
        0.4,  // vol_of_vol
        -0.5, // rho
        0.06, // v0
    );
    let pv_pde = price_call(&market, ModelKey::PdeAdi2D, as_of, expiry, strike);
    let pv_fourier = price_call(&market, ModelKey::HestonFourier, as_of, expiry, strike);

    let rel = (pv_pde - pv_fourier).abs() / pv_fourier;
    assert!(
        rel < 3e-2,
        "Heston ADI 2D PDE ({pv_pde}) must match the Fourier pricer ({pv_fourier}); rel err {rel}"
    );
}

// Rough Heston (semi-analytical Fourier)

/// Inject the six required `ROUGH_HESTON_*` scalars onto a flat-vol market.
fn with_rough_heston_scalars(
    market: MarketContext,
    hurst: f64,
    kappa: f64,
    theta: f64,
    vol_of_vol: f64,
    rho: f64,
    v0: f64,
) -> MarketContext {
    market
        .insert_price(
            "ROUGH_HESTON_HURST",
            MarketScalar::unitless(hurst).expect("valid scalar"),
        )
        .insert_price(
            "ROUGH_HESTON_KAPPA",
            MarketScalar::unitless(kappa).expect("valid scalar"),
        )
        .insert_price(
            "ROUGH_HESTON_THETA",
            MarketScalar::unitless(theta).expect("valid scalar"),
        )
        .insert_price(
            "ROUGH_HESTON_SIGMA_V",
            MarketScalar::unitless(vol_of_vol).expect("valid scalar"),
        )
        .insert_price(
            "ROUGH_HESTON_RHO",
            MarketScalar::unitless(rho).expect("valid scalar"),
        )
        .insert_price(
            "ROUGH_HESTON_V0",
            MarketScalar::unitless(v0).expect("valid scalar"),
        )
}

/// PRICER-LAYER collapse test: with vol-of-vol `σ_v → 0` and `v0 = θ = σ²`,
/// rough-Heston variance is deterministic and flat, so the Fourier price must
/// converge to closed-form Black-Scholes — through the full registry path
/// (scalar sourcing, spot/strike/discount/notional wiring), not just the core
/// math layer where this limit is already tested. A transposition among the
/// `ROUGH_HESTON_{KAPPA,THETA,SIGMA_V,RHO}` scalars in the pricer wiring
/// (κ=1.8 vs θ=0.04 vs σ_v≈0 vs ρ=−0.6 are all distinct) breaks the collapse
/// and fails this test. (A `v0`↔`θ` swap is invisible here since both equal
/// σ² by construction of the limit; the Hurst exponent is inert at σ_v = 0.)
#[test]
fn rough_heston_fourier_collapses_to_black_scholes() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.03);
    let var = vol * vol;

    let market = with_rough_heston_scalars(
        build_standard_market(as_of, spot, vol, rate, 0.0),
        0.3,  // hurst (rough; inert in the σ_v→0 limit)
        1.8,  // kappa
        var,  // theta
        1e-4, // vol_of_vol -> 0
        -0.6, // rho (inert in the limit, but distinct for wiring detection)
        var,  // v0
    );
    let pv = price_call(&market, ModelKey::RoughHestonFourier, as_of, expiry, strike);
    let bs = bs_call_reference(spot, strike, rate, vol);

    let rel = (pv - bs).abs() / bs;
    assert!(
        rel < 2e-2,
        "σ_v→0 rough-Heston Fourier ({pv}) must match Black-Scholes ({bs}); rel err {rel}"
    );
}

#[test]
fn one_day_rough_heston_equity_price_requires_controls_and_resolves_the_gaussian_limit() {
    let as_of = date!(2025 - 01 - 02);
    let expiry = date!(2025 - 01 - 03);
    let market = with_rough_heston_scalars(
        build_standard_market(as_of, 100.0, 0.1, 0.0, 0.0),
        0.1,
        2.0,
        0.01,
        1e-8,
        0.0,
        0.01,
    );
    let mut call = create_call(as_of, expiry, 100.0);
    let pricers = finstack_quant_valuations_equity::EQUITY.pricers();
    let price = |option: &finstack_quant_valuations_equity::equity_option::EquityOption| {
        pricers.price_with_metrics(
            option,
            ModelKey::RoughHestonFourier,
            &market,
            as_of,
            &[],
            PricingOptions::default(),
        )
    };
    assert!(
        price(&call)
            .unwrap_err()
            .to_string()
            .contains("rough_heston_fourier")
    );
    call.instrument_pricing_overrides
        .model_config
        .rough_heston_fourier = Some(
        finstack_quant_models::volatility::rough_heston::RoughHestonControls::new(1e-4, 1e-3)
            .unwrap(),
    );
    let pv = price(&call).unwrap().value.amount() / call.quantity;
    assert!((pv - 0.208815269).abs() < 1e-3, "single-unit price {pv}");
}

/// A rough-Heston Fourier ATM call is positive and in a sane range.
#[test]
fn rough_heston_fourier_atm_is_positive_and_sane() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let market = with_rough_heston_scalars(
        build_standard_market(as_of, 100.0, 0.20, 0.0, 0.0),
        0.1,
        1.5,
        0.04,
        0.3,
        -0.7,
        0.04,
    );
    let pv = price_call(&market, ModelKey::RoughHestonFourier, as_of, expiry, 100.0);
    assert!(
        pv > 0.0,
        "rough Heston Fourier ATM call must be positive, got {pv}"
    );
    in_range(pv, 300.0, 1500.0, "rough Heston Fourier ATM call PV range");
}

/// A rough-Heston QE Monte Carlo ATM call is positive and in a sane range
/// (small path count keeps the test fast).
#[test]
fn rough_heston_mc_atm_is_positive_and_sane() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let market = with_rough_heston_scalars(
        build_standard_market(as_of, 100.0, 0.20, 0.0, 0.0),
        0.1,
        1.5,
        0.04,
        0.3,
        -0.7,
        0.04,
    );
    let mut call = create_call(as_of, expiry, 100.0);
    call.instrument_pricing_overrides.model_config.mc_paths = Some(4_000);
    let pv = finstack_quant_valuations_equity::EQUITY
        .pricers()
        .price_with_metrics(
            &call,
            ModelKey::MonteCarloRoughHeston,
            &market,
            as_of,
            &[],
            PricingOptions::default(),
        )
        .expect("rough Heston MC pricing should succeed")
        .value
        .amount();
    assert!(
        pv > 0.0,
        "rough Heston MC ATM call must be positive, got {pv}"
    );
    in_range(pv, 200.0, 1800.0, "rough Heston MC ATM call PV range");
}

/// Missing `ROUGH_HESTON_*` scalars must hard-error.
#[test]
fn rough_heston_fourier_missing_scalars_error() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let market = build_standard_market(as_of, 100.0, 0.20, 0.0, 0.0);
    let call = create_call(as_of, expiry, 100.0);

    let result = finstack_quant_valuations_equity::EQUITY
        .pricers()
        .price_with_metrics(
            &call,
            ModelKey::RoughHestonFourier,
            &market,
            as_of,
            &[],
            PricingOptions::default(),
        );
    assert!(
        result.is_err(),
        "rough Heston Fourier must error when ROUGH_HESTON_* scalars are missing"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("ROUGH_HESTON_"),
        "error should name a missing ROUGH_HESTON_* scalar, got: {msg}"
    );
}
