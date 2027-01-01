//! Cross-implementation parity guardrails.
//!
//! The audit's dominant root cause was *parallel pricing pathways drifting out
//! of sync*: a bug in one pricer went unnoticed because a sibling pricer for
//! the same instrument did the calculation correctly. The strategic fix is a
//! suite of cross-implementation parity tests that pin one code path against a
//! genuinely-independent sibling, so any future divergence fails a test.
//!
//! Each test here is a **genuine** cross-check — two different code paths that
//! must agree — not a tautology and not the same path priced twice. The
//! tolerances for Monte-Carlo comparisons are the combined MC standard error,
//! not arbitrarily-loose bands.
//!
//! Tests added here (the parity checks not already covered elsewhere):
//!
//! 1. [`gbm_barrier`] — GBM barrier MC vs Heston barrier MC in the degenerate
//!    limit where the Heston variance process collapses to constant variance
//!    (`v0 = θ = σ²`, `σ_v → 0`, `ρ = 0`), i.e. Heston ≡ GBM.
//! 2. [`sabr_beta`] — SABR implied-vol cross-consistency across the β branches
//!    (β=0 normal, interior β, β=1 lognormal), guarding the Hagan
//!    `(1−β)`-exponent fix.
//! 3. [`asian_geometric`] — geometric-average Asian option: registered MC GBM
//!    pricer vs the registered Kemna-Vorst closed-form pricer.
//!
//! Parity tests added by *earlier* remediation tasks are intentionally **not**
//! duplicated here; they are verified to still pass and referenced for the
//! record:
//!
//! * `tests/exotic_harness/tarn_tree_parity.rs` — HW1F MC vs
//!   trinomial-tree parity for a TARN floating note (Task 15).
//! * `../structured-credit/tests/structured_credit/unit/per_name_copula_tests.rs`
//!   (`large_granular_pool_per_name_matches_lhp`, …) — per-name Gaussian-copula
//!   default-simulation MC vs the large-homogeneous-pool (LHP) limit (Task 17).
//! * `src/exotics/snowball/tests/pricer.rs`
//!   (`low_vol_snowball_matches_discounted_coupon_formula`) — HW1F MC
//!   at 10 bp of annual volatility vs a Gaussian payment-measure reference.

#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

/// GBM barrier MC vs Heston barrier MC, degenerate (Heston collapses to GBM).
///
/// # The two code paths
///
/// * `BarrierOptionMcPricer` (`ModelKey::MonteCarloGBM`) — simulates a
///   [`finstack_quant_models::monte_carlo::process::gbm::GbmProcess`] with the
///   exact-lognormal discretization and a [`BarrierOptionPayoff`].
/// * `BarrierOptionHestonMcPricer` (`ModelKey::MonteCarloHeston`) — simulates a
///   two-factor [`finstack_quant_models::monte_carlo::process::heston::HestonProcess`] with
///   the QE discretization, and the *same* `BarrierOptionPayoff`.
///
/// These are genuinely different engines: a one-factor exact-GBM stepper vs a
/// two-factor QE stochastic-volatility stepper.
///
/// # Why they must agree here
///
/// The Heston SDE is
/// ```text
/// dS = (r-q)S dt + √v S dW₁,   dv = κ(θ-v) dt + σᵥ √v dW₂,   dW₁·dW₂ = ρ dt.
/// ```
/// Set `v₀ = θ = σ²`, `σᵥ → 0`, `ρ = 0`. The variance process then has no
/// diffusion and starts already at its mean, so `v_t ≡ σ²` for all `t`. The
/// spot SDE collapses to `dS = (r-q)S dt + σ S dW₁` — exactly GBM with constant
/// log-volatility `σ`. At the QE-discretization level the degenerate spot
/// update `S·exp((r-q)dt − ½σ²dt + σ√dt·z)` is algebraically identical to the
/// exact-GBM step, so the two pricers must price the *same* barrier option to
/// within Monte-Carlo noise.
///
/// # What regression this guards
///
/// A drift in either barrier MC pricer — a wrong drift sign, a missing
/// dividend, a mis-mapped barrier type, an off-by-one in the maturity step, a
/// botched discount factor — would break this equality even though each pricer
/// might still look internally plausible. The Heston pricer is the *only* SV
/// barrier pricer, so without this test its degenerate limit is unchecked.
///
/// # Tolerance
///
/// Both pricers price the same option with the same path count (100 000) and
/// step density (252/yr), so their per-path payoff variances are essentially
/// equal: `seᴳ ≈ seᴴ`. The two estimates use independent RNG streams (the
/// path-dependent pricer's stream vs Philox) and independent seeds, so the
/// difference has standard error `√(seᴳ² + seᴴ²) ≈ seᴴ·√2`. We take a 4·√2·seᴴ
/// band: a 4-sigma bound (false-failure probability ≈ 6·10⁻⁵) that is still far
/// tighter than any structural mis-pricing, which would be of order the price
/// itself (~several units, vs a tolerance of ~0.1).
mod gbm_barrier {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::BarrierType;
    use finstack_quant_core::types::InstrumentId;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_exotics::exotics::barrier_option::BarrierOption;

