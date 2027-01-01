#[cfg(test)]
mod cases {
    use super::super::simulate_period::simulate_period;
    use super::super::*;

    use crate::structured_credit::types::{
        CallScope, DealFees, IncentiveFeeSpec, RecipientType, StructuredCredit,
    };
    use finstack_quant_cashflows::aggregation::cash_total;

    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;

    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::money::Money;

    use super::super::conservation::{par_acquired_at_price, recycle_reinvestment_principal};
    use super::super::period_helpers::{
        SimulationPeriod, collateral_asset_rate_for_period, current_collateral_wac,
        project_term_index,
    };

    use super::super::pool_flows::{
        AssetSeasonedRates, PoolFlowRates, RatedPoolFlowRequest, SpecialServicingFees,
        calculate_pool_flows_with_rates,
    };

    use super::super::diagnostics::{CoverageTestBreach, NonWaterfallSource, PeriodDiagnostics};
    use super::super::state::{SimulationState, WRITEDOWN_DE_MINIMIS, step_down_metrics};

    use crate::structured_credit::{AssetPool, DealType, PoolAsset, Tranche, TrancheStructure};
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::fixings::fixing_series_id;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use time::Month;

    #[test]
    fn coupon_accrual_is_independent_of_payment_adjustment() {
        use time::macros::date;
        let mut deal = StructuredCredit::example().expect("example");
        deal.closing_date = date!(2024 - 03 - 30);
        deal.first_payment_date = date!(2024 - 06 - 30);
        deal.maturity = date!(2024 - 06 - 30);
        deal.pool.reinvestment_period = None;
        deal.cleanup_call_decimal = None;
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        for asset in &mut deal.pool.assets {
            asset.maturity = deal.maturity;
        }
        for tranche in &mut deal.tranches.tranches {
            tranche.maturity = deal.maturity;
        }
        let market = MarketContext::new();
        let run = |deal: &StructuredCredit| {
            simulate_with_source(
                deal,
                &market,
                deal.closing_date,
                Some(&mut DeterministicPoolFlowSource),
            )
            .expect("simulation")
        };
        deal.business_day_convention = Some(BusinessDayConvention::Unadjusted);
        let unadjusted = run(&deal);
        deal.business_day_convention = Some(BusinessDayConvention::ModifiedFollowing);
        let adjusted = run(&deal);
        // The 92 contractual ACT/360 days end on Sunday under both rolls.
        for (run, payment) in [
            (unadjusted, date!(2024 - 06 - 30)),
            (adjusted, date!(2024 - 06 - 28)),
        ] {
            let note = &run.tranches["CLONOTES-A"];
            assert_eq!(note.interest_flows.len(), 1);
            assert_eq!(note.interest_flows[0].0, payment);
            assert!((note.total_interest.amount() - 1_533_333.333_333_333_3).abs() < 1e-6);
        }
    }

    #[test]
    fn contractual_maturity_pays_bullet_when_payment_rolls_backward() {
        use time::macros::date;
        let mut deal = StructuredCredit::example().expect("example");
        deal.closing_date = date!(2024 - 03 - 30);
        deal.first_payment_date = date!(2024 - 06 - 30);
        deal.maturity = date!(2024 - 06 - 30);
        deal.pool.reinvestment_period = None;
        deal.cleanup_call_decimal = None;
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        for asset in &mut deal.pool.assets {
            asset.maturity = deal.maturity;
        }
        for tranche in &mut deal.tranches.tranches {
            tranche.maturity = deal.maturity;
        }
        let run = simulate_with_source(
            &deal,
            &MarketContext::new(),
            deal.closing_date,
            Some(&mut DeterministicPoolFlowSource),
        )
        .expect("bullet simulation");
        let note = &run.tranches["CLONOTES-A"];
        assert_eq!(
            note.principal_flows,
            vec![(
                date!(2024 - 06 - 28),
                Money::from((100_000_000_i64, Currency::USD))
            )]
        );
    }

    fn production_trigger_deal(
        consequence: crate::structured_credit::TriggerConsequence,
    ) -> StructuredCredit {
        use crate::structured_credit::CoverageTrigger;
        let mut deal = StructuredCredit::example().expect("example");
        deal.tranches = TrancheStructure::new(vec![
            Tranche::new(
                "A",
                20.0,
                100.0,
                TrancheSeniority::Senior,
                Money::new(80_000_000.0, Currency::USD).expect("senior"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(4, 2),
                },
                deal.maturity,
            )
            .expect("senior"),
            Tranche::new(
                "EQ",
                0.0,
                20.0,
                TrancheSeniority::Equity,
                Money::new(20_000_000.0, Currency::USD).expect("equity"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                deal.maturity,
            )
            .expect("equity"),
        ])
        .expect("structure");
        deal.tranches.tranches[0].oc_trigger = Some(CoverageTrigger {
            cure_level: Some(1.40),
            ..CoverageTrigger::new(1.30, consequence)
        });
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        deal
    }

    #[test]
    fn production_waterfall_reinvestment_preserves_decimal_cash_budget() {
        use crate::structured_credit::{ReinvestmentCriteria, ReinvestmentPeriod};
        let mut deal = StructuredCredit::example().expect("example");
        deal.pool.reinvestment_period = Some(ReinvestmentPeriod {
            end: deal.maturity,
            is_active: true,
            amortizing_tranches: Vec::new(),
            assumptions: Some(crate::structured_credit::ReinvestmentAssumptions {
                spread_bp: 700.0,
                price_pct: 100.0,
                maturity_months: 120,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: DayCount::Act360,
            }),
            criteria: ReinvestmentCriteria::default(),
        });
        let mut state = SimulationState::new(
            &deal.pool,
            &deal.tranches,
            deal.closing_date,
            deal.closing_date,
            0,
        )
        .expect("state");
        let budget = Money::from_decimal(
            rust_decimal_macros::dec!(10557280.900008413701),
            Currency::USD,
        );
        let spent = recycle_reinvestment_principal(
            &mut state,
            budget,
            1.0,
            deal.first_payment_date,
            &MarketContext::new(),
        )
        .expect("reinvestment");
        assert_eq!(
            spent.amount_decimal(),
            rust_decimal_macros::dec!(10557280.900008413701)
        );
    }

    #[test]
    fn production_waterfall_acceleration_pays_principal_from_excess_interest() {
        use crate::structured_credit::TriggerConsequence;
        for consequence in [
            TriggerConsequence::AccelerateAmortization,
            TriggerConsequence::DivertCashFlow,
        ] {
            let deal = production_trigger_deal(consequence);
            let waterfall = deal.create_waterfall().expect("production waterfall");
            let mut state = SimulationState::new(
                &deal.pool,
                &deal.tranches,
                deal.closing_date,
                deal.closing_date,
                0,
            )
            .expect("state");
            simulate_period(
                &mut state,
                &deal,
                &waterfall,
                SimulationPeriod {
                    accrual_start: deal.closing_date,
                    accrual_end: deal.first_payment_date,
                    payment: deal.first_payment_date,
                    valuation: deal.closing_date,
                    redemption: false,
                },
                &MarketContext::new(),
                3.0,
                &mut DeterministicPoolFlowSource,
            )
            .expect("period");
            // First 91-day Act/360 quarter on USD 100m at 7% less USD 80m at 4%.
            let expected = 960_555.555_555_555_5;
            assert!((state.results["A"].total_principal.amount() - expected).abs() < 1e-6);
            assert_eq!(state.results["EQ"].total_interest.amount(), 0.0);
            assert_eq!(state.tranche_balances["EQ"].amount(), 20_000_000.0);
        }
    }

    #[test]
    fn production_waterfall_revolving_target_retains_ineligible_principal_until_end() {
        use crate::structured_credit::{ReinvestmentCriteria, ReinvestmentPeriod};
        let mut deal = StructuredCredit::example().expect("example");
        let first = deal.first_payment_date;
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.36).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        deal.pool.reinvestment_period = Some(ReinvestmentPeriod {
            end: first,
            is_active: true,
            amortizing_tranches: Vec::new(),
            assumptions: Some(crate::structured_credit::ReinvestmentAssumptions {
                spread_bp: 700.0,
                price_pct: 100.0,
                maturity_months: 120,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: DayCount::Act360,
            }),
            criteria: ReinvestmentCriteria {
                max_price_pct: 99.0,
                ..Default::default()
            },
        });
        let waterfall = deal.create_waterfall().expect("production waterfall");
        let mut state = SimulationState::new(
            &deal.pool,
            &deal.tranches,
            deal.closing_date,
            deal.closing_date,
            0,
        )
        .expect("state");
        let note = deal.tranches.tranches[0].id.as_str();
        simulate_period(
            &mut state,
            &deal,
            &waterfall,
            SimulationPeriod {
                accrual_start: deal.closing_date,
                accrual_end: first,
                payment: first,
                valuation: deal.closing_date,
                redemption: false,
            },
            &MarketContext::new(),
            3.0,
            &mut DeterministicPoolFlowSource,
        )
        .expect("revolving");
        let held = 10_557_280.900_008_414; // USD 100m at 36% CPR for one quarter.
        assert!((state.undistributed_principal.amount() - held).abs() < 1e-6);
        assert_eq!(state.results[note].total_principal.amount(), 0.0);
        simulate_period(
            &mut state,
            &deal,
            &waterfall,
            SimulationPeriod {
                accrual_start: first,
                accrual_end: time::macros::date!(2024 - 07 - 01),
                payment: time::macros::date!(2024 - 07 - 01),
                valuation: deal.closing_date,
                redemption: false,
            },
            &MarketContext::new(),
            3.0,
            &mut DeterministicPoolFlowSource,
        )
        .expect("amortizing");
        assert_eq!(state.undistributed_principal.amount(), 0.0);
        assert!((state.results[note].total_principal.amount() - 20_000_000.0).abs() < 1e-6);
    }

