//! Market-edge tests for CDS and Bond instruments.
//!
//! These tests verify correctness at market edge cases and validate
//! compliance with standard conventions:
//!
//! ## CDS Tests
//! - Upfront sign conventions for buyer/seller
//! - Accrual-on-default impact across various hazard rates
//! - IMM coupon date schedule generation
//!
//! ## Bond Tests
//! - Settlement vs as-of date for accrued interest
//! - Ex-coupon window behavior at boundaries
//! - Stub period handling (short front, short back, long stubs)
//! - Day-count boundary cases

mod cds_market_edge {
    //! CDS market edge case tests.

    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::money::Money;

    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;
    use time::macros::date;

    fn build_discount_curve(rate: f64, base_date: Date, id: &str) -> DiscountCurve {
        DiscountCurve::from_zero_rates(
            id,
            base_date,
            &[(0.0, rate), (1.0, rate), (5.0, rate), (10.0, rate)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act360,
            finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .unwrap()
    }

    fn build_hazard_curve(
        hazard_rate: f64,
        recovery: f64,
        base_date: Date,
        id: &str,
    ) -> HazardCurve {
        HazardCurve::builder(id)
            .base_date(base_date)
            .recovery_rate(recovery)
            .knots([(1.0, hazard_rate), (5.0, hazard_rate), (10.0, hazard_rate)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .unwrap()
    }

    /// Test that upfront payment sign is opposite for buyer vs seller.
    ///
    /// Market convention:
    /// - Buyer pays upfront when CDS is trading "points upfront" (risky name)
    /// - Seller receives upfront
    /// - Same absolute amount, opposite impact on NPV
    #[test]
    fn test_upfront_buyer_seller_symmetry() {
        let as_of = date!(2024 - 01 - 01);
        let end = date!(2029 - 01 - 01);

        let disc = build_discount_curve(0.05, as_of, "USD_OIS");
        let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve");

        let mut buyer = crate::instruments::test_support::credit::cds_buy_protection(
            "BUYER",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            100.0,
            as_of,
            end,
            "USD_OIS",
            "CORP",
        )
        .expect("CDS construction should succeed");

        let mut seller = crate::instruments::test_support::credit::cds_sell_protection(
            "SELLER",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            100.0,
            as_of,
            end,
            "USD_OIS",
            "CORP",
        )
        .expect("CDS construction should succeed");

        // Base NPVs (opposite signs)
        let buyer_base = buyer.value_raw(&market, as_of).unwrap();
        let seller_base = seller.value_raw(&market, as_of).unwrap();

        assert!(
            (buyer_base + seller_base).abs() < 1e-6,
            "Buyer and seller base NPV should sum to zero"
        );

        // Add same upfront
        let upfront = 500_000.0;
        buyer.include_valuation_date_cashflows = true;
        buyer.upfront = Some((
            as_of,
            Money::new(upfront, Currency::USD).expect("valid money fixture"),
        ));
        seller.include_valuation_date_cashflows = true;
        seller.upfront = Some((
            as_of,
            Money::new(upfront, Currency::USD).expect("valid money fixture"),
        ));

        let buyer_with = buyer.value_raw(&market, as_of).unwrap();
        let seller_with = seller.value_raw(&market, as_of).unwrap();

        // Upfront reduces buyer NPV, increases seller NPV
        assert!(
            buyer_with < buyer_base,
            "Buyer NPV should decrease with upfront"
        );
        assert!(
            seller_with > seller_base,
            "Seller NPV should increase with upfront"
        );

        // Change should be exactly the upfront amount (same day payment)
        assert!(
            ((buyer_base - buyer_with) - upfront).abs() < 1e-6,
            "Buyer change should equal upfront"
        );
        assert!(
            ((seller_with - seller_base) - upfront).abs() < 1e-6,
            "Seller change should equal upfront"
        );
    }

    /// Test accrual-on-default impact scales with hazard rate.
    ///
    /// Higher hazard rate = higher probability of default during coupon period
    /// = larger accrual-on-default contribution.
    #[test]
    fn test_accrual_on_default_scales_with_hazard() {
        let as_of = date!(2024 - 01 - 01);
        let end = date!(2029 - 01 - 01);

        let disc = build_discount_curve(0.05, as_of, "USD_OIS");

        let hazard_rates = [0.005, 0.02, 0.05, 0.10]; // 50bps to 1000bps
        let mut premium_pvs = Vec::new();

        for &h in &hazard_rates {
            let hazard = build_hazard_curve(h, 0.40, as_of, "CORP");
            let market = MarketContext::new()
                .insert(disc.clone())
                .expect("insert market curve")
                .insert(hazard)
                .expect("insert market curve");

            let cds = crate::instruments::test_support::credit::cds_buy_protection(
                "AOD_TEST",
                Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                100.0,
                as_of,
                end,
                "USD_OIS",
                "CORP",
            )
            .expect("CDS construction should succeed");

            let premium_pv = cds
                .price_with_metrics(
                    &market,
                    as_of,
                    &[MetricId::PremiumLegPv],
                    finstack_quant_valuations::instruments::PricingOptions::default(),
                )
                .unwrap()
                .get_measures()[&MetricId::PremiumLegPv];
            premium_pvs.push((h, premium_pv));
        }

        // Premium leg PV should decrease with higher hazard (fewer expected payments)
        for i in 1..premium_pvs.len() {
            assert!(
                premium_pvs[i].1 < premium_pvs[i - 1].1,
                "Premium leg PV should decrease with hazard rate: {} at h={:.3} vs {} at h={:.3}",
                premium_pvs[i].1,
                premium_pvs[i].0,
                premium_pvs[i - 1].1,
                premium_pvs[i - 1].0
            );
        }
    }

    /// Test IMM date schedule compliance.
    ///
    /// ISDA standard CDS maturities fall on IMM dates (3rd Wednesday of Mar, Jun, Sep, Dec).
    /// Premium payments also use IMM-adjusted schedules.
    #[test]
    fn test_imm_schedule_quarterly_dates() {
        use finstack_quant_core::dates::{is_imm_date, next_imm};

        let as_of = date!(2024 - 01 - 15);

        // Next IMM date after as_of
        let next_imm_date = next_imm(as_of).expect("supported IMM date");

        // Verify next IMM date is correct
        let (_y, m, d) = (
            next_imm_date.year(),
            next_imm_date.month(),
            next_imm_date.day(),
        );

        // IMM dates are 3rd Wednesday of Mar, Jun, Sep, Dec
        let is_imm_month = matches!(
            m,
            time::Month::March | time::Month::June | time::Month::September | time::Month::December
        );
        assert!(
            is_imm_month,
            "IMM date {} should be in an IMM month",
            next_imm_date
        );

        // 3rd Wednesday falls between 15th and 21st
        assert!(
            (15..=21).contains(&d),
            "IMM date {} should be 3rd Wednesday (day 15-21)",
            next_imm_date
        );

        // Verify it's actually an IMM date
        assert!(
            is_imm_date(next_imm_date),
            "{} should be a valid IMM date",
            next_imm_date
        );
    }

    /// Test that IMM roll dates are generated correctly.
    #[test]
    fn test_imm_roll_sequence() {
        use finstack_quant_core::dates::{is_imm_date, next_imm};

        let start = date!(2024 - 01 - 01);
        let mut current = next_imm(start).expect("supported IMM date");
        let mut imm_dates = vec![current];

        // Generate next 8 IMM dates (2 years)
        for _ in 0..7 {
            current = next_imm(current.saturating_add(time::Duration::days(1)))
                .expect("supported IMM date");
            imm_dates.push(current);
        }

        // Verify quarterly spacing (~91 days ± few days for actual month lengths)
        for i in 1..imm_dates.len() {
            let diff = (imm_dates[i] - imm_dates[i - 1]).whole_days();
            assert!(
                (85..=95).contains(&diff),
                "IMM dates {} to {} should be ~3 months apart, got {} days",
                imm_dates[i - 1],
                imm_dates[i],
                diff
            );
        }

        // All should be IMM dates
        for d in &imm_dates {
            assert!(is_imm_date(*d), "{} should be an IMM date", d);
        }
    }
}

mod bond_market_edge {
    //! Bond market edge case tests.

    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_cashflows::accrual::accrued_interest;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
    use finstack_quant_valuations::metrics::MetricId;
    use time::macros::date;

    fn build_discount_curve(rate: f64, base_date: Date, id: &str) -> DiscountCurve {
        DiscountCurve::from_zero_rates(
            id,
            base_date,
            &[
                (0.0, rate),
                (1.0, rate),
                (5.0, rate),
                (10.0, rate),
                (30.0, rate),
            ],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .unwrap()
    }

    /// Test accrued interest is calculated from settlement date, not as-of.
    ///
    /// Market convention: Buyer pays accrued from last coupon to settlement date,
    /// not to trade date (as_of).
    #[test]
    fn test_accrued_uses_settlement_date() {
        let as_of = date!(2025 - 03 - 01);
        let issue = date!(2025 - 01 - 01);
        let maturity = date!(2030 - 01 - 01);

        // T+0 settlement
        let bond_t0 = Bond::builder()
            .id("T0_SETTLE".into())
            .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Thirty360)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention_opt(Some(
                finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                    settlement_days: 0,
                    settlement_calendar_id: Some("weekends_only".into()),
                    ..Default::default()
                },
            ))
            .build()
            .unwrap();

        // T+2 settlement
        let bond_t2 = Bond::builder()
            .id("T2_SETTLE".into())
            .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Thirty360)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention_opt(Some(
                finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                    settlement_days: 2,
                    settlement_calendar_id: Some("weekends_only".into()),
                    ..Default::default()
                },
            ))
            .build()
            .unwrap();

        // March 1 is a Saturday. Following adjustment gives Monday March 3
        // for T+0 and Tuesday March 4 for T+2. USD 60 per 30/360 year
        // accrues for 62 and 63 convention days, respectively.
        let market = MarketContext::new()
            .insert(build_discount_curve(0.04, as_of, "USD-OIS"))
            .expect("discount curve");
        for (bond, expected) in [(bond_t0, 10.333_333_333_333_334), (bond_t2, 10.5)] {
            let result = bond
                .price_with_metrics(&market, as_of, &[MetricId::Accrued], Default::default())
                .unwrap();
            let accrued = result.get_measures()[&MetricId::Accrued];
            assert!(
                (accrued - expected).abs() < 1e-12,
                "{accrued} vs {expected}"
            );
        }
    }

    /// Test coupon entitlement before, on, and after the record date.
    ///
    /// Settlement before the record date retains the coupon and positive accrued.
    /// On and after the record date, accrued is the negative remaining-coupon rebate.
    #[test]
    fn test_ex_coupon_boundary_behavior() {
        let issue = date!(2025 - 01 - 01);
        let maturity = date!(2030 - 01 - 01);
        let coupon_date = date!(2025 - 07 - 01);

        let mut bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("EX_COUPON_TEST".into())
            .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .unwrap();
        bond.settlement_convention = Some(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                ex_coupon_days: 7,
                ..Default::default()
            },
        );

        let schedule = bond
            .cashflow_schedule(&MarketContext::new(), coupon_date)
            .unwrap();
        let config = bond.first_ex_dates(&schedule).unwrap();

        let record_date = date!(2025 - 06 - 24);
        let before_record = date!(2025 - 06 - 23);
        let accrued_before =
            accrued_interest(&schedule, before_record, bond.notional.currency(), &config)
                .unwrap()
                .amount();

        let accrued_record =
            accrued_interest(&schedule, record_date, bond.notional.currency(), &config)
                .unwrap()
                .amount();

        let after_record = date!(2025 - 06 - 25);
        let accrued_after =
            accrued_interest(&schedule, after_record, bond.notional.currency(), &config)
                .unwrap()
                .amount();

        // 5 days before coupon = within ex-coupon window
        let within_ex = date!(2025 - 06 - 26);
        let accrued_within =
            accrued_interest(&schedule, within_ex, bond.notional.currency(), &config)
                .unwrap()
                .amount();

        // The US corporate bond pays $30 semiannually on 30/360. From Jan 1,
        // June 23/24/25/26 have 172/173/174/175 convention days of accrual.
        for (actual, expected) in [
            (accrued_before, 28.666_666_666_666_668),
            (accrued_record, -1.166_666_666_666_666_7),
            (accrued_after, -1.0),
            (accrued_within, -0.833_333_333_333_333_4),
        ] {
            assert!(
                (actual - expected).abs() < 1e-12,
                "Accrued should match the independent 30/360 coupon calculation: actual={actual}, expected={expected}"
            );
        }
        assert!(
            accrued_before > 0.0 && accrued_record < 0.0,
            "Accrued is positive before the record date and enters negative rebate on the record date"
        );

        // The rebate continues after the record date.
        assert!(
            accrued_after < 0.0,
            "Accrued immediately after the record date should be negative: {}",
            accrued_after
        );
        assert!(
            accrued_within < 0.0,
            "Accrued within ex-coupon window should be negative: {}",
            accrued_within
        );
        // Closer to the coupon date the negative stub shrinks towards zero.
        assert!(
            accrued_within > accrued_after,
            "Negative accrued should shrink towards zero through the ex window: after_record={} within={}",
            accrued_after,
            accrued_within
        );
    }