    use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey};
    use time::Month;

    const SPOT: f64 = 100.0;
    const STRIKE: f64 = 100.0;
    const RATE: f64 = 0.04;
    const DIV_YIELD: f64 = 0.0;
    /// Black-Scholes log-volatility. The degenerate Heston long-run and initial
    /// variances are both `VOL²` so the SV model has constant variance `VOL²`.
    const VOL: f64 = 0.20;

    fn date(y: i32, m: Month, d: u8) -> Date {
        Date::from_calendar_date(y, m, d).expect("valid date")
    }

    /// Market with a flat vol surface at `VOL` and Heston scalars set so the
    /// variance process is (near-)deterministic and equal to the GBM variance:
    /// `HESTON_V0 = HESTON_THETA = VOL²`, `HESTON_SIGMA_V ≈ 0`, `HESTON_RHO = 0`.
    ///
    /// A small positive vol-of-vol `1e-8` exercises the stochastic QE branch.
    /// The deterministic time-change regression below uses literal zero.
    fn market(as_of: Date) -> MarketContext {
        let discount = DiscountCurve::from_zero_rates(
            "USD-OIS",
            as_of,
            &[(5.0, RATE)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .expect("discount curve");
        let surface = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[70.0, 85.0, 100.0, 115.0, 130.0])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .build()
            .expect("vol surface");

        // Degenerate Heston parameters. v0 = theta = VOL^2 pins the variance at
        // the GBM variance; vol_of_vol ~ 0 removes vol-of-vol; rho = 0 removes the
        // spot/variance correlation (and hence the QE variance-correction term).
        let variance = 0.04;
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX",
                MarketScalar::price(Money::new(SPOT, Currency::USD).expect("valid money fixture")),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(DIV_YIELD).expect("valid scalar"),
            )
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "SPX".into(),
                    base_date: as_of,
                    day_count: DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                            v0: variance,
                            kappa: 2.0,
                            theta: variance,
                            vol_of_vol: 1.0e-8,
                            rho: 0.0,
                        },
                },
            )
            .expect("Heston block")
    }

    /// A genuinely-active down-and-out call: barrier `85` sits below the `100`
    /// spot, so a non-trivial fraction of paths knock out. The barrier is
    /// monitored by the *same* `BarrierOptionPayoff` (same 252/yr grid, same
    /// Brownian-bridge correction) under both pricers, so the barrier treatment
    /// cancels and the test isolates the spot *process*.
    fn down_and_out_call(expiry: Date) -> BarrierOption {
        BarrierOption {
            expiry_fixing: None,
            id: InstrumentId::new("BARRIER-GBM-HESTON-PARITY"),
            underlying_ticker: "SPX".to_string(),
            strike: STRIKE,
            barrier: 85.0,
            rebate: None,
            rebate_timing: None,
            option_type: OptionType::Call,
            position: finstack_quant_valuations_core::instruments::Position::Long,
            barrier_type: BarrierType::DownAndOut,
            expiry,
            payment_date: None,
            payment_status: None,
            flat_carry_policy:
                finstack_quant_valuations_exotics::exotics::barrier_option::FlatCarryPolicy::ExactConstant,
            pde_config: None,
            monitoring_start_date: Some(date(2025, Month::January, 1)),
            at_hit_payment: None,
            observed_barrier_breached: None,
            quantity: 1.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            monitoring: finstack_quant_valuations_core::instruments::Monitoring::Continuous,
            discount_curve_id: "USD-OIS".into(),
            spot_id: "SPX".into(),
            vol_surface_id: "SPX-VOL".into(),
            div_yield_id: Some("SPX-DIV".into()),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        }
    }

    #[test]
    fn heston_continuous_barrier_with_zero_initial_variance_matches_time_changed_hit_law() {
        use finstack_quant_core::types::PayoutTiming;

        let as_of = date(2025, Month::January, 1);
        let mut option = down_and_out_call(date(2025, Month::January, 6));
        // A put struck at the down-and-out barrier has zero surviving
        // intrinsic. The only payment is one dollar at expiry after a hit.
        option.option_type = OptionType::Put;
        option.barrier = 99.0;
        option.strike = option.barrier;
        option.rebate = Some(Money::new(1.0, Currency::USD).unwrap());
        option.rebate_timing = Some(PayoutTiming::AtExpiry);
        option
            .instrument_pricing_overrides
            .model_config
            .mc_antithetic = Some(true);
        option.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
        option
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("base".into());
        let market = market(as_of)
            .insert_price("SPX-DIV", MarketScalar::unitless(RATE).unwrap())
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "SPX".into(),
                    base_date: as_of,
                    day_count: DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                            v0: 0.0,
                            kappa: 73.0,
                            theta: VOL * VOL,
                            vol_of_vol: 0.0,
                            rho: 0.0,
                        },
                },
            )
            .expect("Heston block");
        let registry = finstack_quant_valuations_exotics::EXOTICS.pricers();
        let result = registry
            .get_pricer(PricerKey::new(
                InstrumentType::BarrierOption,
                ModelKey::MonteCarloHeston,
            ))
            .unwrap()
            .price_dyn(&option, &market, as_of)
            .unwrap();

        // With r=q, log spot has drift -1/2 per unit of variance time.
        // Here kappa*T = 1 and I = theta*T/e. The reflection principle
        // gives the continuous down-hit probability on this exact clock.
        let expected = 0.4811646139875653;
        let stderr = result.get_measures()[&MetricId::custom("mc_stderr")];
        let actual = result.value.amount();
        assert!(
            (actual - expected).abs() <= 5.0 * stderr,
            "{actual} vs {expected} ± {stderr}"
        );
    }

    /// GBM barrier MC vs degenerate-Heston barrier MC must agree within the
    /// combined Monte-Carlo standard error.
    #[test]
    fn gbm_barrier_mc_matches_degenerate_heston_barrier_mc() {
        let as_of = date(2025, Month::January, 1);
        let expiry = date(2026, Month::January, 1); // 1 year
        let market = market(as_of);
        let option = down_and_out_call(expiry);

        let registry = finstack_quant_valuations_exotics::EXOTICS.pricers();

        // --- GBM barrier MC (ModelKey::MonteCarloGBM) ---------------------------
        let gbm_pricer = registry
            .get_pricer(PricerKey::new(
                InstrumentType::BarrierOption,
                ModelKey::MonteCarloGBM,
            ))
            .expect("GBM barrier pricer is registered");
        let gbm_pv = gbm_pricer
            .price_dyn(&option, &market, as_of)
            .expect("GBM barrier MC price")
            .value
            .amount();

        // --- Heston barrier MC, degenerate (ModelKey::MonteCarloHeston) ---------
        let mut heston_option = option;
        heston_option
            .instrument_pricing_overrides
            .model_config
            .mc_paths = Some(100_000);
        heston_option
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("base".into());
        let heston_pricer = registry
            .get_pricer(PricerKey::new(
                InstrumentType::BarrierOption,
                ModelKey::MonteCarloHeston,
            ))
            .expect("Heston barrier pricer is registered");
        let heston_result = heston_pricer
            .price_dyn(&heston_option, &market, as_of)
            .expect("Heston barrier MC price");
        let heston_pv = heston_result.value.amount();
        // The Heston barrier pricer publishes its MC standard error as a custom
        // measure; this is the genuine, pricer-reported error used to size the
        // tolerance (no hand-tuned constant).
        let heston_se = *heston_result
            .get_measures()
            .get(&MetricId::custom("mc_stderr"))
            .expect("Heston barrier MC publishes an mc_stderr measure");
        for key in [
            "mc_ci_95_low",
            "mc_ci_95_high",
            "mc_num_paths",
            "mc_num_simulated_paths",
        ] {
            assert!(
                heston_result
                    .get_measures()
                    .get(&MetricId::custom(key))
                    .is_some_and(|v| v.is_finite()),
                "Heston barrier MC must publish finite {key}"
            );
        }

        // Both pricers are positive and finite (ITM call, active barrier).
        assert!(
            gbm_pv.is_finite() && gbm_pv > 0.0,
            "GBM barrier PV must be finite and positive, got {gbm_pv}"
        );
        assert!(
            heston_pv.is_finite() && heston_pv > 0.0,
            "Heston barrier PV must be finite and positive, got {heston_pv}"
        );

        // Combined standard error of the difference of two independent MC
        // estimators with (near-)equal per-path variance: √(seᴳ²+seᴴ²) ≈ √2·seᴴ.
        let combined_se = heston_se * std::f64::consts::SQRT_2;
        let tol = 4.0 * combined_se;
        let diff = (gbm_pv - heston_pv).abs();

        println!(
            "barrier GBM↔Heston(degenerate): gbm={gbm_pv:.6}  heston={heston_pv:.6} \
             (seᴴ={heston_se:.6})  |Δ|={diff:.6}  tol={tol:.6}"
        );

        assert!(
            diff < tol,
            "GBM barrier MC and degenerate-Heston barrier MC disagree: \
             gbm={gbm_pv:.6}, heston={heston_pv:.6}, |Δ|={diff:.6} > tol={tol:.6} \
             (4·√2·seᴴ). With v0=θ=σ² and σᵥ→0 the Heston variance is constant \
             and equal to the GBM variance, so the two pricers must agree to \
             within MC noise — a gap this large indicates a genuine drift \
             between the GBM and Heston barrier pricing pathways."
        );
    }
}

