//! Independent revolver valuation references for fixed utilization, scheduled
//! draws and market-anchored credit. Both production paths receive the same
//! contractual inputs for each fixed-utilization case.
//!
//! USD amounts below were computed offline using 48-digit Decimal arithmetic.
//! Unadjusted ACT/360 cash flows settle on weekends-only modified following
//! dates. The reference uses Hagan–West discount interpolation and log-linear
//! projection factors. A microdollar covers floating-point summation on USD
//! balances up to 10 million when there is no sampling error.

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
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_fixed_income::loan_terms::UpfrontFee;
    use finstack_quant_valuations_fixed_income::revolving_credit::{
        DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditBuilder,
        RevolvingCreditFees, StochasticUtilizationSpec, UtilizationProcess,
    };
    use time::Month;

    /// Helper to create test dates
    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
    }

    /// Create a test market context with discount, forward, and hazard curves
    fn create_test_market(base_date: Date) -> MarketContext {
        market_with_hazard_clock(base_date, DayCount::Act360)
    }

    fn market_with_hazard_clock(base_date: Date, hazard_clock: DayCount) -> MarketContext {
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
            .day_count(hazard_clock)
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
                    vec![(date(2024, 12, 30), 0.03)],
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .unwrap(),
            )
    }

    fn mc_overrides()
    -> finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides
    {
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
            .with_mc_paths(10_000)
            .with_mc_antithetic(false)
            .with_mc_seed_scenario("base")
    }

    // At its long-run level with zero diffusion, utilization stays constant.
    // With `mc_config: None`, credit uses Frozen Hazard if `credit_curve_id`
    // is attached, or No Default otherwise (Record 11 §5).
    fn constant_utilization(theta: f64) -> DrawRepaySpec {
        DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
            utilization_process: UtilizationProcess::MeanReverting {
                theta,
                kappa: 1.0,
                sigma: 0.0,
                spread_sensitivity: 0.0,
            },
            mc_config: None,
        }))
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
        let preceding = |spec: DrawRepaySpec| {
            let mut b = RevolvingCredit::builder()
                .id("RC-PRECEDING".into())
                .commitment(Money::from((200_i64, Currency::USD)))
                .drawn(drawn)
                .issue_date(date(2026, 10, 31))
                .maturity(maturity)
                .frequency(Tenor::quarterly())
                .day_count(DayCount::Act360)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .rate(RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                })
                .fees(RevolvingCreditFees::default())
                .business_day_convention(BusinessDayConvention::Preceding)
                .calendar_id("usny".into())
                .discount_curve_id("USD-OIS".into())
                .recovery_rate(0.0);
            if matches!(spec, DrawRepaySpec::Stochastic(_)) {
                b = b.instrument_pricing_overrides(
                    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                        .with_mc_paths(8)
                        .with_mc_antithetic(false)
                        .with_mc_seed_scenario("base"),
                );
            }
            b.draw_repay_spec(spec)
        };

        for spec in [
            DrawRepaySpec::Deterministic(vec![]),
            constant_utilization(0.5),
        ] {
            let facility = preceding(spec).build().unwrap();
            for (as_of, row_date, cash, has_redemption) in [
                (date(2027, 1, 28), cash_date, drawn, true),
                (cash_date, maturity, zero, false),
                (date(2027, 1, 30), maturity, zero, false),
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
                assert_eq!(
                    row.get_principal_delta(),
                    Some(Money::from((-100_i64, Currency::USD)))
                );
                assert_eq!(
                    schedule
                        .outstanding_at_dates(&[date(2027, 1, 30), maturity])
                        .unwrap(),
                    [drawn, zero],
                );
                assert_eq!(
                    schedule
                        .get_settlements(finstack_quant_core::dates::Date::MIN, true)
                        .unwrap()
                        .iter()
                        .any(|(_, value)| *value == drawn),
                    has_redemption,
                );
            }
        }

        // Record 11 §2 closing phase: a commitment increase on maturity Sunday
        // suppresses discretionary draws, leaves held `drawn = 100` unchanged,
        // and retires that $100 without double-counting cash.
        let as_of = date(2027, 1, 30);
        let facility = preceding(constant_utilization(0.5))
            .commitment_steps(vec![
                finstack_quant_valuations_fixed_income::loan_terms::CommitmentStep {
                    date: maturity,
                    amount: Money::from((300_i64, Currency::USD)),
                    reduction_fee_bp: 0.into(),
                },
            ])
            .build()
            .unwrap();
        let schedule = facility
            .cashflow_schedule(&create_test_market(as_of), as_of)
            .unwrap();
        let sunday: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|row| row.get_kind() == CFKind::Notional && row.get_date() == maturity)
            .collect();
        assert_eq!(sunday.len(), 1);
        let retirement = sunday[0];
        assert_eq!(retirement.get_amount(), zero);
        assert_eq!(
            retirement.get_principal_delta(),
            Some(Money::from((-100_i64, Currency::USD)))
        );
        assert_eq!(schedule.outstanding_at_dates(&[maturity]).unwrap(), [zero]);
    }

    fn facility(id: &str, drawn: i64, spec: DrawRepaySpec) -> RevolvingCreditBuilder {
        let mut b = RevolvingCredit::builder()
            .id(id.into())
            .commitment(Money::from((10_000_000_i64, Currency::USD)))
            .drawn(Money::from((drawn, Currency::USD)))
            .issue_date(date(2025, 1, 1))
            .maturity(date(2026, 1, 1))
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
            .discount_curve_id("USD-OIS".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .recovery_rate(0.0);
        if matches!(spec, DrawRepaySpec::Stochastic(_)) {
            b = b.instrument_pricing_overrides(mc_overrides());
        }
        b.draw_repay_spec(spec)
    }

    fn assert_usd(facility: &RevolvingCredit, market: &MarketContext, expected: f64) {
        let pv = facility.value(market, date(2025, 1, 1)).unwrap();
        assert_eq!(pv.currency(), Currency::USD);
        assert!(
            (pv.amount() - expected).abs() < 1e-6,
            "{} returned {pv:?}, expected USD {expected}",
            facility.id
        );
    }

    #[test]
    fn test_parity_simple_fixed_rate() {
        let market = create_test_market(date(2025, 1, 1));
        for spec in [
            DrawRepaySpec::Deterministic(vec![]),
            constant_utilization(0.5),
        ] {
            let loan = facility("RC-FIXED", 5_000_000, spec)
                .business_day_convention(
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                )
                .build()
                .unwrap();
            assert_usd(&loan, &market, 5_171_394.168_316_815);
        }
        // No credit curve and no spread process. Recovery has no effect
        // because this path does not model default.
        let loan = facility("RC-NO-DEFAULT", 5_000_000, constant_utilization(0.5))
            .recovery_rate(1.0)
            .build()
            .unwrap();
        assert_usd(&loan, &market, 5_171_394.168_316_815);
    }

    #[test]
    fn test_parity_floating_rate() {
        let market = create_test_market(date(2025, 1, 1));
        // First fixing 3%, then three projected quarters, 200 bp over the
        // 100 bp floored index. Add the 25/10/5 bp contractual fees.
        for spec in [
            DrawRepaySpec::Deterministic(vec![]),
            constant_utilization(0.5),
        ] {
            let rate = RateSpec::Floating(finstack_quant_cashflows::builder::FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some("USD-SOFR-3M".into()),
                spread_bp: rust_decimal::Decimal::try_from(200.0).expect("valid"),
                gearing: rust_decimal::Decimal::try_from(1.0).expect("valid"),
                gearing_includes_spread: true,
                index_floor_bp: Some(rust_decimal::Decimal::try_from(100.0).expect("valid")),
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 2,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: None,
            });
            let loan = facility("RC-FLOAT", 5_000_000, spec)
                .rate(rate)
                .build()
                .unwrap();
            assert_usd(&loan, &market, 5_180_100.362_366_015);
        }
    }

    #[test]
    fn deterministic_and_stochastic_credit_use_their_own_survival_models() {
        use finstack_quant_valuations_fixed_income::revolving_credit::{
            CreditSpreadProcessSpec, McConfig,
        };
        let market = create_test_market(date(2025, 1, 1));
        let credit_facility = |id, spec| {
            facility(id, 5_000_000, spec)
                .credit_curve_id("BORROWER-HZ".into())
                .recovery_rate(0.4)
                .build()
                .unwrap()
        };

        // ACT/360 survival at 120 bp for the first 360 days, then 150 bp,
        // with exact Rec 11 §8 open-window default integration.
        let det = credit_facility("RC-DET-HAZARD", DrawRepaySpec::Deterministic(vec![]));
        let det_pv = det.value(&market, date(2025, 1, 1)).unwrap().amount();
        assert!(
            (det_pv - 5_133_913.405_249_307).abs() < 0.05,
            "det_pv={det_pv}"
        );

        // Record 11 §5: `mc_config: None` + `credit_curve_id` runs Frozen Hazard
        // (matching deterministic hazard-curve PV up to the sub-10-cent weekly vs
        // monthly MonotoneConvex/day-360-knot recovery grid refinement).
        let frozen_stoch = credit_facility("RC-STOCH-FROZEN", constant_utilization(0.5));
        let frozen_pv = frozen_stoch
            .value(&market, date(2025, 1, 1))
            .unwrap()
            .amount();
        assert!(
            (frozen_pv - det_pv).abs() < 0.10,
            "Frozen Hazard stochastic PV {frozen_pv} must match deterministic PV {det_pv}"
        );

        // Explicit MarketAnchored CIR rejects mixed ACT/360 hazard clock (Rec 11 §6).
        let market_anchored_spec = DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
            utilization_process: UtilizationProcess::MeanReverting {
                theta: 0.5,
                kappa: 1.0,
                sigma: 0.0,
                spread_sensitivity: 0.0,
            },
            mc_config: Some(McConfig {
                credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                    credit_curve_id: "BORROWER-HZ".into(),
                    kappa: 0.1,
                    implied_vol: 0.30,
                    tenor_years: None,
                },
                interest_rate_process: None,
                correlation_matrix: None,
                util_credit_corr: Some(0.0),
            }),
        }));
        let loan = credit_facility("RC-STOCH-HAZARD", market_anchored_spec);
        assert!(matches!(
            loan.value(&market, date(2025, 1, 1)),
            Err(finstack_quant_core::Error::Validation(reason)) if reason.contains("ACT/365F")
        ));

        // With ACT/365F the entire fit window lies in the 120 bp cell.
        let market = market_with_hazard_clock(date(2025, 1, 1), DayCount::Act365F);
        let pv = loan.value(&market, date(2025, 1, 1)).unwrap();
        assert_eq!(pv.currency(), Currency::USD);
        assert!(
            (pv.amount() - 5_134_551.748_017_881).abs() < 302.0,
            "{pv:?}"
        );
    }

    #[test]
    fn test_parity_with_tiered_fees() {
        let market = create_test_market(date(2025, 1, 1));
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

        // Explicit balances at the commitment and usage tier boundaries.
        // The issue-date upfront fee has already settled.
        for (drawn, utilization, expected) in [
            (0, 0.0, 55_057.148_112_043_23),
            (2_500_000, 0.25, 2_611_974.359_393_700_5),
            (5_000_000, 0.50, 5_176_399.363_599_728),
            (7_500_000, 0.75, 7_748_332.160_730_124),
            (9_000_000, 0.90, 9_292_993.397_593_236),
        ] {
            for spec in [
                DrawRepaySpec::Deterministic(vec![]),
                constant_utilization(utilization),
            ] {
                let loan = facility("RC-TIERS", drawn, spec)
                    .fees(fees.clone())
                    .build()
                    .unwrap();
                assert_usd(&loan, &market, expected);
            }
        }
    }

    #[test]
    fn scheduled_draws_and_constant_utilization_have_distinct_cashflows() {
        let market = create_test_market(date(2025, 1, 1));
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

        // The event schedule discounts each advance or repayment on its
        // own date and splits coupon and fee accruals at all three changes.
        let scheduled = facility(
            "RC-DET-EVENTS",
            3_000_000,
            DrawRepaySpec::Deterministic(events),
        )
        .build()
        .unwrap();
        assert_usd(&scheduled, &market, 3_148_951.422_404_293_4);

        let constant = facility("RC-STOCH-CONST", 4_500_000, constant_utilization(0.45))
            .build()
            .unwrap();
        assert_usd(&constant, &market, 4_657_257.868_654_881);
    }

    #[test]
    fn test_parity_different_payment_frequencies() {
        let market = create_test_market(date(2025, 1, 1));
        for (frequency, expected) in [
            (Tenor::monthly(), 5_171_852.007_333_678),
            (Tenor::quarterly(), 5_171_394.168_316_815),
            (Tenor::semi_annual(), 5_170_693.820_338_673),
            (Tenor::annual(), 5_169_293.302_683_419),
        ] {
            for spec in [
                DrawRepaySpec::Deterministic(vec![]),
                constant_utilization(0.5),
            ] {
                let loan = facility("RC-FREQ", 5_000_000, spec)
                    .frequency(frequency)
                    .build()
                    .unwrap();
                assert_usd(&loan, &market, expected);
            }
        }
    }
}
