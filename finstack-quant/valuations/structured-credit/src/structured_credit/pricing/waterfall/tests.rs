use super::allocation::{to_currency_units, to_currency_units_floor, water_fill_allocation};
use super::*;
use crate::structured_credit::types::{CoverageTestAction, RecipientType, WaterfallDistribution};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::market_data::context::MarketContext;

#[cfg(test)]
mod to_currency_units_tests {
    use super::{to_currency_units, to_currency_units_floor};
    use crate::structured_credit::pricing::waterfall::{WaterfallContext, execute_waterfall};
    use crate::structured_credit::types::{
        AllocationMode, AssetPool, DealType, PaymentType, Recipient, TrancheStructure, Waterfall,
        WaterfallTier,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use rust_decimal::Decimal;
    use std::str::FromStr;
    use time::Month;

    #[test]
    fn rejects_overflow_beyond_representable_units() {
        assert!(to_currency_units(100_000_000_000_000_000.0, 100.0).is_err());
    }

    #[test]
    fn rejects_invalid_scale() {
        assert!(to_currency_units(1.0, 0.0).is_err());
        assert!(to_currency_units(1.0, -1.0).is_err());
    }

    #[test]
    fn floor_never_rounds_up_sub_cent_decimal_and_preserves_exact_cents() {
        assert_eq!(
            to_currency_units_floor(Decimal::from_str("100.005").expect("dec"), 2).expect("units"),
            10_000
        );
        assert_eq!(
            to_currency_units_floor(Decimal::from_str("100.0099").expect("dec"), 2).expect("units"),
            10_000
        );
        // `1.13_f64 * 100.0` evaluates to `112.99999999999999` in binary float;
        // exact Decimal scaling must keep 113 cents.
        assert_eq!(
            to_currency_units_floor(Decimal::from_str("1.13").expect("dec"), 2).expect("units"),
            113
        );
    }

    #[test]
    fn pro_rata_tier_with_sub_cent_available_does_not_over_allocate() {
        let date = Date::from_calendar_date(2025, Month::January, 15).expect("date");
        let start = Date::from_calendar_date(2024, Month::December, 15).expect("date");
        let wf = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("fees", 1, PaymentType::Fee)
                    .allocation_mode(AllocationMode::ProRata)
                    .add_recipient(Recipient::fixed_fee(
                        "f1",
                        "fee_1",
                        Money::from_decimal(
                            Decimal::from_str("100.00").expect("dec"),
                            Currency::USD,
                        ),
                    ))
                    .add_recipient(Recipient::fixed_fee(
                        "f2",
                        "fee_2",
                        Money::from_decimal(
                            Decimal::from_str("100.00").expect("dec"),
                            Currency::USD,
                        ),
                    )),
            )
            .validated()
            .expect("valid waterfall");
        let available =
            Money::from_decimal(Decimal::from_str("100.005").expect("dec"), Currency::USD);
        let pool = AssetPool::new("P", DealType::Abs, Currency::USD);
        let tranche = crate::structured_credit::types::Tranche::new(
            "A",
            0.0,
            100.0,
            crate::structured_credit::types::TrancheSeniority::Senior,
            Money::from((100_i64, Currency::USD)),
            finstack_quant_cashflows::builder::RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            date,
        )
        .expect("tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("tranches");
        let market = MarketContext::new();
        let res = execute_waterfall(
            &wf,
            &tranches,
            &pool,
            WaterfallContext {
                available_cash: available,
                interest_collections: available,
                principal_collections: Money::zero(Currency::USD),
                payment_date: date,
                accrual_end: date,
                period_start: start,
                valuation_date: start,
                pool_balance: Money::zero(Currency::USD),
                market: &market,
                tranche_balances: None,
                opening_tranche_balances: None,
                asset_balances: None,
                live_collateral: None,
                special_serviced: None,
                deferred_interest: None,
                reserve_balance: Money::zero(Currency::USD),
                restricted_cash: Money::zero(Currency::USD),
                defaulted_collateral_value: Money::zero(Currency::USD),
                recovery_proceeds: Money::zero(Currency::USD),
                floating_rate_shift: 0.0,
                equity_history: None,
                prior_breach_states: None,
            },
        )
        .expect("execute waterfall");

        assert_eq!(
            res.tier_allocations[0].1.amount_decimal(),
            Decimal::from_str("100.00").expect("dec")
        );
        assert_eq!(
            res.remaining_interest.amount_decimal(),
            Decimal::from_str("0.005").expect("dec")
        );
    }
}

#[cfg(test)]
mod coverage_position_tests {
    //! Positional coverage tests: a `PaymentType::CoverageTest` tier can only
    //! divert the interest still undistributed at its position, so a test on
    //! a junior class never traps a senior class's coupon. The IC cure-sizing
    //! rules (recipient order, out-of-denominator recipients) are covered at
    //! the `CoverageTest::calculate` level in `coverage_tests.rs`.
    use super::WaterfallContext;
    use super::execute_waterfall;
    use crate::structured_credit::types::{
        AllocationMode, AssetPool, AssetType, CoverageTestSpec, DealType, PaymentCalculation,
        PaymentType, PoolAsset, Recipient, RecipientType, Tranche, TrancheSeniority,
        TrancheStructure, Waterfall, WaterfallTier,
    };
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CreditRating, InstrumentId};
    use time::Month;