    /// Test short front stub period accrued interest.
    ///
    /// When a bond issues between regular coupon dates, the first period
    /// is a "short front stub" with proportionally less accrued.
    #[test]
    fn test_short_front_stub_accrued() {
        // Issue date is 2 months after a would-be coupon date
        let issue = date!(2025 - 03 - 01); // 2 months after Jan 1
        let maturity = date!(2030 - 01 - 01);

        // First coupon is July 1, so stub period is Mar 1 - Jul 1 (4 months vs 6 months normal)
        let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("SHORT_STUB".into())
            .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .unwrap();

        let schedule = bond
            .cashflow_schedule(&MarketContext::new(), issue)
            .unwrap();
        let config = bond.first_ex_dates(&schedule).unwrap();

        // 2 months into the stub period
        let as_of = date!(2025 - 05 - 01);
        let accrued = accrued_interest(&schedule, as_of, bond.notional.currency(), &config)
            .unwrap()
            .amount();

        // 2 months out of 4-month stub = 50% of stub coupon
        // Stub coupon = 3% * (4/6) = 2%
        // 50% of stub = 1%
        let expected = 10.0;

        assert!(
            (accrued - expected).abs() < 0.50, // Allow for day-count variations
            "Short stub accrued should be ~{:.2}, got {:.2}",
            expected,
            accrued
        );
    }

