use super::super::config::StochasticPricerConfig;
use super::collector::{PathTrancheMetrics, ScenarioCollector, expected_shortfall};
use super::*;
use crate::structured_credit::pricing::stochastic::calibrations::{
    clo_default_spec, rmbs_default_spec, rmbs_prepay_spec,
};
use crate::structured_credit::types::StructuredCredit;
use finstack_quant_core::dates::DayCount;
use finstack_quant_models::correlation::RecoverySpec;
use finstack_quant_models::credit::pool::{StochasticDefaultSpec, StochasticPrepaySpec};
use finstack_quant_models::monte_carlo::estimate::independent_estimator_stats;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_valuations_core::results::structured_credit::{
    StochasticPricingResult, StructuredCreditPricingMode,
};

mod core_tests {
    use super::*;
    use crate::structured_credit::pricing::stochastic::pricer::ScenarioTreeConfig;
    use crate::structured_credit::{
        AssetPool, DealType, PoolAsset, Tranche, TrancheCashflows, TrancheStructure,
    };
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{DefaultModelSpec, RecoveryModelSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DateExt};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use time::Month;

    fn test_date() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).expect("valid date")
    }

    /// Minimal single-asset/single-tranche deal for tests that need a
    /// structurally valid instrument to prepare a simulation against.
    fn simple_deal(id: &str) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::from((1_000_000_i64, Currency::USD)),
            0.06,
            Date::from_calendar_date(2029, Month::January, 1).expect("valid date"),
            finstack_quant_core::dates::DayCount::Thirty360,
        ));
        let senior = Tranche::new(
            "SENIOR",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((1_000_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("valid date"),
        )
        .expect("senior tranche");
        let mut deal = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Abs,
            crate::structured_credit::StandardDealParams {
                id: id.into(),
                pool,
                tranches: TrancheStructure::new(vec![senior]).expect("structure"),
                closing_date: test_date(),
                maturity: Date::from_calendar_date(2030, Month::January, 1).expect("valid date"),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates");
        deal.calendar_id = Some("nyse".into());
        deal
    }

    fn test_discount_curve() -> std::sync::Arc<DiscountCurve> {
        std::sync::Arc::new(
            DiscountCurve::builder("USD-OIS")
                .base_date(test_date())
                .knots([(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
    }

    #[test]
    fn capture_signed_draws_with_the_exact_discount_used_for_each_payment() {
        use super::super::capture::SelectedScenario;
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
        use finstack_quant_models::capture::PathRequest;

        let as_of = test_date();
        let first = as_of.add_months(6).unwrap();
        let second = as_of.add_months(27).unwrap();
        let draw = Money::from((5_i64, Currency::USD));
        let repayment = Money::from((100_i64, Currency::USD));
        let zero = Money::zero(Currency::USD);
        let cashflows = TrancheCashflows {
            tranche_id: "A".to_string(),
            cashflows: vec![(second, repayment)],
            detailed_flows: vec![
                CashFlowParams::new(first, None, draw.checked_neg(), CFKind::Notional, 0.0, None)
                    .with_principal(draw, first)
                    .build()
                    .unwrap(),
                CashFlowParams::new(second, None, repayment, CFKind::Amortization, 0.0, None)
                    .with_principal(Money::from((-100_i64, Currency::USD)), second)
                    .build()
                    .unwrap(),
            ],
            accrual_periods: Vec::new(),
            interest_flows: Vec::new(),
            principal_flows: vec![(second, repayment)],
            pik_flows: Vec::new(),
            deferred_flows: Vec::new(),
            writedown_flows: Vec::new(),
            final_balance: zero,
            total_interest: zero,
            total_principal: repayment,
            total_pik: zero,
            total_deferred: zero,
            total_writedown: zero,
        };

        let request = PathRequest::all();
        let mut scenario = SelectedScenario::new(&request, as_of, 0, false);
        for (time, date) in [(0.0, as_of), (0.5, first), (2.25, second)] {
            scenario.path.point(time, &[], None);
            scenario.path.dates.push(Some(date));
        }
        let curve = test_discount_curve();
        let metrics =
            PathTrancheMetrics::from_cashflows(&cashflows, as_of, &curve, Some(&mut scenario))
                .expect("path metrics");
        let receipts = &scenario.path.cashflows;
        assert_eq!(receipts.len(), 2);
        assert_eq!(receipts[0].component, "payment::A");
        assert_eq!(receipts[1].component, "draw::A");
        assert_eq!(receipts[1].amount, draw.checked_neg());
        // Hagan-West interpolated discount factors evaluated offline for
        // 2026-04-01 and 2024-07-01. The USD reference includes the signed
        // draw. Only floating-point interpolation noise is allowed.
        let paid_df = receipts[0].discount_factor.expect("payment discount");
        let draw_df = receipts[1].discount_factor.expect("draw discount");
        assert!(
            (paid_df - 0.954_879_935_599_206_8).abs() < 1e-15,
            "{paid_df}"
        );
        assert!(
            (draw_df - 0.990_017_198_966_126_2).abs() < 1e-15,
            "{draw_df}"
        );
        assert!(
            (metrics.pv - 90.537_907_565_090_05).abs() < 1e-12,
            "{}",
            metrics.pv
        );
    }

    #[test]
    fn path_metrics_wal_matches_the_canonical_kernel() {
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
        let as_of = test_date();
        let first = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let second = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let principal_flows = vec![
            (first, Money::from((40_i64, Currency::USD))),
            (second, Money::from((60_i64, Currency::USD))),
        ];
        let zero = Money::from((0_i64, Currency::USD));
        let cashflows = TrancheCashflows {
            tranche_id: "A".to_string(),
            cashflows: principal_flows.clone(),
            detailed_flows: vec![
                CashFlowParams::new(
                    first,
                    None,
                    Money::from((40_i64, Currency::USD)),
                    CFKind::Amortization,
                    0.0,
                    None,
                )
                .with_principal(Money::from((-40_i64, Currency::USD)), first)
                .build()
                .unwrap(),
                CashFlowParams::new(
                    second,
                    None,
                    Money::from((60_i64, Currency::USD)),
                    CFKind::Amortization,
                    0.0,
                    None,
                )
                .with_principal(Money::from((-60_i64, Currency::USD)), second)
                .build()
                .unwrap(),
            ],
            accrual_periods: Vec::new(),
            interest_flows: Vec::new(),
            principal_flows,
            pik_flows: Vec::new(),
            deferred_flows: Vec::new(),
            writedown_flows: Vec::new(),
            final_balance: zero,
            total_interest: zero,
            total_principal: Money::from((100_i64, Currency::USD)),
            total_pik: zero,
            total_deferred: zero,
            total_writedown: zero,
        };

        let metrics = PathTrancheMetrics::from_cashflows(
            &cashflows,
            as_of,
            test_discount_curve().as_ref(),
            None,
        )
        .expect("path metrics");
        // 40 par at 366 days, 60 at 731 days. The independent ACT/365F
        // weighted average is 585/365, rounded to nearest binary64.
        assert_eq!(metrics.wal, Some(1.602_739_726_027_397_2));
        assert_eq!(
            crate::structured_credit::calculate_tranche_wal(&cashflows, as_of)
                .expect("canonical WAL"),
            Some(1.602_739_726_027_397_2),
        );

        let unpaid = TrancheCashflows {
            final_balance: Money::from((50_i64, Currency::USD)),
            ..cashflows
        };
        let no_future_principal = PathTrancheMetrics::from_cashflows(
            &unpaid,
            second,
            test_discount_curve().as_ref(),
            None,
        )
        .expect("other path metrics remain available");
        assert_eq!(no_future_principal.wal, None);
    }

    fn test_instrument() -> StructuredCredit {
        let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::from((1_000_000_i64, Currency::USD)),
            0.06,
            maturity,
            DayCount::Thirty360,
        ));
        let tranche = Tranche::new(
            "A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((1_000_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity,
        )
        .expect("tranche");
        let mut instrument = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Abs,
            crate::structured_credit::StandardDealParams {
                id: "ABS".into(),
                pool,
                tranches: TrancheStructure::new(vec![tranche]).expect("structure"),
                closing_date: test_date(),
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        instrument.credit_model.default_spec =
            DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        instrument.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        instrument
    }

    #[test]
    fn monte_carlo_two_estimators_price_waterfall_cashflows() {
        let instrument = test_instrument();
        let market = MarketContext::new()
            .insert((*test_discount_curve()).clone())
            .expect("insert market curve");
        let config = StochasticPricerConfig::new(
            test_date(),
            test_discount_curve(),
            ScenarioTreeConfig::psa_cdr_fixture(
                test_date()
                    .months_until(instrument.maturity)
                    .expect("valid maturity range") as usize,
            ),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
        );
        let pricer = StochasticPricer::new(config);

        let result = pricer.price(&instrument, &market).expect("price");

        assert_eq!(result.num_paths, 2);
        assert_eq!(result.tranche_results.len(), 1);
        assert!(result.npv.amount().is_finite());
    }

    #[test]
    fn scenario_collector_small_sample_interval_uses_independent_estimator_count() {
        let instrument = test_instrument();
        for antithetic in [false, true] {
            // The independent observations are [1, 3] in either mode:
            // sample variance = 2, standard error = 1, and t_1 is Cauchy.
            let pvs: &[f64] = if antithetic {
                &[0.0, 2.0, 2.0, 4.0]
            } else {
                &[1.0, 3.0]
            };
            let mut collector = ScenarioCollector::new(&instrument, pvs.len(), antithetic, false)
                .expect("collector");
            for &pv in pvs {
                collector.record_deal(pv, 0.0).expect("finite test pv");
            }
            let result = collector
                .finalize(StructuredCreditPricingMode::MonteCarlo {
                    num_paths: 2,
                    antithetic,
                })
                .expect("two independent estimators define sampling uncertainty");
            // 95% confidence limits from the two-sided Cauchy quantile.
            assert_eq!(result.npv.amount(), 2.0);
            assert_eq!(result.pv_std_error, 1.0);
            assert!((result.pv_confidence_interval.0 + 10.706_204_736_174_707).abs() < 1e-10);
            assert!((result.pv_confidence_interval.1 - 14.706_204_736_174_707).abs() < 1e-10);
        }
    }

    #[test]
    fn deal_pv_statistics_reject_insufficient_or_incomplete_estimators() {
        assert!(independent_estimator_stats(&[], false).is_err());
        assert!(independent_estimator_stats(&[1.0], false).is_err());
        assert!(independent_estimator_stats(&[1.0, 3.0], true).is_err());
        assert!(independent_estimator_stats(&[1.0, 3.0, 2.0], true).is_err());
    }

    /// Regression test: catastrophic cancellation in MC variance accumulation.
    ///
    /// The `E[X²] - E[X]²` form (`sq_sum / paths - mean * mean`) suffers
    /// catastrophic cancellation when `delta² ≪ ULP(mean²)`.  For `mean = 5e7`
    /// the ULP of `mean²` is `≈ 0.555` (since `2^−52 · (5e7)² ≈ 0.555`).
    /// When `delta = 0.05` (`delta² = 0.0025 ≪ 0.555`) the two terms in the
    /// subtraction are identical in f64, so the naive form returns **exactly
    /// zero**, collapsing `pv_std_error` to zero even though the true value is
    /// `0.05 / √999 ≈ 0.00158` after the sample-variance correction.
    ///
    /// This test drives `ScenarioCollector` directly with synthetic path outputs
    /// whose population variance is known exactly, then verifies that the
    /// computed `pv_std_error` is accurate.
    ///
    /// For the buggy `E[X²] - E[X]²` form the computed variance is exactly
    /// **0.0** (collapsed), making `pv_std_error = 0.0` even though the true
    /// variance is `0.0025`.  The Welford fix recovers the correct value.
    #[test]
    fn scenario_collector_variance_no_catastrophic_cancellation() {
        let instrument = test_instrument();
        let n = 1000usize;
        let mut collector =
            ScenarioCollector::new(&instrument, n, false, false).expect("collector");

        // Synthetic PVs: alternating mean ± delta where delta is tiny relative to mean.
        // True population variance = delta² = 0.0025.
        // True population std      = 0.05.
        //
        // At mean = 5e7, ULP(mean²) ≈ 0.555.  delta² = 0.0025 ≪ 0.555, so the
        // naive sq_sum/n − mean² subtraction cancels completely to 0.0 in f64.
        for pv in [50_000_000.05, 49_999_999.95].into_iter().cycle().take(n) {
            collector.record_deal(pv, 0.0).expect("finite test pv");
        }

        // Extract the deal-level variance directly via the finalize path.
        let result = collector
            .finalize(StructuredCreditPricingMode::MonteCarlo {
                num_paths: n,
                antithetic: false,
            })
            .expect("valid pricing result");

        // True population variance = delta² = 0.0025
        // Bessel-corrected standard error = 0.05 / sqrt(999).
        let true_std_error = 0.001_581_929_992_920_831_9;

        // The E[X²]-E[X]² form collapses sq_sum/n − mean² to exactly 0.0 here:
        // delta² = 0.0025 is below the ~0.555 ULP of mean², so the subtraction
        // rounds to zero, making pv_std_error = 0. The Welford form is immune.
        assert!(
            result.pv_std_error > 0.0,
            "pv_std_error must be strictly positive (true value ≈ {true_std_error:.8}); \
             got {}. Catastrophic cancellation in sq_sum/n - mean² collapses to 0 \
             when delta²={:.6} ≪ ULP(mean²)≈0.555.",
            result.pv_std_error,
            0.0025,
        );

        // Relative error must be small (< 0.5%). The E[X²]-E[X]² form
        // produces 100% relative error here; Welford is accurate to rounding.
        let rel_err = (result.pv_std_error - true_std_error).abs() / true_std_error;
        assert!(
            rel_err < 0.005,
            "pv_std_error relative error {rel_err:.4} exceeds 0.5%: \
             computed={}, true={true_std_error:.8}. \
             This indicates the E[X²]-E[X]² form is being used instead of Welford.",
            result.pv_std_error
        );
    }

    /// W-23 — antithetic pairs are negatively-correlated draws, not i.i.d.
    /// samples; the deal-PV std-error must be computed over the `n/2` pair
    /// means, not over the `n` per-path values.
    ///
    /// Pathology: per-path PVs alternate `mean ± delta`. Each antithetic pair
    /// `(2k, 2k+1)` therefore averages to *exactly* `mean` — the pair-mean
    /// variance is zero even though the per-path population variance is
    /// `delta²`. The plain i.i.d. estimator `√(delta²/n)` is non-zero and
    /// hence wrong; the pair-aware estimator must report `SE = 0`.
    #[test]
    fn antithetic_std_error_uses_pair_means_not_per_path() {
        let pvs = [10_000_005.0, 9_999_995.0].repeat(500);

        // Plain i.i.d. estimator treats all 1000 paths as independent: it
        // sees per-path population variance = 25 and reports a non-zero SE.
        let iid_se = independent_estimator_stats(&pvs, false)
            .expect("valid observations")
            .get_stderr()
            .expect("finite stderr")
            .expect("1000 samples");
        assert!((iid_se - 0.158_192_999_292_083_16).abs() < 1e-9);

        // Pair-aware estimator: every pair averages to exactly 1e7, so the
        // pair-mean variance — and therefore the SE — is zero.
        let pair_se = independent_estimator_stats(&pvs, true)
            .expect("complete pairs")
            .get_stderr()
            .expect("finite stderr")
            .expect("500 pairs");
        assert!(
            pair_se.abs() < 1e-9,
            "antithetic SE must be ~0 when every pair averages identically; \
             got {pair_se} (i.i.d. estimator would wrongly report {iid_se})"
        );
    }

    /// W-23 — the pair-aware std-error must match an independent recomputation
    /// over the pair-mean sample, and antithetic mode must not *increase* the
    /// reported estimator variance versus the i.i.d. interpretation when the
    /// pairs carry genuine negative correlation.
    #[test]
    fn antithetic_std_error_matches_pair_mean_recomputation() {
        // Five distinct pair means repeated 100 times, with a USD 100
        // deviation on each side. Use the raw observations as inputs.
        let pvs = [
            10_000_100.0,
            9_999_900.0,
            10_000_101.0,
            9_999_901.0,
            10_000_102.0,
            9_999_902.0,
            10_000_103.0,
            9_999_903.0,
            10_000_104.0,
            9_999_904.0,
        ]
        .repeat(100);

        let reported = independent_estimator_stats(&pvs, true)
            .expect("complete pairs")
            .get_stderr()
            .expect("finite stderr")
            .expect("500 pairs");

        // Offline Bessel-corrected standard errors for the 500 pair
        // means and the 1,000 independent observations.
        assert!((reported - 0.063_308_893_783_291_84).abs() < 1e-9);

        let iid = independent_estimator_stats(&pvs, false)
            .expect("valid observations")
            .get_stderr()
            .expect("finite stderr")
            .expect("1000 samples");
        assert!((iid - 3.164_176_356_022_529).abs() < 1e-9);
    }

    /// M2.16 — `evolved_factors` must implement the exact stationary AR(1)/OU
    /// recursion `Z_m = φ·Z_{m−1} + √(1−φ²)·ε_m` with `φ = e^{−κ/12}`.
    #[test]
    fn evolved_factors_applies_stationary_ar1_recursion() {
        let kappa = 1.5_f64;
        let innovations = [0.3, -1.2, 0.7];

        let evolved = StochasticPricer::evolved_factors(&innovations, kappa);

        assert!((evolved[0] - 0.3).abs() < 1e-15, "Z_1 = ε_1");
        // Offline stationary OU monthly recursion at kappa 1.5.
        let expected_1 = -0.299_632_779_018_869_14;
        assert!((evolved[1] - expected_1).abs() < 1e-15);
        let expected_2 = 0.064_797_746_316_344_6;
        assert!((evolved[2] - expected_2).abs() < 1e-15);

        let evolved_neg = StochasticPricer::evolved_factors(&[-0.3, 1.2, -0.7], kappa);
        assert!((evolved_neg[0] + 0.3).abs() < 1e-15);
        assert!((evolved_neg[1] - 0.299_632_779_018_869_14).abs() < 1e-15);
        assert!((evolved_neg[2] + 0.064_797_746_316_344_6).abs() < 1e-15);
    }

    /// Configured `mean_reversion` must change Monte Carlo path statistics.
    #[test]
    fn mean_reversion_changes_path_statistics() {
        let instrument = test_instrument();
        let market = MarketContext::new()
            .insert((*test_discount_curve()).clone())
            .expect("insert market curve");
        let price_with_kappa = |kappa: f64| {
            let mut tree_config = ScenarioTreeConfig::psa_cdr_fixture(24);
            tree_config.factor_mean_reversion = kappa;
            tree_config.default_spec = StochasticDefaultSpec::lognormal_intensity(0.10, 0.8, 0.5)
                .expect("valid intensity");
            let config = StochasticPricerConfig::new(
                test_date(),
                test_discount_curve(),
                tree_config,
                StructuredCreditPricingMode::MonteCarlo {
                    num_paths: 64,
                    antithetic: false,
                },
            );
            StochasticPricer::new(config)
                .price(&instrument, &market)
                .expect("MC price")
        };

        let iid = price_with_kappa(0.0);
        let persistent = price_with_kappa(2.0);

        assert!(
            (iid.npv.amount() - persistent.npv.amount()).abs() > 0.0
                || (iid.pv_std_error - persistent.pv_std_error).abs() > 0.0,
            "mean_reversion must change MC path statistics: \
             npv {} vs {}, std_error {} vs {}",
            iid.npv.amount(),
            persistent.npv.amount(),
            iid.pv_std_error,
            persistent.pv_std_error
        );
    }

    /// M2.13 — canonical sign convention invariant for the MC engine: under
    /// the shipped RMBS/CLO default and recovery calibrations, the two must
    /// co-move NEGATIVELY across systematic-factor realizations (stress = low
    /// factor ⇒ high MDR and low recovery).
    #[test]
    fn mc_engine_defaults_and_recoveries_co_move_negatively() {
        let mut rmbs = ScenarioTreeConfig::psa_cdr_fixture(24);
        rmbs.default_spec = rmbs_default_spec().expect("rmbs default spec");
        rmbs.recovery_spec = RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.4)
            .expect("valid model inputs");

        let mut clo = ScenarioTreeConfig::psa_cdr_fixture(24);
        clo.default_spec = clo_default_spec().expect("clo default spec");
        clo.recovery_spec = RecoverySpec::LogisticNormal {
            center: 0.40,
            logit_scale: 1.25,
            systematic_loading: 0.50,
        };

        for (label, tree_config) in [("rmbs", rmbs), ("clo", clo)] {
            let config = StochasticPricerConfig::new(
                test_date(),
                test_discount_curve(),
                tree_config,
                StructuredCreditPricingMode::monte_carlo(5_000).expect("valid estimator count"),
            )
            .with_pool_granularity(
                finstack_quant_models::credit::pool::PoolGranularity::ConditionalFraction,
            );
            let pricer = StochasticPricer::new(config);

            let zs = [-2.0, -1.0, 0.0, 1.0, 2.0];
            let deal = simple_deal("CO-MOVE-DEAL");
            let prepared = pricer
                .prepare_run(&deal, &MarketContext::new())
                .expect("prepared run");
            let shocks: Vec<_> = zs
                .iter()
                .map(|&z| {
                    pricer
                        .monthly_shock(
                            &prepared,
                            36,
                            z,
                            &mut pricer.prepayment_path(&prepared, (0, false)).unwrap(),
                        )
                        .expect("valid monthly shock")
                })
                .collect();
            let (simulator, _) = pricer.per_name_simulator().unwrap().unwrap();
            let mut rng =
                finstack_quant_models::monte_carlo::rng::philox::PhiloxRng::with_stream(5, 0);
            let mdrs: Vec<f64> = shocks
                .iter()
                .zip(zs)
                .map(|(s, z)| {
                    simulator
                        .conditional_default_prob(z, s.mdr, &mut rng)
                        .unwrap()
                })
                .collect();
            let recoveries: Vec<f64> = shocks.iter().map(|s| s.recovery_rate).collect();

            let corr = finstack_quant_core::math::stats::correlation(&mdrs, &recoveries)
                .expect("correlation")
                .expect("nonconstant rates");
            assert!(
                corr < 0.0,
                "{label}: corr(MDR, recovery) across factor realizations must be \
                 negative, got {corr} (mdrs {mdrs:?}, recoveries {recoveries:?})"
            );
        }
    }
}

/// Tests for per-name copula default simulation (finite-pool Monte Carlo).
///
/// These exercise the path that replaced the pool-wide-MDR-applied-to-all-
/// names defect: the engine now realizes each pool asset's default
/// individually via the copula latent variable, with a documented LHP
/// fast-path for genuinely granular pools.
#[cfg(test)]
mod per_name_copula_tests {
    /// The expected-shortfall sort must use a TOTAL order.
    ///
    /// `partial_cmp(..).unwrap_or(Equal)` is not a total order when a NaN is
    /// present: NaN compares Equal to everything while the finite values keep
    /// their own ordering. Since Rust 1.81 the standard sort detects that and
    /// PANICS. A NaN can reach here via `convert_clamped`, so this was a live
    /// panic path in a pricing loop.
    ///
    /// Positive-sign NaNs are the representation emitted by the live
    /// `convert_clamped` corruption path. They must sort into the worst tail so
    /// the measure surfaces the corrupted path instead of returning a plausible
    /// finite value.
    #[test]
    fn expected_shortfall_places_nan_in_worst_tail() {
        let mut losses = vec![10.0, f64::NAN, 5.0, 100.0, 1.0, f64::NAN, 50.0];
        let es = expected_shortfall(&mut losses, 0.95);
        assert!(
            es.is_nan(),
            "a corrupted worst-tail path must surface as NaN, got {es}"
        );
        assert!(losses[..2].iter().all(|loss| loss.is_nan()));
        assert_eq!(&losses[2..], &[100.0, 50.0, 10.0, 5.0, 1.0]);
    }

    /// With clean input the measure uses exact fractional Acerbi-Tasche tail weighting.
    #[test]
    fn expected_shortfall_is_unchanged_for_finite_losses() {
        let mut losses = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        // 95% confidence over 10 paths -> tail mass 0.5 < 1 -> single worst loss (10.0).
        let es = expected_shortfall(&mut losses, 0.95);
        assert!(
            (es - 10.0).abs() < 1e-12,
            "the 95% ES over 10 sorted losses is the single worst (10.0), got {es}"
        );
        // 85% confidence over 10 paths -> tail mass 1.5 -> (10.0 + 0.5 * 9.0) / 1.5 = 29/3.
        let es_fractional = expected_shortfall(&mut losses, 0.85);
        assert!(
            (es_fractional - 9.666_666_666_666_666).abs() < 1e-12,
            "the 85% ES over 10 sorted losses must weight the fractional boundary, got {es_fractional}"
        );
    }

    use super::*;
    use crate::structured_credit::pricing::stochastic::pricer::ScenarioTreeConfig;
    use crate::structured_credit::{AssetPool, DealType, PoolAsset, Tranche, TrancheStructure};
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{DefaultModelSpec, RecoveryModelSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_models::credit::pool::PoolGranularity;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use time::Month;

    fn close() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).expect("valid date")
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2027, Month::January, 1).expect("valid date")
    }

    fn discount_curve() -> std::sync::Arc<DiscountCurve> {
        std::sync::Arc::new(
            DiscountCurve::builder("USD-OIS")
                .base_date(close())
                .knots([(0.0, 1.0), (1.0, 0.97), (3.0, 0.91), (5.0, 0.85)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
    }

    /// Build a CLO-style deal: `n_assets` identical fixed-rate loans summing
    /// to $100M, tranched senior (0-80%) / mezzanine (80-92%) / equity
    /// (92-100%). Larger `n_assets` ⇒ more granular pool.
    fn clo_deal(n_assets: usize, per_asset: f64) -> StructuredCredit {
        let mut pool = AssetPool::new("CLO-POOL", DealType::Abs, Currency::USD);
        for i in 0..n_assets {
            pool.assets.push(PoolAsset::fixed_rate_bond(
                format!("L{i}"),
                Money::new(per_asset, Currency::USD).expect("valid money fixture"),
                0.07,
                maturity(),
                DayCount::Thirty360,
            ));
        }
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(80_000_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .expect("senior"),
            Tranche::new(
                "MEZZ",
                80.0,
                92.0,
                TrancheSeniority::Mezzanine,
                Money::new(12_000_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(8, 2),
                },
                maturity(),
            )
            .expect("mezz"),
            Tranche::new(
                "EQ",
                92.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(8_000_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity(),
            )
            .expect("equity"),
        ])
        .expect("structure");
        let mut sc = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Abs,
            crate::structured_credit::StandardDealParams {
                id: "CLO-PER-NAME".into(),
                pool,
                tranches,
                closing_date: close(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        sc
    }

    /// Build a pricer config with a Gaussian-copula default model.
    fn copula_config(
        base_cdr: f64,
        correlation: f64,
        num_periods: usize,
        granularity: PoolGranularity,
        num_paths: usize,
    ) -> StochasticPricerConfig {
        copula_config_with_spec(
            StochasticDefaultSpec::gaussian_copula(base_cdr, correlation),
            num_periods,
            granularity,
            num_paths,
        )
    }

    /// Build a copula config with antithetic Monte Carlo sampling enabled.
    fn antithetic_copula_config(
        base_cdr: f64,
        correlation: f64,
        num_periods: usize,
        granularity: PoolGranularity,
        num_paths: usize,
    ) -> StochasticPricerConfig {
        let mut tree_config = ScenarioTreeConfig::psa_cdr_fixture(num_periods);
        tree_config.default_spec = StochasticDefaultSpec::gaussian_copula(base_cdr, correlation);
        StochasticPricerConfig::new(
            close(),
            discount_curve(),
            tree_config,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths,
                antithetic: true,
            },
        )
        .with_pool_granularity(granularity)
    }

    /// Build a pricer config with a Student-t-copula default model.
    fn student_t_copula_config(
        base_cdr: f64,
        correlation: f64,
        degrees_of_freedom: f64,
        num_periods: usize,
        granularity: PoolGranularity,
        num_paths: usize,
    ) -> StochasticPricerConfig {
        copula_config_with_spec(
            StochasticDefaultSpec::Copula {
                base_cdr,
                copula_spec: finstack_quant_models::correlation::CopulaSpec::StudentT {
                    degrees_of_freedom,
                },
                correlation,
            },
            num_periods,
            granularity,
            num_paths,
        )
    }

    /// Build a pricer config from an explicit copula default spec.
    fn copula_config_with_spec(
        default_spec: StochasticDefaultSpec,
        num_periods: usize,
        granularity: PoolGranularity,
        num_paths: usize,
    ) -> StochasticPricerConfig {
        let mut tree_config = ScenarioTreeConfig::psa_cdr_fixture(num_periods);
        tree_config.default_spec = default_spec;
        StochasticPricerConfig::new(
            close(),
            discount_curve(),
            tree_config,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths,
                antithetic: false,
            },
        )
        .with_pool_granularity(granularity)
    }

    fn tranche_pv(result: &StochasticPricingResult, id: &str) -> f64 {
        result
            .tranche_results
            .iter()
            .find(|t| t.tranche_id == id)
            .map(|t| t.npv.amount())
            .unwrap_or_else(|| panic!("tranche {id} missing"))
    }

    #[test]
    fn copula_requires_explicit_granularity_and_unambiguous_names() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .unwrap();
        let mut deal = clo_deal(3, 33_333_333.333_333_332);
        let mut config = copula_config(0.1, 0.4, 36, PoolGranularity::PerName, 8);
        config.pool_granularity = None;
        assert!(
            StochasticPricer::new(config)
                .price(&deal, &market)
                .unwrap_err()
                .to_string()
                .contains("granularity")
        );
        deal.pool.assets[1].id = deal.pool.assets[0].id.clone();
        let config = copula_config(0.1, 0.4, 36, PoolGranularity::PerName, 8);
        assert!(
            StochasticPricer::new(config)
                .price(&deal, &market)
                .unwrap_err()
                .to_string()
                .contains("unique")
        );
    }

    #[test]
    fn copula_period_uses_its_shared_mixing_draw_in_both_granularities() {
        use crate::structured_credit::pricing::simulation_engine::{
            StochasticPathFlowSource, simulate_prepared,
        };
        use finstack_quant_models::correlation::CopulaSpec;
        use time::macros::date;
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .unwrap();
        let deal = clo_deal(80, 1_250_000.0);

        // First monthly defaults in USD for 80 equal names, seed 42,
        // factor Z=0. Independent SplitMix64 + Philox4x32-10 vectors for L0..L79
        // and offline inversion of the t4, chi-square(4) and normal CDFs (Rec 15).
        for (copula_spec, finite, conditional) in [
            (
                CopulaSpec::student_t(4.0).unwrap(),
                0.0,
                681_272.792_227_299,
            ),
            (
                CopulaSpec::random_factor_loading(0.2).unwrap(),
                5_000_000.0,
                1_290_816.863_214_447,
            ),
        ] {
            for (granularity, expected) in [
                (PoolGranularity::PerName, finite),
                (PoolGranularity::ConditionalFraction, conditional),
            ] {
                let spec = StochasticDefaultSpec::Copula {
                    base_cdr: 0.25,
                    copula_spec: copula_spec.clone(),
                    correlation: 0.4,
                };
                let config = copula_config_with_spec(spec, 36, granularity, 8);
                let pricer = StochasticPricer::new(config);
                let prepared = pricer.prepare_run(&deal, &market).unwrap();
                let factors = vec![0.0; pricer.month_count(&deal)];
                let shocks = pricer
                    .path_shocks_from_factors(&deal, &factors, (0, false), &prepared, None)
                    .unwrap();
                let simulator = pricer.per_name_simulator().unwrap().expect("copula");
                let engine = pricer.per_name_engine(&simulator, 0, false, &prepared);
                let mut source = StochasticPathFlowSource::with_per_name(shocks, engine);
                let run = simulate_prepared(&deal, &market, &prepared.sim, &mut source, None)
                    .expect("production path");
                let first = &run.diagnostics.periods[0];
                assert_eq!(first.payment_date, date!(2024 - 02 - 01));
                assert!(
                    (first.defaults.amount() - expected).abs() < 0.01,
                    "{copula_spec:?}/{granularity:?}: {:?}",
                    first.defaults
                );
            }
        }
    }

    /// **LHP-limit parity** — the correctness anchor.
    ///
    /// A large, granular, homogeneous pool priced per-name must converge to
    /// the closed-form LHP result for the *same* pool: per-name → LHP as
    /// `N → ∞`. This both validates the per-name engine and shows the LHP
    /// fast-path is the genuine large-pool limit.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn large_granular_pool_per_name_converges_to_lhp() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        // 600 names ⇒ granular: per-name realized fraction ≈ LHP conditional.
        let deal = clo_deal(600, 166_666.666_666_666_66);

        let per_name = StochasticPricer::new(copula_config(
            0.03,
            0.20,
            36,
            PoolGranularity::PerName,
            1_500,
        ))
        .price(&deal, &market)
        .expect("per-name pricing");
        let lhp = StochasticPricer::new(copula_config(
            0.03,
            0.20,
            36,
            PoolGranularity::ConditionalFraction,
            1_500,
        ))
        .price(&deal, &market)
        .expect("LHP pricing");

        // Each tranche PV must agree within a few MC standard errors. The
        // per-name engine has its own idiosyncratic dispersion, but for a
        // 600-name pool that dispersion is small relative to the systematic
        // channel, so the means converge.
        for id in ["SR", "MEZZ", "EQ"] {
            let pn = tranche_pv(&per_name, id);
            let lh = tranche_pv(&lhp, id);
            let tol = (0.01 * lh.abs()).max(150_000.0);
            assert!(
                (pn - lh).abs() < tol,
                "{id}: per-name PV {pn:.0} should converge to LHP PV {lh:.0} \
                 (|diff|={:.0}, tol={tol:.0})",
                (pn - lh).abs()
            );
        }
    }

    /// Per-name simulation must be deterministic and bit-identical between
    /// repeated runs (seeded `PhiloxRng` substreams).
    #[test]
    fn per_name_pricing_is_deterministic() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(80, 1_250_000.0);

        let run = || {
            StochasticPricer::new(copula_config(0.04, 0.25, 36, PoolGranularity::PerName, 500))
                .price(&deal, &market)
                .expect("per-name pricing")
        };
        let a = run();
        let b = run();

        assert_eq!(
            a.npv.amount(),
            b.npv.amount(),
            "repeated per-name MC runs must be bit-identical"
        );
        for id in ["SR", "MEZZ", "EQ"] {
            assert_eq!(
                tranche_pv(&a, id),
                tranche_pv(&b, id),
                "{id}: repeated per-name runs must produce bit-identical tranche PV"
            );
        }
    }

    /// Item 3 — per-name copula mask / asset-loop alignment.
    ///
    /// The default-indicator mask is sized by the builder from the
    /// performing-asset count at period start; the asset loop claims one
    /// entry per performing asset in pool-index order. With ≥2 defaults per
    /// period the loop mutates `defaulted` mid-iteration — the alignment
    /// must survive that. A misalignment is now a hard `Error` (the engine's
    /// pre-loop length guard), so a successfully-priced, deterministic run
    /// over a high-default scenario proves the mask stays index-aligned.
    ///
    /// This drives a concentrated pool with a high base CDR and high
    /// correlation so multiple names default in the same period across many
    /// paths; if the guard ever tripped the run would error rather than
    /// return a price.
    #[test]
    fn per_name_mask_stays_aligned_with_multiple_defaults_per_period() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        // 30 names ⇒ concentrated; high CDR + high correlation drives several
        // simultaneous defaults per period on a meaningful share of paths.
        let deal = clo_deal(30, 3_333_333.333_333_333_5);

        let run = || {
            StochasticPricer::new(copula_config(
                0.12, // high base CDR
                0.45, // high correlation ⇒ clustered (multi-) defaults
                36,
                PoolGranularity::PerName,
                400,
            ))
            .price(&deal, &market)
            // `.expect` fails loudly if the mask-alignment guard ever errors.
            .expect("per-name pricing must not trip the mask-alignment guard")
        };
        let a = run();
        let b = run();

        // The run completed (guard never tripped) and is bit-reproducible.
        assert!(a.npv.amount().is_finite(), "priced NPV must be finite");
        assert_eq!(
            a.npv.amount(),
            b.npv.amount(),
            "per-name pricing under multi-default periods must be deterministic"
        );
        // The high-default scenario must actually realize losses — otherwise
        // the test would not be exercising the multi-default code path.
        let total_loss = a.expected_loss.amount();
        assert!(
            total_loss > 0.0,
            "high-CDR per-name scenario must realize pool losses (got {total_loss}); \
             otherwise multi-default periods are not exercised"
        );
    }

    /// Item 10 — for a multi-month payment period the per-name copula
    /// systematic factor must aggregate ALL the period's monthly factors as
    /// `(Σ Zₘ)/s`, not just the first month's. White-box test on
    /// `path_shocks_from_factors`: a quarterly deal with crafted month
    /// factors must produce a period systematic `Z` equal to the `s`-scaled
    /// sum, so months 2..M are not silently ignored.
    #[test]
    fn multi_month_copula_systematic_factor_aggregates_all_months() {
        // Quarterly deal ⇒ 3 months per payment period.
        use finstack_quant_core::dates::DateExt;
        let mut deal = clo_deal(60, 1_666_666.666_666_666_7);
        deal.frequency = finstack_quant_core::dates::Tenor::quarterly();
        deal.first_payment_date = deal.closing_date.add_months(3).expect("q1 payment");

        let mut cfg = copula_config(
            0.05,
            0.30,
            12, // 12 monthly periods
            PoolGranularity::PerName,
            16,
        );
        // Fast mean reversion (κ = 6 ⇒ φ ≈ 0.61) so months within a period
        // stay distinct; at κ = 0 (φ = 1) later months equal month 1.
        cfg.tree_config.factor_mean_reversion = 6.0;
        let pricer = StochasticPricer::new(cfg);

        // Craft 6 monthly factors covering two quarterly periods. The first
        // quarter is benign in month 1 but stressed in months 2 and 3 — a
        // month-1-only systematic factor would miss that stress entirely.
        let mut factors = vec![0.10_f64, -2.0, -1.5, 0.3, 0.4, 0.5];
        let prepared = pricer
            .prepare_run(&deal, &MarketContext::new())
            .expect("prepared run");
        assert!(
            pricer
                .path_shocks_from_factors(&deal, &factors, (0, false), &prepared, None)
                .is_err()
        );
        factors.resize(pricer.month_count(&deal), 0.0);
        let shocks = pricer
            .path_shocks_from_factors(&deal, &factors, (0, false), &prepared, None)
            .expect("path shocks");

        assert!(!shocks.is_empty(), "must produce at least one period shock");
        let period0 = shocks[0]
            .per_name
            .expect("per-name plan must be present for a copula deal");

        // Offline stationary OU innovations standardized by the
        // autocorrelated quarterly sum's standard deviation at kappa 6.
        let expected_z = -1.430_006_981_153_757_2;
        assert!(
            (period0.systematic_z - expected_z).abs() < 1e-9,
            "quarter-1 copula systematic factor {} must be the normalized sum \
             of all 3 monthly factors ({expected_z}); a month-1-only factor \
             would be {}",
            period0.systematic_z,
            factors[0],
        );
        // The aggregated factor must be materially stressed (negative), unlike
        // the benign month-1 factor — proving months 2-3 are not ignored.
        assert!(
            period0.systematic_z < -1.0,
            "aggregated systematic factor {} must reflect the months-2-3 \
             stress, not the benign month-1 value {}",
            period0.systematic_z,
            factors[0],
        );
    }

    /// Record 15 item 3 + Independent Check #1: irregular / stub periods wire
    /// actual day-weighted model-month exposure weights `w_m` into
    /// `period_systematic_z_weighted` and `aggregate_monthly_shocks_weighted`.
    #[test]
    fn stub_period_uses_fractional_model_month_exposure_weights() {
        // 1. Direct verification of Record 15 Independent Check #1:
        // weights = [0.5, 1.0], phi = 0.5 => var = 1.75, factors = [-1.0, 0.25]
        // => standardized factor = -0.25 / sqrt(1.75) = -0.1889822365046136.
        let scale = StochasticPricer::period_factor_scale_weighted(&[0.5, 1.0], 0.5);
        assert!((scale - 1.322_875_655_532_295_4).abs() < 1e-12);
        let z_check = (-0.5 * 1.0 + 1.0 * 0.25) / scale;
        assert!((z_check - (-0.188_982_236_504_613_6)).abs() < 1e-12);

        // 2. End-to-end `path_shocks_from_factors` on a 1.5-month stub first
        // period [2024-01-01, 2024-02-15): w_0 = 31/31 = 1.0, w_1 = 14/29.
        let mut deal = clo_deal(60, 1_666_666.666_666_666_7);
        deal.frequency = finstack_quant_core::dates::Tenor::quarterly();
        deal.first_payment_date =
            Date::from_calendar_date(2024, Month::February, 15).expect("stub");
        let mut cfg = copula_config(0.05, 0.30, 12, PoolGranularity::PerName, 16);
        cfg.tree_config.factor_mean_reversion = 6.0;
        let pricer = StochasticPricer::new(cfg);
        let prepared = pricer
            .prepare_run(&deal, &MarketContext::new())
            .expect("prepared run");
        let mut factors = vec![0.0_f64; pricer.month_count(&deal)];
        factors[0] = 1.0;
        factors[1] = -2.0;
        let shocks = pricer
            .path_shocks_from_factors(&deal, &factors, (0, false), &prepared, None)
            .expect("stub path shocks");

        // Offline reference for kappa=6, innovations [1.0, -2.0], w = [1.0, 14/29]:
        // weighted Z = 0.3894193457932659 (uniform [1,1] would be 0.0091550636).
        let expected_weighted_z = 0.389_419_345_793_265_9;
        assert!(
            (shocks[0].systematic_z - expected_weighted_z).abs() < 1e-10,
            "stub period Z ({}) must match fractional w_m reference ({expected_weighted_z})",
            shocks[0].systematic_z
        );
    }

    /// Aggregated period factor `Z_period = (Σ Zₘ)/s` stays `N(0,1)` at every κ.
    ///
    /// The copula barrier `Φ⁻¹(PD)` assumes a standard-normal factor, so
    /// `s` must equal `sqrt(Var(Σ Zₘ))` under the AR(1) autocorrelation.
    #[test]
    fn aggregated_period_factor_is_standard_normal_at_every_kappa() {
        const MONTHS: usize = 6;
        const PATHS: usize = 200_000;

        for kappa in [0.0_f64, 0.25, 1.0, 6.0, 50.0] {
            let mut cfg = copula_config(0.05, 0.30, 12, PoolGranularity::PerName, 16);
            cfg.tree_config.factor_mean_reversion = kappa;
            let pricer = StochasticPricer::new(cfg);
            let prepared = pricer
                .prepare_run(
                    &clo_deal(60, 1_666_666.666_666_666_7),
                    &MarketContext::new(),
                )
                .expect("prepared");

            let mut draws = Vec::with_capacity(PATHS);
            for path in 0..PATHS {
                let mut rng = PhiloxRng::with_stream(20_260_719, 0).substream(path as u64);
                let innovations: Vec<f64> = (0..MONTHS)
                    .map(|_| rng.next_std_normal().expect("normal draw"))
                    .collect();
                let evolved = StochasticPricer::evolved_factors(&innovations, kappa);
                draws.push(pricer.period_systematic_z(&prepared, &evolved));
            }
            let (mean, variance) =
                finstack_quant_core::math::stats::mean_var(&draws).expect("period factor moments");
            let mean = mean.expect("mean");
            let variance = variance.expect("variance");

            assert!(
                mean.abs() < 0.02,
                "kappa={kappa}: aggregated period factor mean {mean:.4} must be ~0"
            );
            assert!(
                (variance - 1.0).abs() < 0.03,
                "kappa={kappa}: aggregated period factor variance {variance:.4} must be ~1"
            );
        }
    }

    /// Persistent systematic factor (κ = 0) widens loss dispersion vs i.i.d.
    /// months (large κ), holding asset correlation fixed.
    ///
    /// Under the canonical single-factor copula one systematic draw governs the
    /// horizon, so defaults cluster; independent monthly factors dilute that.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn persistent_systematic_factor_widens_the_loss_distribution() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(60, 1_666_666.666_666_666_7);

        let unexpected_loss_for = |kappa: f64| -> f64 {
            let mut cfg = copula_config(0.06, 0.30, 36, PoolGranularity::PerName, 6_000);
            cfg.tree_config.factor_mean_reversion = kappa;
            StochasticPricer::new(cfg)
                .price(&deal, &market)
                .expect("per-name copula pricing")
                .unexpected_loss
                .amount()
        };

        // kappa = 0  -> phi = 1     -> one systematic draw for the horizon.
        // kappa = 600 -> phi ~ 0    -> independent monthly factors (the bug).
        let persistent = unexpected_loss_for(0.0);
        let independent = unexpected_loss_for(600.0);

        assert!(
            persistent > independent * 1.10,
            "persistent UL {persistent:.0} should exceed i.i.d. UL \
             {independent:.0} by more than 10%"
        );
    }

    /// The selected copula coefficient controls unexpected loss.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn copula_correlation_changes_the_price() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let run = |correlation| {
            let mut deal = clo_deal(60, 1_666_666.666_666_666_7);
            deal.credit_model.stochastic_default_spec =
                Some(StochasticDefaultSpec::gaussian_copula(0.06, correlation));
            let tree = deal
                .build_scenario_tree_config(close())
                .expect("deal scenarios");
            let config = StochasticPricerConfig::new(
                close(),
                discount_curve(),
                tree,
                StructuredCreditPricingMode::MonteCarlo {
                    num_paths: 4_000,
                    antithetic: false,
                },
            )
            .with_pool_granularity(PoolGranularity::PerName);
            StochasticPricer::new(config)
                .price(&deal, &market)
                .expect("per-name copula pricing")
                .unexpected_loss
                .amount()
        };
        let baseline = run(0.10);
        let high = run(0.45);
        assert!(
            high > baseline * 1.10,
            "UL at 45% ({high:.0}) vs 10% ({baseline:.0})"
        );
    }

    /// The static intensity transform receives a persistent or evolving
    /// systematic factor from the selected product dynamics.
    #[test]
    fn intensity_mean_reversion_drives_the_systematic_factor() {
        let mut deal = clo_deal(20, 5_000_000.0);
        deal.stochastic_seed = Some(42);
        deal.credit_model.stochastic_default_spec = Some(
            StochasticDefaultSpec::lognormal_intensity(0.03, 0.32, 2.5).expect("valid intensity"),
        );

        let as_of = deal.closing_date;
        let tree_config = deal
            .build_scenario_tree_config(as_of)
            .expect("scenario config");

        assert!((tree_config.factor_mean_reversion - 2.5).abs() < 1e-12);
    }

    /// Burnout must ACCUMULATE across a path, not sit at 1.0.
    ///
    /// `update_burnout` had zero production callers and the engine passed a
    /// hard-coded 1.0, so the burnout channel of RefinancingBurnout was inert:
    /// seasoned pools that had already refinanced heavily were modelled with
    /// full prepayment propensity, while `has_burnout()` returned true.
    ///
    /// Burnout is PATH state — it accumulates as realized prepayment runs
    /// above or below expectation — so it must be threaded through the month
    /// loop rather than recomputed per month.
    #[test]
    fn burnout_accumulates_across_a_path() {
        let deal = clo_deal(60, 1_666_666.666_666_666_7);
        let mut cfg = copula_config(0.06, 0.20, 36, PoolGranularity::PerName, 16);
        // RefinancingBurnout with a live burnout rate.
        cfg.tree_config.prepay_spec = rmbs_prepay_spec(0.06).expect("rmbs prepay spec");
        cfg.tree_config.market_refi_rate = Some(0.045);
        let pricer = StochasticPricer::new(cfg);

        // Drive a strongly-prepaying path so realized runs above expected.
        let prepared = pricer
            .prepare_run(&deal, &MarketContext::new())
            .expect("prepared run");
        let factors = vec![1.5_f64; pricer.month_count(&deal)];
        let mut prepayment = pricer.prepayment_path(&prepared, (0, false)).unwrap();
        let _ = pricer
            .path_shocks_from_factors(&deal, &factors, (0, false), &prepared, None)
            .expect("path shocks");

        // Exercise the month loop directly so the state is observable.
        for month in 1..=24u32 {
            let _ = pricer
                .monthly_shock(&prepared, month, 1.5, &mut prepayment)
                .expect("valid monthly shock");
        }

        let burnout = prepayment.burnout;
        assert!(
            burnout < 1.0,
            "after 24 months of above-expectation prepayment the burnout factor \
             must have decayed below 1.0, got {burnout}. A value pinned at 1.0 \
             means the channel is still inert."
        );
        assert!(burnout > 0.0, "burnout must stay in (0, 1], got {burnout}");
    }

    /// Transition frequencies over 4,000 seeded paths of 12 months at a zero
    /// systematic factor, where the monthly transition probabilities are the
    /// configured 10% up and 20% down.
    ///
    /// Every path starts in the low regime, so the share in the high regime
    /// after one month estimates the 10% up probability with standard error
    /// sqrt(0.1 x 0.9 / 4,000) = 0.00474. The share of high months followed
    /// by a high month estimates the 80% stay probability; with at least
    /// 10,000 high months its standard error is at most
    /// sqrt(0.8 x 0.2 / 10,000) = 0.004. Each bound is four standard errors.
    #[test]
    fn regime_switching_transition_frequencies_match_the_configured_probabilities() {
        let deal = clo_deal(24, 4_166_666.666_666_666_5);
        let mut cfg = copula_config(0.06, 0.20, 24, PoolGranularity::PerName, 16);
        cfg.tree_config.seasoning_months = 0;
        cfg.tree_config.prepay_spec = StochasticPrepaySpec::RegimeSwitching {
            initialization: finstack_quant_models::credit::pool::RegimeInitialization::AgeOnly,
            low_cpr: 0.04,
            high_cpr: 0.80,
            transition_up: 0.10,
            transition_down: 0.20,
            log_loading: 0.0,
        };
        let pricer = StochasticPricer::new(cfg);
        let prepared = pricer
            .prepare_run(&deal, &MarketContext::new())
            .expect("prepared run");
        // Offline monthly equivalents of the 4% and 80% annual speeds.
        let low = 0.003_396_053_198_917_559;
        let high = 0.125_514_727_778_832_1;
        let paths = 4_000;
        let mut first_month_high = 0_usize;
        let mut high_months = 0_usize;
        let mut high_to_high = 0_usize;
        for path_index in 0..paths {
            let mut prepayment = pricer
                .prepayment_path(&prepared, (path_index, false))
                .unwrap();
            let mut previous_high = false;
            for month in 1..=12 {
                let smm = pricer
                    .monthly_shock(&prepared, month, 0.0, &mut prepayment)
                    .expect("valid monthly shock")
                    .smm;
                let current_high = (smm - high).abs() < 1e-14;
                assert!(
                    current_high || (smm - low).abs() < 1e-14,
                    "path {path_index}, month {month}: {smm} is neither regime speed"
                );
                if month == 1 {
                    first_month_high += usize::from(current_high);
                } else if previous_high {
                    high_months += 1;
                    high_to_high += usize::from(current_high);
                }
                previous_high = current_high;
            }
        }
        let up_frequency = first_month_high as f64 / paths as f64;
        assert!(
            (up_frequency - 0.10).abs() < 0.019,
            "low-to-high frequency {up_frequency}"
        );
        assert!(high_months >= 10_000, "{high_months} high months");
        let stay_frequency = high_to_high as f64 / high_months as f64;
        assert!(
            (stay_frequency - 0.80).abs() < 0.016,
            "high-to-high frequency {stay_frequency} over {high_months} months"
        );
    }

    #[test]
    fn regime_switching_paths_preserve_monthly_markov_transitions() {
        let deal = clo_deal(24, 4_166_666.666_666_666_5);
        let mut cfg = copula_config(0.06, 0.20, 24, PoolGranularity::PerName, 16);
        cfg.tree_config.seasoning_months = 0;
        cfg.tree_config.prepay_spec = StochasticPrepaySpec::RegimeSwitching {
            initialization: finstack_quant_models::credit::pool::RegimeInitialization::AgeOnly,
            low_cpr: 0.04,
            high_cpr: 0.80,
            transition_up: 0.10,
            transition_down: 0.20,
            log_loading: 0.0,
        };
        let pricer = StochasticPricer::new(cfg);
        let prepared = pricer
            .prepare_run(&deal, &MarketContext::new())
            .expect("prepared run");
        // Offline monthly equivalents of the 4% and 80% annual speeds.
        let low = 0.003_396_053_198_917_559;
        let high = 0.125_514_727_778_832_1;
        // Random123 Philox4x32-10, seed 42, PREPAYRG substreams. The first
        // address is reserved for initialization. The following twelve draws
        // include transitions in both directions and a high-regime run.
        for (path_index, months) in [
            (0, [low; 12]),
            (
                6,
                [high, low, low, low, low, low, low, low, low, low, low, low],
            ),
            (
                8,
                [
                    low, low, low, low, low, low, low, high, high, high, high, high,
                ],
            ),
            (
                9,
                [
                    high, high, low, high, high, low, low, low, low, low, low, high,
                ],
            ),
            (
                12,
                [
                    low, low, high, high, low, low, low, high, low, low, low, low,
                ],
            ),
        ] {
            let mut prepayment = pricer
                .prepayment_path(&prepared, (path_index, false))
                .unwrap();
            for (month, expected) in (1..=12).zip(months) {
                let smm = pricer
                    .monthly_shock(&prepared, month, 0.0, &mut prepayment)
                    .expect("monthly shock")
                    .smm;
                assert!(
                    (smm - expected).abs() < 1e-14,
                    "path {path_index}, month {month}: {smm}"
                );
            }
        }

        let first = pricer.prepayment_path(&prepared, (8, true)).unwrap();
        let repeated = pricer.prepayment_path(&prepared, (8, true)).unwrap();
        let paired = pricer.prepayment_path(&prepared, (9, true)).unwrap();
        for (month, (raw, mirrored)) in (1..).zip([
            (0.414_147_182_961_227_2, 0.585_852_817_038_772_8),
            (0.976_607_652_220_579_2, 0.023_392_347_779_420_786),
            (0.195_876_656_540_657_9, 0.804_123_343_459_342_1),
            (0.859_506_934_421_591_7, 0.140_493_065_578_408_35),
            (0.521_809_736_902_214, 0.478_190_263_097_786),
            (0.398_983_152_733_474_96, 0.601_016_847_266_525),
            (0.671_327_538_149_050_3, 0.328_672_461_850_949_67),
            (0.553_418_504_232_799_4, 0.446_581_495_767_200_63),
            (0.583_438_081_165_334_9, 0.416_561_918_834_665_1),
            (0.138_012_720_133_270_93, 0.861_987_279_866_729_1),
            (0.732_461_011_073_816_4, 0.267_538_988_926_183_55),
            (0.991_720_232_009_066_4, 0.008_279_767_990_933_551),
        ]) {
            assert_eq!(first.uniform_at(month).unwrap(), raw);
            assert_eq!(repeated.uniform_at(month).unwrap(), raw);
            assert_eq!(paired.uniform_at(month).unwrap(), mirrored);
        }
    }

    #[test]
    fn seasoned_regime_and_factor_addresses_preserve_original_months() {
        let deal = clo_deal(24, 4_166_666.666_666_666_5);
        let mut cfg = copula_config(0.06, 0.20, 24, PoolGranularity::PerName, 16);
        cfg.tree_config.seasoning_months = 2;
        cfg.tree_config.prepay_spec = StochasticPrepaySpec::RegimeSwitching {
            initialization: finstack_quant_models::credit::pool::RegimeInitialization::KnownLow,
            low_cpr: 0.04,
            high_cpr: 0.80,
            transition_up: 0.2,
            transition_down: 0.1,
            log_loading: 0.0,
        };
        let pricer = StochasticPricer::new(cfg);
        let prepared = pricer.prepare_run(&deal, &MarketContext::new()).unwrap();
        // Random123 Philox4x32-10, seed 42, path pair 4. The original
        // month 3 PREPAYRG uniform is 0.1958766565406579. Its complement
        // leaves the paired path Low. Speeds are Decimal twelfth-root complements.
        for (path, expected) in [(8, 0.12551472777883216), (9, 0.0033960531989175877)] {
            let mut state = pricer.prepayment_path(&prepared, (path, true)).unwrap();
            let shock = pricer
                .aggregate_monthly_shocks(&prepared, 0, &[0.0], &mut state)
                .unwrap();
            assert!((shock.smm - expected).abs() < 1e-15);
        }
        // Independent pinned normal coordinate 2 of seed 42, stream 0.
        let factors = pricer.monte_carlo_path_factors(&deal, 0, true).unwrap();
        assert!((factors[0] + 0.8536440633116091).abs() < 1e-14);
        let paired = pricer.monte_carlo_path_factors(&deal, 1, true).unwrap();
        assert!((paired[0] - 0.8536440633116091).abs() < 1e-14);
    }

    /// `period_factor_scale` hits its analytic limits at φ = 0 and φ = 1.
    #[test]
    fn period_factor_scale_matches_its_analytic_limits() {
        let m = 6usize;
        // phi = 0 (independent months): Var(sum) = M, so s = sqrt(M).
        let independent = StochasticPricer::period_factor_scale(m, 0.0);
        assert!(
            (independent - 2.449_489_742_783_178).abs() < 1e-12,
            "at phi=0 the divisor must be sqrt(6), got {independent}"
        );
        // phi = 1 (fully persistent): Var(sum) = M^2, so s = M and Z_period = Z_1.
        let persistent = StochasticPricer::period_factor_scale(m, 1.0);
        assert!(
            (persistent - m as f64).abs() < 1e-9,
            "at phi=1 the divisor must be M={m}, got {persistent}"
        );
        // Single-month periods are the identity under either convention.
        assert!((StochasticPricer::period_factor_scale(1, 0.5) - 1.0).abs() < 1e-12);
    }

    /// Item 5 — antithetic per-name pricing must be deterministic and produce
    /// a finite, sensible result. The per-name idiosyncratic substreams are
    /// now paired antithetically (paired paths share a substream; the odd
    /// member negates `εᵢ`), so repeated runs must stay bit-identical.
    #[test]
    fn antithetic_per_name_pricing_is_deterministic() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(60, 1_666_666.666_666_666_7);

        let run = || {
            StochasticPricer::new(antithetic_copula_config(
                0.05,
                0.30,
                36,
                PoolGranularity::PerName,
                200, // 200 estimators ⇒ 400 simulated antithetic paths
            ))
            .price(&deal, &market)
            .expect("antithetic per-name pricing")
        };
        let a = run();
        let b = run();

        assert!(a.npv.amount().is_finite(), "antithetic NPV must be finite");
        assert_eq!(
            a.npv.amount(),
            b.npv.amount(),
            "repeated antithetic per-name MC runs must be bit-identical"
        );
        for id in ["SR", "MEZZ", "EQ"] {
            assert_eq!(
                tranche_pv(&a, id),
                tranche_pv(&b, id),
                "{id}: repeated antithetic per-name runs must produce \
                 bit-identical tranche PV"
            );
        }
        // The reported MC confidence interval must be a valid interval.
        let (lo, hi) = a.pv_confidence_interval;
        assert!(
            lo.is_finite() && hi.is_finite() && lo <= hi,
            "antithetic CI must be a valid finite interval: ({lo}, {hi})"
        );
    }

    /// Concentrated pools must carry strictly more loss dispersion than
    /// granular pools under per-name simulation: with fewer names, the same
    /// correlation, name-level lumpiness fattens the loss tail.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn concentration_increases_loss_dispersion() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");

        let granular = StochasticPricer::new(copula_config(
            0.05,
            0.20,
            36,
            PoolGranularity::PerName,
            3_000,
        ))
        .price(&clo_deal(600, 166_666.666_666_666_66), &market)
        .expect("granular per-name pricing");
        let concentrated = StochasticPricer::new(copula_config(
            0.05,
            0.20,
            36,
            PoolGranularity::PerName,
            3_000,
        ))
        .price(&clo_deal(40, 2_500_000.0), &market)
        .expect("concentrated per-name pricing");

        assert!(
            concentrated.unexpected_loss.amount() > granular.unexpected_loss.amount(),
            "concentrated pool (40 names) loss dispersion {:.0} must exceed \
             granular pool (600 names) dispersion {:.0}",
            concentrated.unexpected_loss.amount(),
            granular.unexpected_loss.amount()
        );
    }

    #[test]
    fn factor_correlated_curves_fail_before_simulation_or_at_the_invalid_month() {
        use finstack_quant_cashflows::builder::PrepaymentModelSpec;

        let deal = clo_deal(10, 10_000_000.0);
        let market = MarketContext::new();
        let scenario = |curve, cpr| {
            let spec = StochasticDefaultSpec::factor_correlated(curve, 0.08, 0.5);
            let mut config =
                copula_config_with_spec(spec, 12, PoolGranularity::ConditionalFraction, 4);
            config.tree_config.prepay_spec = StochasticPrepaySpec::factor_correlated(
                PrepaymentModelSpec::constant_cpr(cpr).expect("valid CPR"),
                0.08,
            );
            StochasticPricer::new(config)
        };
        assert!(DefaultModelSpec::constant_cdr(-0.1).is_err());
        assert!(PrepaymentModelSpec::constant_cpr(1.1).is_err());
        let pricer = scenario(
            DefaultModelSpec::cumulative_loss(vec![0.0, 60.0], 0.5).expect("valid model"),
            0.0,
        );
        assert!(pricer.prepare_run(&deal, &market).is_err());
        let pricer = scenario(
            DefaultModelSpec::constant_cdr(0.0).expect("valid curve"),
            0.0,
        );
        let prepared = pricer.prepare_run(&deal, &market).unwrap();
        let mut prepayment = pricer.prepayment_path(&prepared, (0, false)).unwrap();
        assert!(
            pricer
                .conditional_smm(&prepared, 0, &[0.0], &mut prepayment)
                .is_err()
        );
        let first = pricer
            .monthly_shock(&prepared, 1, 0.0, &mut prepayment)
            .unwrap();
        assert_eq!((first.smm, first.mdr), (0.0, 0.0));
    }

    #[test]
    fn zero_loadings_preserve_small_rates_across_a_payment_period() {
        use finstack_quant_cashflows::builder::PrepaymentModelSpec;

        let mut config = copula_config(0.05, 0.3, 12, PoolGranularity::ConditionalFraction, 4);
        let annual = 4.8e-16;
        config.tree_config.prepay_spec = StochasticPrepaySpec::factor_correlated(
            PrepaymentModelSpec::constant_cpr(annual).expect("valid model"),
            0.0,
        );
        config.tree_config.default_spec = StochasticDefaultSpec::factor_correlated(
            DefaultModelSpec::constant_cdr(annual).expect("valid model"),
            0.0,
            0.5,
        );
        let pricer = StochasticPricer::new(config);
        let prepared = pricer
            .prepare_run(&clo_deal(10, 10_000_000.0), &MarketContext::new())
            .expect("prepared run");
        let mut prepayment = pricer.prepayment_path(&prepared, (0, false)).unwrap();
        let shock = pricer
            .aggregate_monthly_shocks(&prepared, 0, &[-2.0, 0.0, 1.5], &mut prepayment)
            .expect("quarterly shock");
        let expected = 4.0e-17; // Monthly equivalent of 4.8e−16 to first order.
        for rate in [shock.smm, shock.mdr] {
            assert!((rate - expected).abs() < 4e-31, "{rate}");
        }
    }

    #[test]
    fn intensity_default_survival_reaches_the_pool_without_a_monthly_cap() {
        let deal = clo_deal(10, 10_000_000.0);
        // Offline monthly conditional defaults under constant intensities.
        for (hazard, monthly_default) in [
            (2.0, 0.153_518_275_109_385_87),
            (12.0, 0.632_120_558_828_557_7),
        ] {
            let mut config = copula_config(0.05, 0.3, 12, PoolGranularity::ConditionalFraction, 4);
            config.tree_config.default_spec =
                StochasticDefaultSpec::lognormal_intensity(hazard, 0.0, 0.0)
                    .expect("valid intensity");
            let pricer = StochasticPricer::new(config);
            let prepared = pricer
                .prepare_run(&deal, &MarketContext::new())
                .expect("prepared run");
            let factors = [0.0; 12];
            let mut prepayment = pricer.prepayment_path(&prepared, (0, false)).unwrap();
            let shock = pricer
                .aggregate_monthly_shocks(&prepared, 0, &factors, &mut prepayment)
                .expect("pool shock");
            assert!((shock.mdr - monthly_default).abs() < 1e-14);
        }
    }

    #[test]
    fn recovery_uses_raw_period_mean_while_default_uses_standardized_factor() {
        let mut config = copula_config(0.05, 0.3, 36, PoolGranularity::PerName, 20);
        config.tree_config.recovery_spec =
            RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.4).expect("spec");
        config.tree_config.factor_mean_reversion = 20.0;
        let pricer = StochasticPricer::new(config);
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(40, 2_500_000.0);
        let prepared = pricer.prepare_run(&deal, &market).expect("prepared");
        let factors = [-1.0, 0.0, 0.4];
        let mut prepayment = pricer.prepayment_path(&prepared, (0, false)).unwrap();
        let shock = pricer
            .aggregate_monthly_shocks(&prepared, 0, &factors, &mut prepayment)
            .expect("shock");
        let mean = -0.2;
        assert!((shock.recovery_factor - mean).abs() < 1e-15);
        assert_eq!(
            shock.recovery_rate,
            prepared
                .recovery_model
                .conditional_recovery(shock.recovery_factor)
                .expect("mean")
        );
        assert!((pricer.period_systematic_z(&prepared, &factors) - mean).abs() > 0.1);
    }

    #[test]
    fn stochastic_recovery_is_repeatable_and_serial_parallel_identical() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(80, 1_250_000.0);
        for mut config in [
            copula_config(0.05, 0.3, 36, PoolGranularity::PerName, 128),
            student_t_copula_config(0.05, 0.3, 6.0, 36, PoolGranularity::PerName, 128),
        ] {
            config.tree_config.recovery_spec =
                RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.4).expect("spec");
            let pricer = StochasticPricer::new(config);
            let run = |threads| {
                rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .build()
                    .expect("pool")
                    .install(|| {
                        serde_json::to_value(pricer.price(&deal, &market).expect("price"))
                            .expect("result")
                    })
            };
            assert_eq!(run(1), run(4));
            assert_eq!(run(4), run(4));
        }
    }

    #[test]
    #[ignore = "slow: stochastic recovery finite-pool/LHP convergence"]
    fn stochastic_recovery_large_pool_converges_to_lhp() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(600, 166_666.666_666_666_66);
        for student_t in [false, true] {
            let run = |granularity| {
                let mut config = if student_t {
                    student_t_copula_config(0.05, 0.3, 6.0, 36, granularity, 2_000)
                } else {
                    copula_config(0.05, 0.3, 36, granularity, 2_000)
                };
                config.tree_config.recovery_spec =
                    RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.4).expect("spec");
                StochasticPricer::new(config)
                    .price(&deal, &market)
                    .expect("price")
            };
            let finite = run(PoolGranularity::PerName);
            let lhp = run(PoolGranularity::ConditionalFraction);
            let expected = lhp.expected_loss.amount();
            assert!(
                (finite.expected_loss.amount() - expected).abs()
                    < (0.05 * expected.abs()).max(250_000.0)
            );
            for id in ["SR", "MEZZ", "EQ"] {
                let reference = tranche_pv(&lhp, id);
                assert!(
                    (tranche_pv(&finite, id) - reference).abs()
                        < (0.015 * reference.abs()).max(250_000.0)
                );
            }
        }
    }

    /// Per-name idiosyncratic recovery dispersion widens deal-loss variance.
    ///
    /// The constant model is calibrated to the stochastic model mean; only
    /// idiosyncratic scatter differs (`ρ_R = 0`). Asset correlation is kept
    /// low (2%) so the systematic factor does not swamp the channel under test.
    #[test]
    fn per_name_recovery_dispersion_widens_loss_distribution() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(40, 2_500_000.0); // concentrated pool — name-level scatter shows

        let mut constant_cfg = copula_config(0.06, 0.02, 36, PoolGranularity::PerName, 4_000);
        // Offline 96-node Gauss–Hermite mean of the logit-normal recovery.
        constant_cfg.tree_config.recovery_spec =
            RecoverySpec::constant(0.422_989_947_718_986_1).expect("fixed recovery");

        let mut dispersed_cfg = copula_config(0.06, 0.02, 36, PoolGranularity::PerName, 4_000);
        // Zero correlation gives a constant conditional mean, with residual
        // obligor variation around that mean.
        dispersed_cfg.tree_config.recovery_spec =
            RecoverySpec::logistic_normal(0.4, 1.25, 0.0).expect("valid dispersed recovery inputs");

        let constant = StochasticPricer::new(constant_cfg)
            .price(&deal, &market)
            .expect("constant-recovery per-name pricing");
        let dispersed = StochasticPricer::new(dispersed_cfg)
            .price(&deal, &market)
            .expect("dispersed-recovery per-name pricing");

        assert!(
            dispersed.unexpected_loss.amount() > constant.unexpected_loss.amount(),
            "per-name recovery dispersion must widen the loss distribution: \
             dispersed UL {:.0} should exceed constant-recovery UL {:.0}",
            dispersed.unexpected_loss.amount(),
            constant.unexpected_loss.amount(),
        );
    }

    /// Student-t per-name pricing converges to LHP for a large granular pool.
    ///
    /// LHP must condition on the Student-t factor `M = Z/√W`, not the Gaussian `Z`.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn student_t_large_granular_pool_per_name_converges_to_lhp() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(600, 166_666.666_666_666_66);

        let per_name = StochasticPricer::new(student_t_copula_config(
            0.05,
            0.30,
            6.0,
            36,
            PoolGranularity::PerName,
            2_000,
        ))
        .price(&deal, &market)
        .expect("Student-t per-name pricing");
        let lhp = StochasticPricer::new(student_t_copula_config(
            0.05,
            0.30,
            6.0,
            36,
            PoolGranularity::ConditionalFraction,
            2_000,
        ))
        .price(&deal, &market)
        .expect("Student-t LHP pricing");

        let loss_pn = per_name.expected_loss.amount();
        let loss_lhp = lhp.expected_loss.amount();
        let loss_tol = (0.05 * loss_pn.abs()).max(250_000.0);
        assert!(
            (loss_pn - loss_lhp).abs() < loss_tol,
            "Student-t per-name credit loss {loss_pn:.0} should converge to \
             LHP credit loss {loss_lhp:.0} (|diff|={:.0}, tol={loss_tol:.0})",
            (loss_pn - loss_lhp).abs()
        );

        for id in ["SR", "MEZZ", "EQ"] {
            let pn = tranche_pv(&per_name, id);
            let lh = tranche_pv(&lhp, id);
            let tol = (0.015 * lh.abs()).max(250_000.0);
            assert!(
                (pn - lh).abs() < tol,
                "{id}: Student-t per-name PV {pn:.0} should converge to LHP \
                 PV {lh:.0} (|diff|={:.0}, tol={tol:.0})",
                (pn - lh).abs()
            );
        }
    }

    /// Student-t copula default tail dependence: at a fixed correlation, a
    /// concentrated pool priced per-name with a Student-t copula must carry
    /// strictly more loss dispersion than a granular one — the per-name
    /// engine must work end-to-end for the Student-t copula, not just
    /// Gaussian.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn student_t_concentration_increases_loss_dispersion() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");

        let granular = StochasticPricer::new(student_t_copula_config(
            0.05,
            0.25,
            6.0,
            36,
            PoolGranularity::PerName,
            3_000,
        ))
        .price(&clo_deal(600, 166_666.666_666_666_66), &market)
        .expect("Student-t granular per-name pricing");
        let concentrated = StochasticPricer::new(student_t_copula_config(
            0.05,
            0.25,
            6.0,
            36,
            PoolGranularity::PerName,
            3_000,
        ))
        .price(&clo_deal(40, 2_500_000.0), &market)
        .expect("Student-t concentrated per-name pricing");

        assert!(
            concentrated.unexpected_loss.amount() > granular.unexpected_loss.amount(),
            "Student-t concentrated pool (40 names) loss dispersion {:.0} \
             must exceed granular pool (600 names) dispersion {:.0}",
            concentrated.unexpected_loss.amount(),
            granular.unexpected_loss.amount()
        );
    }

    /// Student-t per-name pricing must be deterministic and bit-identical
    /// between repeated runs — the shared mixing `W` is drawn from a seeded
    /// per-path stream.
    #[test]
    fn student_t_per_name_pricing_is_deterministic() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(80, 1_250_000.0);

        let run = || {
            StochasticPricer::new(student_t_copula_config(
                0.04,
                0.25,
                6.0,
                36,
                PoolGranularity::PerName,
                500,
            ))
            .price(&deal, &market)
            .expect("Student-t per-name pricing")
        };
        let a = run();
        let b = run();

        assert_eq!(
            a.npv.amount(),
            b.npv.amount(),
            "repeated Student-t per-name MC runs must be bit-identical"
        );
        for id in ["SR", "MEZZ", "EQ"] {
            assert_eq!(
                tranche_pv(&a, id),
                tranche_pv(&b, id),
                "{id}: repeated Student-t per-name runs must produce \
                 bit-identical tranche PV"
            );
        }
    }

    /// Student-t LHP pricing must be deterministic: the LHP fast-path now
    /// draws a shared mixing `W` per period from the seeded per-path stream,
    /// so repeated runs must stay bit-identical.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn student_t_lhp_pricing_is_deterministic() {
        let market = MarketContext::new()
            .insert((*discount_curve()).clone())
            .expect("insert market curve");
        let deal = clo_deal(600, 166_666.666_666_666_66);

        let run = || {
            StochasticPricer::new(student_t_copula_config(
                0.04,
                0.25,
                6.0,
                36,
                PoolGranularity::ConditionalFraction,
                500,
            ))
            .price(&deal, &market)
            .expect("Student-t LHP pricing")
        };
        let a = run();
        let b = run();

        assert_eq!(
            a.npv.amount(),
            b.npv.amount(),
            "repeated Student-t LHP MC runs must be bit-identical"
        );
    }
}