    fn usd(amount: f64) -> Money {
        Money::new(amount, Currency::USD).expect("valid money fixture")
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2031, Month::January, 1).expect("date")
    }

    fn pool_with(balance: f64) -> AssetPool {
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.assets.push(PoolAsset {
            day_count: finstack_quant_core::dates::DayCount::Act360,
            id: InstrumentId::new("ASSET_0"),
            asset_type: AssetType::FirstLienLoan {},
            balance: usd(balance),
            rate: 0.08,
            spread_bp: Some(400.0),
            forward_curve_id: None,
            index_floor_bp: None,
            reset_lag_days: None,
            maturity: maturity(),
            rating: Some(CreditRating::BB),
            industry: Some("Technology".into()),
            obligor_id: Some("OBLIGOR_0".into()),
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
        pool
    }

    fn tranche(id: &str, a: f64, d: f64, sen: TrancheSeniority, bal: f64, cpn: f64) -> Tranche {
        Tranche::new(
            id,
            a,
            d,
            sen,
            usd(bal),
            RateSpec::Fixed {
                rate: finstack_quant_core::decimal::f64_to_decimal(cpn)
                    .expect("exact fixture rate"),
            },
            maturity(),
        )
        .expect("tranche")
    }

    fn context<'a>(
        market: &'a MarketContext,
        cash: f64,
        interest: f64,
        principal: f64,
        pool_balance: f64,
    ) -> WaterfallContext<'a> {
        let payment_date = Date::from_calendar_date(2024, Month::April, 1).expect("date");
        let period_start = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        WaterfallContext {
            available_cash: usd(cash),
            interest_collections: usd(interest),
            principal_collections: usd(principal),
            payment_date,
            accrual_end: payment_date,
            period_start,
            valuation_date: period_start,
            pool_balance: usd(pool_balance),
            market,
            tranche_balances: None,
            opening_tranche_balances: None,
            asset_balances: None,
            live_collateral: None,
            special_serviced: None,
            deferred_interest: None,
            reserve_balance: usd(0.0),
            restricted_cash: usd(0.0),
            defaulted_collateral_value: usd(0.0),
            recovery_proceeds: usd(0.0),
            floating_rate_shift: 0.0,
            equity_history: None,
            prior_breach_states: None,
        }
    }

    fn assert_coupon(result: &super::WaterfallDistribution, recipient_id: &str, expected: f64) {
        let mut records = result
            .payment_records
            .iter()
            .filter(|r| r.recipient_id == recipient_id);
        let coupon = records.next().expect("coupon payment");
        assert!(!coupon.is_principal);
        assert!(
            (coupon.paid_amount.amount() - expected).abs() < 1e-6,
            "{coupon:?}"
        );
        assert!(
            records.next().is_none(),
            "duplicate coupon for {recipient_id}"
        );
    }

    /// A test after Class B's interest can trap Class C's coupon and the
    /// residual, never Class A's or B's.
    #[test]
    fn test_after_a_junior_class_leaves_senior_coupons_intact() {
        let pool = pool_with(120_000_000.0);
        let tranches = TrancheStructure::new(vec![
            tranche("A", 0.0, 60.0, TrancheSeniority::Senior, 60_000_000.0, 0.05),
            tranche(
                "B",
                60.0,
                80.0,
                TrancheSeniority::Mezzanine,
                20_000_000.0,
                0.07,
            ),
            tranche(
                "C",
                80.0,
                100.0,
                TrancheSeniority::Subordinated,
                20_000_000.0,
                0.10,
            ),
        ])
        .expect("structure");
        // Collateral 120M + 0 principal cash against A + B = 80M gives 1.50,
        // so a 1.60 test on B fails while everything is otherwise healthy.
        let waterfall = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("a_interest", 1, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("a_int", "A")),
            )
            .add_tier(
                WaterfallTier::new("b_interest", 2, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("b_int", "B")),
            )
            .add_tier(WaterfallTier::coverage_tests(
                "b_coverage",
                3,
                vec![CoverageTestSpec::oc("B", 1.60)],
            ))
            .add_tier(
                WaterfallTier::new("c_interest", 4, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("c_int", "C")),
            )
            .add_tier(
                WaterfallTier::new("principal", 5, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal("a_prin", "A", None))
                    .add_recipient(Recipient::tranche_principal("b_prin", "B", None))
                    .add_recipient(Recipient::tranche_principal("c_prin", "C", None)),
            )
            .add_tier(
                WaterfallTier::new("equity", 6, PaymentType::Residual).add_recipient(
                    Recipient::new(
                        "equity_dist",
                        RecipientType::Equity,
                        PaymentCalculation::ResidualCash,
                    ),
                ),
            )
            .validated()
            .expect("waterfall");
        let market = MarketContext::new();
        let result = execute_waterfall(
            &waterfall,
            &tranches,
            &pool,
            context(&market, 3_000_000.0, 3_000_000.0, 0.0, 120_000_000.0),
        )
        .expect("waterfall execution");

        let oc = result
            .coverage_tests
            .iter()
            .find(|(id, _, _)| id == "OC_B")
            .expect("OC_B evaluated");
        assert!(!oc.2, "the B test must fail (ratio {:?})", oc.1);
        assert!(result.had_diversions);

        // Jan 1–Apr 1 2024 ACT/360 coupons on USD 60m at 5% and 20m at 7%.
        assert_coupon(&result, "a_int", 758_333.333_333_333);
        assert_coupon(&result, "b_int", 353_888.888_888_889);
        // Record 11 item 2: unfunded recipients emit explicit zero-paid rows.
        let distributions = result.distributions().expect("distributions");
        assert_eq!(
            distributions
                .get(&RecipientType::Tranche("C".into()))
                .copied(),
            Some(Money::from((0_i64, Currency::USD)))
        );
        let principal = result.principal_distributions().expect("principal");
        assert!(
            (principal[&RecipientType::Tranche("A".into())].amount() - 1_887_777.777_777_778).abs()
                < 1e-6
        );
        assert!((result.diverted_cash.amount() - 1_887_777.777_777_778).abs() < 1e-6);
    }

    /// W-21: an IC-only breach diverts the interest below the test position.
    #[test]
    fn ic_only_breach_diverts_interest_below_the_test() {
        let pool = pool_with(500_000_000.0);
        let tranches = TrancheStructure::from_balances(vec![
            tranche(
                "CLASS_A",
                0.0,
                76.9,
                TrancheSeniority::Senior,
                100_000_000.0,
                0.05,
            ),
            tranche(
                "CLASS_B",
                76.9,
                100.0,
                TrancheSeniority::Subordinated,
                30_000_000.0,
                0.08,
            ),
        ])
        .expect("structure");
        let waterfall = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("a_interest", 1, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("class_a_int", "CLASS_A")),
            )
            // OC 1.05 passes easily (500M collateral); IC 1.20 fails because
            // collections (1.4M) do not cover 1.2 × A's 1.25M coupon.
            .add_tier(WaterfallTier::coverage_tests(
                "a_coverage",
                2,
                vec![
                    CoverageTestSpec::oc("CLASS_A", 1.05),
                    CoverageTestSpec::ic("CLASS_A", 1.20),
                ],
            ))
            .add_tier(
                WaterfallTier::new("b_interest", 3, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("class_b_int", "CLASS_B")),
            )
            .add_tier(
                WaterfallTier::new("principal", 4, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal(
                        "class_a_prin",
                        "CLASS_A",
                        None,
                    ))
                    .add_recipient(Recipient::tranche_principal(
                        "class_b_prin",
                        "CLASS_B",
                        None,
                    )),
            )
            .add_tier(
                WaterfallTier::new("equity", 5, PaymentType::Residual).add_recipient(
                    Recipient::new(
                        "equity_dist",
                        RecipientType::Equity,
                        PaymentCalculation::ResidualCash,
                    ),
                ),
            )
            .validated()
            .expect("waterfall");
        let market = MarketContext::new();
        let result = execute_waterfall(
            &waterfall,
            &tranches,
            &pool,
            context(
                &market,
                21_300_000.0,
                1_400_000.0,
                19_900_000.0,
                500_000_000.0,
            ),
        )
        .expect("waterfall execution");

        let oc = result
            .coverage_tests
            .iter()
            .find(|(id, _, _)| id == "OC_CLASS_A")
            .expect("OC result present");
        let ic = result
            .coverage_tests
            .iter()
            .find(|(id, _, _)| id == "IC_CLASS_A")
            .expect("IC result present");
        assert!(oc.2, "OC test should pass (ratio {:?})", oc.1);
        assert!(!ic.2, "IC test should fail (ratio {:?})", ic.1);

        // The 91-day ACT/360 coupon leaves USD 136,111.11 for diversion
        // alongside the USD 19.9m of principal collections.
        assert_coupon(&result, "class_a_int", 1_263_888.888_888_889);
        assert!((result.diverted_cash.amount() - 136_111.111_111_111).abs() < 1e-6);
        let principal = result.principal_distributions().expect("principal");
        assert!(
            (principal[&RecipientType::Tranche("CLASS_A".into())].amount() - 20_036_111.111_111_11)
                .abs()
                < 1e-6
        );
        let distributions = result.distributions().expect("distributions");
        assert_eq!(
            distributions
                .get(&RecipientType::Tranche("CLASS_B".into()))
                .copied(),
            Some(Money::from((0_i64, Currency::USD)))
        );
    }

    /// Two tests at one position share the senior balances they de-lever, so
    /// the binding cure is the maximum, not the sum.
    #[test]
    fn coverage_cures_at_one_position_are_not_summed() {
        let pool = pool_with(118_000_000.0);
        let tranches = TrancheStructure::from_balances(vec![
            tranche(
                "CLASS_A",
                0.0,
                77.0,
                TrancheSeniority::Senior,
                100_000_000.0,
                0.05,
            ),
            tranche(
                "CLASS_B",
                77.0,
                100.0,
                TrancheSeniority::Subordinated,
                30_000_000.0,
                0.08,
            ),
        ])
        .expect("structure");
        let waterfall = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("interest", 1, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("class_a_int", "CLASS_A"))
                    .add_recipient(Recipient::tranche_interest("class_b_int", "CLASS_B")),
            )
            // Numerator = 118M collateral + 20M principal cash = 138M.
            // CLASS_A denominator 100M (1.38) breaches 1.39; CLASS_B
            // denominator 130M (1.06) breaches 1.07 by more.
            .add_tier(WaterfallTier::coverage_tests(
                "coverage",
                2,
                vec![
                    CoverageTestSpec::oc("CLASS_A", 1.39),
                    CoverageTestSpec::oc("CLASS_B", 1.07),
                ],
            ))
            .add_tier(
                WaterfallTier::new("principal", 3, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal(
                        "class_a_prin",
                        "CLASS_A",
                        Some(usd(99_000_000.0)),
                    ))
                    .add_recipient(Recipient::tranche_principal(
                        "class_b_prin",
                        "CLASS_B",
                        None,
                    )),
            )
            .add_tier(
                WaterfallTier::new("equity", 4, PaymentType::Residual).add_recipient(
                    Recipient::new(
                        "equity_dist",
                        RecipientType::Equity,
                        PaymentCalculation::ResidualCash,
                    ),
                ),
            )
            .validated()
            .expect("waterfall");
        let market = MarketContext::new();
        let result = execute_waterfall(
            &waterfall,
            &tranches,
            &pool,
            context(
                &market,
                45_000_000.0,
                25_000_000.0,
                20_000_000.0,
                118_000_000.0,
            ),
        )
        .expect("waterfall execution");

        let failing = result
            .coverage_tests
            .iter()
            .filter(|(_, _, passing)| !passing)
            .count();
        assert_eq!(
            failing, 2,
            "both OC tests must breach: {:?}",
            result.coverage_tests
        );

        // With USD 138m collateral the debt ceilings are 99,280,575.54 at
        // 139% OC and 128,971,962.62 at 107% OC. The B test binds.
        assert_coupon(&result, "class_a_int", 1_263_888.888_888_889);
        assert_coupon(&result, "class_b_int", 606_666.666_666_667);
        assert!((result.diverted_cash.amount() - 1_028_037.383_177_57).abs() < 1e-6);
    }

    /// Principal paid by a diversion is netted by the regular principal tier.
    #[test]
    fn diversion_never_over_pays_senior_principal() {
        let pool = pool_with(20_000_000.0);
        let class_a_balance = 3_000_000.0;
        let tranches = TrancheStructure::new(vec![
            tranche(
                "CLASS_A",
                0.0,
                10.0,
                TrancheSeniority::Senior,
                class_a_balance,
                0.05,
            ),
            tranche(
                "CLASS_B",
                10.0,
                100.0,
                TrancheSeniority::Subordinated,
                27_000_000.0,
                0.08,
            ),
        ])
        .expect("structure");
        let waterfall = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("interest", 1, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("class_a_int", "CLASS_A"))
                    .add_recipient(Recipient::tranche_interest("class_b_int", "CLASS_B")),
            )
            // Collateral 20M + 9M cash against the 30M stack breaches 1.20.
            .add_tier(WaterfallTier::coverage_tests(
                "coverage",
                2,
                vec![CoverageTestSpec::oc("CLASS_B", 1.20)],
            ))
            .add_tier(
                WaterfallTier::new("principal", 3, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal(
                        "class_a_prin",
                        "CLASS_A",
                        None,
                    ))
                    .add_recipient(Recipient::tranche_principal(
                        "class_b_prin",
                        "CLASS_B",
                        None,
                    )),
            )
            .add_tier(
                WaterfallTier::new("equity", 4, PaymentType::Residual).add_recipient(
                    Recipient::new(
                        "equity_dist",
                        RecipientType::Equity,
                        PaymentCalculation::ResidualCash,
                    ),
                ),
            )
            .validated()
            .expect("waterfall");
        let market = MarketContext::new();
        let result = execute_waterfall(
            &waterfall,
            &tranches,
            &pool,
            context(
                &market,
                10_000_000.0,
                1_000_000.0,
                9_000_000.0,
                20_000_000.0,
            ),
        )
        .expect("waterfall execution");

        assert!(result.had_diversions, "the OC breach must divert");
        assert!(
            result.diverted_cash.amount() > 0.0,
            "interest left after the coupons must reach A principal"
        );
        let principal = result.principal_distributions().expect("principal");
        assert!(
            (principal[&RecipientType::Tranche("CLASS_A".into())].amount() - 3_000_000.0).abs()
                < 1e-6
        );
    }

    /// A `Reinvest` test retains the diverted interest as principal proceeds
    /// instead of paying notes.
    #[test]
    fn reinvest_action_retains_diverted_interest_as_principal() {
        let pool = pool_with(100_000_000.0);
        let tranches = TrancheStructure::new(vec![
            tranche(
                "CLASS_A",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                80_000_000.0,
                0.05,
            ),
            tranche(
                "CLASS_B",
                80.0,
                100.0,
                TrancheSeniority::Subordinated,
                20_000_000.0,
                0.08,
            ),
        ])
        .expect("structure");
        let waterfall = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("interest", 1, PaymentType::Interest)
                    .add_recipient(Recipient::tranche_interest("class_a_int", "CLASS_A"))
                    .add_recipient(Recipient::tranche_interest("class_b_int", "CLASS_B")),
            )
            // 100M against 100M of notes fails a 1.05 reinvestment OC test.
            .add_tier(WaterfallTier::coverage_tests(
                "reinvestment_oc",
                2,
                vec![CoverageTestSpec {
                    action: super::CoverageTestAction::Reinvest,
                    ..CoverageTestSpec::oc("CLASS_B", 1.05)
                }],
            ))
            .add_tier(
                WaterfallTier::new("principal", 3, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal(
                        "class_a_prin",
                        "CLASS_A",
                        Some(usd(80_000_000.0)),
                    )),
            )
            .add_tier(
                WaterfallTier::new("equity", 4, PaymentType::Residual).add_recipient(
                    Recipient::new(
                        "equity_dist",
                        RecipientType::Equity,
                        PaymentCalculation::ResidualCash,
                    ),
                ),
            )
            .validated()
            .expect("waterfall");
        let market = MarketContext::new();
        let result = execute_waterfall(
            &waterfall,
            &tranches,
            &pool,
            context(&market, 2_500_000.0, 2_500_000.0, 0.0, 100_000_000.0),
        )
        .expect("waterfall execution");

        // The 91-day ACT/360 coupons leave the remaining interest in the
        // principal account for reinvestment.
        assert_coupon(&result, "class_a_int", 1_011_111.111_111_111);
        assert_coupon(&result, "class_b_int", 404_444.444_444_444);
        assert!((result.remaining_principal.amount() - 1_084_444.444_444_444).abs() < 1e-6);
        let principal = result.principal_distributions().expect("principal");
        assert_eq!(
            principal
                .get(&RecipientType::Tranche("CLASS_A".into()))
                .copied(),
            Some(Money::from((0_i64, Currency::USD)))
        );
        assert_eq!(
            result
                .distributions()
                .expect("distributions")
                .get(&RecipientType::Equity)
                .copied(),
            Some(Money::from((0_i64, Currency::USD)))
        );
        assert!(
            result
                .diverted_amounts
                .iter()
                .any(|record| record.target_tranche == "principal_account")
        );
    }

    /// A fee tier ranked behind note interest is junior to the IC claim and
    /// must not reduce its numerator.
    #[test]
    fn coverage_economics_late_junior_fee_is_not_deducted_from_ic_numerator() {
        let pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        let tranches = TrancheStructure::new(vec![tranche(
            "CLASS_A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            100_000.0,
            0.05,
        )])
        .expect("structure");
        let build = |late_fee: Option<f64>| {
            let mut builder = Waterfall::new(Currency::USD)
                .add_tier(
                    WaterfallTier::new("note_interest", 1, PaymentType::Interest)
                        .add_recipient(Recipient::tranche_interest("class_a_interest", "CLASS_A")),
                )
                .add_tier(WaterfallTier::coverage_tests(
                    "coverage",
                    2,
                    vec![CoverageTestSpec::ic("CLASS_A", 1.0)],
                ));
            if let Some(amount) = late_fee {
                builder = builder.add_tier(
                    WaterfallTier::new("junior_fee", 3, PaymentType::Fee).add_recipient(
                        Recipient::fixed_fee("junior_fee_recipient", "junior_manager", usd(amount)),
                    ),
                );
            }
            builder.validated().expect("waterfall")
        };
        let market = MarketContext::new();
        let ratio = |late_fee| {
            execute_waterfall(
                &build(late_fee),
                &tranches,
                &pool,
                context(&market, 2_000.0, 2_000.0, 0.0, 100_000.0),
            )
            .expect("waterfall execution")
            .coverage_tests
            .into_iter()
            .find(|(id, _, _)| id == "IC_CLASS_A")
            .expect("IC result")
            .1
            .expect("the IC test has a claim")
        };
        // USD 2,000 of income covers the 91-day ACT/360 note coupon.
        assert!((ratio(None) - 1.582_417_582_417_582_3).abs() < 1e-12);
        assert!((ratio(Some(500.0)) - 1.582_417_582_417_582_3).abs() < 1e-12);
    }
}

