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
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::pricer::ModelKey;
use time::macros::date;

// Offline QuantLib 1.43 BlackCalculator USD call PV for 100 shares at 20%
// volatility, zero dividends and a continuous 3% rate over 366 ACT/365F days.
const BS_CALL: f64 = 942.813643969816;

/// Inject a scoped Heston `StochasticVolModel` block onto a flat-vol market.
fn with_heston_scalars(
    market: MarketContext,
    kappa: f64,
    theta: f64,
    vol_of_vol: f64,
    rho: f64,
    v0: f64,
) -> MarketContext {
    market
        .insert_stochastic_vol_model(
            finstack_quant_core::market_data::context::StochasticVolModel {
                underlying: "AAPL".into(),
                base_date: date!(2024 - 01 - 01),
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                parameters:
                    finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                        v0,
                        kappa,
                        theta,
                        vol_of_vol,
                        rho,
                    },
            },
        )
        .expect("Heston block")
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
    if model == ModelKey::MonteCarloHeston {
        let config = &mut call.instrument_pricing_overrides.model_config;
        config.mc_paths = Some(100_000);
        config.steps_per_year = Some(252.0);
        config.mc_seed_scenario = Some("base".into());
    }
    if model == ModelKey::MonteCarloRoughHeston {
        let config = &mut call.instrument_pricing_overrides.model_config;
        config.mc_paths = Some(100_000);
        config.mc_seed_scenario = Some("base".into());
        config.rough_steps = Some(100);
        config.rough_history_budget = Some(1_000_000_000);
        config.rough_use_parallel = Some(false);
        config.mc_antithetic = Some(false);
    }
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
    let bs = BS_CALL;

    let rel = (pv - bs).abs() / bs;
    assert!(
        rel < 1.5e-2,
        "CN1D PDE ({pv}) must match Black-Scholes ({bs}); rel err {rel}"
    );
}

/// Gamma of the European CN1D PDE must track analytic Black-Scholes gamma for a
/// SHORT-DATED ATM call.
///
/// The spot sits right at the payoff kink, where discretization error
/// concentrates. This guards the end-to-end gamma quality of the production PDE
/// configuration (Rannacher-damped CN per Rannacher 1984; Giles & Carter 2006)
/// against grid/scheme regressions. Longer maturities and the other Greeks are
/// covered in `test_pde_greeks.rs`.
#[test]
fn pde_cn1d_gamma_matches_analytic_for_short_dated_atm() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 01 - 19); // ~2.6 weeks
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.03);

    let market = build_standard_market(as_of, spot, vol, rate, 0.0);
    let option = create_call(as_of, expiry, strike);
    let result = finstack_quant_valuations_equity::EQUITY
        .pricers()
        .price_with_metrics(
            &option,
            ModelKey::PdeCrankNicolson1D,
            &market,
            as_of,
            &[finstack_quant_valuations_core::metrics::MetricId::Gamma],
            PricingOptions::default(),
        )
        .expect("PDE gamma");
    let gamma_pde =
        result.get_measures()[&finstack_quant_valuations_core::metrics::MetricId::Gamma];
    // QuantLib 1.43 BlackCalculator, USD per squared spot unit, 100 shares, ACT/365F.
    let gamma_bs = 8.96852370534855;

    let rel = (gamma_pde - gamma_bs).abs() / gamma_bs;
    assert!(
        rel < 2e-2,
        "CN1D gamma ({gamma_pde}) must track analytic BS gamma ({gamma_bs}) \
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
    let var = 0.04;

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
    let bs = BS_CALL;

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

/// Missing Heston parameter block must hard-error rather than silently fall back to
/// representative defaults.
#[test]
fn heston_fourier_missing_scalars_error() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    // Standard market WITHOUT any Heston parameter block.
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
        "Heston Fourier must error when the scoped Heston block is missing"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("heston") && msg.contains("AAPL"),
        "error should name missing heston block, got: {msg}"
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
    let var = 0.04;

    let market = with_heston_scalars(
        build_standard_market(as_of, spot, vol, rate, 0.0),
        1.0,
        var,
        1e-3,
        0.0,
        var,
    );
    let pv = price_call(&market, ModelKey::MonteCarloHeston, as_of, expiry, strike);
    let bs = BS_CALL;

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

    // QuantLib 1.43 AnalyticHestonEngine, 192-point Gauss-Laguerre,
    // USD for 100 shares. Retain the 3% ADI discretization budget.
    approx_eq(pv_pde, 1086.8996650564163, 32.60698995169249, "Heston ADI");
    approx_eq(pv_fourier, 1086.8996650564163, 1e-5, "Heston Fourier");
}

