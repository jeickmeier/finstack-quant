//! Comprehensive tests for private markets fund waterfall functionality.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_equity::private_markets_fund::*;
use time::Month;

fn test_currency() -> Currency {
    Currency::USD
}

fn test_date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

/// Create a simple 2x return scenario for testing.
fn simple_2x_scenario() -> (PeFundWaterfallSpec, Vec<FundEvent>) {
    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                PeFundWaterfallTranche::CatchUp { gp_share: 1.0 },
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .unwrap();

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::new(1000000.0, test_currency()).expect("valid money fixture"),
        ),
        FundEvent::distribution(
            test_date(2025, 1, 1),
            Money::new(2000000.0, test_currency()).expect("valid money fixture"),
        ),
    ];

    (spec, events)
}

#[test]
fn test_return_of_capital_first() {
    let (spec, events) = simple_2x_scenario();
    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).unwrap();

    let roc = &ledger.rows[0];
    assert_eq!(roc.tranche.as_ref(), "Return of Capital");
    assert_eq!(roc.to_lp.amount(), 1_000_000.0);
    assert_eq!(roc.to_gp.amount(), 0.0);
    assert_eq!(roc.lp_unreturned.amount(), 0.0);
}

#[test]
fn test_preferred_return_calculation() {
    let (spec, events) = simple_2x_scenario();
    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).unwrap();

    // USD 1m compounded at the 8% hurdle for 1,827 ACT/365F days,
    // after returning principal. The next tranche catches the GP up to 20%.
    let pref = &ledger.rows[1];
    assert_eq!(pref.tranche.as_ref(), "Preferred Return 8.0%");
    assert!((pref.to_lp.amount() - 469_947.82948652554).abs() < 1e-6);
    assert_eq!(pref.to_gp.amount(), 0.0);
    let catchup = &ledger.rows[2];
    assert_eq!(catchup.tranche.as_ref(), "Catch-Up");
    assert_eq!(catchup.to_lp.amount(), 0.0);
    assert!((catchup.to_gp.amount() - 117_486.95737163138).abs() < 1e-6);
}

#[test]
fn test_promote_split() {
    let (spec, events) = simple_2x_scenario();
    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).unwrap();

    // Residual 80/20 split after the dated preference and full GP catch-up.
    assert_eq!(ledger.rows.len(), 4);
    let promote = &ledger.rows[3];
    assert_eq!(promote.tranche.as_ref(), "Promote 0.0%+ (80%/20%)");
    assert!((promote.to_lp.amount() - 330_052.17051347446).abs() < 1e-6);
    assert!((promote.to_gp.amount() - 82_513.04262836861).abs() < 1e-6);
    assert!((promote.gp_carry_cum.amount() - 200_000.0).abs() < 1e-6);
}

#[test]
fn test_currency_mismatch_error() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![PeFundWaterfallTranche::ReturnOfCapital],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .unwrap();

    let mixed_currency_events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::new(1000000.0, Currency::USD).expect("valid money fixture"),
        ),
        FundEvent::distribution(
            test_date(2025, 1, 1),
            Money::new(1500000.0, Currency::EUR).expect("valid money fixture"),
        ), // Different currency
    ];

    let result = PrivateMarketsFund::new("TEST", Currency::USD, spec, mixed_currency_events);

    assert!(result.is_err(), "Should error on currency mismatch");
    if let Err(finstack_quant_core::Error::CurrencyMismatch { expected, actual }) = result {
        assert_eq!(expected, Currency::USD);
        assert_eq!(actual, Currency::EUR);
    } else {
        panic!("Expected CurrencyMismatch error");
    }
}