#[cfg(test)]
mod water_fill_tests {
    use super::*;
    use crate::structured_credit::types::{
        AllocationMode, AssetPool, DealType, PaymentType, Recipient, Tranche, TrancheSeniority,
        TrancheStructure, Waterfall, WaterfallTier,
    };
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::money::Money;
    use time::Month;

    /// The waterfall must report its OWN interest/principal split.
    ///
    /// `distributions` keys a tranche's interest and principal under the same
    /// `RecipientType::Tranche(id)`, so the engine's Step 5 had to reconstruct
    /// the split by assuming interest is satisfied first. That reclassified
    /// principal as interest whenever a tranche carried a shortfall — the exact
    /// state an OC cure addresses — leaving the balance unretired so the cure
    /// could not de-lever the ratio it was sized to fix.
    ///
    /// This pins the contract that removes the guesswork: for a tranche paid
    /// from BOTH an interest tier and a principal tier, `distributions` holds
    /// the total while `principal_distributions` holds only the principal.
    #[test]
    fn distribution_reports_the_principal_portion_separately() {
        let ccy = Currency::USD;
        let payment_date = Date::from_calendar_date(2024, Month::April, 1).expect("date");
        let period_start = Date::from_calendar_date(2024, Month::January, 1).expect("date");

        let tranche = Tranche::new(
            "A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((1_000_000_i64, ccy)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("date"),
        )
        .expect("tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("structure");

        let waterfall = Waterfall::new(ccy)
            .add_tier(
                WaterfallTier::new("interest", 1, PaymentType::Interest)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_interest("A_int", "A")),
            )
            .add_tier(
                WaterfallTier::new("principal", 2, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal("A_prin", "A", None)),
            )
            .validated()
            .expect("valid waterfall");

        let market = MarketContext::new();
        let result = execute_waterfall(
            &waterfall,
            &tranches,
            &AssetPool::new("POOL", DealType::Clo, ccy),
            WaterfallContext {
                available_cash: Money::from((300_000_i64, ccy)),
                interest_collections: Money::from((13_000_i64, ccy)),
                principal_collections: Money::from((287_000_i64, ccy)),
                payment_date,
                accrual_end: payment_date,
                period_start,
                valuation_date: period_start,
                pool_balance: Money::from((1_000_000_i64, ccy)),
                market: &market,
                tranche_balances: None,
                opening_tranche_balances: None,
                asset_balances: None,
                live_collateral: None,
                special_serviced: None,
                deferred_interest: None,
                reserve_balance: Money::from((0_i64, ccy)),
                restricted_cash: Money::from((0_i64, ccy)),
                defaulted_collateral_value: Money::from((0_i64, ccy)),
                recovery_proceeds: Money::from((0_i64, ccy)),
                floating_rate_shift: 0.0,
                equity_history: None,
                prior_breach_states: None,
            },
        )
        .expect("waterfall executes");

        let key = RecipientType::Tranche("A".to_string());
        let total = result
            .distributions()
            .expect("distributions")
            .get(&key)
            .copied()
            .expect("tranche paid")
            .amount();
        let principal = result
            .principal_distributions()
            .expect("principal_distributions")
            .get(&key)
            .copied()
            .expect("tranche principal")
            .amount();

        // The 91-day ACT/360 note coupon is paid from the interest account.
        let interest = result
            .payment_records
            .iter()
            .find(|r| r.recipient_id == "A_int")
            .expect("interest payment");
        assert!((interest.paid_amount.amount() - 12_638.888_888_889).abs() < 1e-6);
        assert!((principal - 287_000.0).abs() < 1e-6);
        assert!((total - 299_638.888_888_889).abs() < 1e-6);
    }

