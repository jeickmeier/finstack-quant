use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use smallvec::smallvec;
use time::Month;

fn test_currency() -> Currency {
    Currency::USD
}

fn test_date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("Valid date"), day)
        .expect("Valid date")
}

#[test]
fn waterfall_spec_builder() {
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
    .expect("Operation succeeded");

    assert_eq!(spec.style, WaterfallStyle::European);
    assert_eq!(spec.tranches.len(), 4);
    assert_eq!(spec.day_count, DayCount::Act365F);
}

#[test]
fn fund_event_creation() {
    let contrib = FundEvent::contribution(
        test_date(2020, 1, 1),
        Money::from((1000000_i64, test_currency())),
    );

    assert_eq!(contrib.kind, FundEventKind::Contribution);

    let distrib = FundEvent::distribution(
        test_date(2025, 1, 1),
        Money::from((1500000_i64, test_currency())),
    );

    assert_eq!(distrib.kind, FundEventKind::Distribution);
}

#[test]
fn simple_waterfall_allocation() {
    let spec = {
        let spec = PeFundWaterfallSpec {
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
    .expect("Operation succeeded");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1000000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2025, 1, 1),
            Money::from((1500000_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("Operation succeeded");

    assert!(!ledger.rows.is_empty());

    // Should have return of capital and promote allocation
    let roc_rows: Vec<_> = ledger
        .rows
        .iter()
        .filter(|r| r.tranche.contains("Return of Capital"))
        .collect();
    assert_eq!(roc_rows.len(), 1);

    // LP should get back their $1M capital first
    let total_lp_roc = roc_rows[0].to_lp.amount();
    assert!((total_lp_roc - 1000000.0).abs() < 1e-6);
}

#[test]
fn mixed_currency_events_rejected() {
    let spec = {
        let spec = PeFundWaterfallSpec {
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
    .expect("spec builds");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1_000_000_i64, Currency::USD)),
        ),
        FundEvent::distribution(
            test_date(2025, 1, 1),
            Money::from((1_500_000_i64, Currency::EUR)),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let err = engine
        .run(&events)
        .expect_err("mixed-currency events must be rejected");
    assert!(matches!(
        err,
        finstack_quant_core::Error::CurrencyMismatch { .. }
    ));
}

#[test]
fn american_waterfall_processes_deals_chronologically() {
    let spec = {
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
    .expect("spec builds");

    // The chronological order of the two deals is the REVERSE of their deal_id
    // order, so this only passes if deals are processed by earliest date rather
    // than by id or hash bucket.
    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1_000_000_i64, test_currency())),
        )
        .with_deal_id("A_late"),
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1_000_000_i64, test_currency())),
        )
        .with_deal_id("Z_early"),
        FundEvent::proceeds(
            test_date(2022, 1, 1),
            Money::from((1_000_000_i64, test_currency())),
            "A_late",
        ),
        FundEvent::proceeds(
            test_date(2021, 1, 1),
            Money::from((1_000_000_i64, test_currency())),
            "Z_early",
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("runs");

    let first_deal = ledger
        .rows
        .iter()
        .find_map(|r| r.deal_id.as_deref())
        .expect("at least one deal-tagged row");
    assert_eq!(first_deal, "Z_early");
}

#[test]
fn american_waterfall_invariant_to_input_order() {
    let spec = {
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
    .expect("spec builds");

    let mut events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1_000_000_i64, test_currency())),
        )
        .with_deal_id("deal_a"),
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1_000_000_i64, test_currency())),
        )
        .with_deal_id("deal_b"),
        FundEvent::proceeds(
            test_date(2022, 1, 1),
            Money::from((1_500_000_i64, test_currency())),
            "deal_a",
        ),
        FundEvent::proceeds(
            test_date(2021, 1, 1),
            Money::from((900_000_i64, test_currency())),
            "deal_b",
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger_a = engine.run(&events).expect("runs");
    events.reverse();
    let ledger_b = engine.run(&events).expect("runs");
    assert_eq!(ledger_a.rows, ledger_b.rows);
}