#[test]
fn test_american_vs_european_style() {
    // Identical deal-tagged events can be aggregated by the European style or
    // evaluated independently by the American style.
    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::new(500000.0, test_currency()).expect("valid money fixture"),
        )
        .with_deal_id("Deal_A"),
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::new(500000.0, test_currency()).expect("valid money fixture"),
        )
        .with_deal_id("Deal_B"),
        FundEvent::proceeds(
            test_date(2023, 1, 1),
            Money::new(200000.0, test_currency()).expect("valid money fixture"),
            "Deal_A",
        ),
        FundEvent::proceeds(
            test_date(2025, 1, 1),
            Money::new(1800000.0, test_currency()).expect("valid money fixture"),
            "Deal_B",
        ),
    ];

    // European style - aggregate at fund level
    let euro_spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .unwrap();

    let euro_engine = EquityWaterfallEngine::new(&euro_spec);
    let euro_ledger = euro_engine.run(&events).unwrap();

    // American style - allocate per deal
    let american_spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::American,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .unwrap();

    let american_engine = EquityWaterfallEngine::new(&american_spec);
    let american_ledger = american_engine.run(&events).unwrap();

    // Fund-level profit is USD 1m. Only deal B earns deal-level carry
    // on USD 1.3m profit. The two ROC rows carry no GP proceeds.
    assert_eq!(euro_ledger.rows.len(), 3);
    assert_eq!(american_ledger.rows.len(), 3);
    for row in [
        &euro_ledger.rows[0],
        &euro_ledger.rows[1],
        &american_ledger.rows[0],
        &american_ledger.rows[1],
    ] {
        assert_eq!(row.to_gp.amount(), 0.0);
    }
    assert_eq!(euro_ledger.rows[2].to_gp.amount(), 200_000.0);
    assert_eq!(american_ledger.rows[0].deal_id.as_deref(), Some("Deal_A"));
    assert_eq!(american_ledger.rows[2].deal_id.as_deref(), Some("Deal_B"));
    assert_eq!(american_ledger.rows[2].to_gp.amount(), 260_000.0);
}

#[test]
fn test_waterfall_spec_validation() {
    // Valid spec should pass
    let valid_spec = {
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    };
    assert!(valid_spec.is_ok());

    // Invalid promote shares (don't sum to 1.0)
    let invalid_spec = PeFundWaterfallSpec {
        style: WaterfallStyle::European,
        tranches: smallvec::smallvec![PeFundWaterfallTranche::PromoteTier {
            hurdle_irr: 0.0,
            lp_share: 0.7,
            gp_share: 0.4, // 0.7 + 0.4 = 1.1 > 1.0
        }],
        clawback: None,
        day_count: DayCount::Act365F,
        catch_up_mode: CatchUpMode::Full,
    };
    assert!(invalid_spec.validate().is_err());

    // Negative shares should fail
    let negative_spec = PeFundWaterfallSpec {
        style: WaterfallStyle::European,
        tranches: smallvec::smallvec![PeFundWaterfallTranche::PromoteTier {
            hurdle_irr: 0.0,
            lp_share: -0.2, // Negative share
            gp_share: 1.2,
        }],
        clawback: None,
        day_count: DayCount::Act365F,
        catch_up_mode: CatchUpMode::Full,
    };
    assert!(negative_spec.validate().is_err());
}

#[test]
fn test_deterministic_allocation() {
    let (spec, events) = simple_2x_scenario();
    let engine = EquityWaterfallEngine::new(&spec);

    // Run multiple times and ensure identical results
    let ledger1 = engine.run(&events).unwrap();
    let ledger2 = engine.run(&events).unwrap();
    let ledger3 = engine.run(&events).unwrap();

    assert_eq!(ledger1.rows.len(), ledger2.rows.len());
    assert_eq!(ledger2.rows.len(), ledger3.rows.len());

    for i in 0..ledger1.rows.len() {
        let row1 = &ledger1.rows[i];
        let row2 = &ledger2.rows[i];
        let row3 = &ledger3.rows[i];

        assert_eq!(row1.date, row2.date);
        assert_eq!(row2.date, row3.date);
        assert_eq!(row1.tranche, row2.tranche);
        assert_eq!(row2.tranche, row3.tranche);
        assert!((row1.to_lp.amount() - row2.to_lp.amount()).abs() < 1e-12);
        assert!((row2.to_lp.amount() - row3.to_lp.amount()).abs() < 1e-12);
        assert!((row1.to_gp.amount() - row2.to_gp.amount()).abs() < 1e-12);
        assert!((row2.to_gp.amount() - row3.to_gp.amount()).abs() < 1e-12);
    }
}

#[test]
fn test_ledger_export_formats() {
    let (spec, events) = simple_2x_scenario();
    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).unwrap();

    // Test JSON export
    let json = serde_json::to_string(&ledger).unwrap();
    assert!(json.contains("rows"), "JSON should contain rows");
    assert!(json.contains("meta"), "JSON should contain metadata");
}