    use super::water_fill_allocation;

    /// The subordination-inversion case: a small-balance senior carrying a large
    /// weight must not leak its capped excess to the residual tier; the freed
    /// units water-fill onto the outstanding junior.
    #[test]
    fn capped_senior_excess_redistributes_to_junior() {
        // available = 100 units; senior weight 0.8 but cap 10; junior weight 0.2
        // cap 1000. Senior takes 10, junior absorbs the remaining 90.
        let alloc = water_fill_allocation(100, &[0.8, 0.2], &[10, 1000]).unwrap();
        assert_eq!(alloc, vec![10, 90]);
    }

    /// Equal-weight pro-rata with unequal balances: the small recipient is
    /// capped and the large recipient takes the rest — nothing leaks.
    #[test]
    fn equal_weight_unequal_caps_no_leak() {
        let alloc = water_fill_allocation(100, &[1.0, 1.0], &[10, 1000]).unwrap();
        assert_eq!(alloc, vec![10, 90]);
    }

    /// When every recipient's request is fully covered (available >= total
    /// requested), each receives exactly its cap and the rest stays unplaced
    /// (to flow to the next tier).
    #[test]
    fn all_requests_covered_leaves_residual() {
        let alloc = water_fill_allocation(100, &[1.0, 1.0], &[30, 40]).unwrap();
        assert_eq!(alloc, vec![30, 40]);
    }