/// SABR implied-volatility cross-consistency across the β branches.
///
/// # The code paths being cross-checked
///
/// [`SabrModel::implied_vol`] has three structurally distinct branches
/// selected by the CEV exponent β:
///
/// * **β = 0** — the *normal* (Bachelier) branch: `f_mid^(1-β)` is forced to
///   `1`, the log-moneyness `z` uses an arithmetic difference, and the
///   time-correction term drops the `(1-β)²α²` and `ρβνα` pieces.
/// * **0 < β < 1** — the *general CEV* branch with the Obloj (2008)
///   geometric-mean `z`-correction.
/// * **β = 1** — the *lognormal* branch: `f_mid^(1-β) = 1`, `z` uses
///   `ln(F/K)`, and the `(1-β)²` time-correction pieces vanish.
///
/// These are genuinely different formulas, not a parametrized single path. A
/// regression in one branch does not show up in the others — exactly the
/// drift-between-pathways pattern the audit flagged.
///
/// # What regression this guards
///
/// The audit's M1 fix corrected the Hagan `(1-β)` exponent in the volatility
/// denominator. Before the fix the β=1 branch was *wrong* (it used `F^β = F`
/// instead of `F^(1-β) = 1`, so ATM vol came out as `α/F` rather than `α`)
/// while the β=0.5 branch was *accidentally correct*. A single-branch unit test
/// on β=0.5 would have passed throughout. A **cross-β** consistency check is
/// the structural guardrail against that whole class of regression: it asserts
/// the branches agree where the SABR model says they must.
///
/// The genuine `SabrParameters` (the production pricer type) is exercised — not a
/// re-implementation.
mod sabr_beta {
    use finstack_quant_models::volatility::VolatilityConvention;
    use finstack_quant_models::volatility::sabr::SabrParameters;

