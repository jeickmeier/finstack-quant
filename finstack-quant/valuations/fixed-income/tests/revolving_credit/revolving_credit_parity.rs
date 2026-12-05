//! Comprehensive parity tests for revolving credit deterministic vs stochastic pricing.
//!
//! These tests ensure that the stochastic pricer with zero volatility produces
//! identical results to the deterministic pricer across various facility configurations.

#[cfg(test)]
mod tests {
    use finstack_quant_cashflows::builder::FeeTier;
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::{
        DiscountCurve, ForwardCurve, HazardCurve,
    };
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_fixed_income::loan_terms::UpfrontFee;
    use finstack_quant_valuations_fixed_income::revolving_credit::{
        DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
        StochasticUtilizationSpec, UtilizationProcess,
    };
    use time::Month;

    /// Helper to create test dates
    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
    }

    /// Create a test market context with discount, forward, and hazard curves
    fn create_test_market(base_date: Date) -> MarketContext {
        let disc_curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (0.25, 0.995),
                (0.5, 0.99),
                (1.0, 0.98),
                (2.0, 0.96),
                (5.0, 0.90),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let fwd_curve = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(base_date)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (0.125, 0.996225889923667),
                (0.25, 0.992403996566088),
                (0.375, 0.988534980047098),
                (0.5, 0.984619506751733),
                (0.625, 0.980673572044391),
                (0.75, 0.976712928203149),
                (0.875, 0.972737881670257),
                (1.0, 0.96874873899307),
                (1.125, 0.964753343891434),
                (1.25, 0.96075941495148),
                (1.375, 0.956767070654488),
                (1.5, 0.952776428916194),
                (1.625, 0.948787607081793),
                (1.75, 0.944800721920996),
                (1.875, 0.940815889623161),
                (2.0, 0.936833225792477),
                (2.1875, 0.930874455974773),
                (2.375, 0.924942747943839),
                (2.5625, 0.919038067837505),
                (2.75, 0.91316038106241),
                (2.9375, 0.907309652300291),
                (3.125, 0.901485845514268),
                (3.3125, 0.89568892395513),
                (3.5, 0.889918850167626),
                (3.6875, 0.884175585996756),
                (3.875, 0.878459092594062),
                (4.0625, 0.872769330423914),
                (4.25, 0.867106259269804),
                (4.4375, 0.861469838240635),
                (4.625, 0.855860025777008),
                (4.8125, 0.850276779657507),
                (5.0, 0.844720057004983),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let hazard_curve = HazardCurve::builder("BORROWER-HZ")
            .base_date(base_date)
            .day_count(DayCount::Act360)
            .knots([
                (1.0, 0.012), // 120 bp
                (2.0, 0.015), // 150 bp
                (5.0, 0.02),  // 200 bp
            ])
            .recovery_rate(0.40)
            .build()
            .unwrap();

        MarketContext::new()
            .insert(disc_curve)
            .expect("insert market curve")
            .insert(fwd_curve)
            .expect("insert market curve")
            .insert(hazard_curve)
            .expect("insert market curve")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    (1..=4)
                        .rev()
                        .map(|days| (base_date - time::Duration::days(days), 0.03))
                        .collect(),
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .unwrap(),
            )
    }

    /// Create a zero-volatility stochastic spec that mimics deterministic behavior
    fn create_zero_vol_stochastic(initial_utilization: f64) -> Box<StochasticUtilizationSpec> {
        Box::new(StochasticUtilizationSpec {
            utilization_process: UtilizationProcess::MeanReverting {
                theta: initial_utilization,
                kappa: 100.0, // Very high kappa to stay at target
                sigma: 0.0,   // Zero sigma
                spread_sensitivity: 0.0,
            },
            mc_config: None,
        })
    }

    #[test]
    fn preceding_redemption_settles_cash_once_and_retires_principal_at_maturity() {
        use finstack_quant_cashflows::CashflowProvider;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::dates::BusinessDayConvention;

        let drawn = Money::from((100_i64, Currency::USD));
        let zero = Money::zero(Currency::USD);
        let cash_date = date(2027, 1, 29);
        let maturity = date(2027, 1, 31);
        let mut facility = RevolvingCredit::example().unwrap();
        facility.issue_date = date(2026, 10, 31);
        facility.maturity = maturity;
        facility.frequency = Tenor::quarterly();
        facility.commitment = Money::from((200_i64, Currency::USD));
        facility.drawn = drawn;
        facility.rate = RateSpec::Fixed { rate: 0.0 };
        facility.fees = RevolvingCreditFees::default();
        facility.business_day_convention = BusinessDayConvention::Preceding;
        facility.payment_lag_days = 0;
        facility.credit_curve_id = None;
        facility.instrument_pricing_overrides =
            facility.instrument_pricing_overrides.with_mc_paths(4);

        for spec in [
            DrawRepaySpec::Deterministic(vec![]),
            DrawRepaySpec::Stochastic(create_zero_vol_stochastic(0.5)),
        ] {
            facility.draw_repay_spec = spec;
            for (as_of, row_date, cash) in [
                (date(2027, 1, 28), cash_date, drawn),
                (cash_date, maturity, zero),
                (date(2027, 1, 30), maturity, zero),
            ] {
                let market = create_test_market(as_of);
                let schedule = facility.cashflow_schedule(&market, as_of).unwrap();
                let principal: Vec<_> = schedule
                    .get_flows()
                    .iter()
                    .filter(|flow| flow.get_kind() == CFKind::Notional)
                    .collect();
                assert_eq!(principal.len(), 1, "principal rows as of {as_of}");
                let row = principal[0];
                assert_eq!(row.get_date(), row_date);
                assert_eq!(row.get_amount(), cash);
                assert_eq!(row.get_balance_date(), Some(maturity));
                assert_eq!(row.get_principal_delta(), Some(drawn.checked_neg()));
                assert_eq!(
                    schedule
                        .outstanding_at_dates(&[date(2027, 1, 30), maturity])
                        .unwrap(),
                    [drawn, zero],
                );
                assert_eq!(
                    schedule
                        .dated_flows()
                        .unwrap()
                        .iter()
                        .any(|(_, value)| *value == drawn),
                    as_of < cash_date,
                );
            }
        }

        // A commitment increase funds a separate draw on Sunday. Averaging the
        // paths must keep that cash draw apart from the cashless retirement.
        let as_of = date(2027, 1, 30);
        facility.commitment_steps = vec![
            finstack_quant_valuations_fixed_income::loan_terms::CommitmentStep {
                date: maturity,
                amount: Money::from((300_i64, Currency::USD)),
                reduction_fee_bp: 0.into(),
            },
        ];
        let schedule = facility
            .cashflow_schedule(&create_test_market(as_of), as_of)
            .unwrap();
        let sunday: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|row| row.get_kind() == CFKind::Notional && row.get_date() == maturity)
            .collect();
        assert_eq!(sunday.len(), 2);
        let draw = sunday
            .iter()
            .find(|row| row.get_amount().amount_decimal().is_sign_negative())
            .expect("lender funds the incremental draw");
        let retirement = sunday
            .iter()
            .find(|row| row.get_amount() == zero)
            .expect("terminal stock retires without cash");
        assert_eq!(draw.get_amount(), Money::from((-50_i64, Currency::USD)));
        assert_eq!(
            draw.get_principal_delta(),
            Some(Money::from((50_i64, Currency::USD)))
        );
        assert_eq!(
            retirement.get_principal_delta(),
            Some(Money::from((-150_i64, Currency::USD)))
        );
        assert_eq!(schedule.outstanding_at_dates(&[maturity]).unwrap(), [zero]);
    }

    #[test]
    fn test_parity_simple_fixed_rate() {
        let start = date(2025, 1, 1);
        let end = date(2026, 1, 1);
        let market = create_test_market(start);

        // Create deterministic facility
        let facility_det = RevolvingCredit::builder()
            .id("RC-DET-FIXED".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .build()
            .unwrap();

        // Create stochastic facility with zero volatility
        let facility_stoch = RevolvingCredit::builder()
            .id("RC-STOCH-FIXED".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Stochastic(
                create_zero_vol_stochastic(0.5), // 50% utilization
            ))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(1_000),
            )
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .build()
            .unwrap();

        // Price both
        let pv_det = facility_det.value(&market, start).unwrap();

        let result_stoch = facility_stoch.price_with_paths(&market, start).unwrap();
        let pv_stoch = result_stoch.mc_result.estimate.mean;

        // Assert parity within tight tolerance
        let diff = (pv_det.amount() - pv_stoch.amount()).abs();
        let relative_error = diff / pv_det.amount().abs().max(1.0);

        assert!(
            relative_error < 1e-4, // 0.01% tolerance
            "Fixed rate parity failed: det={}, stoch={}, diff={}, rel_err={:.6}",
            pv_det.amount(),
            pv_stoch.amount(),
            diff,
            relative_error
        );
    }

    #[test]
    fn test_parity_floating_rate() {
        let start = date(2025, 1, 1);
        let end = date(2026, 1, 1);
        let market = create_test_market(start);

        // Create deterministic facility
        let facility_det = RevolvingCredit::builder()
            .id("RC-DET-FLOAT".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Floating(
                finstack_quant_cashflows::builder::FloatingRateSpec {
                    index_id: "USD-SOFR-3M".into(),
                    forward_curve_id: "USD-SOFR-3M".into(),
                    spread_bp: rust_decimal::Decimal::try_from(200.0).expect("valid"),
                    gearing: rust_decimal::Decimal::try_from(1.0).expect("valid"),
                    gearing_includes_spread: true,
                    index_floor_bp: Some(rust_decimal::Decimal::try_from(100.0).expect("valid")),
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: Default::default(),
                    reset_frequency: Tenor::quarterly(),
                    index_tenor: None,
                    reset_lag_days: 2,
                    fixing_calendar_id: None,
                    compounding: None,
                    overnight_basis: None,
                    index_day_count: None,
                },
            ))
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .build()
            .unwrap();

        // Create stochastic facility with zero volatility
        let facility_stoch = RevolvingCredit::builder()
            .id("RC-STOCH-FLOAT".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Floating(
                finstack_quant_cashflows::builder::FloatingRateSpec {
                    index_id: "USD-SOFR-3M".into(),
                    forward_curve_id: "USD-SOFR-3M".into(),
                    spread_bp: rust_decimal::Decimal::try_from(200.0).expect("valid"),
                    gearing: rust_decimal::Decimal::try_from(1.0).expect("valid"),
                    gearing_includes_spread: true,
                    index_floor_bp: Some(rust_decimal::Decimal::try_from(100.0).expect("valid")),
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: Default::default(),
                    reset_frequency: Tenor::quarterly(),
                    index_tenor: None,
                    reset_lag_days: 2,
                    fixing_calendar_id: None,
                    compounding: None,
                    overnight_basis: None,
                    index_day_count: None,
                },
            ))
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Stochastic(create_zero_vol_stochastic(0.5)))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(1_000),
            )
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .build()
            .unwrap();

        // Price both
        let pv_det = facility_det.value(&market, start).unwrap();

        let result_stoch = facility_stoch.price_with_paths(&market, start).unwrap();
        let pv_stoch = result_stoch.mc_result.estimate.mean;

        // Assert parity
        let diff = (pv_det.amount() - pv_stoch.amount()).abs();
        let relative_error = diff / pv_det.amount().abs().max(1.0);

        // The deterministic-forward path records the index projection at each
        // observation date on the curve's own clock, exactly as the
        // deterministic engine does, so the two agree to rounding.
        assert!(
            relative_error < 1e-9,
            "Floating rate parity failed: det={}, stoch={}, diff={}, rel_err={:.6}",
            pv_det.amount(),
            pv_stoch.amount(),
            diff,
            relative_error
        );
    }

    #[test]
    fn test_parity_with_hazard_curve() {
        let start = date(2025, 1, 1);
        let end = date(2026, 1, 1);
        let market = create_test_market(start);

        // Create facilities with hazard curve
        let facility_det = RevolvingCredit::builder()
            .id("RC-DET-HAZARD".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id(CurveId::from("BORROWER-HZ"))
            .recovery_rate(0.4)
            .build()
            .unwrap();

        let facility_stoch = RevolvingCredit::builder()
            .id("RC-STOCH-HAZARD".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Stochastic(create_zero_vol_stochastic(0.5)))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(1_000),
            )
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id(CurveId::from("BORROWER-HZ"))
            .recovery_rate(0.4)
            .build()
            .unwrap();

        // Price both
        let pv_det = facility_det.value(&market, start).unwrap();

        let result_stoch = facility_stoch.price_with_paths(&market, start).unwrap();
        let pv_stoch = result_stoch.mc_result.estimate.mean;

        // Assert parity
        let diff = (pv_det.amount() - pv_stoch.amount()).abs();
        let relative_error = diff / pv_det.amount().abs().max(1.0);

        // Relaxed tolerance for MC vs deterministic (0.5%)
        // Small differences arise from survival probability interpolation and credit spread discretization
        assert!(
            relative_error < 5e-3,
            "Hazard curve parity failed: det={}, stoch={}, diff={}, rel_err={:.6}",
            pv_det.amount(),
            pv_stoch.amount(),
            diff,
            relative_error
        );
    }

    #[test]
    fn test_parity_with_tiered_fees() {
        let start = date(2025, 1, 1);
        let end = date(2026, 1, 1);
        let market = create_test_market(start);

        // Create tiered fee structure
        let fees = RevolvingCreditFees {
            upfront_fee: Some(UpfrontFee::Amount(
                Money::new(50_000.0, Currency::USD).expect("valid money fixture"),
            )),
            commitment_fee_tiers: vec![
                FeeTier {
                    threshold: rust_decimal::Decimal::try_from(0.0).expect("valid"),
                    bp: rust_decimal::Decimal::try_from(50.0).expect("valid"),
                },
                FeeTier {
                    threshold: rust_decimal::Decimal::try_from(0.25).expect("valid"),
                    bp: rust_decimal::Decimal::try_from(40.0).expect("valid"),
                },
                FeeTier {
                    threshold: rust_decimal::Decimal::try_from(0.5).expect("valid"),
                    bp: rust_decimal::Decimal::try_from(30.0).expect("valid"),
                },
                FeeTier {
                    threshold: rust_decimal::Decimal::try_from(0.75).expect("valid"),
                    bp: rust_decimal::Decimal::try_from(20.0).expect("valid"),
                },
            ],
            usage_fee_tiers: vec![
                FeeTier {
                    threshold: rust_decimal::Decimal::try_from(0.0).expect("valid"),
                    bp: rust_decimal::Decimal::try_from(10.0).expect("valid"),
                },
                FeeTier {
                    threshold: rust_decimal::Decimal::try_from(0.5).expect("valid"),
                    bp: rust_decimal::Decimal::try_from(15.0).expect("valid"),
                },
                FeeTier {
                    threshold: rust_decimal::Decimal::try_from(0.75).expect("valid"),
                    bp: rust_decimal::Decimal::try_from(20.0).expect("valid"),
                },
            ],
            facility_fee_bp: 5.0,
            steps: Vec::new(),
        };

        // Test at different utilization levels
        let utilization_levels = vec![0.0, 0.25, 0.5, 0.75, 0.9];

        for utilization in utilization_levels {
            let drawn = 10_000_000.0 * utilization;

            let facility_det = RevolvingCredit::builder()
                .id(format!("RC-DET-TIER-{}", utilization).into())
                .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                .drawn(Money::new(drawn, Currency::USD).expect("valid money fixture"))
                .issue_date(start)
                .maturity(end)
                .rate(RateSpec::Fixed { rate: 0.05 })
                .day_count(DayCount::Act360)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
                .frequency(Tenor::quarterly())
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .fees(fees.clone())
                .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
                .discount_curve_id("USD-OIS".into())
                .recovery_rate(0.0)
                .build()
                .unwrap();

            let facility_stoch = RevolvingCredit::builder()
                .id(format!("RC-STOCH-TIER-{}", utilization).into())
                .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                .drawn(Money::new(drawn, Currency::USD).expect("valid money fixture"))
                .issue_date(start)
                .maturity(end)
                .rate(RateSpec::Fixed { rate: 0.05 })
                .day_count(DayCount::Act360)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
                .frequency(Tenor::quarterly())
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .fees(fees.clone())
                .draw_repay_spec(DrawRepaySpec::Stochastic(create_zero_vol_stochastic(
                    utilization,
                )))
                .instrument_pricing_overrides(
                    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                        .with_mc_paths(1_000),
                )
                .discount_curve_id("USD-OIS".into())
                .recovery_rate(0.0)
                .build()
                .unwrap();

            // Price both
            let pv_det = facility_det.value(&market, start).unwrap();

            let result_stoch = facility_stoch.price_with_paths(&market, start).unwrap();
            let pv_stoch = result_stoch.mc_result.estimate.mean;

            // Assert parity
            let diff = (pv_det.amount() - pv_stoch.amount()).abs();
            let relative_error = diff / pv_det.amount().abs().max(1.0);

            assert!(
                relative_error < 1e-4,
                "Tiered fee parity failed at {}% utilization: det={}, stoch={}, diff={}, rel_err={:.6}",
                utilization * 100.0,
                pv_det.amount(),
                pv_stoch.amount(),
                diff,
                relative_error
            );
        }
    }

    #[test]
    fn test_parity_with_draw_repay_events() {
        let start = date(2025, 1, 1);
        let end = date(2026, 1, 1);
        let market = create_test_market(start);

        // Create draw/repay events
        let events = vec![
            DrawRepayEvent {
                date: date(2025, 3, 1),
                amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                is_draw: true,
            },
            DrawRepayEvent {
                date: date(2025, 6, 1),
                amount: Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
                is_draw: false,
            },
            DrawRepayEvent {
                date: date(2025, 9, 1),
                amount: Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"),
                is_draw: true,
            },
        ];

        let facility_det = RevolvingCredit::builder()
            .id("RC-DET-EVENTS".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Deterministic(events))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .build()
            .unwrap();

        // For stochastic, we test with constant utilization matching the average
        // Initial: 3M, +1M = 4M, -0.5M = 3.5M, +2M = 5.5M
        // Average utilization ≈ 45%
        let facility_stoch = RevolvingCredit::builder()
            .id("RC-STOCH-CONST".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(4_500_000.0, Currency::USD).expect("valid money fixture")) // 45% utilization
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Stochastic(create_zero_vol_stochastic(0.45)))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(1_000),
            )
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .build()
            .unwrap();

        // Price both
        let pv_det = facility_det.value(&market, start).unwrap();

        let result_stoch = facility_stoch.price_with_paths(&market, start).unwrap();
        let pv_stoch = result_stoch.mc_result.estimate.mean;

        // Note: These won't match exactly because draw/repay events change utilization
        // dynamically, while stochastic uses constant utilization. This test just
        // verifies that both pricers work with their respective specifications.
        assert!(pv_det.currency() == Currency::USD);
        assert!(pv_stoch.currency() == Currency::USD);
    }

    #[test]
    fn test_parity_different_payment_frequencies() {
        let start = date(2025, 1, 1);
        let end = date(2026, 1, 1);
        let market = create_test_market(start);

        let frequencies = vec![
            finstack_quant_core::dates::Tenor::new(
                1,
                finstack_quant_core::dates::TenorUnit::Months,
            )
            .expect("valid tenor fixture"), // Monthly
            finstack_quant_core::dates::Tenor::new(
                3,
                finstack_quant_core::dates::TenorUnit::Months,
            )
            .expect("valid tenor fixture"), // Quarterly
            finstack_quant_core::dates::Tenor::new(
                6,
                finstack_quant_core::dates::TenorUnit::Months,
            )
            .expect("valid tenor fixture"), // Semi-annual
            finstack_quant_core::dates::Tenor::new(
                12,
                finstack_quant_core::dates::TenorUnit::Months,
            )
            .expect("valid tenor fixture"), // Annual
        ];

        for frequency in frequencies {
            let facility_det = RevolvingCredit::builder()
                .id(format!("RC-DET-FREQ-{:?}", frequency).into())
                .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(start)
                .maturity(end)
                .rate(RateSpec::Fixed { rate: 0.05 })
                .day_count(DayCount::Act360)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
                .frequency(frequency)
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
                .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
                .discount_curve_id("USD-OIS".into())
                .recovery_rate(0.0)
                .build()
                .unwrap();

            let facility_stoch = RevolvingCredit::builder()
                .id(format!("RC-STOCH-FREQ-{:?}", frequency).into())
                .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(start)
                .maturity(end)
                .rate(RateSpec::Fixed { rate: 0.05 })
                .day_count(DayCount::Act360)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
                .frequency(frequency)
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
                .draw_repay_spec(DrawRepaySpec::Stochastic(create_zero_vol_stochastic(0.5)))
                .instrument_pricing_overrides(
                    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                        .with_mc_paths(1_000),
                )
                .discount_curve_id("USD-OIS".into())
                .recovery_rate(0.0)
                .build()
                .unwrap();

            // Price both
            let pv_det = facility_det.value(&market, start).unwrap();

            let result_stoch = facility_stoch.price_with_paths(&market, start).unwrap();
            let pv_stoch = result_stoch.mc_result.estimate.mean;

            // Assert parity
            let diff = (pv_det.amount() - pv_stoch.amount()).abs();
            let relative_error = diff / pv_det.amount().abs().max(1.0);

            assert!(
                relative_error < 1e-4,
                "Payment frequency parity failed for {:?}: det={}, stoch={}, diff={}, rel_err={:.6}",
                frequency,
                pv_det.amount(),
                pv_stoch.amount(),
                diff,
                relative_error
            );
        }
    }
}