    /// Conservation under tight caps: the allocation never exceeds total_units
    /// and never exceeds any per-recipient cap.
    #[test]
    fn conserves_and_respects_caps() {
        let caps = [13, 27, 5, 200];
        let alloc = water_fill_allocation(101, &[0.4, 0.3, 0.2, 0.1], &caps).unwrap();
        assert_eq!(alloc, [13, 27, 5, 56]);
    }

    /// All-zero weights on open recipients are rejected instead of mapped to
    /// equal weights (Rec 11).
    #[test]
    fn zero_weights_are_rejected() {
        let err = water_fill_allocation(10, &[0.0, 0.0], &[100, 100])
            .expect_err("all-zero weights must be rejected");
        assert!(err.to_string().contains("positive total weight"));
    }

    /// Regression test: exact water-filling locks only capped recipients and
    /// floors once at the end, avoiding the in-loop flooring defect.
    #[test]
    fn water_fill_floors_only_after_locking_capped_recipients() {
        // Exact unconstrained shares: 5 * [1/9, 2/9, 6/9] = [0.556, 1.111, 3.333].
        // Index 2 hits cap 3 -> remaining 2 split [1, 2] = [0.667, 1.333] -> [1, 1, 3].
        // (Flooring inside the loop gave [0, 1, 3] leaving 1 -> [0, 2, 3].)
        let alloc = water_fill_allocation(5, &[1.0, 2.0, 6.0], &[10, 10, 3]).unwrap();
        assert_eq!(alloc, vec![1, 1, 3]);
    }

