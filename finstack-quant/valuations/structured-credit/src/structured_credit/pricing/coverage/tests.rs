use finstack_quant_core::FxHashMap;

/// The engine always supplies a claim map. Tests that want "every tranche
/// owes its full uncapped coupon" state that explicitly with this helper.
fn uncapped_claims(ids: &[&'static str]) -> FxHashMap<&'static str, Option<f64>> {
    ids.iter().map(|id| (*id, None)).collect()
}

mod coverage_tests {
    use super::super::evaluator::*;
    use super::uncapped_claims;
    use crate::structured_credit::types::{
        AssetPool, CoverageTestSpec, DealType, Tranche, TrancheSeniority, TrancheStructure,
    };
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::FxHashMap;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::money::Money;

    use time::Month;

    #[test]
    fn test_oc_test_creation() {
        let test = CoverageTestSpec::oc("A", 1.15);
        assert_eq!(test.trigger_level, 1.15);
    }

    #[test]
    fn test_oc_test_calculation() {
        let pool = AssetPool::new("TEST", DealType::Clo, Currency::USD);
        let test = CoverageTestSpec::oc("TEST_TRANCHE", 1.25);

        let tranche = Tranche::new(
            "TEST_TRANCHE",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("Valid date"),
        )
        .expect("Valid tranche");

        let tranches = TrancheStructure::new(vec![tranche]).expect("Valid tranche structure");

        let context = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            valuation_date: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((0_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: None,
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["TEST_TRANCHE"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = test.evaluate(&context).expect("calculation should succeed");

        assert_eq!(result.ratio, 0.0);
        assert!(!result.passing);
    }

    #[test]
    fn test_ic_test_calculation() {
        let pool = AssetPool::new("TEST", DealType::Clo, Currency::USD);
        let test = CoverageTestSpec::ic("TEST_TRANCHE", 1.20);

        let tranche = Tranche::new(
            "TEST_TRANCHE",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("Valid date"),
        )
        .expect("Valid tranche");

        let tranches = TrancheStructure::new(vec![tranche]).expect("Valid tranche structure");

        let context = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            valuation_date: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((1_500_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: None,
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["TEST_TRANCHE"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = test.evaluate(&context).expect("calculation should succeed");

        assert!((result.ratio - 1.2).abs() < 0.01);
        assert!(result.passing);
    }

    /// IC must cover the same claim the waterfall pays: current coupon plus
    /// unpaid non-PIK arrears. Omitting deferred from the denominator makes a
    /// deal with carried shortfalls look healthier than the cash it owes.
    #[test]
    fn ic_denominator_includes_deferred_arrears() {
        let pool = AssetPool::new("TEST", DealType::Clo, Currency::USD);
        let test = CoverageTestSpec::ic("TEST_TRANCHE", 1.20);
        let tranche = Tranche::new(
            "TEST_TRANCHE",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("Valid date"),
        )
        .expect("Valid tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("Valid tranche structure");
        let mut deferred = FxHashMap::default();
        deferred.insert(
            "TEST_TRANCHE".to_string(),
            Money::from((1_250_i64, Currency::USD)),
        );
        let context = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            valuation_date: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((1_500_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: None,
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["TEST_TRANCHE"]),
            floating_rate_shift: 0.0,
            deferred_interest: Some(&deferred),
            prior_breach_states: None,
        };

        let result = test.evaluate(&context).expect("calculation should succeed");
        // Coupon ≈ 100k × 5% / 4 = 1,250; plus 1,250 deferred => 2,500 due.
        // Collections 1,500 / 2,500 = 0.60, which fails a 1.20 test.
        // Without deferred the ratio would be 1.20 and the test would pass.
        assert!(
            (result.ratio - 0.60).abs() < 0.02,
            "IC must include deferred arrears; got {}",
            result.ratio
        );
        assert!(!result.passing);
    }

    /// PIK shortfalls live in balance, not the deferred map. A stale deferred
    /// entry on a PIK tranche must not inflate the IC denominator.
    #[test]
    fn ic_denominator_ignores_deferred_on_pik_tranche() {
        let pool = AssetPool::new("TEST", DealType::Clo, Currency::USD);
        let test = CoverageTestSpec::ic("TEST_TRANCHE", 1.20);
        let mut tranche = Tranche::new(
            "TEST_TRANCHE",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("Valid date"),
        )
        .expect("Valid tranche");
        tranche.pik_enabled = true;
        let tranches = TrancheStructure::new(vec![tranche]).expect("Valid tranche structure");
        let mut deferred = FxHashMap::default();
        deferred.insert(
            "TEST_TRANCHE".to_string(),
            Money::from((1_250_i64, Currency::USD)),
        );
        let context = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            valuation_date: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((1_500_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: None,
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["TEST_TRANCHE"]),
            floating_rate_shift: 0.0,
            deferred_interest: Some(&deferred),
            prior_breach_states: None,
        };

        let result = test.evaluate(&context).expect("calculation should succeed");
        // Coupon ≈ 100k × 5% / 4 = 1,250; stale deferred is ignored.
        // Collections 1,500 / 1,250 = 1.20.
        assert!(
            (result.ratio - 1.20).abs() < 0.02,
            "PIK IC denominator must be coupon only; got {}",
            result.ratio
        );
        assert!(result.passing);
    }

    /// W-22: the OC cure amount must account for the cash term leaving the
    /// numerator when it is diverted to pay down notes. Diverting the computed
    /// cure must bring the OC ratio to exactly the required ratio.
    #[test]
    fn test_oc_cure_with_cash_in_numerator_restores_exact_ratio() {
        // Numerator = collateral (90k) + cash (30k), both retained on interest diversion.
        // Denominator = 100k. Ratio = 120k / 100k = 1.20, breaches a 1.25 trigger.
        let pool = AssetPool::new("TEST", DealType::Clo, Currency::USD);
        let trigger_level = 1.25_f64;
        let test = CoverageTestSpec::oc("SENIOR", trigger_level);

        let tranche = Tranche::new(
            "SENIOR",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("Valid date"),
        )
        .expect("Valid tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("Valid tranche structure");

        let collateral = 90_000.0_f64;
        let cash = 30_000.0_f64;
        let context = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            valuation_date: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            period_start: None,
            cash_balance: Money::new(cash, Currency::USD).expect("valid money fixture"),
            interest_collections: Money::from((0_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: Some(
                Money::new(collateral, Currency::USD).expect("valid money fixture"),
            ),
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["SENIOR"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = test.evaluate(&context).expect("calculation should succeed");
        assert!(!result.passing, "OC test should breach (ratio 1.20 < 1.25)");

        let cure = result.cure_amount.expect("breach must yield a cure amount");
        let x = cure.amount();
        assert!(
            x <= cash + 1e-6,
            "cure {x} should be fundable from available cash {cash}"
        );

        // USD 120k of collateral and cash covers USD 96k at the 1.25 trigger.
        assert!((x - 4_000.0).abs() < 1e-6);
        let mut balances = finstack_quant_core::FxHashMap::default();
        balances.insert(
            "SENIOR".to_string(),
            Money::from((96_000_i64, Currency::USD)),
        );
        let cured = test
            .evaluate(&TestContext {
                tranche_balances: Some(&balances),
                ..context
            })
            .expect("post-cure OC");
        assert!((cured.ratio - trigger_level).abs() < 1e-6);
    }

    /// Item 11 — a near-1.0 OC trigger must NOT produce an exploding cure.
    ///
    /// The cure formula carries a `1/(1 − trigger_level)` factor. With a
    /// trigger like 1.001 that factor is ~1000×, so an unbounded cure would be
    /// orders of magnitude larger than any principal the structure holds. The
    /// cure must be capped at the OC denominator (test tranche + senior
    /// balances) — the most a coverage diversion could ever pay down.
    #[test]
    fn test_oc_cure_is_capped_at_denominator_for_near_one_trigger() {
        let pool = AssetPool::new("TEST", DealType::Clo, Currency::USD);
        // Trigger just above 1.0 — the pathological regime for the cure.
        let trigger_level = 1.001_f64;
        let test = CoverageTestSpec::oc("SENIOR", trigger_level);

        let tranche = Tranche::new(
            "SENIOR",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("Valid date"),
        )
        .expect("Valid tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("Valid tranche structure");

        // Collateral well below par so the OC ratio breaches 1.001.
        let collateral = 50_000.0_f64;
        let denominator = 100_000.0_f64; // single senior tranche balance
        let context = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            valuation_date: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((0_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: Some(
                Money::new(collateral, Currency::USD).expect("valid money fixture"),
            ),
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["SENIOR"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = test.evaluate(&context).expect("calculation should succeed");
        assert!(!result.passing, "OC test must breach (ratio 0.5 < 1.001)");

        let cure = result.cure_amount.expect("breach must yield a cure amount");
        // The raw formula would give a cure of roughly
        //   (50k − 1.001·100k)/(1 − 1.001) ≈ 50.1M — absurdly large.
        // The capped cure must never exceed the OC denominator.
        assert!(
            cure.amount() <= denominator + 1e-6,
            "near-1.0-trigger OC cure {} must be capped at the denominator \
             {denominator} — the raw formula explodes to tens of millions",
            cure.amount()
        );
        assert!(
            cure.amount() > 0.0,
            "a breaching OC test must still report a positive cure"
        );
    }

    /// C4 regression: a real CLO/ABS can carry several notes at one seniority
    /// level (Class A-1, A-2, A-3 all `Senior`). `payment_priority` must rank
    /// every note distinctly by structural seniority, NOT collapse them onto a
    /// per-`TrancheSeniority` constant. If they collapse, `senior_to` returns
    /// `[]` for same-seniority notes and the OC denominator omits them.
    #[test]
    fn test_same_seniority_notes_get_distinct_priorities_and_oc_denominator() {
        use finstack_quant_core::dates::Date;
        let mat = Date::from_calendar_date(2034, Month::January, 1).expect("date");
        let cpn = || RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        };
        // Three Senior notes at distinct attachment points + an Equity note.
        // Capital stack (most senior first, lowest attachment): A-1 0-25,
        // A-2 25-50, A-3 50-75, Equity 75-100. Passed in seniority order.
        let a1 = Tranche::new(
            "A-1",
            0.0,
            25.0,
            TrancheSeniority::Senior,
            Money::from((25_000_i64, Currency::USD)),
            cpn(),
            mat,
        )
        .expect("tranche");
        let a2 = Tranche::new(
            "A-2",
            25.0,
            50.0,
            TrancheSeniority::Senior,
            Money::from((25_000_i64, Currency::USD)),
            cpn(),
            mat,
        )
        .expect("tranche");
        let a3 = Tranche::new(
            "A-3",
            50.0,
            75.0,
            TrancheSeniority::Senior,
            Money::from((25_000_i64, Currency::USD)),
            cpn(),
            mat,
        )
        .expect("tranche");
        let equity = Tranche::new(
            "EQUITY",
            75.0,
            100.0,
            TrancheSeniority::Equity,
            Money::from((25_000_i64, Currency::USD)),
            cpn(),
            mat,
        )
        .expect("tranche");

        let tranches = TrancheStructure::new(vec![a1, a2, a3, equity]).expect("structure");

        // senior_to(A-2) must include A-1 only — not A-2 itself, not A-3/Equity.
        let senior_to_a2: Vec<&str> = tranches
            .senior_to("A-2")
            .expect("senior_to")
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(
            senior_to_a2,
            vec!["A-1"],
            "A-1 is the only note senior to A-2"
        );

        // The OC denominator for a junior tranche (A-3) = its own balance plus
        // ALL senior notes (A-1 + A-2). All three senior notes must contribute.
        let oc_denominator = tranches.senior_balance("A-3").unwrap().amount() + 25_000.0;
        assert_eq!(
            oc_denominator, 75_000.0,
            "A-3 OC denominator must include A-1 + A-2 + A-3 balances"
        );

        // A-2's OC denominator reflects A-1's balance (senior_balance non-zero).
        assert_eq!(
            tranches.senior_balance("A-2").unwrap().amount(),
            25_000.0,
            "A-2 senior_balance must equal A-1's balance"
        );

        // Priorities must be distinct and strictly increasing by seniority.
        let p = |id: &str| {
            tranches
                .tranches
                .iter()
                .find(|t| t.id.as_str() == id)
                .expect("tranche")
                .payment_priority
        };
        assert!(p("A-1") < p("A-2"));
        assert!(p("A-2") < p("A-3"));
        assert!(p("A-3") < p("EQUITY"));
    }

    /// W-21: an IC-test breach must produce a non-`None` cure amount equal to
    /// the senior interest shortfall, so IC-only breaches actually divert cash.
    #[test]
    fn test_ic_breach_yields_senior_interest_shortfall_cure() {
        let pool = AssetPool::new("TEST", DealType::Clo, Currency::USD);
        let trigger_level = 1.20_f64;
        let test = CoverageTestSpec::ic("TEST_TRANCHE", trigger_level);

        let tranche = Tranche::new(
            "TEST_TRANCHE",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            Date::from_calendar_date(2030, Month::January, 1).expect("Valid date"),
        )
        .expect("Valid tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("Valid tranche structure");

        // Interest collections far below interest due => IC test breaches.
        let context = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            valuation_date: Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"),
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((100_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: None,
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["TEST_TRANCHE"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = test.evaluate(&context).expect("calculation should succeed");
        assert!(!result.passing, "IC test should breach");
        let cure = result
            .cure_amount
            .expect("an IC breach must yield a non-None cure amount");
        assert!(
            cure.amount() > 0.0,
            "IC cure must be positive (the interest shortfall), got {}",
            cure.amount()
        );
    }
}

mod haircut_tests {
    use super::super::evaluator::*;
    use super::uncapped_claims;
    use crate::structured_credit::types::{
        AssetPool, CoverageRules, CoverageTestSpec, DealType, PoolAsset, Tranche, TrancheSeniority,
        TrancheStructure,
    };
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::FxHashMap;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::fixings::fixing_series_id;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CreditRating, CurveId};
    use rust_decimal::Decimal;
    use time::Month;

    fn maturity() -> Date {
        Date::from_calendar_date(2034, Month::January, 1).expect("date")
    }

    /// Pool of two 500k assets: one AAA, one CCC.
    fn rated_pool() -> AssetPool {
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        for (id, rating) in [("AAA1", CreditRating::AAA), ("CCC1", CreditRating::CCC)] {
            let mut asset = PoolAsset::fixed_rate_bond(
                id,
                Money::from((500_000_i64, Currency::USD)),
                0.07,
                maturity(),
                DayCount::Thirty360,
            );
            asset.rating = Some(rating);
            pool.assets.push(asset);
        }
        pool
    }

    fn single_tranche() -> TrancheStructure {
        TrancheStructure::new(vec![
            Tranche::new(
                "A",
                0.0,
                100.0,
                TrancheSeniority::Senior,
                Money::from((500_000_i64, Currency::USD)),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .expect("tranche"),
        ])
        .expect("structure")
    }

    /// Carry CCC collateral at 50% of par — the standard CLO convention.
    fn ccc_haircuts() -> indexmap::IndexMap<CreditRating, f64> {
        let mut m = indexmap::IndexMap::new();
        m.insert(CreditRating::CCC, 0.5);
        m
    }

    /// Senior fees must be deducted from the IC numerator.
    ///
    /// Fees rank AHEAD of every note, so cash spent on them is not available to
    /// cover note interest. Market convention is
    /// `(collections − senior fees) / interest due`. Using raw collections
    /// overstates IC and lets a deal pass a test it should fail.
    ///
    /// With no fee tier modelled the deduction is zero, which hid the defect.
    #[test]
    fn senior_fees_tighten_the_ic_test() {
        let pool = rated_pool();
        let tranches = single_tranche();
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2025, Month::April, 1).expect("date");
        let period_start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let mut balances = FxHashMap::default();
        balances.insert("A".to_string(), Money::from((500_000_i64, Currency::USD)));

        let ratio_with_fees = |fees: f64| {
            let ctx = TestContext {
                pool: &pool,
                tranches: &tranches,
                as_of,
                valuation_date: as_of,
                period_start: Some(period_start),
                cash_balance: Money::from((0_i64, Currency::USD)),
                interest_collections: Money::from((10_000_i64, Currency::USD)),
                rules: None,
                market: Some(&market),
                tranche_balances: Some(&balances),
                opening_tranche_balances: None,
                payable_principal_tranche_ids: None,
                asset_balances: None,
                live_collateral: None,
                current_pool_balance: Some(Money::from((400_000_i64, Currency::USD))),
                senior_fees: Money::new(fees, Currency::USD).expect("valid money fixture"),
                restricted_cash: Money::from((0_i64, Currency::USD)),
                defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
                interest_claim_caps: &uncapped_claims(&["A"]),
                floating_rate_shift: 0.0,
                deferred_interest: None,
                prior_breach_states: None,
            };
            CoverageTestSpec::ic("A", 1.20)
                .evaluate(&ctx)
                .expect("ic test")
                .ratio
        };

        let without = ratio_with_fees(0.0);
        let with = ratio_with_fees(4_000.0);

        assert!(
            with < without,
            "senior fees must REDUCE the IC ratio: {with:.4} with a 4,000 fee \
             vs {without:.4} without. Equal values mean the numerator is still \
             raw collections."
        );
        // A USD 6,250 coupon against USD 10,000 gross or USD 6,000 net.
        assert!((without - 1.60).abs() < 1e-9);
        assert!((with - 0.96).abs() < 1e-9);
    }

    /// The IC cure must be a PRINCIPAL paydown, since that is how the
    /// diversion applies it.
    ///
    /// The old cure was the cash shortfall `R*I_due - I_coll`, which answers
    /// "how much extra interest cash would clear the test" — but the diversion
    /// pays down senior PRINCIPAL, which adds nothing to interest collections.
    /// Restoring IC by de-levering needs `X >= (I_due - I_coll/R) / (r*tau)`,
    /// which is larger by roughly `1/(r*tau)` — two orders of magnitude at a
    /// quarterly 5% coupon.
    #[test]
    fn ic_cure_is_a_delevering_paydown_not_a_cash_shortfall() {
        let pool = rated_pool();
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2025, Month::April, 1).expect("date");
        let period_start = Date::from_calendar_date(2025, Month::January, 1).expect("date");

        // Single senior note, 5% coupon, quarterly.
        let tranches = single_tranche();
        let mut balances = FxHashMap::default();
        balances.insert("A".to_string(), Money::from((500_000_i64, Currency::USD)));

        let ctx = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of,
            valuation_date: as_of,
            period_start: Some(period_start),
            cash_balance: Money::from((0_i64, Currency::USD)),
            // Collections far below what the coupon demands => a hard breach.
            interest_collections: Money::from((100_i64, Currency::USD)),
            rules: None,
            market: Some(&market),
            tranche_balances: Some(&balances),
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: Some(Money::from((400_000_i64, Currency::USD))),
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["A"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = CoverageTestSpec::ic("A", 1.20)
            .evaluate(&ctx)
            .expect("ic test");
        assert!(!result.passing, "the IC test must breach");

        let cure = result
            .cure_amount
            .expect("a breach must produce a cure")
            .amount();

        // A USD 100 collection at 1.20x supports USD 6,666.67 of the
        // USD 500k note for the 90-day Act/360 quarter at 5%.
        assert!((cure - 493_333.333_333_333_3).abs() < 1e-6);
    }

    #[test]
    fn coverage_economics_ic_cure_crosses_into_second_rate_piecewise() {
        let pool = rated_pool();
        let as_of = Date::from_calendar_date(2025, Month::April, 1).expect("date");
        let period_start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let maturity = maturity();
        let senior = Tranche::new(
            "A",
            0.0,
            50.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(4, 2),
            },
            maturity,
        )
        .expect("senior tranche");
        let test_tranche = Tranche::new(
            "B",
            50.0,
            100.0,
            TrancheSeniority::Subordinated,
            Money::from((100_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(16, 2),
            },
            maturity,
        )
        .expect("test tranche");
        let tranches =
            TrancheStructure::new(vec![senior, test_tranche]).expect("tranche structure");
        let collections = 100.0;
        let trigger_level = 1.20;
        let ctx = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of,
            valuation_date: as_of,
            period_start: Some(period_start),
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::new(collections, Currency::USD)
                .expect("valid money fixture"),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: None,
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["B"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = CoverageTestSpec::ic("B", trigger_level)
            .evaluate(&ctx)
            .expect("IC test");
        let actual = result.cure_amount.expect("breach cure").amount();
        // The 90-day quarter at 16% leaves USD 2,083.33 of B outstanding
        // after the entire USD 100k A note has been paid off.
        let expected = 197_916.666_666_666_66;
        assert!(
            (actual - expected).abs() < 1e-6,
            "cure must exhaust the 100k senior balance, then use the junior \
             tranche's 16% rate × accrual for the remaining reduction: \
             expected {expected:.6}, got {actual:.6}"
        );
    }

    #[test]
    fn coverage_economics_floating_cure_uses_denominator_market_rate() {
        let pool = rated_pool();
        let as_of = Date::from_calendar_date(2025, Month::April, 1).expect("date");
        let forward_curve_id = CurveId::new("USD-3M");
        let forward = ForwardCurve::builder(forward_curve_id.clone())
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (1.0, 0.960_789_439_152_323_2)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
        let fixing = ScalarTimeSeries::new(
            fixing_series_id("USD-3M"),
            vec![(as_of, 0.0325)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixing series");
        let market = MarketContext::new()
            .insert(forward)
            .expect("insert market curve")
            .insert_series(fixing)
            .with_published_fixings(as_of, vec!["USD-3M".into()])
            .expect("April fixing was published");
        let floating_coupon = RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-3M".into(),
            forward_curve_id: Some(forward_curve_id),
            spread_bp: Decimal::from(100),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: Some(finstack_quant_core::dates::DayCount::Act360),
        });
        let tranche = Tranche::new(
            "A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((100_000_i64, Currency::USD)),
            floating_coupon,
            maturity(),
        )
        .expect("floating tranche");
        let tranches = TrancheStructure::new(vec![tranche]).expect("tranche structure");
        let collections = 100.0;
        let trigger_level = 1.20;
        let ctx = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of,
            valuation_date: as_of,
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::new(collections, Currency::USD)
                .expect("valid money fixture"),
            rules: None,
            market: Some(&market),
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: None,
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["A"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let ic = CoverageTestSpec::ic("A", trigger_level);
        let assert_cure = |context: &TestContext<'_>, expected_ratio: f64, expected_cure: f64| {
            let result = ic.evaluate(context).expect("IC test");
            assert!(!result.passing);
            assert!((result.ratio - expected_ratio).abs() < 1e-12);
            assert!(
                (result.cure_amount.expect("breach cure").amount() - expected_cure).abs() < 1e-6
            );
        };
        // The published 3.25% reset plus 100 bp determines quarterly point-in-time coverage.
        assert_cure(&ctx, 0.094_117_647_058_823_53, 92_156.862_745_098_04);

        let payment = Date::from_calendar_date(2025, Month::August, 1).unwrap();
        let start = Date::from_calendar_date(2025, Month::May, 1).unwrap();
        let projected = TestContext {
            as_of: payment,
            valuation_date: as_of,
            period_start: Some(start),
            ..ctx
        };
        // Independently evaluated IC and principal cure in USD on USD 100k.
        // May to August covers 92 Act/360 days at 4% continuously compounded
        // plus a simple 100 bp spread, with USD 100 collected at 1.20x.
        let ratio = 0.077_941_088_418_977_47;
        let cure = 93_504.909_298_418_54;
        assert_cure(&projected, ratio, cure);
        let before_release = TestContext {
            valuation_date: start,
            ..projected
        };
        assert_cure(&before_release, ratio, cure);

        let published_market = market
            .clone()
            .with_published_fixings(start, vec!["USD-3M".into()])
            .expect("May publication cutoff");
        let after_release = TestContext {
            market: Some(&published_market),
            ..before_release
        };
        let error = ic
            .evaluate(&after_release)
            .expect_err("missing published May fixing");
        assert!(error.to_string().contains("2025-05-01"), "{error}");
    }

    /// A configured haircut must track the CURRENT pool balance, not
    /// freeze at the closing-date snapshot.
    ///
    /// `context.pool` is `&instrument.pool`, never mutated during simulation.
    /// Before this fix, setting any haircut bypassed the `current_pool_balance`
    /// override entirely, so the OC numerator stayed at its closing value while
    /// the denominator amortized — the ratio inflated monotonically and the
    /// test could never breach.
    #[test]
    fn haircut_applies_to_the_current_pool_balance() {
        let pool = rated_pool();
        let tranches = single_tranche();
        let market = MarketContext::new();
        let rules = CoverageRules {
            rating_haircuts: ccc_haircuts(),
            ..Default::default()
        };
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");

        // The pool has amortized from 1,000,000 to 400,000.
        let current = Money::from((400_000_i64, Currency::USD));
        let ctx = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of,
            valuation_date: as_of,
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((0_i64, Currency::USD)),
            rules: Some(&rules),
            market: Some(&market),
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: Some(current),
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["A"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = CoverageTestSpec::oc("A", 1.0)
            .evaluate(&ctx)
            .expect("oc test");

        // Haircut factor: (500k + 0.5*500k) / 1,000k = 0.75.
        // Numerator must be 400k * 0.75 = 300k against a 500k tranche => 0.60.
        assert!(
            (result.ratio - 0.60).abs() < 1e-9,
            "the haircut must scale the CURRENT balance: expected 0.60 \
             (400k x 0.75 / 500k), got {}. A ratio near 1.5 means the numerator \
             is still the frozen closing pool.",
            result.ratio
        );
        assert!(
            !result.passing,
            "a 0.60 OC ratio against a 1.0 requirement must breach"
        );
    }

    #[test]
    fn coverage_economics_oc_haircuts_use_uneven_live_asset_balances() {
        let pool = rated_pool();
        let tranches = single_tranche();
        let rules = CoverageRules {
            rating_haircuts: ccc_haircuts(),
            ..Default::default()
        };
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        // Closing balances are 500k AAA / 500k CCC. Live balances have become
        // 100k AAA / 300k CCC, so a 50% CCC haircut produces 250k, not the
        // 300k implied by scaling the 400k aggregate with the stale 75% mix.
        let live_asset_balances = [100_000.0, 300_000.0];
        let ctx = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of,
            valuation_date: as_of,
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((0_i64, Currency::USD)),
            rules: Some(&rules),
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: Some(&live_asset_balances),
            live_collateral: None,
            current_pool_balance: Some(Money::from((400_000_i64, Currency::USD))),
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["A"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = CoverageTestSpec::oc("A", 1.0)
            .evaluate(&ctx)
            .expect("OC test");
        assert!(
            (result.ratio - 0.50).abs() < 1e-9,
            "live per-asset haircut should be (100k + 50% × 300k) / 500k = \
             0.50, got {}",
            result.ratio
        );
    }

    /// Without haircuts the current-balance override is used directly,
    /// so this path is unchanged.
    #[test]
    fn absent_haircuts_use_the_current_balance_unscaled() {
        let pool = rated_pool();
        let tranches = single_tranche();
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");

        let ctx = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of,
            valuation_date: as_of,
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((0_i64, Currency::USD)),
            rules: None,
            market: Some(&market),
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: Some(Money::from((400_000_i64, Currency::USD))),
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["A"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };

        let result = CoverageTestSpec::oc("A", 1.0)
            .evaluate(&ctx)
            .expect("oc test");
        assert!(
            (result.ratio - 0.80).abs() < 1e-9,
            "without haircuts the ratio is 400k / 500k = 0.80, got {}",
            result.ratio
        );
    }

    /// Record 12 item 5 + Independent Check #3: entry 1.20 and cure 1.25
    /// applied to 1.19, 1.20, 1.24, 1.25, and 1.20 give breach, breach,
    /// breach, cure, and clear; opening `in_breach` persists until cure;
    /// `cure_threshold < trigger_level` is rejected.
    #[test]
    fn coverage_hysteresis_and_opening_breach_state_follow_rec12_item5() {
        let pool = rated_pool();
        let tranches = single_tranche();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let spec = CoverageTestSpec::oc("A", 1.20).with_cure_threshold(1.25);

        let eval_at = |ratio: f64, prior: Option<&finstack_quant_core::FxHashMap<String, bool>>| {
            let ctx = TestContext {
                pool: &pool,
                tranches: &tranches,
                as_of,
                valuation_date: as_of,
                period_start: None,
                cash_balance: Money::from((0_i64, Currency::USD)),
                interest_collections: Money::from((0_i64, Currency::USD)),
                rules: None,
                market: None,
                tranche_balances: None,
                opening_tranche_balances: None,
                payable_principal_tranche_ids: None,
                asset_balances: None,
                live_collateral: None,
                current_pool_balance: Some(
                    Money::new(500_000.0 * ratio, Currency::USD).expect("money"),
                ),
                senior_fees: Money::from((0_i64, Currency::USD)),
                restricted_cash: Money::from((0_i64, Currency::USD)),
                defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
                interest_claim_caps: &uncapped_claims(&["A"]),
                floating_rate_shift: 0.0,
                deferred_interest: None,
                prior_breach_states: prior,
            };
            spec.evaluate(&ctx).expect("evaluate")
        };

        let mut breach_states = finstack_quant_core::FxHashMap::default();
        let expected_passing = [false, false, false, true, true];
        for (&ratio, &want_pass) in [1.19, 1.20, 1.24, 1.25, 1.20].iter().zip(&expected_passing) {
            let res = eval_at(ratio, Some(&breach_states));
            assert_eq!(
                res.passing, want_pass,
                "ratio {ratio} with prior={breach_states:?}"
            );
            breach_states.insert(res.test_id.clone(), !res.passing);
        }

        // Opening in_breach = true without external state map stays breached at 1.22.
        let seasoned = CoverageTestSpec::oc("A", 1.20)
            .with_cure_threshold(1.25)
            .with_in_breach(true);
        let ctx_122 = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of,
            valuation_date: as_of,
            period_start: None,
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((0_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: Some(Money::new(500_000.0 * 1.22, Currency::USD).expect("money")),
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["A"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };
        let res_seasoned = seasoned.evaluate(&ctx_122).expect("seasoned oc");
        assert!(!res_seasoned.passing);
        // Cure targets cure_threshold 1.25: 500k - 610k / 1.25 = 12,000.
        assert!((res_seasoned.cure_amount.expect("cure").amount() - 12_000.0).abs() < 1e-6);

        // Invalid cure_threshold < trigger_level errors.
        let invalid = CoverageTestSpec::oc("A", 1.20).with_cure_threshold(1.15);
        assert!(invalid.evaluate(&ctx_122).is_err());
    }

    /// Record 12 item 7: failing IC test reports current-period interest
    /// shortfall separately from prospective pro forma principal-paydown cure.
    #[test]
    fn ic_test_separates_current_shortfall_from_prospective_principal_cure() {
        let pool = rated_pool();
        let tranches = single_tranche();
        let as_of = Date::from_calendar_date(2025, Month::April, 1).expect("date");
        let period_start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        // Single 500k senior tranche at 5% Act/360 for 90 days -> coupon due = 6,250.
        // Interest collections = 5,000, senior fees = 0 -> IC = 0.80 < 1.20.
        // Current interest shortfall = 1.20 * 6,250 - 5,000 = 2,500.
        // Prospective principal cure = (6,250 - 5,000 / 1.20) / (0.05 * 90/360) = 166,666.66666666666.
        let ctx = TestContext {
            pool: &pool,
            tranches: &tranches,
            as_of,
            valuation_date: as_of,
            period_start: Some(period_start),
            cash_balance: Money::from((0_i64, Currency::USD)),
            interest_collections: Money::from((5_000_i64, Currency::USD)),
            rules: None,
            market: None,
            tranche_balances: None,
            opening_tranche_balances: None,
            payable_principal_tranche_ids: None,
            asset_balances: None,
            live_collateral: None,
            current_pool_balance: None,
            senior_fees: Money::from((0_i64, Currency::USD)),
            restricted_cash: Money::from((0_i64, Currency::USD)),
            defaulted_collateral_value: Money::from((0_i64, Currency::USD)),
            interest_claim_caps: &uncapped_claims(&["A"]),
            floating_rate_shift: 0.0,
            deferred_interest: None,
            prior_breach_states: None,
        };
        let res = CoverageTestSpec::ic("A", 1.20)
            .evaluate(&ctx)
            .expect("ic eval");
        assert!(!res.passing);
        assert!((res.ratio - 0.80).abs() < 1e-12);
        assert!(
            (res.current_shortfall.expect("current shortfall").amount() - 2_500.0).abs() < 1e-6
        );
        let prospective = res
            .prospective_cure_amount
            .expect("prospective cure")
            .amount();
        assert!((prospective - 166_666.666_666_666_66).abs() < 1e-6);
        assert!((res.cure_amount.expect("cure").amount() - prospective).abs() < 1e-9);
    }
}