    #[test]
    fn production_waterfall_stop_reinvestment_overrides_active_period() {
        use crate::structured_credit::{
            ReinvestmentCriteria, ReinvestmentPeriod, TriggerConsequence,
        };
        let mut deal = production_trigger_deal(TriggerConsequence::StopReinvestment);
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.36).expect("valid model");
        deal.pool.reinvestment_period = Some(ReinvestmentPeriod {
            end: deal.maturity,
            is_active: true,
            amortizing_tranches: Vec::new(),
            assumptions: None,
            criteria: ReinvestmentCriteria::default(),
        });
        let waterfall = deal.create_waterfall().expect("production waterfall");
        let mut state = SimulationState::new(
            &deal.pool,
            &deal.tranches,
            deal.closing_date,
            deal.closing_date,
            0,
        )
        .expect("state");
        simulate_period(
            &mut state,
            &deal,
            &waterfall,
            SimulationPeriod {
                accrual_start: deal.closing_date,
                accrual_end: deal.first_payment_date,
                payment: deal.first_payment_date,
                valuation: deal.closing_date,
                redemption: false,
            },
            &MarketContext::new(),
            3.0,
            &mut DeterministicPoolFlowSource,
        )
        .expect("triggered period");
        // USD 100m at 36% CPR for one quarter.
        assert!(
            (state.results["A"].total_principal.amount() - 10_557_280.900_008_414).abs() < 1e-6
        );
        assert!((state.pool_outstanding.amount() - 89_442_719.099_991_59).abs() < 1e-6);
    }

    #[test]
    fn production_waterfall_terminal_spread_is_interest_and_conserved() {
        let mut deal = StructuredCredit::example().expect("example");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        let market = MarketContext::new();
        let baseline = simulate_with_source(
            &deal,
            &market,
            deal.closing_date,
            Some(&mut DeterministicPoolFlowSource),
        )
        .map(|run| run.tranches)
        .expect("baseline");
        deal.pool.excess_spread_account = Money::new(12345.0, Currency::USD).expect("spread");
        let actual = simulate_with_source(
            &deal,
            &market,
            deal.closing_date,
            Some(&mut DeterministicPoolFlowSource),
        )
        .map(|run| run.tranches)
        .expect("funded spread");
        // Ten years with 3,653 ACT/360 days, with a separate USD 12,345
        // terminal interest release in the funded case.
        for (results, interest) in [
            (baseline, 60_883_333.333_333_336),
            (actual, 60_895_678.333_333_336),
        ] {
            let note = &results["CLONOTES-A"];
            assert!((note.total_interest.amount() - interest).abs() < 1e-6);
            assert_eq!(note.total_principal.amount(), 100_000_000.0);
        }
    }

    #[test]
    fn production_waterfall_predefaulted_par_is_not_performing_collateral() {
        let mut deal = StructuredCredit::example().expect("example");
        deal.pool.assets[0].defaulted = true;
        deal.pool.assets[0].recovery_amount =
            Some(Money::new(70_000_000.0, Currency::USD).expect("recovery"));
        deal.pool.assets[0].default_date = Some(deal.closing_date);
        let state = SimulationState::new(
            &deal.pool,
            &deal.tranches,
            deal.closing_date,
            deal.closing_date,
            0,
        )
        .expect("state");
        assert_eq!(state.pool_outstanding.amount(), 0.0);
        assert!(
            state
                .pool_state
                .balances
                .iter()
                .all(|balance| *balance == 0.0)
        );
        assert_eq!(
            state
                .recovery_queue
                .pending_amount(Currency::USD)
                .expect("pending amount")
                .amount(),
            70_000_000.0
        );
        assert_eq!(state.initial_realized_loss, 30_000_000.0);
    }

    #[test]
    fn production_waterfall_equity_interest_preserves_loss_absorbing_principal() {
        let mut deal = StructuredCredit::example().expect("example");
        deal.tranches = TrancheStructure::new(vec![
            Tranche::new(
                "A",
                20.0,
                100.0,
                TrancheSeniority::Senior,
                Money::new(80_000_000.0, Currency::USD).expect("balance"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(6, 2),
                },
                deal.maturity,
            )
            .expect("senior"),
            Tranche::new(
                "EQ",
                0.0,
                20.0,
                TrancheSeniority::Equity,
                Money::new(20_000_000.0, Currency::USD).expect("balance"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                deal.maturity,
            )
            .expect("equity"),
        ])
        .expect("capital structure");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        let waterfall = deal.create_waterfall().expect("production waterfall");
        let mut state = SimulationState::new(
            &deal.pool,
            &deal.tranches,
            deal.closing_date,
            deal.closing_date,
            0,
        )
        .expect("state");
        let equity = deal
            .tranches
            .tranches
            .iter()
            .find(|t| t.seniority == TrancheSeniority::Equity)
            .expect("equity");
        let opening = equity.current_balance;
        let mut source = DeterministicPoolFlowSource;
        simulate_period(
            &mut state,
            &deal,
            &waterfall,
            SimulationPeriod {
                accrual_start: deal.closing_date,
                accrual_end: deal.first_payment_date,
                payment: deal.first_payment_date,
                valuation: deal.closing_date,
                redemption: false,
            },
            &MarketContext::new(),
            3.0,
            &mut source,
        )
        .expect("period");
        let result = state.results.get(equity.id.as_str()).expect("equity flows");
        assert!(
            result.total_interest.amount() > 0.0,
            "equity receives excess interest"
        );
        assert_eq!(result.total_principal.amount(), 0.0);
        assert_eq!(state.tranche_balances[equity.id.as_str()], opening);
    }

    #[test]
    fn production_waterfall_inactive_reinvestment_pays_principal() {
        use crate::structured_credit::{ReinvestmentCriteria, ReinvestmentPeriod};
        let mut deal = StructuredCredit::example().expect("example");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.36).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        deal.pool.reinvestment_period = Some(ReinvestmentPeriod {
            end: deal.maturity,
            is_active: false,
            amortizing_tranches: Vec::new(),
            assumptions: Some(crate::structured_credit::ReinvestmentAssumptions {
                spread_bp: 700.0,
                price_pct: 100.0,
                maturity_months: 120,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: DayCount::Act360,
            }),
            criteria: ReinvestmentCriteria::default(),
        });
        let waterfall = deal.create_waterfall().expect("production waterfall");
        let mut state = SimulationState::new(
            &deal.pool,
            &deal.tranches,
            deal.closing_date,
            deal.closing_date,
            0,
        )
        .expect("state");
        let mut source = DeterministicPoolFlowSource;
        simulate_period(
            &mut state,
            &deal,
            &waterfall,
            SimulationPeriod {
                accrual_start: deal.closing_date,
                accrual_end: deal.first_payment_date,
                payment: deal.first_payment_date,
                valuation: deal.closing_date,
                redemption: false,
            },
            &MarketContext::new(),
            3.0,
            &mut source,
        )
        .expect("period");
        // Three months of 36% annual CPR on USD 100m.
        let principal = state.results["CLONOTES-A"].total_principal.amount();
        let expected = 10_557_280.900_008_414;
        assert!(
            (principal - expected).abs() < 1e-6,
            "principal {principal}, expected {expected}"
        );
    }

    /// An OAS rate shift must move FLOATING coupon projections.
    ///
    /// If the simulated rate path scaled prepayment only, pool-asset and
    /// tranche floating coupons would still project off the deterministic
    /// forward curve: a stochastic discount factor applied to deterministic
    /// coupons — the wrong instrument, since coupon/discount correlation is
    /// exactly what makes a floater rate-insensitive.
    #[test]
    fn rate_shift_moves_floating_collateral_coupons() {
        let base = Date::from_calendar_date(2024, Month::January, 1).expect("base");
        let curve =
            finstack_quant_core::market_data::term_structures::ForwardCurve::builder("SOFR-3M")
                .base_date(base)
                .day_count(DayCount::Act360)
                .index_tenor(Tenor::quarterly())
                .knots([(0.0, 1.0), (10.0, 0.670_320_046_035_639_3)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("forward curve should build");
        let accrual_start = Date::from_calendar_date(2024, Month::June, 1).expect("start");
        let market = MarketContext::new();

        let unshifted = collateral_asset_rate_for_period(
            &curve,
            &market,
            accrual_start,
            period_helpers::CollateralCoupon {
                spread_bp: Some(100.0),
                day_count: DayCount::Act360,
                index_floor_rate: None,
                reset_lag_days: 2,
            },
            0.0,
            base,
        )
        .expect("unshifted rate");
        let shifted = collateral_asset_rate_for_period(
            &curve,
            &market,
            accrual_start,
            period_helpers::CollateralCoupon {
                spread_bp: Some(100.0),
                day_count: DayCount::Act360,
                index_floor_rate: None,
                reset_lag_days: 2,
            },
            0.01,
            base,
        )
        .expect("shifted rate");

        assert!(
            (shifted - unshifted - 0.01).abs() < 1e-12,
            "a +100bp path shift must raise the projected floating coupon by \
             exactly that: {unshifted:.6} -> {shifted:.6}"
        );

        // An index floor binds before the spread: SOFR+400 with a 1% floor on
        // a path that pushes the index to −1% pays 1% + 4% = 5%.
        let index_floored = collateral_asset_rate_for_period(
            &curve,
            &market,
            accrual_start,
            period_helpers::CollateralCoupon {
                spread_bp: Some(400.0),
                day_count: DayCount::Act360,
                index_floor_rate: Some(0.01),
                reset_lag_days: 2,
            },
            -0.05,
            base,
        )
        .expect("index-floored rate");
        assert!(
            (index_floored - 0.05).abs() < 1e-12,
            "max(4% − 5%, 1%) + 4% = 5%, got {index_floored}"
        );

        // Record 03 item 5: preserve signed rates (no projected-only zero floor).
        let signed_negative = collateral_asset_rate_for_period(
            &curve,
            &market,
            accrual_start,
            period_helpers::CollateralCoupon {
                spread_bp: Some(100.0),
                day_count: DayCount::Act360,
                index_floor_rate: None,
                reset_lag_days: 2,
            },
            -0.50,
            base,
        )
        .expect("signed rate");
        assert!(
            (signed_negative - (unshifted - 0.50)).abs() < 1e-12 && signed_negative < 0.0,
            "projected floating coupon must preserve signed rates without a projected-only zero floor, got {signed_negative}"
        );
    }

    #[test]
    fn collateral_term_rate_is_discount_factor_implied() {
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
        let curve =
            finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-3M")
                .base_date(base)
                .day_count(DayCount::Act365F)
                .index_tenor(Tenor::quarterly())
                .knots([
                    (0.0, 1.0),
                    (0.25, 0.995_945_740_789_945),
                    (0.5, 0.982_652_235_665_073_2),
                    (1.0, 0.895_834_135_296_528_2),
                ])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("forward curve should build");
        let start_date = Date::from_calendar_date(2025, Month::April, 1).expect("valid start date");
        let fixing_date = Date::from_calendar_date(2025, Month::March, 28).expect("fixing date");
        // Offline log-linear interpolation at the coupon start Apr 1 and its
        // three-month maturity Jul 1 (days 90 and 181 on Act/365F), quoted on
        // 91 Act/360 days. The index has no published conventions.
        let expected = 0.052_855_625_965_262_37;

        let actual = project_term_index(&curve, fixing_date, start_date, DayCount::Act360)
            .expect("term projection should succeed");

        assert!((actual - expected).abs() < 1e-14);
        // The same growth annualized on the curve's Act/365F clock.
        let curve_basis_rate = 0.053_589_731_881_446_57;
        assert!((actual - curve_basis_rate).abs() > 1e-5);
    }

    /// A reset published before the valuation date needs its exact fixing: a
    /// supplied series without it is an error, never a projection.
    #[test]
    fn collateral_coupon_rejects_a_published_reset_missing_from_its_series() {
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
        let curve = ForwardCurve::builder("USD-3M")
            .base_date(base)
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve should build");
        let other_date = Date::from_calendar_date(2024, Month::August, 29).expect("fixing date");
        let series = ScalarTimeSeries::new(
            fixing_series_id("USD-3M"),
            vec![(other_date, 0.041)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixing series");
        let error = collateral_asset_rate_for_period(
            &curve,
            &MarketContext::new().insert_series(series),
            Date::from_calendar_date(2024, Month::December, 1).expect("valid start date"),
            period_helpers::CollateralCoupon {
                spread_bp: Some(125.0),
                day_count: DayCount::Act360,
                index_floor_rate: None,
                reset_lag_days: 2,
            },
            0.0,
            base,
        )
        .expect_err("a published reset should require its fixing");

        assert!(error.to_string().contains("FIXING:USD-3M"));
    }

    #[test]
    fn seasoned_collateral_rejects_missing_fixing_series_for_published_reset() {
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
        let curve = ForwardCurve::builder("USD-3M")
            .base_date(base)
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (0.5, 0.98), (1.0, 0.946)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
        let accrual_start =
            Date::from_calendar_date(2024, Month::December, 1).expect("accrual start");

        // Record 03 item 5: retired stored-rate fallback when fixing series is missing.
        let err = collateral_asset_rate_for_period(
            &curve,
            &MarketContext::new(),
            accrual_start,
            period_helpers::CollateralCoupon {
                spread_bp: Some(125.0),
                day_count: DayCount::Act360,
                index_floor_rate: None,
                reset_lag_days: 2,
            },
            0.0,
            base,
        )
        .expect_err("published reset without fixing series must fail closed");
        assert!(err.to_string().contains("FIXING:USD-3M"), "{err}");
    }

    #[test]
    fn collateral_term_rate_uses_past_fixing_for_future_accrual_start() {
        let curve_base =
            Date::from_calendar_date(2025, Month::January, 6).expect("valid curve base");
        let accrual_start =
            Date::from_calendar_date(2025, Month::January, 7).expect("valid accrual start");
        let curve = ForwardCurve::builder("USD-3M")
            .base_date(curve_base)
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
        let fixing_date =
            Date::from_calendar_date(2025, Month::January, 3).expect("valid fixing date");
        let series = ScalarTimeSeries::new(
            fixing_series_id("USD-3M"),
            vec![(fixing_date, 0.041)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixing series");
        let context = MarketContext::new().insert_series(series);

        let rate = collateral_asset_rate_for_period(
            &curve,
            &context,
            accrual_start,
            period_helpers::CollateralCoupon {
                spread_bp: None,
                day_count: DayCount::Act360,
                index_floor_rate: None,
                reset_lag_days: 2,
            },
            0.0,
            curve_base,
        )
        .expect("future accrual with historical fixing");
        assert!((rate - 0.041).abs() < 1e-14);
    }

    #[test]
    fn collateral_wac_projects_each_assets_own_curve_tenor() {
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid base");
        let period_start =
            Date::from_calendar_date(2025, Month::April, 1).expect("valid period start");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid maturity");
        let curve_3m = ForwardCurve::builder("USD-3M")
            .base_date(base)
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (0.5, 0.9838), (1.0, 0.9512)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("3M curve");
        let curve_6m = ForwardCurve::builder("USD-6M")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .index_tenor(Tenor::semi_annual())
            .knots([(0.0, 1.0), (0.5, 0.9741), (1.0, 0.9277)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("6M curve");
        let context = MarketContext::new()
            .insert(curve_3m.clone())
            .expect("insert market curve")
            .insert(curve_6m.clone())
            .expect("insert market curve");
        let mut pool = AssetPool::new("MIXED", DealType::Clo, Currency::USD);
        pool.assets.push(PoolAsset::floating_rate_loan(
            "A-3M",
            Money::from((100_i64, Currency::USD)),
            "USD-3M",
            0.0,
            maturity,
            DayCount::Act360,
            2,
        ));
        pool.assets.push(PoolAsset::floating_rate_loan(
            "A-6M",
            Money::from((100_i64, Currency::USD)),
            "USD-6M",
            0.0,
            maturity,
            DayCount::Act360,
            2,
        ));
        let tranche = Tranche::new(
            "AAA",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((200_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .expect("tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("tranche structure");
        let state = SimulationState::new(&pool, &tranches, base, base, 0).expect("state");

        let fixing_date = Date::from_calendar_date(2025, Month::March, 28).expect("fixing date");
        let rate_3m = project_term_index(&curve_3m, fixing_date, period_start, DayCount::Act360)
            .expect("3M rate");
        let rate_6m = project_term_index(&curve_6m, fixing_date, period_start, DayCount::Act360)
            .expect("6M rate");
        let actual =
            current_collateral_wac(&state, &context, period_start).expect("collateral WAC");
        // Offline log-linear projections from the Apr 1 coupon start to Jul 1
        // and Oct 1. Both quotes use Act/360. The loans have equal face value.
        assert!((rate_3m - 0.033_185_386_062_893_06).abs() < 1e-14);
        assert!((rate_6m - 0.075_176_454_788_787_96).abs() < 1e-14);
        assert!((actual - 0.054_180_920_425_840_51).abs() < 1e-14);
    }

    #[test]
    fn collateral_wac_fixes_each_asset_at_its_own_reset_lag() {
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid base");
        let period_start =
            Date::from_calendar_date(2025, Month::April, 1).expect("valid period start");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid maturity");
        let curve = ForwardCurve::builder("SOFR-3M")
            .base_date(base)
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (0.5, 0.9838), (1.0, 0.9512)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("3M curve");
        let context = MarketContext::new()
            .insert(curve.clone())
            .expect("insert market curve");
        let mut pool = AssetPool::new("LAGS", DealType::Clo, Currency::USD);
        for (id, lag) in [("LAG-0", 0), ("LAG-5", 5)] {
            pool.assets.push(PoolAsset::floating_rate_loan(
                id,
                Money::from((100_i64, Currency::USD)),
                "SOFR-3M",
                0.0,
                maturity,
                DayCount::Act360,
                lag,
            ));
        }
        let tranche = Tranche::new(
            "AAA",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((200_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .expect("tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("tranche structure");
        let state = SimulationState::new(&pool, &tranches, base, base, 0).expect("state");

        let march_25 = Date::from_calendar_date(2025, Month::March, 25).expect("fixing date");
        let rate_lag_0 = project_term_index(&curve, period_start, period_start, DayCount::Act360)
            .expect("lag-0 rate");
        let rate_lag_5 = project_term_index(&curve, march_25, period_start, DayCount::Act360)
            .expect("lag-5 rate");
        let actual =
            current_collateral_wac(&state, &context, period_start).expect("collateral WAC");
        // Term SOFR fixes on Apr 1 and Mar 25 and settles two business days
        // later: offline Act/360 projections over Apr 3 - Jul 3 and
        // Mar 27 - Jun 27 on QuantLib's SOFR calendar, equally weighted.
        assert!((rate_lag_0 - 0.033_955_187_641_598_88).abs() < 1e-14);
        assert!((rate_lag_5 - 0.032_802_031_174_17).abs() < 1e-14);
        assert!((actual - 0.033_378_609_407_884_44).abs() < 1e-14);
    }

    /// `AssetPool::wac` and the simulated `PeriodDiagnostics::wac` average
    /// one population (performing fixed-rate collateral), so on the closing
    /// state they agree bit for bit. Independent reference: the hand WAC of
    /// the two performing fixed rows, (10·6% + 20·9%) / 30 = 8%. The floating
    /// row (400 bp) and the defaulted 12% row are outside the population; the
    /// pre-unification `AssetPool` WAC averaged all four rows over the full
    /// 65-unit balance instead (≈ 5.815%).
    #[test]
    fn pool_wac_matches_period_diagnostics_population() {
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("maturity");
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("base");
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        let mut pool = AssetPool::new("WAC", DealType::Clo, Currency::USD);
        for (id, balance, rate) in [("F1", 10, 0.06), ("F2", 20, 0.09)] {
            pool.assets.push(PoolAsset::fixed_rate_bond(
                id,
                usd(balance),
                rate,
                maturity,
                DayCount::Thirty360,
            ));
        }
        pool.assets.push(PoolAsset::floating_rate_loan(
            "L1",
            usd(30),
            "USD-3M",
            400.0,
            maturity,
            DayCount::Act360,
            2,
        ));
        let mut defaulted =
            PoolAsset::fixed_rate_bond("D1", usd(5), 0.12, maturity, DayCount::Thirty360);
        defaulted.defaulted = true;
        pool.assets.push(defaulted);
        let tranche = Tranche::new(
            "AAA",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            usd(60),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .expect("tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("tranche structure");
        let state = SimulationState::new(&pool, &tranches, base, base, 0).expect("state");

        let (diagnostics_wac, _, _) = state::pool_composition(&state).expect("composition");
        // Rounding only: two products and one division on exact inputs.
        let wac = pool.wac().expect("fixed-rate balance");
        assert!((wac - 0.08).abs() < 1e-15, "{wac}");
        assert_eq!(Some(wac), diagnostics_wac);
    }

    #[test]
    fn reinvestment_par_build_scales_inversely_with_price() {
        // At par, $1 of cash buys $1 of par.
        assert!((par_acquired_at_price(100.0, 1.0) - 100.0).abs() < 1e-9);
        // At a 97 price, $100 of cash buys 100 / 0.97 ≈ 103.09 of par (par build).
        assert!((par_acquired_at_price(100.0, 0.97) - 103.092_783_505_154_64).abs() < 1e-9);
        // A premium price (> par) acquires less par than cash spent.
        assert!(par_acquired_at_price(100.0, 1.02) < 100.0);
        // Degenerate non-positive price falls back to 1:1 par recycling.
    }

    // ── W-25: cleanup-call redemption must include accrued interest ──────

    fn cleanup_test_date() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).expect("valid date")
    }

    fn cleanup_discount_curve() -> finstack_quant_core::market_data::term_structures::DiscountCurve
    {
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(cleanup_test_date())
            .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.88)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve")
    }

    /// A single-tranche ABS with a high CPR so the pool amortizes below the
    /// 10% cleanup threshold partway through its life, triggering an optional
    /// cleanup-call redemption mid-period.
    fn cleanup_call_deal() -> StructuredCredit {
        let maturity = Date::from_calendar_date(2029, Month::January, 1).expect("valid date");
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::from((10_000_000_i64, Currency::USD)),
            0.06,
            maturity,
            DayCount::Thirty360,
        ));
        let tranche = Tranche::new(
            "A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((10_000_000_i64, Currency::USD)),
            // Non-zero coupon so the stub-period accrued interest is non-zero.
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity,
        )
        .expect("tranche");
        let mut instrument = StructuredCredit {
            cleanup_call_decimal: Some(0.10),
            liquidation_price_pct: Some(100.0),
            ..StructuredCredit::new_standard(
                crate::structured_credit::DealType::Abs,
                crate::structured_credit::StandardDealParams {
                    id: "ABS-CLEANUP".into(),
                    pool,
                    tranches: TrancheStructure::new(vec![tranche]).expect("structure"),
                    closing_date: cleanup_test_date(),
                    maturity,
                    discount_curve_id: "USD-OIS".into(),
                    calendar_id: None,
                },
            )
            .expect("valid structured-credit dates")
            .with_calendar_id("nyse")
        };
        // 60% CPR: the pool factor crosses below 10% within ~4 years, well
        // before maturity, so a cleanup call genuinely fires mid-life.
        instrument.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.60).expect("valid model");
        instrument.credit_model.default_spec =
            DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        instrument.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        instrument
    }

    /// W-25 — a cleanup-call redemption must settle the note at par PLUS
    /// accrued interest for the stub period, not at par balance only.
    ///
    /// Cleanup-call redemption records accrued interest on the cleanup date.
    #[test]
    fn cleanup_call_redemption_includes_accrued_interest() {
        let instrument = cleanup_call_deal();
        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("insert market curve");

        let results = simulate_with_source(
            &instrument,
            &market,
            cleanup_test_date(),
            Some(&mut DeterministicPoolFlowSource),
        )
        .map(|run| run.tranches)
        .expect("simulation");

        let tranche = results.get("A").expect("tranche A result");

        // 60% annual CPR first takes pool par below 10% after month 31.
        // The September ACT/360 coupon is followed by remaining face and
        // the withheld residual. USD amounts from the monthly par schedule.
        let date = time::macros::date!(2026 - 09 - 01);
        assert_eq!(tranche.cashflows.last().expect("cleanup").0, date);
        assert!((sum_on(&tranche.interest_flows, date) - 4_036.616_660_287_103).abs() < 1e-6);
        assert!((sum_on(&tranche.principal_flows, date) - 938_187.839_915_115_2).abs() < 1e-6);
        assert!((sum_on(&tranche.cashflows, date) - 942_224.456_575_402_3).abs() < 1e-6);
    }

    // ── Cash-conservation fixes: items 1, 2, 13 ─────────────────────────

    use crate::structured_credit::types::{ReinvestmentCriteria, ReinvestmentPeriod};

    fn cc_test_date() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).expect("valid date")
    }

    fn cc_discount_curve() -> finstack_quant_core::market_data::term_structures::DiscountCurve {
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(cc_test_date())
            .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.88), (10.0, 0.75)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve")
    }

    /// Reinvestment-period principal is recycled into collateral (not dropped).
    #[test]
    fn reinvestment_period_principal_is_recycled_not_lost() {
        let maturity = Date::from_calendar_date(2034, Month::January, 1).expect("valid date");
        let reinvest_end = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

        // Build a CLO whose pool prepays fast (high CPR). During the 6y
        // reinvestment period, that prepaid principal must be recycled.
        let build_deal = |with_reinvestment: bool| {
            let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
            pool.assets.push(PoolAsset::fixed_rate_bond(
                "L1",
                Money::from((100_000_000_i64, Currency::USD)),
                0.07,
                maturity,
                DayCount::Thirty360,
            ));
            if with_reinvestment {
                pool.reinvestment_period = Some(ReinvestmentPeriod {
                    end: reinvest_end,
                    is_active: true,
                    amortizing_tranches: Vec::new(),
                    assumptions: Some(crate::structured_credit::ReinvestmentAssumptions {
                        spread_bp: 700.0,
                        price_pct: 100.0,
                        maturity_months: 120,
                        forward_curve_id: None,
                        reset_lag_days: None,
                        all_in_floor_bp: None,
                        day_count: DayCount::Act360,
                    }),
                    criteria: ReinvestmentCriteria::default(),
                });
            }
            let tranche = Tranche::new(
                "A",
                0.0,
                100.0,
                TrancheSeniority::Senior,
                Money::from((100_000_000_i64, Currency::USD)),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity,
            )
            .expect("tranche");
            let mut instrument = StructuredCredit::new_standard(
                crate::structured_credit::DealType::Clo,
                crate::structured_credit::StandardDealParams {
                    id: "CLO-REINVEST".into(),
                    pool,
                    tranches: TrancheStructure::new(vec![tranche]).expect("structure"),
                    closing_date: cc_test_date(),
                    maturity,
                    discount_curve_id: "USD-OIS".into(),
                    calendar_id: None,
                },
            )
            .expect("valid structured-credit dates")
            .with_calendar_id("nyse");
            instrument.credit_model.prepayment_spec =
                PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
            instrument.credit_model.default_spec =
                DefaultModelSpec::constant_cdr(0.0).expect("valid model");
            instrument.credit_model.recovery_spec =
                RecoveryModelSpec::constant(0.40, 0).expect("valid model");
            instrument
        };

        let market = MarketContext::new()
            .insert(cc_discount_curve())
            .expect("insert market curve");

        let with_reinvest = simulate_with_source(
            &build_deal(true),
            &market,
            cc_test_date(),
            Some(&mut DeterministicPoolFlowSource),
        )
        .map(|run| run.tranches)
        .expect("simulation with reinvestment");

        let tranche = with_reinvest.get("A").expect("tranche A");

        let total_interest = tranche.total_interest.amount();
        let total_principal = tranche.total_principal.amount();

        assert!(
            total_principal > 99_000_000.0,
            "with reinvestment recycling senior must be repaid nearly in full; \
             got principal {total_principal:.0}"
        );
        assert!(
            total_interest > 25_000_000.0,
            "a $100M tranche held flat through a 6y reinvestment period at 5% \
             must collect substantial interest; got {total_interest:.0}"
        );
        // Final balance must be (near) zero — the tranche fully amortizes.
        assert!(
            tranche.final_balance.amount() < 1.0,
            "tranche must fully amortize by maturity; final balance {}",
            tranche.final_balance.amount()
        );
    }

    /// Write-downs are capped at current balance; principal + write-down ≤ face.
    #[test]
    fn loss_allocation_caps_writedown_by_face_net_of_principal_repaid() {
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        // High prepayments amortize the senior tranche before defaults
        // exhaust the junior claims and reach the senior balance.
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "L1",
            Money::from((100_000_000_i64, Currency::USD)),
            0.07,
            maturity,
            DayCount::Thirty360,
        ));
        // The subordinated tranche absorbs losses after equity.
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "A",
                0.0,
                70.0,
                TrancheSeniority::Senior,
                Money::from((70_000_000_i64, Currency::USD)),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity,
            )
            .expect("senior"),
            Tranche::new(
                "B",
                70.0,
                92.0,
                TrancheSeniority::Subordinated,
                Money::from((22_000_000_i64, Currency::USD)),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(7, 2),
                },
                maturity,
            )
            .expect("subordinated"),
            Tranche::new(
                "EQ",
                92.0,
                100.0,
                TrancheSeniority::Equity,
                Money::from((8_000_000_i64, Currency::USD)),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity,
            )
            .expect("equity"),
        ])
        .expect("structure");
        let mut instrument = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Clo,
            crate::structured_credit::StandardDealParams {
                id: "CLO-LOSS-CAP".into(),
                pool,
                tranches,
                closing_date: cc_test_date(),
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        // Heavy prepayment + heavy default running together.
        instrument.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.40).expect("valid model");
        instrument.credit_model.default_spec =
            DefaultModelSpec::constant_cdr(0.30).expect("valid model");
        instrument.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.0, 0).expect("valid model");

        let market = MarketContext::new()
            .insert(cc_discount_curve())
            .expect("insert market curve");
        let results = simulate_with_source(
            &instrument,
            &market,
            cc_test_date(),
            Some(&mut DeterministicPoolFlowSource),
        )
        .map(|run| run.tranches)
        .expect("simulation");

        // CLOs preserve par until final settlement. The independent 24-quarter
        // 30% CDR / 40% CPR ledger pays the 5% senior ACT/360 coupon first,
        // using principal once 30/360 collateral interest falls short.
        // Quarters 21–23 leave USD 195,478.72582 of senior coupon arrears.
        // The maturity payment clears those arrears before retiring face.
        for (id, principal, loss) in [
            ("A", 54_392_891.892_240_554, 15_607_108.107_759_446),
            ("B", 0.0, 22_000_000.0),
        ] {
            let note = &results[id];
            assert!(
                (note.total_principal.amount() - principal).abs() < WRITEDOWN_DE_MINIMIS,
                "{id} principal {:?}",
                note.total_principal
            );
            assert!((note.total_writedown.amount() - loss).abs() < WRITEDOWN_DE_MINIMIS);
            assert!(note.final_balance.amount().abs() < WRITEDOWN_DE_MINIMIS);
        }
    }

    /// Item 13 — per-period cash conservation: every dollar of pool collateral
    /// cashflow must be accounted for as a tranche cashflow, a reserve
    /// movement, or principal recycled during reinvestment. This drives the
    /// in-engine debug assertion on a representative deal and asserts the
    /// deal-level identity holds across the whole simulation.
    #[test]
    fn per_period_cash_conservation_holds_over_full_simulation() {
        let maturity = Date::from_calendar_date(2031, Month::January, 1).expect("valid date");

        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "L1",
            Money::from((80_000_000_i64, Currency::USD)),
            0.07,
            maturity,
            DayCount::Thirty360,
        ));
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "L2",
            Money::from((20_000_000_i64, Currency::USD)),
            0.065,
            maturity,
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "A",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::from((80_000_000_i64, Currency::USD)),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity,
            )
            .expect("senior"),
            Tranche::new(
                "B",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::from((20_000_000_i64, Currency::USD)),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity,
            )
            .expect("equity"),
        ])
        .expect("structure");
        let mut instrument = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Clo,
            crate::structured_credit::StandardDealParams {
                id: "CLO-CONSERVE".into(),
                pool,
                tranches,
                closing_date: cc_test_date(),
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        instrument.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
        instrument.credit_model.default_spec =
            DefaultModelSpec::constant_cdr(0.05).expect("valid model");
        instrument.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 6).expect("valid model");

        let market = MarketContext::new()
            .insert(cc_discount_curve())
            .expect("insert market curve");
        // The per-period cash-conservation debug assertion fires inside
        // simulate_period; reaching `finalize` without a panic is the test.
        let results = simulate_with_source(
            &instrument,
            &market,
            cc_test_date(),
            Some(&mut DeterministicPoolFlowSource),
        )
        .map(|run| run.tranches)
        .expect("simulation");

        // 28 quarterly 30/360 periods. The independent level-rate pool
        // schedule includes half-period interest on defaults and all tail recoveries.
        let rows: Vec<_> = results
            .values()
            .flat_map(|r| r.cashflows.iter().copied())
            .collect();
        let cash = cash_total(&rows, Currency::USD).expect("cash");
        assert!(
            (cash.amount() - 116_465_204.248_799_68).abs() < 1e-6,
            "{cash}"
        );
    }

    /// Rep-line partial prepayment retires whole loans after the scheduled payment.
    #[test]
    fn level_pay_scheduled_principal_tracks_surviving_loans() {
        use time::macros::date;
        let closing = date!(2024 - 01 - 01);
        let pay1 = date!(2024 - 04 - 01);
        let pay2 = date!(2024 - 07 - 01);
        let (pool, tranches) =
            level_pay_pool_and_tranches(date!(2034 - 01 - 01), 0.06, 1_000_000.0);
        let market = MarketContext::new()
            .insert(cc_discount_curve())
            .expect("insert market curve");
        let mut state = SimulationState::new(&pool, &tranches, closing, closing, 0).expect("state");

        let months_per_period = 3.0_f64;
        // Three months at 20.6299474% SMM retire 50% of the surviving pool.
        let rates = PoolFlowRates {
            smm: 0.206_299_474_015_900_2,
            mdr: 0.0,
            recovery_rate: super::super::recovery::RecoveryFactor::Rate(0.0),
        };
        let flows1 = calculate_pool_flows_with_rates(RatedPoolFlowRequest {
            state: &mut state,
            pay_date: pay1,
            accrual_end: pay1,
            prev_date: closing,
            months_per_period,
            context: &market,
            rates,
            asset_rates: AssetSeasonedRates::default(),
            copula_outcome: None,
            delinquency: None,
            special_servicing: SpecialServicingFees::default(),
            card: None,
        })
        .expect("period 1 flows");
        // USD 1m, 40 quarters, 6% nominal. Offline annuity schedule
        // gives USD 33,427.10169727917 before the period-one prepayment.
        assert!((flows1.scheduled_principal.amount() - 18_427.101_697_279_17).abs() < 1e-6);
        assert!((flows1.prepayment.amount() - 490_786.449_151_360_43).abs() < 1e-6);
        assert!((state.pool_state.balances[0] - 490_786.449_151_360_43).abs() < 1e-6);
        assert!(
            (state.pool_state.level_payments[0].expect("surviving payment")
                - 16_713.550_848_639_585)
                .abs()
                < 1e-6
        );

        let flows2 = calculate_pool_flows_with_rates(RatedPoolFlowRequest {
            state: &mut state,
            pay_date: pay2,
            accrual_end: pay2,
            prev_date: pay1,
            months_per_period,
            context: &market,
            rates: PoolFlowRates {
                smm: 0.0,
                mdr: 0.0,
                recovery_rate: super::super::recovery::RecoveryFactor::Rate(0.0),
            },
            asset_rates: AssetSeasonedRates::default(),
            copula_outcome: None,
            delinquency: None,
            special_servicing: SpecialServicingFees::default(),
            card: None,
        })
        .expect("period 2 flows");

        assert!((flows2.scheduled_principal.amount() - 9_351.754_111_369_18).abs() < 1e-6);
        assert_eq!(flows2.prepayment.amount(), 0.0);
        assert!(
            (state.pool_state.level_payments[0].expect("period two payment")
                - 16_713.550_848_639_585)
                .abs()
                < 1e-6
        );
    }

    /// Build a single-asset 30-year level-pay pool for amortization tests.
    fn level_pay_pool_and_tranches(
        maturity: Date,
        rate: f64,
        balance: f64,
    ) -> (AssetPool, TrancheStructure) {
        use crate::structured_credit::types::AssetType;
        use finstack_quant_core::types::InstrumentId;

        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset {
            day_count: DayCount::Thirty360,
            id: InstrumentId::new("MTG1"),
            asset_type: AssetType::SingleFamilyMortgage { ltv: None },
            balance: Money::new(balance, Currency::USD).expect("valid money fixture"),
            rate,
            spread_bp: None,
            forward_curve_id: None,
            index_floor_bp: None,
            reset_lag_days: None,
            maturity,
            rating: None,
            industry: None,
            obligor_id: None,
            defaulted: false,
            recovery_amount: None,
            default_date: None,
            purchase_price: None,
            acquisition_date: None,
            origination_date: None,
            smm_override: None,
            mdr_override: None,
            recovery_rate: None,
            commitment: None,
            contractual_payment: None,
            amortization_term_months: None,
            io_months: None,
            market_price_pct: None,
            delinquency_buckets: None,
            arrears_interest: None,
            arrears_principal: None,
            advances: None,
            balloon: None,
            prepayment_penalty: None,
            special_servicing: None,
            noi: None,
            liquidation: None,
        });
        let tranche = Tranche::new(
            "A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::new(balance, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity,
        )
        .expect("tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("structure");
        (pool, tranches)
    }

    #[test]
    fn small_monthly_rates_survive_aggregation_and_generate_pool_cashflows() {
        use super::super::pool_flow_source::period_averaged_monthly_rate;

        let closing = cc_test_date();
        let pay = time::macros::date!(2025 - 01 - 01);
        let maturity = time::macros::date!(2054 - 01 - 01);
        let (pool, tranches) = level_pay_pool_and_tranches(maturity, 0.06, 1e15);
        let mut state = SimulationState::new(&pool, &tranches, closing, closing, 0).expect("state");
        // Monthly survival rounds to one, but compounding twelve months
        // produces roughly 48 cents of defaults on this balance.
        let rate = period_averaged_monthly_rate(0..12, |_| Ok(4e-17)).expect("monthly rate");
        let flows = calculate_pool_flows_with_rates(RatedPoolFlowRequest {
            state: &mut state,
            pay_date: pay,
            accrual_end: pay,
            prev_date: closing,
            months_per_period: 12.0,
            context: &MarketContext::new(),
            rates: PoolFlowRates {
                smm: rate,
                mdr: rate,
                recovery_rate: super::super::recovery::RecoveryFactor::Rate(0.0),
            },
            asset_rates: AssetSeasonedRates::default(),
            copula_outcome: None,
            delinquency: None,
            special_servicing: SpecialServicingFees::default(),
            card: None,
        })
        .expect("pool flows");
        assert!((flows.default.amount() - 0.48).abs() < 1e-14);
        assert!(flows.prepayment.amount() > 0.0);
    }

    fn level_pay_deal(balance: f64, cpr: f64) -> StructuredCredit {
        use time::macros::date;
        let maturity = date!(2054 - 01 - 01);
        let (pool, tranches) = level_pay_pool_and_tranches(maturity, 0.06, balance);
        let mut deal = StructuredCredit::new_standard(
            DealType::Abs,
            crate::structured_credit::StandardDealParams {
                id: "ABS-LEVEL".into(),
                pool,
                tranches,
                closing_date: date!(2024 - 01 - 01),
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: Some("nyse".into()),
            },
        )
        .expect("level-pay ABS");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(cpr).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        deal
    }

    /// SIFMA amortization of USD 100m over 360 months at 6% nominal.
    /// Offline monthly balances with 0 and 0.5% SMM, weighted by the
    /// ACT/365F time to each QuantLib 1.43 NYSE modified-following date.
    #[test]
    fn level_pay_amortization_scales_payment_by_prepayment_survival() {
        use crate::structured_credit::metrics::calculate_tranche_wal;
        use time::macros::date;
        let closing = date!(2024 - 01 - 01);
        let market = MarketContext::new()
            .insert(cc_discount_curve())
            .expect("market");
        for (cpr, expected_wal) in [
            (0.0, 19.320_303_251_402_5),
            (0.058_377_193_085_624_28, 10.758_169_786_370_78),
        ] {
            let deal = level_pay_deal(100_000_000.0, cpr);
            let run = deal
                .run_simulation(&market, closing)
                .expect("ABS simulation");
            let note = &run.tranches["A"];
            assert_eq!(note.principal_flows.len(), 360);
            assert_eq!(note.principal_flows[359].0, date!(2054 - 01 - 02));
            assert!((note.total_principal.amount() - 100_000_000.0).abs() < 1e-6);
            assert!(note.final_balance.amount().abs() < 1e-6);
            let wal = calculate_tranche_wal(note, closing)
                .expect("tranche WAL")
                .expect("positive repayments");
            assert!((wal - expected_wal).abs() < 1e-5, "CPR {cpr}, WAL {wal}");
        }
    }

    /// Scheduled principal matches the mbs_passthrough SIFMA re-derivation.
    #[test]
    fn level_pay_scheduled_principal_matches_mbs_passthrough_convention() {
        let deal = level_pay_deal(100.0, 0.058_377_193_085_624_28);
        let closing = deal.closing_date;
        let schedule = prepare_deal_simulation(&deal, closing)
            .expect("schedule")
            .expect("pool");
        let market = MarketContext::new()
            .insert(cc_discount_curve())
            .expect("market");
        let mut state =
            SimulationState::new(&deal.pool, &deal.tranches, closing, closing, 0).expect("state");
        let mut source = DeterministicPoolFlowSource;

        // Independent SIFMA amortization schedule, months 1 through 120.
        // USD 100, 360 monthly payments at 6% nominal, 0.5% SMM applied
        // after each payment. Values are scheduled principal, in USD.
        #[rustfmt::skip]
        let scheduled = [
            0.099_550_525_153, 0.099_548_036_390, 0.099_545_547_689, 0.099_543_059_050,
            0.099_540_570_474, 0.099_538_081_959, 0.099_535_593_507, 0.099_533_105_117,
            0.099_530_616_790, 0.099_528_128_524, 0.099_525_640_321, 0.099_523_152_180,
            0.099_520_664_101, 0.099_518_176_085, 0.099_515_688_130, 0.099_513_200_238,
            0.099_510_712_408, 0.099_508_224_640, 0.099_505_736_935, 0.099_503_249_291,
            0.099_500_761_710, 0.099_498_274_191, 0.099_495_786_734, 0.099_493_299_339,
            0.099_490_812_007, 0.099_488_324_737, 0.099_485_837_529, 0.099_483_350_383,
            0.099_480_863_299, 0.099_478_376_277, 0.099_475_889_318, 0.099_473_402_421,
            0.099_470_915_586, 0.099_468_428_813, 0.099_465_942_102, 0.099_463_455_453,
            0.099_460_968_867, 0.099_458_482_343, 0.099_455_995_881, 0.099_453_509_481,
            0.099_451_023_143, 0.099_448_536_868, 0.099_446_050_654, 0.099_443_564_503,
            0.099_441_078_414, 0.099_438_592_387, 0.099_436_106_422, 0.099_433_620_519,
            0.099_431_134_679, 0.099_428_648_900, 0.099_426_163_184, 0.099_423_677_530,
            0.099_421_191_938, 0.099_418_706_408, 0.099_416_220_941, 0.099_413_735_535,
            0.099_411_250_192, 0.099_408_764_911, 0.099_406_279_691, 0.099_403_794_534,
            0.099_401_309_440, 0.099_398_824_407, 0.099_396_339_436, 0.099_393_854_528,
            0.099_391_369_681, 0.099_388_884_897, 0.099_386_400_175, 0.099_383_915_515,
            0.099_381_430_917, 0.099_378_946_381, 0.099_376_461_908, 0.099_373_977_496,
            0.099_371_493_147, 0.099_369_008_859, 0.099_366_524_634, 0.099_364_040_471,
            0.099_361_556_370, 0.099_359_072_331, 0.099_356_588_354, 0.099_354_104_440,
            0.099_351_620_587, 0.099_349_136_796, 0.099_346_653_068, 0.099_344_169_402,
            0.099_341_685_798, 0.099_339_202_255, 0.099_336_718_775, 0.099_334_235_357,
            0.099_331_752_001, 0.099_329_268_708, 0.099_326_785_476, 0.099_324_302_306,
            0.099_321_819_199, 0.099_319_336_153, 0.099_316_853_170, 0.099_314_370_249,
            0.099_311_887_389, 0.099_309_404_592, 0.099_306_921_857, 0.099_304_439_184,
            0.099_301_956_573, 0.099_299_474_024, 0.099_296_991_537, 0.099_294_509_112,
            0.099_292_026_750, 0.099_289_544_449, 0.099_287_062_210, 0.099_284_580_034,
            0.099_282_097_919, 0.099_279_615_867, 0.099_277_133_876, 0.099_274_651_948,
            0.099_272_170_082, 0.099_269_688_278, 0.099_267_206_535, 0.099_264_724_855,
            0.099_262_243_237, 0.099_259_761_681, 0.099_257_280_187, 0.099_254_798_755,
        ];
        assert_eq!(schedule.periods.len(), 360);
        for (index, reference_sched) in scheduled.into_iter().enumerate() {
            let period = &schedule.periods[index];
            let flows = source
                .calculate_pool_flows(PoolFlowRequest {
                    state: &mut state,
                    instrument: &deal,
                    pay_date: period.get_payment_date(),
                    accrual_end: period.get_accrual_end(),
                    prev_date: period.get_accrual_start(),
                    seasoning: u32::try_from(index).expect("period")
                        ..u32::try_from(index + 1).expect("period"),
                    months_per_period: 1.0,
                    context: &market,
                })
                .expect("pool flows");
            let engine_sched = flows.scheduled_principal.amount();
            assert!(
                (engine_sched - reference_sched).abs() <= 1e-6 * reference_sched,
                "period {index} scheduled principal {engine_sched:.10} vs {reference_sched:.10}"
            );
        }
    }

    /// Loss allocation is junior-first by `payment_priority` (not seniority enum).
    #[test]
    fn loss_allocation_runs_junior_first_within_a_pari_passu_class() {
        let maturity = Date::from_calendar_date(2034, Month::January, 1).expect("date");
        let closing = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        let (pool, _) = level_pay_pool_and_tranches(maturity, 0.06, 1_000_000.0);

        // Two pari-passu Senior notes plus a Mezzanine and an Equity class —
        // the seniority enum cannot distinguish A-1 from A-2.
        let mk = |id: &str, seniority, attach: f64, detach: f64, bal: f64| {
            Tranche::new(
                id,
                attach,
                detach,
                seniority,
                Money::new(bal, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity,
            )
            .expect("tranche")
        };
        let tranches = TrancheStructure::new(vec![
            mk("A1", TrancheSeniority::Senior, 60.0, 100.0, 400_000.0),
            mk("A2", TrancheSeniority::Senior, 30.0, 60.0, 300_000.0),
            mk("B", TrancheSeniority::Mezzanine, 10.0, 30.0, 200_000.0),
            mk("E", TrancheSeniority::Equity, 0.0, 10.0, 100_000.0),
        ])
        .expect("structure");

        let state = SimulationState::new(&pool, &tranches, closing, closing, 0).expect("state");

        let order: Vec<&str> = state
            .loss_alloc_order
            .iter()
            .map(|&i| state.tranches.tranches[i].id.as_str())
            .collect();

        assert_eq!(
            order,
            vec!["E", "B", "A2", "A1"],
            "losses must be junior-first; within Senior, A2 before A1"
        );
    }

    /// Build a simple amortizing ABS with an optionally funded reserve account.
    fn reserve_account_deal(reserve: f64) -> StructuredCredit {
        let maturity = Date::from_calendar_date(2029, Month::January, 1).expect("valid date");
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::from((10_000_000_i64, Currency::USD)),
            0.06,
            maturity,
            DayCount::Thirty360,
        ));
        pool.reserve_account = Money::new(reserve, Currency::USD).expect("valid money fixture");
        let tranche = Tranche::new(
            "A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((10_000_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity,
        )
        .expect("tranche");
        let mut instrument = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Abs,
            crate::structured_credit::StandardDealParams {
                id: "ABS-RESERVE".into(),
                pool,
                tranches: TrancheStructure::new(vec![tranche]).expect("structure"),
                closing_date: cleanup_test_date(),
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        instrument.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        instrument.credit_model.default_spec =
            DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        instrument.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        instrument
    }

    /// Total cash distributed to every tranche over the life of a deal.
    fn total_distributed(instrument: &StructuredCredit) -> f64 {
        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("insert market curve");
        let results = instrument
            .run_simulation(&market, cleanup_test_date())
            .map(|run| run.tranches)
            .expect("simulation");
        let rows: Vec<_> = results
            .values()
            .flat_map(|tc| tc.cashflows.iter().copied())
            .collect();
        finstack_quant_cashflows::aggregation::cash_total(&rows, Currency::USD)
            .expect("distributed cash")
            .amount()
    }

    /// Build a deal with an excess-spread account and optional senior fees.
    fn excess_spread_deal(with_fees: bool) -> StructuredCredit {
        use crate::structured_credit::types::{ExcessSpreadSpec, WaterfallRules};
        let mut deal = reserve_account_deal(0.0);
        // Note coupon well below collateral, so genuine excess spread exists.
        deal.tranches.tranches[0].coupon = RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(2, 2),
        };
        deal.waterfall_rules = Some(WaterfallRules {
            excess_spread: Some(ExcessSpreadSpec {
                target_balance: Money::from((10_000_000_i64, Currency::USD)),
                trap_loss_decimal: None,
            }),
            ..Default::default()
        });
        if with_fees {
            deal = deal.with_standard_fees().expect("CLO starter fees");
        }
        deal
    }

    /// N7 — the spread account must reach the residual holder even when the
    /// most junior class is not labelled `Equity`.
    ///
    /// `release_spread_account` required a `TrancheSeniority::Equity` tranche
    /// and silently zeroed the balance otherwise — the same cash-sink class as
    /// the original reserve defect. A deal whose junior class is
    /// Subordinated is an ordinary structure and lost the whole balance.
    ///
    /// Only the junior tranche's SENIORITY LABEL differs between the two runs,
    /// so waterfall mechanics and payment ordering are identical and the
    /// comparison isolates the release path. (A with/without-account comparison
    /// would not: capturing surplus interest slows the turbo paydown, which
    /// legitimately changes lifetime totals.)
    #[test]
    fn spread_account_releases_to_a_non_equity_residual_holder() {
        use crate::structured_credit::types::{ExcessSpreadSpec, WaterfallRules};

        let build = |junior_seniority: TrancheSeniority| -> StructuredCredit {
            let maturity = Date::from_calendar_date(2029, Month::January, 1).expect("date");
            let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
            pool.assets.push(PoolAsset::fixed_rate_bond(
                "A1",
                Money::from((10_000_000_i64, Currency::USD)),
                0.06,
                maturity,
                DayCount::Thirty360,
            ));
            let mk = |id: &str, sen, attach: f64, detach: f64, bal: f64| {
                Tranche::new(
                    id,
                    attach,
                    detach,
                    sen,
                    Money::new(bal, Currency::USD).expect("valid money fixture"),
                    RateSpec::Fixed {
                        rate: rust_decimal::Decimal::new(2, 2),
                    },
                    maturity,
                )
                .expect("tranche")
            };
            let tranches = TrancheStructure::new(vec![
                mk("SR", TrancheSeniority::Senior, 20.0, 100.0, 8_000_000.0),
                mk("JR", junior_seniority, 0.0, 20.0, 2_000_000.0),
            ])
            .expect("structure");
            let mut deal = StructuredCredit::new_standard(
                crate::structured_credit::DealType::Abs,
                crate::structured_credit::StandardDealParams {
                    id: "ABS-SPREAD".into(),
                    pool,
                    tranches,
                    closing_date: cleanup_test_date(),
                    maturity,
                    discount_curve_id: "USD-OIS".into(),
                    calendar_id: None,
                },
            )
            .expect("valid structured-credit dates")
            .with_calendar_id("nyse");
            deal.credit_model.prepayment_spec =
                PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
            deal.credit_model.default_spec =
                DefaultModelSpec::constant_cdr(0.0).expect("valid model");
            deal.credit_model.recovery_spec =
                RecoveryModelSpec::constant(0.40, 0).expect("valid model");
            deal.waterfall_rules = Some(WaterfallRules {
                excess_spread: Some(ExcessSpreadSpec {
                    target_balance: Money::from((10_000_000_i64, Currency::USD)),
                    trap_loss_decimal: None,
                }),
                ..Default::default()
            });
            deal
        };

        // Five years of USD 50,000 monthly interest and the par balloon.
        for label in [TrancheSeniority::Equity, TrancheSeniority::Subordinated] {
            let cash = total_distributed(&build(label));
            assert!((cash - 13_000_000.0).abs() < 1e-6, "{label:?}: {cash}");
        }
    }

    /// N1 — excess-spread capture must rank senior fees ahead of note interest.
    ///
    /// `debt_interest_due` predated the fee tier and
    /// summed note coupon + deferred only, so the capture skimmed surplus the
    /// fee tier needed and the notes deferred despite ample excess spread.
    #[test]
    fn fee_aware_capture_does_not_starve_note_interest() {
        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("insert market curve");
        let results = (excess_spread_deal(true))
            .run_simulation(&market, cleanup_test_date())
            .map(|run| run.tranches)
            .expect("simulation");

        // The tranche is NOT pik_enabled, so its shortfalls land in
        // `total_deferred`. Reading `total_pik` here would pass vacuously.
        let total_deferred = results["A"].total_deferred.amount();
        assert!(
            total_deferred < 1.0,
            "6% collateral against a 2% coupon leaves ample spread for both the \
             fee tier and note interest, so the notes must not defer. Deferred \
             {total_deferred:.2} means the capture is skimming cash fees need (N1)."
        );
    }

    /// N1 — senior fees are real cash leaving the deal, so the notes receive
    /// strictly less once fees are charged.
    #[test]
    fn senior_fees_reduce_cash_reaching_the_notes() {
        let with_fees = total_distributed(&excess_spread_deal(true));
        let without_fees = total_distributed(&excess_spread_deal(false));
        // The USD 25,000 annual trustee fee and 50bp ACT/360 servicing
        // accrue for five years and 1,827 actual days respectively.
        assert!((without_fees - 13_000_000.0).abs() < 1e-6, "{without_fees}");
        assert!((with_fees - 12_621_250.0).abs() < 1e-6, "{with_fees}");
    }

    /// Funded reserve is released to investors (not destroyed as a sink).
    #[test]
    fn funded_reserve_account_is_released_to_investors_not_destroyed() {
        const RESERVE: f64 = 250_000.0;
        let without = total_distributed(&reserve_account_deal(0.0));
        let with = total_distributed(&reserve_account_deal(RESERVE));

        // Five years of 5% note coupons over 1,827 ACT/360 days.
        assert!((without - 12_537_500.0).abs() < 1e-6, "{without}");
        assert!((with - 12_787_500.0).abs() < 1e-6, "{with}");
    }

    /// Reserve is drawn to cover a current-period debt-interest shortfall.
    ///
    /// Asserts first-period interest (not lifetime totals): without a draw the
    /// shortfall is deferred and cured at maturity, so lifetime totals match.
    #[test]
    fn reserve_account_is_drawn_to_cover_interest_shortfall() {
        // USD 10m. January collateral accrues 30/360 at 6%. The
        // ACT/360 note accrues 31 days at 9% and draws the shortfall.
        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("market");
        for (reserve, expected) in [(0.0, 50_000.0), (250_000.0, 77_500.0)] {
            let mut deal = reserve_account_deal(reserve);
            deal.tranches.tranches[0].coupon = RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(9, 2),
            };
            let run = deal
                .run_simulation(&market, cleanup_test_date())
                .expect("simulation");
            let (day, interest) = run.tranches["A"]
                .interest_flows
                .first()
                .expect("first note interest");
            assert_eq!(*day, time::macros::date!(2024 - 02 - 01));
            assert!(
                (interest.amount() - expected).abs() < 1e-6,
                "interest {interest}"
            );
        }
    }

    /// A two-class CLO-shaped deal (senior note + equity) carrying enough
    /// collateral defaults to erode overcollateralization.
    fn oc_trigger_deal(
        triggers: Vec<crate::structured_credit::types::CoverageTestSpec>,
    ) -> StructuredCredit {
        let maturity = Date::from_calendar_date(2029, Month::January, 1).expect("valid date");
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::from((10_000_000_i64, Currency::USD)),
            0.08,
            maturity,
            DayCount::Thirty360,
        ));
        let senior = Tranche::new(
            "CLASS_A",
            20.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((8_000_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity,
        )
        .expect("senior");
        let equity = Tranche::new(
            "EQUITY",
            0.0,
            20.0,
            TrancheSeniority::Equity,
            Money::from((2_000_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .expect("equity");
        let mut instrument = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Clo,
            crate::structured_credit::StandardDealParams {
                id: "CLO-OC".into(),
                pool,
                tranches: TrancheStructure::new(vec![senior, equity]).expect("structure"),
                closing_date: cleanup_test_date(),
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        instrument.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        // Sustained defaults erode the pool and therefore the OC ratio.
        instrument.credit_model.default_spec =
            DefaultModelSpec::constant_cdr(0.05).expect("valid model");
        instrument.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        instrument.coverage_triggers = triggers;
        instrument
    }

    /// A three-class CLO (senior / mezzanine / equity) — the realistic shape,
    /// where a failing OC test has subordinated interest available to divert.
    fn clo_with_mezz(
        triggers: Vec<crate::structured_credit::types::CoverageTestSpec>,
    ) -> StructuredCredit {
        let maturity = Date::from_calendar_date(2029, Month::January, 1).expect("valid date");
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::from((10_000_000_i64, Currency::USD)),
            0.08,
            maturity,
            DayCount::Thirty360,
        ));
        let mk = |id: &str, seniority, attach: f64, detach: f64, bal: f64, rate: f64| {
            Tranche::new(
                id,
                attach,
                detach,
                seniority,
                Money::new(bal, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: finstack_quant_core::decimal::f64_to_decimal(rate)
                        .expect("exact fixture rate"),
                },
                maturity,
            )
            .expect("tranche")
        };
        let tranches = TrancheStructure::new(vec![
            mk(
                "CLASS_A",
                TrancheSeniority::Senior,
                30.0,
                100.0,
                7_000_000.0,
                0.05,
            ),
            mk(
                "CLASS_B",
                TrancheSeniority::Mezzanine,
                10.0,
                30.0,
                2_000_000.0,
                0.08,
            ),
            mk(
                "EQUITY",
                TrancheSeniority::Equity,
                0.0,
                10.0,
                1_000_000.0,
                0.0,
            ),
        ])
        .expect("structure");
        let mut instrument = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Clo,
            crate::structured_credit::StandardDealParams {
                id: "CLO-MEZZ".into(),
                pool,
                tranches,
                closing_date: cleanup_test_date(),
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        instrument.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        instrument.credit_model.default_spec =
            DefaultModelSpec::constant_cdr(0.03).expect("valid model");
        instrument.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        instrument.coverage_triggers = triggers;
        instrument
    }

    /// Failing OC test traps subordinated interest and accelerates senior principal.
    #[test]
    fn failing_oc_test_diverts_subordinated_interest_to_senior_principal() {
        use crate::structured_credit::types::CoverageTestSpec;

        let untriggered = clo_with_mezz(vec![]);
        // Pool 10M against 7M senior = 143% OC at closing. A 175% requirement
        // breaches from the first period.
        let triggered = clo_with_mezz(vec![CoverageTestSpec::oc("CLASS_A", 1.75)]);

        // Assert timing: excess cure cash returns to CLASS_B, so lifetime totals
        // can converge while the trap still delays subordinated interest.
        let interest_wal = |deal: &StructuredCredit, tranche: &str| -> f64 {
            let market = MarketContext::new()
                .insert(cleanup_discount_curve())
                .expect("insert market curve");
            let results = deal
                .run_simulation(&market, cleanup_test_date())
                .map(|run| run.tranches)
                .expect("simulation");
            let flows = &results
                .get(tranche)
                .expect("tranche results")
                .interest_flows;
            finstack_quant_cashflows::aggregation::repayment_life(
                flows.iter().copied(),
                cleanup_test_date(),
                Currency::USD,
                false,
            )
            .expect("interest payment timing")
            .expect("positive interest")
        };

        let mezz_wal_without = interest_wal(&untriggered, "CLASS_B");
        let mezz_wal_with = interest_wal(&triggered, "CLASS_B");
        assert!(
            mezz_wal_with > mezz_wal_without,
            "a breaching OC test must DEFER subordinated interest: CLASS_B \
             interest WAL was {mezz_wal_with:.4}y with the trigger vs \
             {mezz_wal_without:.4}y without. Equal values mean the cure has no \
             source — the test position is not placed between the senior and \
             subordinated interest tiers."
        );

        // Faster delevering reduces lifetime interest, so measure the senior
        // benefit through earlier principal rather than nominal cash.
        let senior_principal_wal = |deal: &StructuredCredit| -> f64 {
            let market = MarketContext::new()
                .insert(cleanup_discount_curve())
                .expect("insert market curve");
            let results = deal
                .run_simulation(&market, cleanup_test_date())
                .map(|run| run.tranches)
                .expect("simulation");
            crate::structured_credit::calculate_tranche_wal(
                &results["CLASS_A"],
                cleanup_test_date(),
            )
            .expect("senior principal WAL")
            .expect("positive repayments")
        };

        let wal_without = senior_principal_wal(&untriggered);
        let wal_with = senior_principal_wal(&triggered);
        assert!(
            wal_with < wal_without,
            "trapped subordinated interest must accelerate senior principal: \
             CLASS_A WAL was {wal_with:.4}y with the trigger vs \
             {wal_without:.4}y without"
        );
    }

    /// Interest-tier split is identity when no coverage test is failing.
    #[test]
    fn interest_tier_split_is_identity_without_triggers() {
        let deal = clo_with_mezz(vec![]);
        let waterfall = deal
            .create_waterfall()
            .expect("valid create_waterfall fixture");

        let tier_ids: Vec<&str> = waterfall.tiers.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            tier_ids,
            vec![
                "CLASS_A_interest",
                "CLASS_B_interest",
                "principal",
                "equity"
            ],
            "the standard waterfall must give every note its own interest tier \
             so coverage tests can sit between them"
        );

        // Interest recipients must still appear in payment_priority order
        // across the two tiers, which is what makes the split identity.
        let interest_order: Vec<String> = waterfall
            .tiers
            .iter()
            .filter(|t| t.id.ends_with("interest"))
            .flat_map(|t| t.recipients.iter().map(|r| r.id.clone()))
            .collect();
        assert_eq!(
            interest_order,
            vec![
                "CLASS_A_interest".to_string(),
                "CLASS_B_interest".to_string()
            ],
            "splitting must preserve the seniority ordering of interest payments"
        );
    }

    /// Deal-attached OC trigger is evaluated and reports a breach.
    #[test]
    fn oc_trigger_is_evaluated_and_reports_its_breach() {
        use crate::structured_credit::pricing::waterfall::WaterfallContext;
        use crate::structured_credit::pricing::waterfall::execute_waterfall;
        use crate::structured_credit::types::CoverageTestSpec;

        // A 150% OC requirement against a 10M pool supporting an 8M senior note
        // (125% at closing) is breached immediately.
        let deal = oc_trigger_deal(vec![CoverageTestSpec::oc("CLASS_A", 1.50)]);
        let waterfall = deal
            .create_waterfall()
            .expect("valid create_waterfall fixture");
        assert_eq!(
            waterfall.coverage_tests().count(),
            1,
            "deal trigger must reach the executing waterfall"
        );

        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("insert market curve");
        let ccy = Currency::USD;
        let pay = Date::from_calendar_date(2024, Month::April, 1).expect("date");
        let result = execute_waterfall(
            &waterfall,
            &deal.tranches,
            &deal.pool,
            WaterfallContext {
                available_cash: Money::from((500_000_i64, ccy)),
                interest_collections: Money::from((200_000_i64, ccy)),
                principal_collections: Money::from((300_000_i64, ccy)),
                payment_date: pay,
                accrual_end: pay,
                period_start: cleanup_test_date(),
                valuation_date: cleanup_test_date(),
                pool_balance: Money::from((10_000_000_i64, ccy)),
                market: &market,
                tranche_balances: None,
                opening_tranche_balances: None,
                asset_balances: None,
                live_collateral: None,
                special_serviced: None,
                deferred_interest: None,
                reserve_balance: Money::from((0_i64, ccy)),
                restricted_cash: Money::from((0_i64, Currency::USD)),
                defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
                recovery_proceeds: Money::from((0_i64, ccy)),
                floating_rate_shift: 0.0,
                equity_history: None,
                prior_breach_states: None,
            },
        )
        .expect("waterfall executes");

        let oc = result
            .coverage_tests
            .iter()
            .find(|(id, _, _)| id == "OC_CLASS_A")
            .expect("OC test must appear in the waterfall result");
        let (_, ratio, passing) = oc;
        let ratio = ratio.expect("the OC test has a claim");
        assert!(
            !passing,
            "OC ratio {ratio:.4} against a 1.50 requirement must breach"
        );
        assert!(
            (ratio - 1.2875).abs() < 0.05,
            "OC ratio must be ~(10M pool + 0.3M cash)/8M senior = 1.2875, got {ratio:.4}"
        );
    }

    /// Deal with no triggers reports no coverage tests.
    #[test]
    fn deal_without_triggers_reports_no_coverage_tests() {
        use crate::structured_credit::pricing::waterfall::WaterfallContext;
        use crate::structured_credit::pricing::waterfall::execute_waterfall;

        let deal = oc_trigger_deal(vec![]);
        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("insert market curve");
        let ccy = Currency::USD;
        let result = execute_waterfall(
            &deal
                .create_waterfall()
                .expect("valid create_waterfall fixture"),
            &deal.tranches,
            &deal.pool,
            WaterfallContext {
                available_cash: Money::from((500_000_i64, ccy)),
                interest_collections: Money::from((200_000_i64, ccy)),
                principal_collections: Money::from((300_000_i64, ccy)),
                payment_date: Date::from_calendar_date(2024, Month::April, 1).expect("date"),
                accrual_end: Date::from_calendar_date(2024, Month::April, 1).expect("date"),
                period_start: cleanup_test_date(),
                valuation_date: cleanup_test_date(),
                pool_balance: Money::from((10_000_000_i64, ccy)),
                market: &market,
                tranche_balances: None,
                opening_tranche_balances: None,
                asset_balances: None,
                live_collateral: None,
                special_serviced: None,
                deferred_interest: None,
                reserve_balance: Money::from((0_i64, ccy)),
                restricted_cash: Money::from((0_i64, Currency::USD)),
                defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
                recovery_proceeds: Money::from((0_i64, ccy)),
                floating_rate_shift: 0.0,
                equity_history: None,
                prior_breach_states: None,
            },
        )
        .expect("waterfall executes");

        assert!(
            result.coverage_tests.is_empty(),
            "deal with no triggers must run no coverage tests"
        );
    }

    /// Empty trigger list builds a waterfall with no coverage triggers.
    #[test]
    fn absent_coverage_triggers_are_identity() {
        let deal = oc_trigger_deal(vec![]);
        assert!(
            deal.coverage_triggers.is_empty(),
            "the default must be no triggers"
        );
        let waterfall = deal
            .create_waterfall()
            .expect("valid create_waterfall fixture");
        assert!(
            waterfall.coverage_tests().next().is_none(),
            "deal with no triggers must build a waterfall with none"
        );
    }

    /// Trigger naming an unknown tranche is rejected.
    #[test]
    fn coverage_trigger_for_unknown_tranche_is_rejected() {
        use crate::structured_credit::types::CoverageTestSpec;

        use finstack_quant_valuations_core::instruments::Instrument;

        let mut deal = oc_trigger_deal(vec![]);
        deal.coverage_triggers = vec![CoverageTestSpec::oc("NOT_A_TRANCHE", 1.2)];
        let err = deal
            .validate_invariants()
            .expect_err("a trigger naming an unknown tranche must be rejected");
        let msg = err.to_string();
        assert!(
            msg.contains("NOT_A_TRANCHE"),
            "the error must name the offending tranche; got: {msg}"
        );
    }

    /// Attached senior fees build a fee tier and pay service providers first.
    #[test]
    fn attached_fees_are_built_and_paid_ahead_of_the_notes() {
        let without = reserve_account_deal(0.0);
        let with_fees = reserve_account_deal(0.0)
            .with_standard_fees()
            .expect("starter fees");

        assert!(
            with_fees.fees.is_some(),
            "with_standard_fees must attach the deal-type calibration"
        );

        let fee_tiers = |deal: &StructuredCredit| {
            deal.create_waterfall()
                .expect("valid create_waterfall fixture")
                .tiers
                .iter()
                .filter(|t| t.id == "fees")
                .count()
        };
        assert_eq!(
            fee_tiers(&without),
            0,
            "a deal with no fees must have no fee tier"
        );
        assert_eq!(fee_tiers(&with_fees), 1, "fees must build a fee tier");

        // The first monthly ACT/360 accrual is 31 days. The trustee is
        // paid in twelve fixed installments. Servicing is annualized at 50bp.
        for (deal, fees, residual) in [
            (without, 0.0, 6_944.444_444_444_445),
            (with_fees, 6_388.888_888_888_889, 555.555_555_555_555_5),
        ] {
            let run = deal
                .run_simulation(&MarketContext::new(), cleanup_test_date())
                .expect("first payment");
            let first = &run.diagnostics.periods[0];
            assert_eq!(first.payment_date, time::macros::date!(2024 - 02 - 01));
            assert!((first.fees_paid.amount() - fees).abs() < 1e-6);
            let payments = first.waterfall.distributions().expect("payments");
            assert!((payments[&RecipientType::Equity].amount() - residual).abs() < 1e-6);
            assert!(
                (payments[&RecipientType::Tranche("A".into())].amount() - 43_055.555_555_555_555)
                    .abs()
                    < 1e-6
            );
            if deal.fees.is_some() {
                assert!(
                    (payments[&RecipientType::ServiceProvider("Trustee".into())].amount()
                        - 2_083.333_333_333_333_5)
                        .abs()
                        < 1e-6
                );
                assert!(
                    (payments[&RecipientType::ServiceProvider("Servicer".into())].amount()
                        - 4_305.555_555_555_556)
                        .abs()
                        < 1e-6
                );
            }
        }
    }

    // ── W-26: cleanup-call redemption must INCLUDE pending recoveries ───────

    /// Principal-only ABS with 30% annual defaults, 40% recovery and a
    /// 24-month lag. The senior debt retains par until legal final.
    fn cleanup_with_large_recovery_queue_deal(
        senior_face: i64,
        equity_face: i64,
        attachment: f64,
    ) -> StructuredCredit {
        let start = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
        // Long maturity so the deal runs to cleanup before expiring.
        let maturity = Date::from_calendar_date(2035, Month::January, 1).expect("valid date");
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::from((10_000_000_i64, Currency::USD)),
            0.0,
            maturity,
            DayCount::Thirty360,
        ));
        let senior = Tranche::new(
            "A",
            attachment,
            100.0,
            TrancheSeniority::Senior,
            Money::from((senior_face, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .expect("senior");
        let equity = Tranche::new(
            "E",
            0.0,
            attachment,
            TrancheSeniority::Equity,
            Money::from((equity_face, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .expect("equity");
        let mut instrument = StructuredCredit {
            cleanup_call_decimal: Some(0.10),
            liquidation_price_pct: Some(100.0),
            ..StructuredCredit::new_standard(
                crate::structured_credit::DealType::Abs,
                crate::structured_credit::StandardDealParams {
                    id: "ABS-BIG-RECOVERY-QUEUE".into(),
                    pool,
                    tranches: TrancheStructure::new(vec![senior, equity]).expect("structure"),
                    closing_date: start,
                    maturity,
                    discount_curve_id: "USD-OIS".into(),
                    calendar_id: None,
                },
            )
            .expect("valid structured-credit dates")
            .with_calendar_id("nyse")
        };
        instrument.credit_model.default_spec =
            DefaultModelSpec::constant_cdr(0.30).expect("valid model");
        instrument.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        instrument.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 24).expect("valid model");
        instrument
    }

    /// Record 14 item 4: pending recoveries are retained on their contractual
    /// lag schedule and are NOT monetized immediately at a cleanup call;
    /// without enough immediate sale proceeds to cover senior par, the
    /// optional cleanup is declined and the pending recovery tail settles on
    /// its lagged dates.
    #[test]
    fn cleanup_call_does_not_monetize_pending_recovery_queue() {
        let deal = cleanup_with_large_recovery_queue_deal(4_500_000, 5_500_000, 55.0);
        let run = deal
            .run_simulation(&MarketContext::new(), deal.closing_date)
            .expect("declined cleanup continues to maturity");
        let tranche = &run.tranches["A"];
        // Pending recoveries are NOT monetized at month 78; cleanup is declined
        // and the deal continues with recoveries settling on their contractual
        // lagged dates.
        assert_ne!(sources(&run), vec![NonWaterfallSource::Redemption]);
        assert!(
            tranche.cashflows.last().expect("final").0 > time::macros::date!(2030 - 08 - 01),
            "pending recoveries must continue past the ineligible cleanup date"
        );
    }

    #[test]
    fn cleanup_is_declined_when_pending_recoveries_cannot_cover_senior_par() {
        let deal = cleanup_with_large_recovery_queue_deal(8_000_000, 2_000_000, 20.0);
        let run = deal
            .run_simulation(&MarketContext::new(), deal.closing_date)
            .expect("unfunded cleanup");
        // The eleven-year 30% CDR balance plus 40% of all defaulted
        // principal falls short of USD 8m. The final claim settles in 2037.
        let tranche = &run.tranches["A"];
        assert_eq!(sources(&run), vec![NonWaterfallSource::RecoveryRelease]);
        assert_eq!(
            tranche.principal_flows.last().expect("tail recovery").0,
            time::macros::date!(2037 - 01 - 02)
        );
        assert!((tranche.total_principal.amount() - 4_118_639.604_58).abs() < 1e-6);
        assert!((tranche.total_writedown.amount() - 3_881_360.395_42).abs() < 1e-6);
        assert!(tranche.final_balance.amount().abs() < 1e-6);
    }

    /// Item 12 — interest must stop accruing when an asset defaults.
    ///
    /// A defaulting asset must not accrue the full period's interest on its
    /// full pre-default balance. With defaults assumed uniformly distributed
    /// over the period, the defaulting fraction `period_mdr` accrues on
    /// average HALF the period's interest, so total interest is scaled by
    /// `(1 − 0.5·period_mdr)`.
    ///
    /// White-box test: a single non-amortizing asset, two runs at the same
    /// balance/rate — one with zero default, one with a high MDR. The
    /// high-MDR run's interest must equal the zero-default interest times
    /// `(1 − 0.5·period_mdr)`, strictly less than the full accrual.
    #[test]
    fn interest_accrual_stops_at_default() {
        let closing = time::macros::date!(2024 - 01 - 01);
        let maturity = time::macros::date!(2034 - 01 - 01);
        let pay1 = time::macros::date!(2024 - 04 - 01);
        let balance = 1_000_000.0;
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "BND1",
            Money::from((1_000_000_i64, Currency::USD)),
            0.08,
            maturity,
            DayCount::Thirty360,
        ));
        let months_per_period = 3.0;
        let market = MarketContext::new();
        let make_tranches = || {
            let tranche = Tranche::new(
                "A",
                0.0,
                100.0,
                TrancheSeniority::Senior,
                Money::new(balance, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity,
            )
            .expect("tranche");
            TrancheStructure::new(vec![tranche]).expect("structure")
        };

        let one_period_interest = |mdr: f64, tranches: &TrancheStructure| -> f64 {
            let mut state =
                SimulationState::new(&pool, tranches, closing, closing, 0).expect("state");
            let flows = calculate_pool_flows_with_rates(RatedPoolFlowRequest {
                state: &mut state,
                pay_date: pay1,
                accrual_end: pay1,
                prev_date: closing,
                months_per_period,
                context: &market,
                rates: PoolFlowRates {
                    smm: 0.0,
                    mdr,
                    recovery_rate: super::super::recovery::RecoveryFactor::Rate(0.40),
                },
                asset_rates: AssetSeasonedRates::default(),
                copula_outcome: None,
                delinquency: None,
                special_servicing: SpecialServicingFees::default(),
                card: None,
            })
            .expect("flows");
            flows.interest.amount()
        };

        // Independent 30/360 quarter at 8% on USD 1m. With 10% monthly
        // defaults, 27.1% of opening principal earns half-period interest.
        let tranches = make_tranches();
        let full = one_period_interest(0.0, &tranches);
        let with_defaults = one_period_interest(0.1, &tranches);
        assert!((full - 20_000.0).abs() < 1.0);
        assert!((with_defaults - 17_290.0).abs() < 1.0);
    }

    /// Lagged recoveries still pending at simulation end are drained, not dropped.
    #[test]
    fn pending_recoveries_at_simulation_end_are_drained_not_dropped() {
        let closing = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("date");
        let face_senior = 90_000_000.0_f64;

        let build_deal = |lag_months: u32| {
            let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
            pool.assets.push(PoolAsset::fixed_rate_bond(
                "A1",
                Money::from((100_000_000_i64, Currency::USD)),
                0.06,
                maturity,
                DayCount::Thirty360,
            ));
            let tranches = TrancheStructure::new(vec![
                Tranche::new(
                    "A",
                    0.0,
                    90.0,
                    TrancheSeniority::Senior,
                    Money::new(face_senior, Currency::USD).expect("valid money fixture"),
                    RateSpec::Fixed {
                        rate: rust_decimal::Decimal::new(5, 2),
                    },
                    maturity,
                )
                .expect("senior"),
                Tranche::new(
                    "EQ",
                    90.0,
                    100.0,
                    TrancheSeniority::Equity,
                    Money::from((10_000_000_i64, Currency::USD)),
                    RateSpec::Fixed {
                        rate: rust_decimal::Decimal::new(0, 1),
                    },
                    maturity,
                )
                .expect("equity"),
            ])
            .expect("structure");
            let mut instrument = StructuredCredit::new_standard(
                crate::structured_credit::DealType::Abs,
                crate::structured_credit::StandardDealParams {
                    id: "ABS-TAIL-RECOVERY".into(),
                    pool,
                    tranches,
                    closing_date: closing,
                    maturity,
                    discount_curve_id: "USD-OIS".into(),
                    calendar_id: None,
                },
            )
            .expect("valid structured-credit dates")
            .with_calendar_id("nyse");
            // CDR 20%: defaults occur in every period including the final
            // year, so with a 12-month lag the queue is non-empty at the
            // final scheduled date. No prepayments, 40% recovery.
            instrument.credit_model.default_spec =
                DefaultModelSpec::constant_cdr(0.20).expect("valid model");
            instrument.credit_model.prepayment_spec =
                PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
            instrument.credit_model.recovery_spec =
                RecoveryModelSpec::constant(0.40, lag_months).expect("valid model");
            instrument
        };

        let market = MarketContext::new()
            .insert(cc_discount_curve())
            .expect("insert market curve");
        let run = |lag: u32| {
            simulate_with_source(
                &build_deal(lag),
                &market,
                closing,
                Some(&mut DeterministicPoolFlowSource),
            )
            .map(|run| run.tranches)
            .expect("simulation")
        };
        let lagged = run(12);
        let immediate = run(0);

        // Independent monthly schedule at 20% CDR and 40% recovery.
        // Equity absorbs the first USD 10m. Principal timing changes
        // while nominal cash including the 30/360 coupon is invariant.
        for results in [&lagged, &immediate] {
            let senior = &results["A"];
            assert!((senior.total_principal.amount() - 70_720_000.0).abs() < 1e-6);
            assert!((senior.total_writedown.amount() - 19_280_000.0).abs() < 1e-6);
            assert!(senior.final_balance.amount().abs() < 1e-6);
            let rows: Vec<_> = results
                .values()
                .flat_map(|r| r.cashflows.iter().copied())
                .collect();
            let cash = cash_total(&rows, Currency::USD).expect("deal cash");
            assert!(
                (cash.amount() - 83_841_976.206_869_29).abs() < 1e-6,
                "{cash}"
            );
        }
        assert_eq!(
            lagged["A"].principal_flows.last().expect("tail recovery").0,
            time::macros::date!(2028 - 01 - 04)
        );
        assert_eq!(
            immediate["A"].principal_flows.last().expect("maturity").0,
            time::macros::date!(2027 - 01 - 04)
        );
    }

    // ── Period waterfall detail and its reconciliation to tranche flows ──

    use super::super::diagnostics::tranche_credit_enhancement;
    use crate::structured_credit::types::CallAssumption;

    /// The records and the booked flows are the same `Money` values: float noise
    /// from summing them is the only allowed gap.
    const RECONCILE_TOLERANCE: f64 = 1e-6;

    fn sum_on(flows: &[(Date, Money)], date: Date) -> f64 {
        let rows: Vec<_> = flows.iter().copied().filter(|(d, _)| *d == date).collect();
        cash_total(&rows, Currency::USD)
            .expect("dated flows")
            .amount()
    }

    /// For every tranche and date: `payment_records` plus `non_waterfall_payments`
    /// equal the tranche's interest flows, its principal flows and its cashflows.
    fn assert_period_detail_reconciles(deal: &StructuredCredit, run: &SimulationRun) {
        let periods = &run.diagnostics.periods;
        for tranche in &deal.tranches.tranches {
            let id = tranche.id.as_str();
            let flows = &run.tranches[id];
            let key = if tranche.seniority == TrancheSeniority::Equity {
                RecipientType::Equity
            } else {
                RecipientType::Tranche(id.to_string())
            };
            let mut dates: Vec<Date> = flows
                .interest_flows
                .iter()
                .chain(&flows.principal_flows)
                .chain(&flows.cashflows)
                .map(|(date, _)| *date)
                .collect();
            dates.extend(periods.iter().map(|period| period.payment_date));
            dates.extend(
                periods
                    .iter()
                    .flat_map(|period| &period.non_waterfall_payments)
                    .map(|payment| payment.payment_date),
            );
            dates.sort();
            dates.dedup();
            for date in dates {
                let records: Vec<_> = periods
                    .iter()
                    .filter(|period| period.payment_date == date)
                    .flat_map(|period| &period.waterfall.payment_records)
                    .filter(|record| record.recipient == key)
                    .collect();
                let external: Vec<_> = periods
                    .iter()
                    .flat_map(|period| &period.non_waterfall_payments)
                    .filter(|payment| payment.payment_date == date && payment.tranche_id == id)
                    .collect();
                let waterfall = records.iter().map(|r| r.paid_amount);
                let waterfall_interest = records
                    .iter()
                    .filter(|r| !r.is_principal)
                    .map(|r| r.paid_amount);
                let waterfall_principal = records
                    .iter()
                    .filter(|r| r.is_principal)
                    .map(|r| r.paid_amount);
                let external_interest = external.iter().map(|p| p.interest);
                let external_principal = external.iter().map(|p| p.principal);
                let usd = Money::zero(Currency::USD);
                let interest = usd
                    .checked_sum_exact(waterfall_interest.chain(external_interest.clone()))
                    .expect("reported interest");
                let principal = usd
                    .checked_sum_exact(waterfall_principal.chain(external_principal.clone()))
                    .expect("reported principal");
                let cash = usd
                    .checked_sum_exact(waterfall.chain(external_interest).chain(external_principal))
                    .expect("reported cash");
                assert!(
                    (interest.amount() - sum_on(&flows.interest_flows, date)).abs()
                        <= RECONCILE_TOLERANCE
                );
                assert!(
                    (principal.amount() - sum_on(&flows.principal_flows, date)).abs()
                        <= RECONCILE_TOLERANCE
                );
                assert!(
                    (cash.amount() - sum_on(&flows.cashflows, date)).abs() <= RECONCILE_TOLERANCE
                );
            }
        }
    }

    fn run_reconciled(deal: &StructuredCredit) -> SimulationRun {
        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("insert market curve");
        let run = deal
            .run_simulation(&market, deal.closing_date)
            .expect("simulation");
        assert_period_detail_reconciles(deal, &run);
        run
    }

    fn sources(run: &SimulationRun) -> Vec<NonWaterfallSource> {
        let mut sources: Vec<NonWaterfallSource> = Vec::new();
        for payment in run
            .diagnostics
            .periods
            .iter()
            .flat_map(|period| &period.non_waterfall_payments)
        {
            if !sources.contains(&payment.source) {
                sources.push(payment.source);
            }
        }
        sources
    }

    /// `distributions` cannot be JSON, so the period keeps a projection.
    #[test]
    fn waterfall_distribution_recipient_maps_do_not_serialize_to_json() {
        let mut map = std::collections::BTreeMap::new();
        map.insert(
            RecipientType::Tranche("A".to_string()),
            Money::from((1_i64, Currency::USD)),
        );
        assert!(serde_json::to_string(&map).is_err());
    }

    /// The executor's own records reach the period: every tier's allocation and
    /// a paid coupon by name, and the interest/principal classification.
    #[test]
    fn period_waterfall_reports_who_was_paid() {
        let deal = clo_with_mezz(Vec::new());
        let run = run_reconciled(&deal);
        let first = &run.diagnostics.periods[0];
        let waterfall = &first.waterfall;
        assert!(waterfall.total_available.amount() > 0.0);
        assert!(!waterfall.tier_allocations.is_empty());
        let coupon = waterfall
            .payment_records
            .iter()
            .find(|record| {
                record.recipient == RecipientType::Tranche("CLASS_A".to_string())
                    && !record.is_principal
            })
            .expect("senior coupon");
        let booked = sum_on(&run.tranches["CLASS_A"].interest_flows, first.payment_date);
        // Senior ACT/360 coupon on USD 7m at 5%, first 91 days.
        assert!((booked - 88_472.222_222_222_22).abs() < RECONCILE_TOLERANCE);
        assert!((coupon.paid_amount.amount() - 88_472.222_222_222_22).abs() < RECONCILE_TOLERANCE);
        assert!(
            (coupon.requested_amount.amount() - 88_472.222_222_222_22).abs() < RECONCILE_TOLERANCE
        );
        assert_eq!(coupon.shortfall.amount(), 0.0);
        let parsed: PeriodDiagnostics =
            serde_json::from_str(&serde_json::to_string(first).expect("serialize"))
                .expect("deserialize");
        assert_eq!(&parsed, first);
    }

    /// A breached OC test's diversion is on the period, cash and all.
    #[test]
    fn period_waterfall_reports_a_diversion() {
        use crate::structured_credit::types::CoverageTestSpec;
        let deal = clo_with_mezz(vec![CoverageTestSpec::oc("CLASS_A", 2.0)]);
        let run = run_reconciled(&deal);
        let waterfall = &run.diagnostics.periods[0].waterfall;
        assert!(waterfall.had_diversions);
        // First-quarter interest, including mid-period default accrual,
        // left after paying the USD 7m senior coupon.
        assert!(
            (waterfall.diverted_cash.amount() - 110_769.189_505_927_35).abs() < 1e-6,
            "{:?}",
            waterfall.diverted_cash
        );
        assert_eq!(waterfall.diverted_amounts.len(), 1);
        assert!(
            (waterfall.diverted_amounts[0].amount.amount() - 110_769.189_505_927_35).abs() < 1e-6
        );
        assert!(
            waterfall
                .payment_records
                .iter()
                .any(|record| record.diverted)
        );
    }

    /// A clean-up call redeems the notes outside the waterfall.
    #[test]
    fn cleanup_call_redemption_is_recorded_on_the_last_period() {
        let run = run_reconciled(&cleanup_call_deal());
        assert_eq!(sources(&run), vec![NonWaterfallSource::Redemption]);
        let last = run.diagnostics.periods.last().expect("period");
        let redemption = &last.non_waterfall_payments[0];
        assert_eq!(redemption.tranche_id, "A");
        assert_eq!(redemption.payment_date, last.payment_date);
        assert!(redemption.principal.amount() > 0.0);
    }

    /// A deal call above par: the premium is interest, the surplus goes to the
    /// most junior class, and every class's record reconciles.
    #[test]
    fn deal_call_premium_and_surplus_reconcile() {
        let mut deal = clo_with_mezz(Vec::new());
        deal.liquidation_price_pct = Some(100.0);
        deal.call_assumption = Some(CallAssumption {
            date: Date::from_calendar_date(2026, Month::January, 1).expect("date"),
            price_pct: 101.0,
            scope: CallScope::Deal,
            after_early_amortization_months: None,
        });
        let run = run_reconciled(&deal);
        assert_eq!(sources(&run), vec![NonWaterfallSource::Redemption]);
        let payments = &run
            .diagnostics
            .periods
            .last()
            .expect("period")
            .non_waterfall_payments;
        let class_a = payments
            .iter()
            .find(|payment| payment.tranche_id == "CLASS_A")
            .expect("senior redeemed");
        assert!(class_a.interest.amount() > 0.0, "the premium is interest");
        assert!(
            payments
                .iter()
                .any(|payment| payment.tranche_id == "EQUITY")
        );
    }

    /// A funded reserve is released to the notes at deal end.
    #[test]
    fn terminal_reserve_release_is_recorded_on_the_last_period() {
        let run = run_reconciled(&reserve_account_deal(1_000_000.0));
        assert!(sources(&run).contains(&NonWaterfallSource::ReserveAccountRelease));
    }

    /// The excess-spread account is released at deal end, and a loss trap
    /// sends it to principal.
    #[test]
    fn terminal_spread_release_is_recorded_on_the_last_period() {
        let run = run_reconciled(&excess_spread_deal(false));
        assert!(sources(&run).contains(&NonWaterfallSource::SpreadAccountRelease));
    }

    /// Reserve interest routed to a tranche is on the period that earned it.
    #[test]
    fn reserve_interest_routed_to_a_tranche_is_recorded_on_each_period() {
        let mut deal = reserve_account_deal(1_000_000.0);
        deal.pool.reserve_account_rate = 0.04;
        deal.pool.reserve_interest_destination =
            crate::structured_credit::ReserveInterestDestination::Tranche {
                tranche_id: "A".to_string(),
            };
        let run = run_reconciled(&deal);
        for period in &run.diagnostics.periods[..run.diagnostics.periods.len() - 1] {
            let [payment] = period.non_waterfall_payments.as_slice() else {
                panic!("{}: expected one payment", period.payment_date);
            };
            assert_eq!(payment.source, NonWaterfallSource::ReserveInterest);
            assert_eq!(payment.payment_date, period.payment_date);
            assert!(payment.interest.amount() > 0.0);
        }
    }

    /// Recoveries still pending at deal end settle after the last period and
    /// carry their own later date on its record.
    #[test]
    fn recoveries_settling_after_the_last_period_carry_their_own_date() {
        let mut deal = clo_with_mezz(Vec::new());
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.20).expect("valid model");
        deal.credit_model.recovery_spec =
            RecoveryModelSpec::constant(0.40, 18).expect("valid model");
        let run = run_reconciled(&deal);
        let last = run.diagnostics.periods.last().expect("period");
        let later = last
            .non_waterfall_payments
            .iter()
            .filter(|payment| payment.source == NonWaterfallSource::RecoveryRelease)
            .find(|payment| payment.payment_date > last.payment_date);
        assert!(later.is_some(), "a recovery settles after the last period");
    }

    /// An incentive fee taken from a terminal release to equity is reported
    /// next to the net cash equity received.
    #[test]
    fn incentive_fee_on_a_terminal_release_is_reported_with_the_payment() {
        let mut deal = clo_with_mezz(Vec::new());
        deal.liquidation_price_pct = Some(100.0);
        deal.call_assumption = Some(CallAssumption {
            date: Date::from_calendar_date(2026, Month::January, 1).expect("date"),
            price_pct: 100.0,
            scope: CallScope::Deal,
            after_early_amortization_months: None,
        });
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        let mut fees = DealFees::clo_standard(Currency::USD).expect("CLO starter fees");
        fees.incentive_fee = Some(IncentiveFeeSpec {
            hurdle_irr: 0.0,
            share: 0.5,
        });
        deal.fees = Some(fees);
        let run = run_reconciled(&deal);
        let last = run.diagnostics.periods.last().expect("period");
        let payment = last
            .non_waterfall_payments
            .iter()
            .find(|p| p.tranche_id == "EQUITY" && p.incentive_fee.amount() > 0.0)
            .expect("equity fee");
        assert!(payment.incentive_fee.amount() <= last.fees_paid.amount());
    }

    /// With no payment period left, the settlement still has a record.
    #[test]
    fn deal_with_no_period_left_records_its_settlement() {
        let mut deal = reserve_account_deal(1_000_000.0);
        deal.pool.assets.clear();
        let run = run_reconciled(&deal);
        let [settlement] = run.diagnostics.periods.as_slice() else {
            panic!("one settlement record");
        };
        assert_eq!(
            sources(&run),
            vec![NonWaterfallSource::ReserveAccountRelease]
        );
        assert_eq!(settlement.waterfall.total_available.amount(), 0.0);
        assert_eq!(
            settlement.non_waterfall_payments[0].principal,
            Money::from((1_000_000_i64, Currency::USD))
        );
    }

    /// `CLASS_A` interest and sequential principal, then remaining cash to
    /// `CLASS_B`, optionally followed by a residual-holder tier.
    fn residual_to_class_b_deal(equity_tier: bool, principal_order: [&str; 2]) -> StructuredCredit {
        use crate::structured_credit::types::{
            PaymentCalculation, PaymentType, Recipient, Waterfall, WaterfallTier,
        };
        let mut deal = clo_with_mezz(Vec::new());
        let mut principal = WaterfallTier::new("principal", 2, PaymentType::Principal);
        for class in principal_order {
            principal = principal.add_recipient(Recipient::tranche_principal(
                format!("{class}_principal"),
                class,
                None,
            ));
        }
        let mut waterfall = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("interest", 1, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("a_interest", "CLASS_A")),
            )
            .add_tier(principal)
            .add_tier(
                WaterfallTier::new("residual", 3, PaymentType::Residual).add_recipient(
                    Recipient::new(
                        "b_residual",
                        RecipientType::Tranche("CLASS_B".to_string()),
                        PaymentCalculation::ResidualCash,
                    ),
                ),
            );
        if equity_tier {
            waterfall = waterfall.add_tier(
                WaterfallTier::new("equity", 4, PaymentType::Residual).add_recipient(
                    Recipient::new(
                        "equity",
                        RecipientType::Equity,
                        PaymentCalculation::ResidualCash,
                    ),
                ),
            );
        }
        deal.waterfall = Some(waterfall.validated().expect("waterfall"));
        deal
    }

    /// Residual cash paid to a debt class is a turbo: it reconciles as principal
    /// on every date, retires the balance and never exceeds it.
    #[test]
    fn residual_to_a_debt_class_pays_down_principal() {
        let deal = residual_to_class_b_deal(false, ["CLASS_A", "CLASS_B"]);
        let run = run_reconciled(&deal);
        let first = &run.diagnostics.periods[0];
        let date = first.payment_date;
        let flows = &run.tranches["CLASS_B"];
        let [record] = first
            .waterfall
            .payment_records
            .iter()
            .filter(|record| record.recipient == RecipientType::Tranche("CLASS_B".to_string()))
            .filter(|record| record.paid_amount.amount() > 0.0)
            .collect::<Vec<_>>()[..]
        else {
            panic!("one payment to CLASS_B");
        };
        assert!(record.is_principal);
        let paid = record.paid_amount.amount();
        assert!(paid > 0.0);
        assert!((paid - sum_on(&flows.cashflows, date)).abs() <= RECONCILE_TOLERANCE);
        assert!((paid - sum_on(&flows.principal_flows, date)).abs() <= RECONCILE_TOLERANCE);
        assert_eq!(sum_on(&flows.interest_flows, date), 0.0);
        // The cap reads the running balance, so payments spread over several
        // periods stop at the original balance only if each one retired it.
        assert!(flows.principal_flows.len() > 1);
        assert_eq!(flows.total_interest.amount(), 0.0);
        assert!((flows.total_principal.amount() - 2_000_000.0).abs() <= RECONCILE_TOLERANCE);
        let cash = cash_total(&flows.cashflows, Currency::USD)
            .expect("class B")
            .amount();
        assert!((cash - 2_000_000.0).abs() <= RECONCILE_TOLERANCE);
    }

    /// Cash paid in `period` to `recipient`, one entry per payment made.
    fn paid_to(period: &PeriodDiagnostics, recipient: &RecipientType) -> Vec<f64> {
        period
            .waterfall
            .payment_records
            .iter()
            .filter(|record| record.recipient == *recipient)
            .map(|record| record.paid_amount.amount())
            .filter(|paid| *paid > 0.0)
            .collect()
    }

    /// The turbo stops at the balance: within the period that retires the class,
    /// the cash above it reaches the next tier.
    #[test]
    fn residual_above_a_debt_balance_passes_to_the_next_tier() {
        let deal = residual_to_class_b_deal(true, ["CLASS_A", "CLASS_B"]);
        let run = run_reconciled(&deal);
        let class_b = RecipientType::Tranche("CLASS_B".to_string());
        assert!(
            run.diagnostics.periods.iter().any(|period| {
                !paid_to(period, &class_b).is_empty()
                    && !paid_to(period, &RecipientType::Equity).is_empty()
            }),
            "no period pays both the class and the tier after it"
        );
        let total = run.tranches["CLASS_B"].total_principal.amount();
        assert!((total - 2_000_000.0).abs() <= RECONCILE_TOLERANCE);
    }

    /// A class also paying down through an earlier principal tier takes only
    /// what is left of its balance from the residual tier, so it is never overpaid.
    #[test]
    fn residual_to_a_debt_class_nets_principal_paid_earlier_in_the_period() {
        let deal = residual_to_class_b_deal(false, ["CLASS_B", "CLASS_A"]);
        let run = run_reconciled(&deal);
        let class_b = RecipientType::Tranche("CLASS_B".to_string());
        let payments: Vec<Vec<f64>> = run
            .diagnostics
            .periods
            .iter()
            .map(|period| paid_to(period, &class_b))
            .collect();
        assert!(payments.iter().any(|paid| paid.len() == 2));
        let total = run.tranches["CLASS_B"].total_principal.amount();
        assert!((total - 2_000_000.0).abs() <= RECONCILE_TOLERANCE);
    }

    /// `CLASS_A` coupon and sequential principal, plus one extra recipient for
    /// `CLASS_B` in a tier funded after them.
    fn deal_paying_class_b(
        recipient_id: &str,
        calculation: crate::structured_credit::types::PaymentCalculation,
    ) -> StructuredCredit {
        use crate::structured_credit::types::{PaymentType, Recipient, WaterfallTier};
        let mut deal = residual_to_class_b_deal(false, ["CLASS_A", "CLASS_B"]);
        let waterfall = deal.waterfall.as_mut().expect("waterfall");
        waterfall.tiers[2] = WaterfallTier::new("residual", 3, PaymentType::Residual)
            .add_recipient(Recipient::new(
                recipient_id,
                RecipientType::Tranche("CLASS_B".to_string()),
                calculation,
            ));
        deal
    }

    /// A fixed amount used to reach `cashflows` alone: lifetime cash 3,000,000
    /// on a 2,000,000 note. The engine now refuses to price it, whichever path
    /// built the deal.
    #[test]
    fn simulation_rejects_a_fixed_amount_paid_to_a_debt_class() {
        use crate::structured_credit::types::PaymentCalculation;
        let deal = deal_paying_class_b(
            "b_extra",
            PaymentCalculation::FixedAmount {
                amount: Money::from((50_000_i64, Currency::USD)),
                rounding: None,
            },
        );
        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("insert market curve");
        let message = deal
            .run_simulation(&market, deal.closing_date)
            .expect_err("rejected")
            .to_string();
        assert!(message.contains("fixed_amount"), "{message}");
        assert!(message.contains("CLASS_B"), "{message}");
    }

    /// A coupon rounded up pays cents above the claim the engine computes
    /// unrounded. That cash is still interest, so no gap opens.
    #[test]
    fn coupon_rounded_above_its_claim_is_booked_as_interest() {
        use crate::structured_credit::types::{
            PaymentCalculation, PaymentType, Recipient, RoundingConvention, WaterfallTier,
        };
        let mut deal = residual_to_class_b_deal(true, ["CLASS_A", "CLASS_B"]);
        let waterfall = deal.waterfall.as_mut().expect("waterfall");
        waterfall.tiers[0] = WaterfallTier::new("interest", 1, PaymentType::Interest)
            .add_recipient(Recipient::new(
                "a_interest",
                RecipientType::Tranche("CLASS_A".to_string()),
                PaymentCalculation::TrancheInterest {
                    tranche_id: "CLASS_A".to_string(),
                    rounding: Some(RoundingConvention::Ceiling),
                },
            ));
        let run = run_reconciled(&deal);
        assert!(run.tranches["CLASS_A"].total_interest.amount() > 0.0);
    }

    /// Carryover the engine cannot settle against a balance is rejected: the
    /// tranche must accrue it and the recipient must carry the engine's id.
    #[test]
    fn simulation_rejects_carryover_with_no_balance_behind_it() {
        use crate::structured_credit::types::PaymentCalculation;
        let market = MarketContext::new()
            .insert(cleanup_discount_curve())
            .expect("insert market curve");
        for recipient_id in ["b_extra", "net_wac_carryover_CLASS_B"] {
            let deal = deal_paying_class_b(
                recipient_id,
                PaymentCalculation::NetWacCarryover {
                    tranche_id: "CLASS_B".to_string(),
                    amount: Money::from((10_000_i64, Currency::USD)),
                },
            );
            let message = deal
                .run_simulation(&market, deal.closing_date)
                .expect_err("rejected")
                .to_string();
            assert!(message.contains("net_wac_carryover_CLASS_B"), "{message}");
        }
    }

    /// The carryover the validation admits: a capped class accruing it, repaid
    /// under the engine's recipient id, reconciles as interest.
    #[test]
    fn carryover_a_custom_waterfall_repays_reconciles_as_interest() {
        use crate::structured_credit::types::{
            AfcSpec, PaymentCalculation, PaymentType, Recipient, WaterfallRules, WaterfallTier,
        };
        let mut deal = deal_paying_class_b(
            "net_wac_carryover_CLASS_B",
            PaymentCalculation::NetWacCarryover {
                tranche_id: "CLASS_B".to_string(),
                amount: Money::from((0_i64, Currency::USD)),
            },
        );
        let waterfall = deal.waterfall.as_mut().expect("waterfall");
        waterfall.tiers[0] = WaterfallTier::new("interest", 1, PaymentType::Interest)
            .add_recipient(Recipient::tranche_interest("a_interest", "CLASS_A"))
            .add_recipient(Recipient::tranche_interest("b_interest", "CLASS_B"));
        deal.waterfall_rules = Some(WaterfallRules {
            afc: Some(AfcSpec {
                capped_tranches: vec!["CLASS_B".to_string()],
                net_wac_fee_bp: Some(100.0),
                carryover: true,
            }),
            ..WaterfallRules::default()
        });
        let run = run_reconciled(&deal);
        let class_b = RecipientType::Tranche("CLASS_B".to_string());
        let repaid = run
            .diagnostics
            .periods
            .iter()
            .flat_map(|period| &period.waterfall.payment_records)
            .filter(|record| {
                record.recipient == class_b && record.recipient_id == "net_wac_carryover_CLASS_B"
            })
            .any(|record| record.paid_amount.amount() > 0.0);
        assert!(repaid);
    }

    // ── First coverage breach and credit enhancement ─────────────────────

    fn breach<'a>(run: &'a SimulationRun, test_id: &str) -> &'a CoverageTestBreach {
        run.diagnostics
            .first_breaches
            .iter()
            .find(|breach| breach.test_id == test_id)
            .expect("test listed")
    }

    /// A pool eroding through an OC level: the first failing period is reported,
    /// not the first period and not a later one.
    #[test]
    fn first_breach_is_the_first_failing_period() {
        use crate::structured_credit::types::CoverageTestSpec;
        let mut deal = oc_trigger_deal(vec![CoverageTestSpec::oc("CLASS_A", 1.20)]);
        // No recovery cash pays the senior note down, so the ratio only erodes.
        deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");
        let run = run_reconciled(&deal);
        let tests: Vec<(Date, bool)> = run
            .diagnostics
            .periods
            .iter()
            .flat_map(|period| {
                period
                    .coverage_tests
                    .iter()
                    .map(|test| (period.payment_date, test.passing))
            })
            .collect();
        let failing = tests
            .iter()
            .position(|(_, passing)| !passing)
            .expect("the test fails");
        assert!(failing > 0, "the test passes at first");
        assert_eq!(
            breach(&run, "OC_CLASS_A").first_breach,
            Some(tests[failing].0)
        );
    }

    /// A test that never fails is still listed, with no date.
    #[test]
    fn first_breach_is_none_when_the_test_always_passes() {
        use crate::structured_credit::types::CoverageTestSpec;
        let mut deal = oc_trigger_deal(vec![CoverageTestSpec::oc("CLASS_A", 1.01)]);
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        let run = run_reconciled(&deal);
        assert_eq!(
            run.diagnostics.first_breaches,
            vec![CoverageTestBreach {
                test_id: "OC_CLASS_A".to_string(),
                first_breach: None,
            }]
        );
    }

    /// One entry per test, sorted by id; none for a deal without tests.
    #[test]
    fn first_breaches_are_sorted_by_test_id() {
        use crate::structured_credit::types::CoverageTestSpec;
        let deal = clo_with_mezz(vec![
            CoverageTestSpec::oc("CLASS_B", 1.01),
            CoverageTestSpec::oc("CLASS_A", 1.01),
            CoverageTestSpec::ic("CLASS_A", 1.01),
        ]);
        let run = run_reconciled(&deal);
        let ids: Vec<&str> = run
            .diagnostics
            .first_breaches
            .iter()
            .map(|breach| breach.test_id.as_str())
            .collect();
        assert_eq!(ids, vec!["IC_CLASS_A", "OC_CLASS_A", "OC_CLASS_B"]);
        assert!(
            run_reconciled(&clo_with_mezz(Vec::new()))
                .diagnostics
                .first_breaches
                .is_empty()
        );
    }

    /// A tranche trigger that diverts nothing never reaches `coverage_tests`,
    /// and its first breach is still reported under its trigger id.
    #[test]
    fn tranche_trigger_without_a_diversion_reports_its_first_breach() {
        use crate::structured_credit::types::{CoverageTrigger, TriggerConsequence};
        let mut deal = clo_with_mezz(Vec::new());
        deal.tranches.tranches[0].oc_trigger = Some(CoverageTrigger::new(
            2.0,
            TriggerConsequence::StopReinvestment,
        ));
        let run = run_reconciled(&deal);
        let first = &run.diagnostics.periods[0];
        assert!(first.coverage_tests.is_empty());
        assert_eq!(
            breach(&run, "OC_CLASS_A_trigger").first_breach,
            Some(first.payment_date)
        );
    }

    /// A diverting trigger reports one entry under one id, whichever source saw it.
    #[test]
    fn diverting_tranche_trigger_has_one_entry() {
        use crate::structured_credit::types::{CoverageTrigger, TriggerConsequence};
        let mut deal = clo_with_mezz(Vec::new());
        deal.tranches.tranches[0].oc_trigger = Some(CoverageTrigger::new(
            2.0,
            TriggerConsequence::DivertCashFlow,
        ));
        let run = run_reconciled(&deal);
        let first = &run.diagnostics.periods[0];
        assert_eq!(first.coverage_tests[0].test_id, "OC_CLASS_A_trigger");
        assert_eq!(run.diagnostics.first_breaches.len(), 1);
        assert_eq!(
            breach(&run, "OC_CLASS_A_trigger").first_breach,
            Some(first.payment_date)
        );
    }

    /// 7M / 2M / 1M notes over 10M of collateral: 30%, 10%, 0%.
    #[test]
    fn credit_enhancement_matches_a_hand_calculation() {
        let mut deal = clo_with_mezz(Vec::new());
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        let run = run_reconciled(&deal);
        let first = &run.diagnostics.periods[0];
        assert_eq!(first.pool_balance.amount(), 10_000_000.0);
        let values: Vec<(&str, f64)> = first
            .credit_enhancement
            .iter()
            .map(|ce| (ce.tranche_id.as_str(), ce.credit_enhancement))
            .collect();
        assert_eq!(
            values,
            vec![("CLASS_A", 0.3), ("CLASS_B", 0.1), ("EQUITY", 0.0)]
        );
    }

    /// With prepayments and defaults: `(pool − notes at or ahead) ÷ pool` on the
    /// balances the row and the tranche flows report at that period's end.
    #[test]
    fn credit_enhancement_follows_end_of_period_balances() {
        let mut deal = clo_with_mezz(Vec::new());
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        let run = run_reconciled(&deal);
        let period = &run.diagnostics.periods[3];
        // Independent four-quarter roll-forward at 3% CDR and 20% CPR,
        // with 40% immediate recovery. Class A has USD 4,925,960.97
        // outstanding and B is still at USD 2m, on USD 7.76m collateral.
        assert!((period.pool_balance.amount() - 7_760_000.0).abs() < 1e-6);
        assert!(
            (period.credit_enhancement[0].credit_enhancement - 0.365_211_215_442_162_84).abs()
                < 1e-9
        );
        assert!(
            (period.credit_enhancement[1].credit_enhancement - 0.107_479_256_679_276_21).abs()
                < 1e-9
        );
    }

    /// The step-down trigger reads the recorded function's senior value.
    #[test]
    fn step_down_metric_is_the_senior_tranche_credit_enhancement() {
        let deal = clo_with_mezz(Vec::new());
        let mut state = SimulationState::new(
            &deal.pool,
            &deal.tranches,
            deal.closing_date,
            deal.closing_date,
            0,
        )
        .expect("state");
        state.principal_funding_account = Money::from((500_000_i64, Currency::USD));
        let senior = deal
            .tranches
            .tranches
            .iter()
            .find(|tranche| tranche.id.as_str() == "CLASS_A")
            .expect("senior");
        let value = tranche_credit_enhancement(&state, senior);
        assert_eq!(value, 0.333_333_333_333_333_3);
        assert_eq!(step_down_metrics(&state).credit_enhancement, Some(value));
    }

    /// Two `Senior` classes and a mezzanine under a `MinCreditEnhancement`
    /// trigger of `level`. `TrancheStructure::new` ranks A1 ahead of A2.
    fn same_seniority_deal(level: f64) -> StructuredCredit {
        let mut deal = clo_with_mezz(Vec::new());
        let maturity = deal.maturity;
        let mk = |id: &str, seniority, attach: f64, detach: f64, bal: f64, rate: f64| {
            Tranche::new(
                id,
                attach,
                detach,
                seniority,
                Money::new(bal, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: finstack_quant_core::decimal::f64_to_decimal(rate)
                        .expect("exact fixture rate"),
                },
                maturity,
            )
            .expect("tranche")
        };
        deal.tranches = TrancheStructure::new(vec![
            mk(
                "A1",
                TrancheSeniority::Senior,
                60.0,
                100.0,
                4_000_000.0,
                0.05,
            ),
            mk(
                "A2",
                TrancheSeniority::Senior,
                30.0,
                60.0,
                3_000_000.0,
                0.05,
            ),
            mk(
                "B",
                TrancheSeniority::Mezzanine,
                10.0,
                30.0,
                2_000_000.0,
                0.08,
            ),
            mk("EQ", TrancheSeniority::Equity, 0.0, 10.0, 1_000_000.0, 0.0),
        ])
        .expect("structure");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        deal.waterfall_rules = Some(crate::structured_credit::WaterfallRules {
            step_down: Some(crate::structured_credit::StepDownSpec {
                step_down_date: deal.closing_date,
                triggers: vec![
                    crate::structured_credit::StepDownTrigger::MinCreditEnhancement(level),
                ],
            }),
            ..Default::default()
        });
        deal
    }

    fn state_of(deal: &StructuredCredit) -> SimulationState<'_> {
        SimulationState::new(
            &deal.pool,
            &deal.tranches,
            deal.closing_date,
            deal.closing_date,
            0,
        )
        .expect("state")
    }

    /// `TrancheStructure::new` and deserialization give same-seniority classes
    /// distinct priorities, so the trigger subtracts A1 alone: the sharing of
    /// `tranche_credit_enhancement` moved no value for any deal built that way.
    #[test]
    fn same_seniority_classes_stay_ranked_so_the_trigger_value_is_the_first_class_alone() {
        let deal = same_seniority_deal(0.45);
        assert_eq!(
            deal.tranches
                .tranches
                .iter()
                .map(|t| t.payment_priority)
                .collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        let state = state_of(&deal);
        assert_eq!(step_down_metrics(&state).credit_enhancement, Some(0.60));
        // The step-down is in effect because the trigger reads 0.60 and not 0.30:
        // on the first payment date principal reaches the classes behind A1.
        let run = run_reconciled(&deal);
        let first_date = run.diagnostics.periods[0].payment_date;
        assert!(sum_on(&run.tranches["A1"].principal_flows, first_date) > 0.0);
        assert!(sum_on(&run.tranches["A2"].principal_flows, first_date) > 0.0);
    }

    /// Priorities tied by writing the public field (no constructor, wire form or
    /// binding does) are the one place the two formulas differ.
    #[test]
    fn tied_priorities_written_by_hand_subtract_every_tied_class() {
        let mut deal = same_seniority_deal(0.45);
        deal.tranches.tranches[1].payment_priority = 1;
        let state = state_of(&deal);
        assert_eq!(step_down_metrics(&state).credit_enhancement, Some(0.30));
    }

    /// A retired note leaves its OC and IC tests with no claim: the record states
    /// no ratio or cushion, and the test still passes.
    #[test]
    fn a_retired_note_has_no_ratio_or_cushion() {
        use crate::structured_credit::types::CoverageTestSpec;
        let mut deal = clo_with_mezz(vec![
            CoverageTestSpec::oc("CLASS_A", 1.2),
            CoverageTestSpec::ic("CLASS_A", 1.1),
            CoverageTestSpec::oc("CLASS_B", 1.1),
        ]);
        deal.tranches.tranches[0].current_balance = Money::from((0_i64, Currency::USD));
        let run = run_reconciled(&deal);
        let tests = &run.diagnostics.periods[0].coverage_tests;
        let retired: Vec<_> = tests
            .iter()
            .filter(|test| test.test_id.contains("CLASS_A"))
            .collect();
        assert_eq!(retired.len(), 2);
        for test in retired {
            assert_eq!(test.ratio, None, "{}", test.test_id);
            assert_eq!(test.cushion, None, "{}", test.test_id);
            assert!(test.passing, "{}", test.test_id);
        }
        let live = tests
            .iter()
            .find(|test| test.test_id.contains("CLASS_B"))
            .expect("CLASS_B test");
        assert_eq!(
            live.cushion.expect("claim outstanding"),
            live.ratio.expect("claim outstanding") - live.trigger_level
        );
        let json = serde_json::to_value(&run.diagnostics.periods[0].coverage_tests).expect("json");
        assert!(
            json.as_array()
                .expect("rows")
                .iter()
                .any(|row| row["ratio"].is_null())
        );
    }
}