    /// Cash conservation across an interest-only period (no tranche receives
    /// principal) and a sequential paydown period where Senior A receives
    /// principal while Mezzanine B receives zero principal (and only B has a
    /// carried deferred-interest entry).
    #[test]
    fn cash_conservation_when_some_tranches_receive_zero_principal() {
        let ccy = Currency::USD;
        let period_start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let payment_date = Date::from_calendar_date(2025, Month::April, 1).expect("date");

        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("date");
        let tranche_a = Tranche::new(
            "A",
            20.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((1_000_000_i64, ccy)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(4, 2),
            },
            maturity,
        )
        .expect("tranche A");
        let tranche_b = Tranche::new(
            "B",
            0.0,
            20.0,
            TrancheSeniority::Mezzanine,
            Money::from((250_000_i64, ccy)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(8, 2),
            },
            maturity,
        )
        .expect("tranche B");
        let tranches = TrancheStructure::new(vec![tranche_a, tranche_b]).expect("structure");

        let waterfall = Waterfall::new(ccy)
            .add_tier(
                WaterfallTier::new("interest", 1, PaymentType::Interest)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_interest("A_int", "A"))
                    .add_recipient(Recipient::tranche_interest("B_int", "B")),
            )
            .add_tier(
                WaterfallTier::new("principal", 2, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal("A_prin", "A", None))
                    .add_recipient(Recipient::tranche_principal("B_prin", "B", None)),
            )
            .validated()
            .expect("valid waterfall");