    /// **β=1 ATM, ν=0 ⇒ vol = α, for any forward.**
    ///
    /// With β=1, ν=0, ρ=0 the SABR dynamics reduce to `dF = αF dW` — pure GBM
    /// with constant log-vol α — so the ATM implied vol is exactly α and is
    /// *independent of the forward level*. The pre-M1-fix code returned `α/F`,
    /// which equals α only at `F = 1`; sweeping the forward over four orders of
    /// magnitude makes that bug fail loudly. This pins the β=1 branch.
    #[test]
    fn beta_one_atm_vol_equals_alpha_for_any_forward() {
        let alpha = 0.22_f64;
        let params = SabrParameters::new(alpha, 1.0, 0.0, 0.0, None)
            .expect("β=1, ν=0 SABR params are valid");

        for &forward in &[0.02_f64, 1.0, 100.0, 4_000.0] {
            let vol = params
                .implied_vol(forward, forward, 1.0, VolatilityConvention::Lognormal)
                .expect("β=1 ATM vol should compute");
            assert!(
                (vol - alpha).abs() < 1e-10,
                "β=1, ν=0 ATM SABR vol must equal α={alpha} independent of the \
                 forward; got {vol} at F={forward}. A forward-dependent result \
                 is the signature of the pre-M1 Hagan-exponent bug (α/F)."
            );
        }
    }