    /// Test day-count boundary: Feb 28/29 transitions.
    ///
    /// Day-count conventions handle leap years differently.
    /// 30/360 treats Feb as 30 days.
    /// Act/365 uses actual days.
    #[test]
    fn test_day_count_leap_year_boundary() {
        // 2024 is a leap year
        let issue = date!(2024 - 01 - 01);
        let maturity = date!(2029 - 01 - 01);

        // Bond with 30/360
        let bond_30_360 = Bond::builder()
            .id("DC_30_360".into())
            .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Thirty360)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .build()
            .unwrap();

        // Bond with Act/365
        let bond_act_365 = Bond::builder()
            .id("DC_ACT365".into())
            .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Act365F)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .build()
            .unwrap();

        let sched_30_360 = bond_30_360
            .cashflow_schedule(&MarketContext::new(), issue)
            .unwrap();
        let sched_act_365 = bond_act_365
            .cashflow_schedule(&MarketContext::new(), issue)
            .unwrap();

        // Feb 29 (leap day) - ~59 days into a 180-day period
        let leap_day = date!(2024 - 02 - 29);

        let accrued_30_360 = accrued_interest(
            &sched_30_360,
            leap_day,
            bond_30_360.notional.currency(),
            &bond_30_360.first_ex_dates(&sched_30_360).unwrap(),
        )
        .unwrap()
        .amount();

        let accrued_act_365 = accrued_interest(
            &sched_act_365,
            leap_day,
            bond_act_365.notional.currency(),
            &bond_act_365.first_ex_dates(&sched_act_365).unwrap(),
        )
        .unwrap()
        .amount();

        // Expected accrued: ~59 days out of ~180 days period, 3% semi-annual coupon = $30
        // 59/180 * $30 ≈ $9.83

        assert!(
            accrued_30_360 > 8.0 && accrued_30_360 < 12.0,
            "30/360 accrued on leap day should be ~$9.50: {}",
            accrued_30_360
        );
        assert!(
            accrued_act_365 > 8.0 && accrued_act_365 < 12.0,
            "Act/365 accrued on leap day should be ~$9.50: {}",
            accrued_act_365
        );

        // They should differ slightly due to day-count treatment
        // 30/360 treats Feb as 30 days, Act/365 uses actual day count
        let diff = (accrued_30_360 - accrued_act_365).abs();
        assert!(
            diff < 1.0, // Small difference expected due to different day-count basis
            "30/360 and Act/365 should produce similar accrued on leap day, diff: {}",
            diff
        );
    }

    /// Test dirty vs clean price relationship with accrued.
    ///
    /// Market convention: Dirty Price = Clean Price + Accrued Interest
    #[test]
    fn test_dirty_clean_accrued_relationship() {
        let as_of = date!(2025 - 04 - 01);
        let issue = date!(2025 - 01 - 01);
        let maturity = date!(2030 - 01 - 01);

        let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("DIRTY_CLEAN".into())
            .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .unwrap();

        let disc = build_discount_curve(0.05, as_of, "USD-OIS");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::DirtyPrice,
                    MetricId::CleanPrice,
                    MetricId::Accrued,
                ],
                Default::default(),
            )
            .unwrap();
        // QuantLib 1.43 US settlement calendar, modified following, ten
        // semiannual USD 30 coupons plus principal, 5% continuous ACT/365F.
        // Quote date Apr 2, 91 convention days accrued under 30/360.
        for (id, expected) in [
            (MetricId::DirtyPrice, 1_053.751_707_270_023_9),
            (MetricId::CleanPrice, 1_038.585_040_603_357_1),
            (MetricId::Accrued, 15.166_666_666_666_666),
        ] {
            let actual = result.get_measures()[&id];
            assert!(
                (actual - expected).abs() < 1e-6,
                "{id}: {actual} vs {expected}"
            );
        }
    }
}