        let market = MarketContext::new();
        let pool = AssetPool::new("POOL", DealType::Clo, ccy);

        // Period 1: interest-only cashflow — neither A nor B receives principal.
        let io_result = execute_waterfall(
            &waterfall,
            &tranches,
            &pool,
            WaterfallContext {
                available_cash: Money::from((15_000_i64, ccy)),
                interest_collections: Money::from((15_000_i64, ccy)),
                principal_collections: Money::from((0_i64, ccy)),
                payment_date,
                accrual_end: payment_date,
                period_start,
                valuation_date: period_start,
                pool_balance: Money::from((1_250_000_i64, ccy)),
                market: &market,
                tranche_balances: None,
                opening_tranche_balances: None,
                asset_balances: None,
                live_collateral: None,
                special_serviced: None,
                deferred_interest: None,
                reserve_balance: Money::from((0_i64, ccy)),
                restricted_cash: Money::from((0_i64, ccy)),
                defaulted_collateral_value: Money::from((0_i64, ccy)),
                recovery_proceeds: Money::from((0_i64, ccy)),
                floating_rate_shift: 0.0,
                equity_history: None,
                prior_breach_states: None,
            },
        )
        .expect("IO waterfall executes");

        let key_a = RecipientType::Tranche("A".to_string());
        let key_b = RecipientType::Tranche("B".to_string());
        let io_dists = io_result.distributions().expect("io distributions");
        let io_prins = io_result
            .principal_distributions()
            .expect("io principal distributions");
        assert_eq!(io_dists.len(), 2);
        assert!((io_dists[&key_a].amount() - 10_000.0).abs() < 1e-6);
        assert!((io_dists[&key_b].amount() - 5_000.0).abs() < 1e-6);
        assert_eq!(io_result.remaining_cash.amount(), 0.0);
        // Record 11 item 2: `allocate_sequential` emits explicit zero-paid
        // rows for remaining unfunded recipients rather than omitting them.
        assert_eq!(
            io_prins.get(&key_a).copied(),
            Some(Money::from((0_i64, ccy)))
        );
        assert_eq!(
            io_prins.get(&key_b).copied(),
            Some(Money::from((0_i64, ccy)))
        );