    /// **The off-ATM branch limits to the ATM branch across all three β
    /// branches.**
    ///
    /// `SabrParameters::implied_vol` contains *two* internal code paths: an
    /// ATM short-circuit (taken when forward and strike are within a relative
    /// `1e-8`) and the full off-ATM `z/χ(z)` expansion. Pricing exactly ATM
    /// (`K = F`) takes the short-circuit; pricing a hair away (`K = F·(1±ε)`
    /// with `ε ≫ 1e-8`) takes the off-ATM path. As `ε → 0` the off-ATM result
    /// must converge to the ATM result. We assert this for β ∈ {0, 0.5, 1} and
    /// for strikes bracketing the forward from both sides. A failure means the
    /// off-ATM and ATM code paths for that β branch disagree in the limit — a
    /// structural inconsistency within the branch.
    #[test]
    fn off_atm_vol_converges_to_atm_branch_across_beta_branches() {
        let forward = 100.0_f64;
        let expiry = 1.5_f64;
        // Nominal 20% vol at F=100, with normal vol quoted in price units.
        for (beta, alpha, quote_type) in [
            (0.0, 20.0, VolatilityConvention::Normal),
            (0.5, 2.0, VolatilityConvention::Lognormal),
            (1.0, 0.2, VolatilityConvention::Lognormal),
        ] {
            let params = SabrParameters::new(alpha, beta, 0.35, -0.25, None)
                .expect("SABR params should be valid");

            // Exactly ATM: routed through the ATM short-circuit path.
            let atm = params
                .implied_vol(forward, forward, expiry, quote_type)
                .expect("ATM vol should compute");
            // Strikes a hair away from the forward, from both sides: each is
            // routed through the off-ATM z/χ(z) branch, but close enough that
            // it must collapse to the ATM value.
            for strike in [100.0001, 99.9999] {
                let near_atm = params
                    .implied_vol(forward, strike, expiry, quote_type)
                    .expect("near-ATM vol should compute");
                let rel = (near_atm - atm).abs() / atm;
                assert!(
                    rel < 1e-4,
                    "β={beta}: near-ATM (K={strike}) implied vol \
                     ({near_atm}) must converge to the ATM-branch vol ({atm}); \
                     relative gap {rel:.2e}. A mismatch means the off-ATM and \
                     ATM code paths for this β branch disagree in the limit."
                );
            }
        }
    }