#[test]
fn validate_waterfall_spec() {
    // Valid spec
    let valid_spec = {
        let spec = PeFundWaterfallSpec {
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
    };
    assert!(valid_spec.is_ok());

    // Invalid spec - promote shares don't sum to 1.0
    let invalid_spec = PeFundWaterfallSpec {
        style: WaterfallStyle::European,
        tranches: smallvec![PeFundWaterfallTranche::PromoteTier {
            hurdle_irr: 0.0,
            lp_share: 0.7,
            gp_share: 0.4, // 0.7 + 0.4 = 1.1 > 1.0
        }],
        clawback: None,
        day_count: DayCount::Act365F,
        catch_up_mode: CatchUpMode::Full,
    };

    assert!(invalid_spec.validate().is_err());
}

/// A waterfall spec that cannot exhaustively allocate a distribution must
/// FAIL, not silently drop the residual.
///
/// Before the fix, `allocate_distribution` discarded whatever
/// `remaining_amount` survived the tranche loop: a plausible
/// ROC + preferred spec (no terminal promote tier) on a distribution
/// exceeding capital + pref silently vanished the super-preferred profit
/// from LP cashflows, PV, IRR, MOIC, DPI and TVPI — with no error.
#[test]
fn incomplete_spec_with_residual_cash_errors_instead_of_dropping_it() {
    // ROC + 8% pref only — no residual-splitting tier.
    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .expect("spec builds");

    // 1000 in, 1500 out after 4 years: ROC takes 1000, the pref
    // entitlement is ~1000·(1.08⁴ − 1) ≈ 360 — leaving ~140 unallocated.
    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2024, 1, 1),
            Money::from((1500_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let err = engine
        .run(&events)
        .expect_err("residual cash the spec cannot allocate must error");
    let msg = err.to_string();
    assert!(
        msg.contains("allocate") || msg.contains("residual") || msg.contains("remain"),
        "error must explain the unallocated residual: {msg}"
    );

    // The same spec WITH a terminal promote tier allocates everything and
    // must keep working.
    let complete = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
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
    }
    .expect("complete spec builds");
    let ledger = EquityWaterfallEngine::new(&complete)
        .run(&events)
        .expect("exhaustive spec allocates fully");
    // 1,461 ACT/365F days at 8% and an 80/20 residual split.
    let end = test_date(2024, 1, 1);
    assert!((ledger.realized_lp_to_date(end) - 1472.1551704581877).abs() < 1e-6);
    assert!((ledger.realized_gp_to_date(end) - 27.84482954181225).abs() < 1e-6);
}

#[test]
fn catchup_precise_reaches_target_split() {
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
    .expect("Operation succeeded");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((100_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2024, 1, 1),
            Money::from((280_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("Operation succeeded");

    let total_gp: f64 = ledger.realized_gp_to_date(test_date(2024, 1, 1));
    let total_lp: f64 = ledger.realized_lp_to_date(test_date(2024, 1, 1));
    // Full catch-up pays the GP 20% of the USD 180 profit.
    assert!((total_gp - 36.0).abs() < 1e-6);
    assert!((total_lp - 244.0).abs() < 1e-6);

    // Catch-up row should exist with positive GP allocation (likely ~9)
    let catchup_rows: Vec<_> = ledger
        .rows
        .iter()
        .filter(|r| r.tranche.contains("Catch-Up") && r.to_gp.amount() > 0.0)
        .collect();
    assert!(!catchup_rows.is_empty());
}

/// a promote tier's hurdle must gate the GP split.
/// Until the LP-net IRR reaches the hurdle, the tier pays the LP at 100%;
/// only the excess is split at lp/gp shares.
#[test]
fn promote_tier_hurdle_gates_gp_split() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.20,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .expect("spec builds");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2021, 1, 1),
            Money::from((1400_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("runs");

    let total_gp: f64 = ledger.realized_gp_to_date(test_date(2021, 1, 1));
    let total_lp: f64 = ledger.realized_lp_to_date(test_date(2021, 1, 1));

    // LP must first be brought to the 20% hurdle IRR at 100%:
    // entitlement = 1000 · 1.20^t with t = 366/365 (Act/365F, 2020 leap).
    let expected_gp = 39.8800873861707;

    assert!(
        (total_gp - expected_gp).abs() < 0.1,
        "GP carry must only apply above the hurdle entitlement: \
         expected ~{expected_gp}, got {total_gp}"
    );
    assert!(
        total_gp < 79.0,
        "GP carry {total_gp} must be below the ungated 20% of profit (80)"
    );
    assert!((total_lp - 1360.1199126138293).abs() < 1e-6, "LP proceeds");
}

/// when the distribution cannot bring the LP to the
/// hurdle IRR, the GP receives nothing from the promote tier.
#[test]
fn promote_tier_below_hurdle_pays_lp_only() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.20,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .expect("spec builds");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2021, 1, 1),
            Money::from((1100_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("runs");

    let total_gp: f64 = ledger.realized_gp_to_date(test_date(2021, 1, 1));
    let total_lp: f64 = ledger.realized_lp_to_date(test_date(2021, 1, 1));
    assert!(
        total_gp.abs() < 1e-9,
        "GP must receive nothing below the hurdle, got {total_gp}"
    );
    assert!((total_lp - 1100.0).abs() < 1e-6, "LP receives everything");
}

/// multiple promote tiers cascade — each tier's split
/// applies only between its own hurdle and the next tier's hurdle.
#[test]
fn promote_tiers_cascade_at_next_hurdle() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.08,
                    lp_share: 0.8,
                    gp_share: 0.2
                },
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.20,
                    lp_share: 0.7,
                    gp_share: 0.3
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .expect("spec builds");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2021, 1, 1),
            Money::from((2000_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("runs");

    // Independent USD waterfall, 366 ACT/365F days. The LP moves from
    // 8% to 20% in the 80/20 band, then receives 70% above it.
    let expected_gp_tier1 = 30.0929546797248;
    let expected_gp_tier2 = 230.792244675339;

    assert_eq!(ledger.rows.len(), 3);
    assert!(ledger.rows[1].tranche.starts_with("Promote 8.0%"));
    assert!(ledger.rows[2].tranche.starts_with("Promote 20.0%"));
    let gp_tier1 = ledger.rows[1].to_gp.amount();
    let gp_tier2 = ledger.rows[2].to_gp.amount();

    assert!(
        (gp_tier1 - expected_gp_tier1).abs() < 0.1,
        "tier-1 GP should be ~{expected_gp_tier1}, got {gp_tier1}"
    );
    assert!(
        (gp_tier2 - expected_gp_tier2).abs() < 0.1,
        "tier-2 GP should be ~{expected_gp_tier2}, got {gp_tier2}"
    );

    let end = test_date(2021, 1, 1);
    assert!((ledger.realized_lp_to_date(end) - 1739.1148006449364).abs() < 1e-6);
    assert!((ledger.realized_gp_to_date(end) - 260.8851993550636).abs() < 1e-6);
}

/// the ledger's `lp_irr_to_date` must be computed
/// from the LP-net history (contributions + ledger `to_lp`), not from
/// gross fund events that include GP carry.
#[test]
fn lp_irr_to_date_uses_ledger_net_flows() {
    let spec = {
        let spec = PeFundWaterfallSpec {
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
    .expect("spec builds");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2021, 1, 1),
            Money::from((1500_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("runs");

    // LP receives 1000 (RoC) + 0.8·500 = 1400 net of GP carry.
    let total_lp: f64 = ledger.realized_lp_to_date(test_date(2021, 1, 1));
    assert!((total_lp - 1400.0).abs() < 1e-6);

    // Annualized 1.4x net and 1.5x gross returns over 366 ACT/365F days.
    let expected_net_irr = 0.39871353915593;
    let gross_irr = 0.498339177876276;

    let last_irr = ledger
        .rows
        .last()
        .and_then(|r| r.lp_irr_to_date)
        .expect("last row has an LP IRR");
    assert!(
        (last_irr - expected_net_irr).abs() < 1e-3,
        "lp_irr_to_date {last_irr} should match the LP-net IRR {expected_net_irr}"
    );
    assert!(
        last_irr < gross_irr - 0.05,
        "lp_irr_to_date {last_irr} must sit well below the gross-event IRR {gross_irr}"
    );
}

#[test]
fn clawback_preserves_early_return_dates_with_every_holdback() {
    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1_000_000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2021, 1, 1),
            Money::from((1_200_000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2025, 1, 1),
            Money::from((100_000_i64, test_currency())),
        ),
    ];
    for holdback in [0.0, 0.5, 1.0] {
        let spec = {
            let spec = PeFundWaterfallSpec {
                clawback: Some(ClawbackSpec {
                    holdback_decimal: Some(holdback),
                    ..Default::default()
                }),
                tranches: smallvec::smallvec![
                    PeFundWaterfallTranche::ReturnOfCapital,
                    PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                    PeFundWaterfallTranche::CatchUp { gp_share: 1.0 },
                    PeFundWaterfallTranche::PromoteTier {
                        hurdle_irr: 0.08,
                        lp_share: 0.8,
                        gp_share: 0.2
                    }
                ],
                ..Default::default()
            };
            spec.validate().map(|()| spec)
        }
        .expect("spec");
        let ledger = EquityWaterfallEngine::new(&spec)
            .run(&events)
            .expect("dated reconciliation");
        let gp: f64 = ledger.realized_gp_to_date(test_date(2025, 1, 1));
        let lp: f64 = ledger.realized_lp_to_date(test_date(2025, 1, 1));
        assert!((gp - 60_000.0).abs() < 1e-6, "holdback={holdback}, gp={gp}");
        assert!((lp - 1_240_000.0).abs() < 1e-6);
        assert!(
            ledger
                .rows
                .iter()
                .filter(|row| row.tranche.contains("Clawback"))
                .all(|row| row.to_gp.amount() >= -1e-6)
        );
    }
}

#[test]
fn clawback_reconciles_later_capital_and_releases_escrow_to_lp() {
    for (later_capital, expected_gp, expected_lp) in [(40_i64, 2.0, 148.0), (90_i64, 0.0, 150.0)] {
        let events = vec![
            FundEvent::contribution(
                test_date(2020, 1, 1),
                Money::from((100_i64, test_currency())),
            ),
            FundEvent::distribution(
                test_date(2021, 1, 1),
                Money::from((150_i64, test_currency())),
            ),
            FundEvent::contribution(
                test_date(2023, 1, 1),
                Money::from((later_capital, test_currency())),
            ),
        ];
        for holdback in [0.0, 0.5, 1.0] {
            let spec = {
                let spec = PeFundWaterfallSpec {
                    clawback: Some(ClawbackSpec {
                        holdback_decimal: Some(holdback),
                        ..Default::default()
                    }),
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
            .expect("spec");
            let ledger = EquityWaterfallEngine::new(&spec)
                .run(&events)
                .expect("later-capital reconciliation");
            let gp: f64 = ledger.realized_gp_to_date(test_date(2023, 1, 1));
            let lp: f64 = ledger.realized_lp_to_date(test_date(2023, 1, 1));
            assert!(
                (gp - expected_gp).abs() < 1e-6,
                "capital={later_capital} holdback={holdback} gp={gp}"
            );
            assert!(
                (lp - expected_lp).abs() < 1e-6,
                "escrow must be fully allocated"
            );
        }
    }
}

#[test]
fn dated_hurdle_uses_fixed_rate_npv_with_later_contributions() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.08,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .expect("spec");
    let start = test_date(2020, 1, 1);
    let early = test_date(2021, 1, 1);
    let later = test_date(2024, 1, 1);
    let end = test_date(2025, 1, 1);
    let flows = vec![
        (start, Money::from((-100_i64, test_currency()))),
        (early, Money::from((150_i64, test_currency()))),
        (later, Money::from((-90_i64, test_currency()))),
    ];
    // Net USD entitlement with each dated flow compounded at 8% ACT/365F to 2025.
    let expected = 40.0989020965341;
    let actual = EquityWaterfallEngine::new(&spec)
        .calculate_preferred_amount(0.08, &flows, end)
        .expect("fixed hurdle has a unique additional-payment solution");
    assert!((actual - expected).abs() < 1e-12);
}

#[test]
fn clawback_preserves_dated_partial_capital_and_catchup_modes() {
    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((100_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2021, 1, 1),
            Money::from((50_i64, test_currency())),
        ),
        FundEvent::contribution(
            test_date(2022, 1, 1),
            Money::from((20_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2023, 1, 1),
            Money::from((150_i64, test_currency())),
        ),
    ];
    // Independent dated 8% ACT/365F preferred balance with the USD 50
    // capital return in 2021 and USD 20 call in 2022. Both catch-up
    // modes can reach 20% of the full USD 80 profit.
    for (mode, expected_gp, expected_lp) in [
        (None, 12.144_447_179_797_432, 187.855_552_820_202_57),
        (Some(CatchUpMode::Partial), 16.0, 184.0),
        (Some(CatchUpMode::Full), 16.0, 184.0),
    ] {
        let mut tranches = smallvec![
            PeFundWaterfallTranche::ReturnOfCapital,
            PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
        ];
        if mode.is_some() {
            tranches.push(PeFundWaterfallTranche::CatchUp { gp_share: 0.5 });
        }
        tranches.push(PeFundWaterfallTranche::PromoteTier {
            hurdle_irr: 0.08,
            lp_share: 0.8,
            gp_share: 0.2,
        });
        let plain = PeFundWaterfallSpec {
            tranches,
            catch_up_mode: mode.unwrap_or_default(),
            ..Default::default()
        };
        plain.validate().expect("spec");
        let baseline = EquityWaterfallEngine::new(&plain)
            .run(&events)
            .expect("dated allocations");
        let baseline_gp: f64 = baseline.realized_gp_to_date(test_date(2023, 1, 1));
        assert!((baseline_gp - expected_gp).abs() < 1e-6);
        for holdback in [0.0, 0.5, 1.0] {
            let mut reconciled = plain.clone();
            reconciled.clawback = Some(ClawbackSpec {
                holdback_decimal: Some(holdback),
                ..Default::default()
            });
            let ledger = EquityWaterfallEngine::new(&reconciled)
                .run(&events)
                .expect("reconciled allocations");
            let gp: f64 = ledger.realized_gp_to_date(test_date(2023, 1, 1));
            let lp: f64 = ledger.realized_lp_to_date(test_date(2023, 1, 1));
            assert!(
                (gp - expected_gp).abs() < 1e-6,
                "mode={mode:?} holdback={holdback}, gp={gp}, expected={expected_gp}"
            );
            assert!((lp - expected_lp).abs() < 1e-6);
        }
    }
}

#[test]
fn american_deal_carry_is_reconciled_against_whole_fund_capital() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::American,
            clawback: Some(ClawbackSpec {
                holdback_decimal: Some(0.5),
                ..Default::default()
            }),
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
    .expect("spec");
    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((100_i64, test_currency())),
        )
        .with_deal_id("A"),
        FundEvent::distribution(
            test_date(2021, 1, 1),
            Money::from((150_i64, test_currency())),
        )
        .with_deal_id("A"),
        FundEvent::contribution(
            test_date(2023, 1, 1),
            Money::from((90_i64, test_currency())),
        )
        .with_deal_id("B"),
    ];
    let ledger = EquityWaterfallEngine::new(&spec)
        .run(&events)
        .expect("deal allocation and fund clawback");
    assert!(
        ledger
            .rows
            .iter()
            .any(|row| row.deal_id.as_deref() == Some("A") && row.to_gp.amount() > 0.0)
    );
    let gp: f64 = ledger.realized_gp_to_date(test_date(2023, 1, 1));
    let lp: f64 = ledger.realized_lp_to_date(test_date(2023, 1, 1));
    assert!(gp.abs() < 1e-12);
    assert!((lp - 150.0).abs() < 1e-12);
}

#[test]
fn clawback_fund_end_overdistribution() {
    let claw = ClawbackSpec {
        holdback_decimal: None,
        ..Default::default()
    };

    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            clawback: Some(claw),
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
    .expect("Operation succeeded");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((100_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2022, 1, 1),
            Money::from((150_i64, test_currency())),
        ),
        FundEvent::contribution(
            test_date(2023, 1, 1),
            Money::from((90_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("Operation succeeded");

    // Last row should be clawback settlement with negative GP amount
    let last = ledger.rows.last().expect("rows");
    assert!(last.tranche.contains("Clawback Settlement"));
    assert!(last.to_gp.amount() < 0.0);
    // In this scenario, first promote paid GP 10; final profit is 0 so GP should return ~10
    assert!((last.to_gp.amount() + 10.0).abs() < 1e-6);
}

#[test]
fn clawback_no_catchup_does_not_over_release() {
    // No catch-up tranche: GP entitlement on lifetime profit is the
    // promote share of profit *above the preferred return*, not
    // profit × gp_share. The old formula released 10 (= 50 × 0.2); the
    // catch-up-aware replay releases only (50 − pref) × 0.2.
    let claw = ClawbackSpec {
        holdback_decimal: Some(1.0), // all carry held back until settlement
        ..Default::default()
    };

    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            clawback: Some(claw),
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
    }
    .expect("spec");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((100_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2022, 1, 1),
            Money::from((150_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("run");

    let settlement = ledger
        .rows
        .iter()
        .find(|r| r.tranche.contains("Clawback Settlement"))
        .expect("settlement row");

    // Act365F tenor 2020-01-01 → 2022-01-01 is 731/365 years.
    let expected_gp = 6.66708072203466;
    assert!(
        (settlement.to_gp.amount() - expected_gp).abs() < 1e-3,
        "settlement {} should equal promote share above pref {expected_gp}",
        settlement.to_gp.amount()
    );
    assert!(
        settlement.to_gp.amount() < 10.0 - 1e-6,
        "must not over-release to the GP at profit × gp_share (10): {}",
        settlement.to_gp.amount()
    );
}

#[test]
fn partial_catchup_consumes_both_gp_and_lp_shares() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            catch_up_mode: CatchUpMode::Partial,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                PeFundWaterfallTranche::CatchUp { gp_share: 0.5 },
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
    .expect("spec");
    let events = vec![
        FundEvent::contribution(
            test_date(2021, 1, 1),
            Money::from((100_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2022, 1, 1),
            Money::from((109_i64, test_currency())),
        ),
    ];
    let ledger = EquityWaterfallEngine::new(&spec)
        .run(&events)
        .expect("waterfall");
    let gp: f64 = ledger.realized_gp_to_date(test_date(2022, 1, 1));
    let lp: f64 = ledger.realized_lp_to_date(test_date(2022, 1, 1));
    assert!((gp - 0.5).abs() < 1e-10, "GP {gp}");
    assert!((lp - 108.5).abs() < 1e-10);
}

#[test]
fn clawback_partial_catchup_does_not_over_release() {
    // Partial catch-up caps the GP's catch-up take at gp_share of each
    // dollar, so lifetime GP entitlement is below the full-catch-up
    // profit × promote-share figure the old settlement formula used.
    let claw = ClawbackSpec {
        holdback_decimal: Some(1.0),
        ..Default::default()
    };

    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            catch_up_mode: CatchUpMode::Partial,
            clawback: Some(claw),
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                PeFundWaterfallTranche::CatchUp { gp_share: 0.5 },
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
    .expect("spec");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((100_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2022, 1, 1),
            Money::from((120_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("run");

    let settlement = ledger
        .rows
        .iter()
        .find(|r| r.tranche.contains("Clawback Settlement"))
        .expect("settlement row");

    // Replay economics: RoC 100 → pref P = 100·1.08^t − 100 → catch-up
    // takes min(0.5 × remaining, needed) → promote splits the rest 80/20.
    let expected_gp = 1.66770180508664; // USD after 731 ACT/365F days.
    assert!(
        (settlement.to_gp.amount() - expected_gp).abs() < 1e-3,
        "settlement {} should equal partial-catch-up entitlement {expected_gp}",
        settlement.to_gp.amount()
    );
    // Old formula: profit × first promote gp_share = 20 × 0.2 = 4.0.
    assert!(
        settlement.to_gp.amount() < 4.0 - 1e-6,
        "must not over-release at full-catch-up economics (4.0): {}",
        settlement.to_gp.amount()
    );
}

#[test]
fn clawback_settles_on_the_last_event_date() {
    let claw = ClawbackSpec {
        holdback_decimal: Some(0.1),
        ..Default::default()
    };

    let spec = {
        let spec = PeFundWaterfallSpec {
            clawback: Some(claw),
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
    .expect("Operation succeeded");

    let events = vec![
        FundEvent::contribution(
            test_date(2025, 1, 1),
            Money::from((100_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2025, 6, 15), // 2025Q2
            Money::from((150_i64, test_currency())),
        ),
    ];

    let ledger = EquityWaterfallEngine::new(&spec)
        .run(&events)
        .expect("Operation succeeded");

    // Find clawback settlement row
    let clawback_row = ledger
        .rows
        .iter()
        .find(|r| r.tranche.contains("Clawback Settlement"))
        .expect("Should have clawback settlement");

    assert_eq!(clawback_row.date, test_date(2025, 6, 15));
}

/// Regression test: C16 — PreferredIrr tranche must not double-count same-date LP cash
/// already allocated by earlier tranches (e.g. ReturnOfCapital) within the same distribution.
///
/// Setup: LP contributes $1 000 at t=0. At t=5y the fund returns $1 500.
/// Tranches: ReturnOfCapital → PreferredIrr(8%) → PromoteTier(80/20).
///
/// RoC tranche allocates $1 000 to LP first.  Remaining $500 goes to preferred.
/// 8% IRR over 5y on $1 000 requires ~$1 469.33 total to LP.  The LP has already
/// received $1 000 as RoC, so the preferred tier should award at most ~$469.33 to LP.
///
/// The buggy code omits the $1 000 same-date RoC cash from the IRR solve, making it
/// think the LP has received $0 so far on this date, so it computes ~$1 469 as the
/// preferred requirement — far more than the $500 remaining — and allocates the full
/// $500 to the preferred tier, leaving $0 for the promote tier.
///
/// After the fix the preferred tier is correctly capped and the promote tier receives
/// its share of the remaining profit.
#[test]
fn preferred_irr_does_not_double_count_same_date_roc() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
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
    }
    .expect("Valid spec");

    // LP contributes $1 000; fund distributes $1 500 five years later.
    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2025, 1, 1),
            Money::from((1500_i64, test_currency())),
        ),
    ];

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger = engine.run(&events).expect("Run succeeded");

    let total_lp: f64 = ledger.realized_lp_to_date(test_date(2025, 1, 1));
    let total_gp: f64 = ledger.realized_gp_to_date(test_date(2025, 1, 1));

    // USD 1,000 compounded at 8% over 1,827 ACT/365F days, then 80/20
    // on only the proceeds remaining after principal and preference.
    assert!((total_lp - 1493.9895658973053).abs() < 1e-6);
    assert!((total_gp - 6.010434102694797).abs() < 1e-6);
    assert_eq!(ledger.rows[1].tranche.as_ref(), "Preferred Return 8.0%");
    assert!((ledger.rows[1].to_lp.amount() - 469.947829486526).abs() < 1e-6);
}

#[test]
fn non_finite_preferred_irr_rejected_at_build() {
    // Bad hurdle inputs must fail loudly at construction, not mid-solve.
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, -1.1] {
        let result = {
            let spec = PeFundWaterfallSpec {
                tranches: smallvec::smallvec![PeFundWaterfallTranche::PreferredIrr {
                    hurdle_irr: bad
                }],
                ..Default::default()
            };
            spec.validate().map(|()| spec)
        };
        assert!(
            matches!(result, Err(finstack_quant_core::Error::Validation(_))),
            "non-finite preferred IRR {bad} must be rejected at build"
        );
    }
}

#[test]
fn out_of_range_catchup_share_rejected_at_build() {
    for bad in [-0.1, 1.5, f64::NAN] {
        let result = {
            let spec = PeFundWaterfallSpec {
                tranches: smallvec::smallvec![
                    PeFundWaterfallTranche::ReturnOfCapital,
                    PeFundWaterfallTranche::CatchUp { gp_share: bad },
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
        assert!(
            matches!(result, Err(finstack_quant_core::Error::Validation(_))),
            "catch-up GP share {bad} must be rejected at build"
        );
    }
}

#[test]
fn out_of_range_holdback_pct_rejected_at_build() {
    for bad in [-0.1, 1.5, f64::NAN] {
        let result = {
            let spec = PeFundWaterfallSpec {
                clawback: Some(ClawbackSpec {
                    holdback_decimal: Some(bad),
                    ..Default::default()
                }),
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
        };
        assert!(
            matches!(result, Err(finstack_quant_core::Error::Validation(_))),
            "holdback percentage {bad} must be rejected at build"
        );
    }
}

#[test]
fn american_rejects_events_without_deal_id() {
    let spec = {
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
    .expect("spec builds");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((1_000_000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2022, 1, 1),
            Money::from((1_500_000_i64, test_currency())),
        ),
    ];

    let error = EquityWaterfallEngine::new(&spec)
        .run(&events)
        .expect_err("American waterfall requires deal-tagged events");
    assert!(error.to_string().contains("deal_id"));
}

#[test]
fn american_tracks_carry_independently_by_deal() {
    let spec = {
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
    .expect("spec builds");

    let events = vec![
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((100_i64, test_currency())),
        )
        .with_deal_id("WINNER"),
        FundEvent::contribution(
            test_date(2020, 1, 1),
            Money::from((100_i64, test_currency())),
        )
        .with_deal_id("LOSER"),
        FundEvent::proceeds(
            test_date(2021, 1, 1),
            Money::from((150_i64, test_currency())),
            "WINNER",
        ),
        FundEvent::proceeds(
            test_date(2022, 1, 1),
            Money::from((50_i64, test_currency())),
            "LOSER",
        ),
    ];

    let ledger = EquityWaterfallEngine::new(&spec)
        .run(&events)
        .expect("deal-by-deal waterfall runs");
    assert_eq!(ledger.rows.len(), 3);
    for (row, (deal, carry)) in
        ledger
            .rows
            .iter()
            .zip([("WINNER", 0.0), ("WINNER", 10.0), ("LOSER", 0.0)])
    {
        assert_eq!(row.deal_id.as_deref(), Some(deal));
        assert_eq!(row.to_gp.amount(), carry);
    }
}

#[test]
fn same_date_events_are_order_invariant() {
    // A same-date contribution and distribution must produce the same
    // economics regardless of caller input order: contributions are
    // canonically processed first.
    let spec = {
        let spec = PeFundWaterfallSpec {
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
    .expect("spec builds");

    let contribution = FundEvent::contribution(
        test_date(2020, 1, 1),
        Money::from((1_000_000_i64, test_currency())),
    );
    let same_day_call = FundEvent::contribution(
        test_date(2022, 1, 1),
        Money::from((500_000_i64, test_currency())),
    );
    let distribution = FundEvent::distribution(
        test_date(2022, 1, 1),
        Money::from((1_200_000_i64, test_currency())),
    );

    let engine = EquityWaterfallEngine::new(&spec);
    let ledger_a = engine
        .run(&[
            contribution.clone(),
            same_day_call.clone(),
            distribution.clone(),
        ])
        .expect("runs");
    let ledger_b = engine
        .run(&[contribution, distribution, same_day_call])
        .expect("runs");
    assert_eq!(ledger_a.rows, ledger_b.rows);

    // Same-day called capital is at risk before the distribution: the
    // return-of-capital tier covers the full 1.5M of contributions.
    assert_eq!(ledger_a.rows.len(), 1);
    assert_eq!(ledger_a.rows[0].tranche.as_ref(), "Return of Capital");
    let roc_lp = ledger_a.rows[0].to_lp.amount();
    assert!(
        (roc_lp - 1_200_000.0).abs() < 1e-6,
        "distribution should be consumed by RoC against 1.5M unreturned, got {roc_lp}"
    );
}

#[test]
fn lp_irr_to_date_propagates_invalid_day_count_and_handles_same_sign_flows() {
    let mut spec = {
        let spec = PeFundWaterfallSpec {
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
    .expect("valid spec");

    let engine = EquityWaterfallEngine::new(&spec);
    let same_sign = vec![
        (
            test_date(2020, 1, 1),
            Money::from((-100_i64, test_currency())),
        ),
        (
            test_date(2021, 1, 1),
            Money::from((-50_i64, test_currency())),
        ),
    ];
    assert_eq!(
        engine
            .calculate_lp_irr_to_date(&same_sign)
            .expect("economically undefined IRR yields None"),
        None
    );

    let two_sign = vec![
        (
            test_date(2020, 1, 1),
            Money::from((-100_i64, test_currency())),
        ),
        (
            test_date(2021, 1, 1),
            Money::from((120_i64, test_currency())),
        ),
    ];
    assert!(
        engine
            .calculate_lp_irr_to_date(&two_sign)
            .expect("valid two-sign flows")
            .is_some()
    );

    spec.day_count = DayCount::Thirty360;
    let bad_engine = EquityWaterfallEngine::new(&spec);
    let err = bad_engine
        .calculate_lp_irr_to_date(&two_sign)
        .expect_err("unsupported day_count must not be masked as None");
    assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
}

#[test]
fn partial_catchup_credits_lp_share_toward_subsequent_promote_hurdle() {
    let spec = {
        let spec = PeFundWaterfallSpec {
            catch_up_mode: CatchUpMode::Partial,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                PeFundWaterfallTranche::CatchUp { gp_share: 0.5 },
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.15,
                    lp_share: 0.8,
                    gp_share: 0.2
                }
            ],
            ..Default::default()
        };
        spec.validate().map(|()| spec)
    }
    .expect("valid waterfall spec");

    let events = vec![
        FundEvent::contribution(
            test_date(2021, 1, 1),
            Money::from((1_000_i64, test_currency())),
        ),
        FundEvent::distribution(
            test_date(2022, 1, 1),
            Money::from((1_200_i64, test_currency())),
        ),
    ];

    let ledger = EquityWaterfallEngine::new(&spec)
        .run(&events)
        .expect("waterfall execution");

    let catchup = ledger
        .rows
        .iter()
        .find(|row| row.tranche.as_ref() == "Catch-Up")
        .expect("catch-up row");
    assert!((catchup.to_lp.amount() - catchup.to_gp.amount()).abs() < 1e-6);

    let promote = ledger
        .rows
        .iter()
        .find(|row| row.tranche.contains("Promote 15.0%+"))
        .expect("promote row");
    // USD 53.333333 catch-up, half credited to LP before the 15% hurdle.
    let expected_promote_gp = 4.666_666_666_666_667;
    assert!(
        (promote.to_gp.amount() - expected_promote_gp).abs() < 1e-3,
        "promote GP split must credit Catch-Up LP allocation toward 15% hurdle: got {}, expected {expected_promote_gp}",
        promote.to_gp.amount()
    );
}

#[test]
fn american_run_from_frozen_prefix_preserves_historical_rows() {
    let base_spec = PeFundWaterfallSpec {
        style: WaterfallStyle::American,
        tranches: smallvec::smallvec![
            PeFundWaterfallTranche::ReturnOfCapital,
            PeFundWaterfallTranche::PromoteTier {
                hurdle_irr: 0.0,
                lp_share: 0.80,
                gp_share: 0.20,
            },
        ],
        ..Default::default()
    };
    let bumped_spec = PeFundWaterfallSpec {
        style: WaterfallStyle::American,
        tranches: smallvec::smallvec![
            PeFundWaterfallTranche::ReturnOfCapital,
            PeFundWaterfallTranche::PromoteTier {
                hurdle_irr: 0.0,
                lp_share: 0.70,
                gp_share: 0.30,
            },
        ],
        ..Default::default()
    };
    let events = vec![
        FundEvent::contribution(
            test_date(2022, 1, 1),
            Money::from((1_000_i64, test_currency())),
        )
        .with_deal_id("DEAL-A")
        .with_event_id("c-a1"),
        FundEvent::distribution(
            test_date(2023, 1, 1),
            Money::from((1_500_i64, test_currency())),
        )
        .with_deal_id("DEAL-A")
        .with_event_id("d-a1"),
        FundEvent::contribution(
            test_date(2022, 6, 1),
            Money::from((1_000_i64, test_currency())),
        )
        .with_deal_id("DEAL-B")
        .with_event_id("c-b1"),
        FundEvent::distribution(
            test_date(2024, 1, 1),
            Money::from((1_500_i64, test_currency())),
        )
        .with_deal_id("DEAL-B")
        .with_event_id("d-b1"),
    ];

    let freeze_through = test_date(2023, 6, 30);
    let base_ledger = EquityWaterfallEngine::new(&base_spec)
        .run(&events)
        .expect("base american ledger");
    let frozen_ledger = EquityWaterfallEngine::new(&bumped_spec)
        .run_from_frozen_prefix(&events, &base_ledger, freeze_through)
        .expect("frozen american ledger");

    let frozen_base: Vec<_> = base_ledger
        .rows
        .iter()
        .filter(|r| r.date <= freeze_through)
        .collect();
    let frozen_bumped: Vec<_> = frozen_ledger
        .rows
        .iter()
        .filter(|r| r.date <= freeze_through)
        .collect();
    assert_eq!(frozen_base.len(), frozen_bumped.len());
    for (b, n) in frozen_base.iter().zip(frozen_bumped.iter()) {
        assert_eq!(b.date, n.date);
        assert_eq!(b.deal_id, n.deal_id);
        assert_eq!(b.tranche, n.tranche);
        assert_eq!(b.to_lp, n.to_lp);
        assert_eq!(b.to_gp, n.to_gp);
    }

    // Future deal B profit of 500 uses bumped 70/30 split (GP = 150, LP = 350).
    let deal_b_promote = frozen_ledger
        .rows
        .iter()
        .find(|r| r.deal_id.as_deref() == Some("DEAL-B") && r.tranche.contains("Promote"))
        .expect("deal B promote row");
    assert!((deal_b_promote.to_gp.amount() - 150.0).abs() < 1e-9);
    assert!((deal_b_promote.to_lp.amount() - 350.0).abs() < 1e-9);
}