        // Period 2: partial principal paydown — A receives principal, B receives
        // zero principal, and only B carries deferred interest (A is absent).
        let mut deferred = FxHashMap::default();
        deferred.insert("B".to_string(), Money::from((500_i64, ccy)));

        let p2_result = execute_waterfall(
            &waterfall,
            &tranches,
            &pool,
            WaterfallContext {
                available_cash: Money::from((120_000_i64, ccy)),
                interest_collections: Money::from((20_000_i64, ccy)),
                principal_collections: Money::from((100_000_i64, ccy)),
                payment_date,
                accrual_end: payment_date,
                period_start,
                valuation_date: period_start,
                pool_balance: Money::from((1_250_000_i64, ccy)),
                market: &market,
                tranche_balances: None,
                opening_tranche_balances: None,
                asset_balances: None,
                live_collateral: None,
                special_serviced: None,
                deferred_interest: Some(&deferred),
                reserve_balance: Money::from((0_i64, ccy)),
                restricted_cash: Money::from((0_i64, ccy)),
                defaulted_collateral_value: Money::from((0_i64, ccy)),
                recovery_proceeds: Money::from((0_i64, ccy)),
                floating_rate_shift: 0.0,
                equity_history: None,
                prior_breach_states: None,
            },
        )
        .expect("period 2 waterfall executes");

        let p2_dists = p2_result.distributions().expect("p2 distributions");
        let p2_prins = p2_result
            .principal_distributions()
            .expect("p2 principal distributions");
        assert_eq!(p2_dists.len(), 2);
        assert!((p2_dists[&key_a].amount() - 110_000.0).abs() < 1e-6);
        assert!((p2_prins[&key_a].amount() - 100_000.0).abs() < 1e-6);
        assert!((p2_result.remaining_cash.amount() - 4_500.0).abs() < 1e-6);
        assert_eq!(
            p2_prins.get(&key_b).copied(),
            Some(Money::from((0_i64, ccy))),
            "mezzanine B receives zero principal while senior A is still outstanding"
        );
        // B receives its quarterly coupon (250k * 8% * 90/360 = 5,000) + 500 carried deferred interest.
        let b_total = p2_dists.get(&key_b).expect("B interest paid").amount();
        assert!(
            (b_total - 5_500.0).abs() < 1e-6,
            "B total interest with deferred carry should be 5,500, got {b_total}"
        );
    }

    #[test]
    fn water_fill_rejects_all_zero_weights_even_when_cash_exceeds_caps() {
        let err = super::super::allocation::water_fill_allocation(25, &[0.0, 0.0], &[10, 10])
            .expect_err("all-zero weights must fail even when total_units >= sum(caps)");
        assert!(err.to_string().contains("positive total weight"), "{err}");
    }

    #[test]
    fn water_fill_excludes_zero_weight_recipients_in_fast_path() {
        let alloc =
            super::super::allocation::water_fill_allocation(35, &[1.0, 1.0, 0.0], &[10, 10, 10])
                .expect("positive weights fill caps while zero-weight stays locked out");
        assert_eq!(alloc, vec![10, 10, 0]);
    }
}