// Rough Heston (semi-analytical Fourier)

/// Inject a scoped rough Heston `StochasticVolModel` block onto a flat-vol market.
fn with_rough_heston_scalars(
    market: MarketContext,
    base_date: finstack_quant_core::dates::Date,
    [hurst, kappa, theta, vol_of_vol, rho, v0]: [f64; 6],
) -> MarketContext {
    market
        .insert_stochastic_vol_model(
            finstack_quant_core::market_data::context::StochasticVolModel {
                underlying: "AAPL".into(),
                base_date,
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                parameters:
                    finstack_quant_core::market_data::context::StochasticVolParameters::RoughHeston {
                        v0,
                        kappa,
                        theta,
                        vol_of_vol,
                        rho,
                        hurst,
                    },
            },
        )
        .expect("rough Heston block")
}

/// PRICER-LAYER collapse test: with vol-of-vol `σ_v → 0` and `v0 = θ = σ²`,
/// rough-Heston variance is deterministic and flat, so the Fourier price must
/// converge to closed-form Black-Scholes — through the full registry path
/// (scalar sourcing, spot/strike/discount/notional wiring), not just the core
/// math layer where this limit is already tested. A transposition among the
/// scoped `StochasticVolParameters::RoughHeston` block in the pricer wiring
/// (κ=1.8 vs θ=0.04 vs σ_v≈0 vs ρ=−0.6 are all distinct) breaks the collapse
/// and fails this test. (A `v0`↔`θ` swap is invisible here since both equal
/// σ² by construction of the limit; the Hurst exponent is inert at σ_v = 0.)
#[test]
fn rough_heston_fourier_collapses_to_black_scholes() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.03);
    let var = 0.04;

    let market = with_rough_heston_scalars(
        build_standard_market(as_of, spot, vol, rate, 0.0),
        as_of,
        [
            0.3,  // hurst (rough; inert in the σ_v→0 limit)
            1.8,  // kappa
            var,  // theta
            1e-4, // vol_of_vol -> 0
            -0.6, // rho (inert in the limit, but distinct for wiring detection)
            var,  // v0
        ],
    );
    let pv = price_call(&market, ModelKey::RoughHestonFourier, as_of, expiry, strike);
    let bs = BS_CALL;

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
        as_of,
        [0.1, 2.0, 0.01, 1e-8, 0.0, 0.01],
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
    // QuantLib 1.43 one-day Gaussian limit in USD for 100 calls.
    let pv = price(&call).unwrap().value.amount();
    assert!(
        (pv - 20.881_569_492_069_65).abs() < 0.1,
        "total premium {pv}"
    );
}

/// A rough-Heston Fourier ATM call is positive and in a sane range.
#[test]
fn rough_heston_fourier_atm_is_positive_and_sane() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let market = with_rough_heston_scalars(
        build_standard_market(as_of, 100.0, 0.20, 0.0, 0.0),
        as_of,
        [0.1, 1.5, 0.04, 0.3, -0.7, 0.04],
    );
    let pv = price_call(&market, ModelKey::RoughHestonFourier, as_of, expiry, 100.0);
    assert!(
        pv > 0.0,
        "rough Heston Fourier ATM call must be positive, got {pv}"
    );
    in_range(pv, 300.0, 1500.0, "rough Heston Fourier ATM call PV range");
}

/// A rough-Heston QE Monte Carlo ATM call is positive and in a sane range.
#[test]
fn rough_heston_mc_atm_is_positive_and_sane() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let market = with_rough_heston_scalars(
        build_standard_market(as_of, 100.0, 0.20, 0.0, 0.0),
        as_of,
        [0.1, 1.5, 0.04, 0.3, -0.7, 0.04],
    );
    let pv = price_call(
        &market,
        ModelKey::MonteCarloRoughHeston,
        as_of,
        expiry,
        100.0,
    );
    assert!(
        pv > 0.0,
        "rough Heston MC ATM call must be positive, got {pv}"
    );
    in_range(pv, 200.0, 1800.0, "rough Heston MC ATM call PV range");
}

/// Missing rough Heston parameter block must hard-error.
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
        "rough Heston Fourier must error when the scoped rough Heston block is missing"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("rough_heston") && msg.contains("AAPL"),
        "error should name missing rough_heston block, got: {msg}"
    );
}