    /// **β monotone-continuity: the smile deforms smoothly as β varies.**
    ///
    /// Holding the ATM vol fixed (by re-scaling α so `α/F^(1-β)` is constant),
    /// the implied vol at a fixed off-ATM strike must vary *continuously* with
    /// β — no jump as β crosses from the general branch into the β=1 special
    /// case. We sample β on a fine grid through β=1 and assert successive vols
    /// differ by less than a small bound. A discontinuity at β≈1 would betray
    /// an inconsistency between the general-CEV branch and the β=1 branch — the
    /// precise failure mode the M1 fix addressed.
    #[test]
    fn implied_vol_is_continuous_in_beta_through_the_lognormal_branch() {
        let forward = 100.0_f64;
        let strike = 115.0_f64;
        let expiry = 1.0_f64;
        let nu = 0.30_f64;
        let rho = -0.20_f64;
        // Matched nominal ATM level of 20% at F=100.
        let vol_at = |(beta, alpha): (f64, f64)| -> f64 {
            let params = SabrParameters::new(alpha, beta, nu, rho, None)
                .expect("SABR params should be valid");
            params
                .implied_vol(forward, strike, expiry, VolatilityConvention::Lognormal)
                .expect("vol should compute")
        };

        // Fine β grid through the exact β=1 lognormal special-case boundary.
        let parameters = [
            (0.900, 0.3169786384922227),
            (0.950, 0.2517850823588335),
            (0.980, 0.21929563922863704),
            (0.999, 0.20092315805567906),
            (1.000, 0.2),
        ];
        let vols = parameters.map(vol_at);

        for w in vols.windows(2) {
            let step = (w[1] - w[0]).abs();
            assert!(
                step < 5e-3,
                "SABR implied vol must be continuous in β through the β=1 \
                 lognormal branch: a step of {step:.4} between adjacent β \
                 values ({vols:?}) signals a discontinuity between the \
                 general-CEV and β=1 code paths."
            );
        }

        // Sanity: an OTM strike with this skew genuinely produces a smile, so
        // the continuity check above is non-vacuous (the vols are not all
        // identical).
        let spread = vols.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            - vols.iter().cloned().fold(f64::INFINITY, f64::min);
        assert!(
            spread > 1e-4,
            "expected a non-trivial β-dependence so the continuity test is \
             meaningful; got near-constant vols {vols:?}"
        );
    }

    /// **β=0 normal branch behaves correctly: ATM, ν=0 ⇒ vol = α.**
    ///
    /// With β=0 and ν=0 the SABR model is the pure Bachelier (normal) model
    /// with constant normal vol α, so the ATM implied (normal) vol is exactly
    /// α. This pins the normal branch — the branch that was *accidentally*
    /// fine before M1 — so a future regression there is caught too.
    #[test]
    fn beta_zero_normal_branch_atm_vol_equals_alpha() {
        // alpha here is a normal (absolute) vol, e.g. 2.0 price units.
        let alpha = 2.0_f64;
        let params = SabrParameters::new(alpha, 0.0, 0.0, 0.0, None)
            .expect("β=0, ν=0 SABR params are valid");

        for &forward in &[50.0_f64, 100.0, 250.0] {
            let vol = params
                .implied_vol(forward, forward, 2.0, VolatilityConvention::Normal)
                .expect("β=0 ATM vol should compute");
            assert!(
                (vol - alpha).abs() < 1e-10,
                "β=0, ν=0 ATM normal SABR vol must equal α={alpha}; got {vol} \
                 at F={forward}."
            );
        }
    }
}