#[test]
fn test_lp_cashflows_via_ledger() {
    let (spec, events) = simple_2x_scenario();
    let pe =
        PrivateMarketsFund::new("TEST_FUND", test_currency(), spec, events).expect("valid fund");

    let ledger = pe.run_waterfall().unwrap();
    let lp_flows = ledger.lp_cashflows().expect("valid lp_cashflows fixture");
    assert_eq!(lp_flows.len(), 2);
    assert_eq!(
        lp_flows[0],
        (
            test_date(2020, 1, 1),
            Money::from((-1_000_000_i64, Currency::USD))
        )
    );
    assert_eq!(lp_flows[1].0, test_date(2025, 1, 1));
    assert!((lp_flows[1].1.amount() - 1_800_000.0).abs() < 1e-6);
}

/// Property test: LP unreturned capital should never go negative.
#[test]
fn property_lp_unreturned_non_negative() {
    let (spec, events) = simple_2x_scenario();
    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).unwrap();

    for row in &ledger.rows {
        assert!(
            row.lp_unreturned.amount() >= -1e-6,
            "LP unreturned should never be negative, got {} on {}",
            row.lp_unreturned.amount(),
            row.date
        );
    }
}

/// Property test: GP carry should be non-decreasing (absent clawback).
#[test]
fn property_gp_carry_monotonic() {
    let (spec, events) = simple_2x_scenario();
    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).unwrap();

    let mut prev_carry = 0.0;
    for row in &ledger.rows {
        assert!(
            row.gp_carry_cum.amount() >= prev_carry - 1e-6,
            "GP carry should be non-decreasing, got {} after {} on {}",
            row.gp_carry_cum.amount(),
            prev_carry,
            row.date
        );
        prev_carry = row.gp_carry_cum.amount();
    }
}

/// Test complex waterfall with multiple tiers.
#[test]
fn test_multi_tier_waterfall() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                PeFundWaterfallTranche::CatchUp { gp_share: 1.0 },
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.12,
                    lp_share: 0.8,
                    gp_share: 0.2
                },
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.15,
                    lp_share: 0.7,
                    gp_share: 0.3
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .unwrap();

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::new(1000000.0, test_currency()).expect("valid money fixture"),
        ),
        FundEvent::distribution(
            test_date(2025, 1, 1),
            Money::new(3000000.0, test_currency()).expect("valid money fixture"),
        ), // 3x return
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).unwrap();

    assert!(!ledger.rows.is_empty(), "Should have allocation rows");

    // Should have multiple promote tiers
    let promote_rows: Vec<_> = ledger
        .rows
        .iter()
        .filter(|r| r.tranche.contains("Promote"))
        .collect();

    // With a 3x return, should hit multiple promote tiers
    assert!(!promote_rows.is_empty(), "Should have promote allocations");
}

/// Serialize and deserialize waterfall spec.
#[test]
fn test_waterfall_spec_serde_stability() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            clawback: Some(ClawbackSpec {
                holdback_decimal: Some(0.1),
                ..Default::default()
            }),
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                PeFundWaterfallTranche::CatchUp { gp_share: 1.0 },
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .unwrap();

    // Serialize to JSON
    let json = serde_json::to_string(&spec).unwrap();

    // Deserialize back
    let deserialized: PeFundWaterfallSpec = serde_json::from_str(&json).unwrap();

    // Should be identical
    assert_eq!(spec, deserialized);

    // Verify key fields are preserved
    assert_eq!(deserialized.style, WaterfallStyle::European);
    assert_eq!(deserialized.tranches.len(), 4);
    assert_eq!(deserialized.day_count, DayCount::Act365F);
    assert!(deserialized.clawback.is_some());
}

/// Test allocation ledger serde stability.
#[test]
fn test_allocation_ledger_serde_stability() {
    let (spec, events) = simple_2x_scenario();
    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).unwrap();

    // Serialize to JSON
    let json = serde_json::to_string(&ledger).unwrap();

    // Deserialize back
    let deserialized: AllocationLedger = serde_json::from_str(&json).unwrap();

    // Should have same number of rows
    assert_eq!(ledger.rows.len(), deserialized.rows.len());

    // Check first row details match
    if !ledger.rows.is_empty() {
        let orig = &ledger.rows[0];
        let deser = &deserialized.rows[0];

        assert_eq!(orig.date, deser.date);
        assert_eq!(orig.tranche, deser.tranche);
        assert!((orig.to_lp.amount() - deser.to_lp.amount()).abs() < 1e-12);
        assert!((orig.to_gp.amount() - deser.to_gp.amount()).abs() < 1e-12);
    }
}