/// Compare independent Monte Carlo and analytic prices on the same twelve
/// calendar fixings. Each date, including expiry, is an exact GBM event.
/// The geometric payoff uses no control variate. Its sampling error follows
/// from the exact lognormal moments on these ACT/365F dates.
mod asian_geometric {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DateExt, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::InstrumentId;
    use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey};
    use finstack_quant_valuations_exotics::exotics::asian_option::AsianOption;
    use time::Month;

    const SPOT: f64 = 100.0;
    const STRIKE: f64 = 100.0;
    const RATE: f64 = 0.05;
    const DIV_YIELD: f64 = 0.0;
    const VOL: f64 = 0.25;
    const N_FIXINGS: i32 = 12;
    const PATHS: usize = 100_000;

    fn date(y: i32, m: Month, d: u8) -> Date {
        Date::from_calendar_date(y, m, d).expect("valid date")
    }

    fn market(as_of: Date) -> MarketContext {
        let discount = DiscountCurve::from_zero_rates(
            "USD-OIS",
            as_of,
            &[(3.0, RATE)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .expect("discount curve");
        let surface = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[70.0, 85.0, 100.0, 115.0, 130.0])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .build()
            .expect("vol surface");
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX",
                MarketScalar::price(Money::new(SPOT, Currency::USD).expect("valid money fixture")),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(DIV_YIELD).expect("valid scalar"),
            )
    }

    fn geometric_asian_call(as_of: Date, expiry: Date) -> AsianOption {
        let fixing_dates = (1..=N_FIXINGS)
            .map(|i| as_of.add_months(i).expect("fixing"))
            .collect();
        AsianOption {
            id: InstrumentId::new("ASIAN-GEO-MC-ANALYTIC-PARITY"),
            underlying_ticker: "SPX".to_string(),
            strike: STRIKE,
            option_type: OptionType::Call,
            position: finstack_quant_valuations_core::instruments::Position::Long,
            averaging_method: AveragingMethod::Geometric,
            expiry,
            payment_date: None,
            payment_status: None,
            fixing_authority: None,
            mc_estimator: Some(
                finstack_quant_valuations_exotics::exotics::asian_option::AsianMcEstimator::PlainGbm,
            ),
            fixing_dates,
            quantity: 1.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            spot_id: "SPX".into(),
            vol_surface_id: "SPX-VOL".into(),
            div_yield_id: Some("SPX-DIV".into()),
            instrument_pricing_overrides: InstrumentPricingOverrides::default()
                .with_mc_paths(PATHS),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
            past_fixings: Vec::new(),
        }
    }

    #[test]
    fn geometric_asian_mc_matches_kemna_vorst_closed_form() {
        let as_of = date(2025, Month::January, 1);
        let expiry = as_of.add_months(N_FIXINGS).expect("expiry");
        let market = market(as_of);
        let option = geometric_asian_call(as_of, expiry);

        let registry = finstack_quant_valuations_exotics::EXOTICS.pricers();

        // --- MC GBM pricer (ModelKey::MonteCarloGBM) ----------------------------
        let mc_pricer = registry
            .get_pricer(PricerKey::new(
                InstrumentType::AsianOption,
                ModelKey::MonteCarloGBM,
            ))
            .expect("Asian MC pricer is registered");
        let mc_pv = mc_pricer
            .price_dyn(&option, &market, as_of)
            .expect("Asian geometric MC price")
            .value
            .amount();

        // --- Kemna-Vorst closed-form pricer (ModelKey::AsianGeometricBS) --------
        let analytic_pricer = registry
            .get_pricer(PricerKey::new(
                InstrumentType::AsianOption,
                ModelKey::AsianGeometricBS,
            ))
            .expect("Asian geometric analytical pricer is registered");
        let analytic_pv = analytic_pricer
            .price_dyn(&option, &market, as_of)
            .expect("Asian geometric closed-form price")
            .value
            .amount();

        assert!(
            mc_pv.is_finite() && mc_pv > 0.0,
            "geometric Asian MC PV must be finite and positive, got {mc_pv}"
        );
        assert!(
            analytic_pv.is_finite() && analytic_pv > 0.0,
            "geometric Asian closed-form PV must be finite and positive, got {analytic_pv}"
        );

        // Offline Kemna-Vorst and truncated second lognormal moment.
        // USD per call and sampling error for 100,000 monthly paths.
        assert!((analytic_pv - 6.964187715040202).abs() < 1e-10);
        let se = 0.032199390355547704;
        let tol = 4.0 * se;
        let diff = (mc_pv - analytic_pv).abs();

        println!(
            "geometric Asian MC↔Kemna-Vorst: mc={mc_pv:.6}  analytic={analytic_pv:.6} \
             (se≈{se:.6})  |Δ|={diff:.6}  tol={tol:.6}"
        );

        assert!(
            diff < tol,
            "geometric Asian MC GBM and Kemna-Vorst closed-form prices \
             disagree: mc={mc_pv:.6}, analytic={analytic_pv:.6}, |Δ|={diff:.6} \
             > tol={tol:.6} (4·se). The discrete geometric average is exactly \
             lognormal under GBM, so the MC estimate must converge to the \
             closed form — a gap this large indicates a genuine drift between \
             the Asian MC payoff and the geometric closed-form pricer."
        );
    }
}
