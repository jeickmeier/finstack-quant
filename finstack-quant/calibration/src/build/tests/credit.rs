//! Quote-to-CDS-instrument construction tests.
#![allow(clippy::unwrap_used, clippy::panic)]

use crate::build::BuildCtx;
use crate::build::cds::build_cds_instrument;
use crate::build::cds_tranche::{CdsTrancheBuildOverrides, build_cds_tranche_instrument};
use crate::quotes::CdsQuote;
use crate::quotes::CdsTrancheQuote;
use crate::quotes::Pillar;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use finstack_quant_valuations_core::market::conventions::{CdsConvention, CdsValuationConvention};
use finstack_quant_valuations_credit::cds::IsdaCdsSchedule;
use rust_decimal::Decimal;
use time::macros::date;

#[test]
fn test_build_cds_par_spread() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 10).unwrap();
    let mut curve_ids = FxHashMap::default();
    curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("credit".to_string(), "XYZ-CORP-SNR".to_string());
    let ctx = BuildCtx::new(as_of, 1_000_000.0, curve_ids);

    // Use USD:IsdaNa
    let key = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    };

    let quote = CdsQuote::CdsParSpread {
        id: "CDS-TEST-1".into(),
        entity: "XYZ-CORP-SNR".to_string(),
        convention: key,
        pillar: Pillar::Tenor(Tenor::parse("5Y").unwrap()),
        spread_bp: 120.0,
        recovery_rate: 0.40,
    };

    // Note: This relies on USD:IsdaNa being in the embedded registry.
    // If not, we might fail like in rates. But we added IsdaNa to enum.
    let instrument = build_cds_instrument(&quote, &ctx).expect("build cds par");

    assert_eq!(instrument.id(), "CDS-TEST-1");

    {
        let cds = instrument;
        assert_eq!(cds.notional.currency(), Currency::USD);
        assert_eq!(cds.premium_leg.coupon_bp, Decimal::from(120));
        assert_eq!(cds.protection_leg.recovery_rate, 0.40);
        assert_eq!(cds.protection_leg.settlement_delay, 0);
        assert_eq!(cds.convention, CdsConvention::IsdaNa);
        assert_eq!(cds.doc_clause, Some(CdsDocClause::IsdaNa));
        // Verify discount/credit curve ids come from BuildCtx role mappings
        assert_eq!(cds.premium_leg.discount_curve_id.as_str(), "USD-OIS");
        assert_eq!(cds.protection_leg.credit_curve_id.as_str(), "XYZ-CORP-SNR");
    }
}

#[test]
fn test_build_cds_upfront() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 10).unwrap();
    let mut curve_ids = FxHashMap::default();
    curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("credit".to_string(), "XYZ-CREDIT".to_string());

    let ctx = BuildCtx::new(as_of, 1_000_000.0, curve_ids.clone());

    let key = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    };

    let quote = CdsQuote::CdsUpfront {
        id: "CDS-TEST-UP".into(),
        entity: "XYZ-CORP-SNR".to_string(),
        convention: key.clone(),
        pillar: Pillar::Tenor(Tenor::parse("5Y").unwrap()),
        coupon_bp: 100.0,
        upfront_fraction: 0.02,
        upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
        recovery_rate: 0.40,
    };

    let instrument = build_cds_instrument(&quote, &ctx).expect("build cds upfront");

    {
        let cds = instrument;
        assert_eq!(cds.premium_leg.coupon_bp, Decimal::from(100)); // Running
        assert_eq!(cds.protection_leg.settlement_delay, 0);
        assert_eq!(cds.convention, CdsConvention::IsdaNa);
        assert_eq!(cds.doc_clause, Some(CdsDocClause::IsdaNa));
        let (settlement, amount) = cds.upfront.unwrap();
        assert_eq!(settlement, date!(2025 - 01 - 15));
        assert_eq!(amount.amount(), 20_000.0);
        assert_eq!(cds.premium_leg.discount_curve_id.as_str(), "USD-OIS");
        assert_eq!(cds.protection_leg.credit_curve_id.as_str(), "XYZ-CREDIT");
    }

    let dirty_ctx = BuildCtx::new(as_of, 1_000_000.0, curve_ids)
        .with_cds_valuation_convention(Some(CdsValuationConvention::IsdaDirty));
    let actual_quote = CdsQuote::CdsUpfront {
        id: "CDS-TEST-UP-CASH".into(),
        entity: "XYZ-CORP-SNR".to_string(),
        convention: key,
        pillar: Pillar::Tenor(Tenor::parse("5Y").unwrap()),
        coupon_bp: 100.0,
        upfront_fraction: 0.02,
        upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
        recovery_rate: 0.40,
    };
    let dirty_cds = build_cds_instrument(&actual_quote, &dirty_ctx).expect("build dirty upfront");
    assert_eq!(dirty_cds.upfront.expect("upfront").1.amount(), 20_000.0);
}

#[test]
fn clean_upfront_settles_at_t_plus_three_on_the_quote_calendar() {
    // TARGET closes for Good Friday and Easter Monday. Only the dirty
    // convention takes the regional one-day lag from the EUR registry.
    let ctx = BuildCtx::new(
        date!(2025 - 04 - 17),
        1_000_000.0,
        [
            ("discount".into(), "EUR-OIS".into()),
            ("credit".into(), "XYZ-EUR".into()),
        ]
        .into_iter()
        .collect(),
    );
    let quote = CdsQuote::CdsUpfront {
        id: "CDS-EUR".into(),
        entity: "XYZ-EUR".into(),
        convention: CdsConventionKey {
            currency: Currency::EUR,
            doc_clause: CdsDocClause::IsdaEu,
        },
        pillar: Pillar::Date(date!(2030 - 06 - 20)),
        coupon_bp: 100.0,
        upfront_fraction: 0.02,
        upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
        recovery_rate: 0.40,
    };
    let clean = build_cds_instrument(&quote, &ctx).unwrap();
    assert_eq!(clean.protection_leg.settlement_delay, 0);
    assert_eq!(clean.upfront.unwrap().0, date!(2025 - 04 - 24));
    let dirty_ctx = ctx.with_cds_valuation_convention(Some(CdsValuationConvention::IsdaDirty));
    let dirty = build_cds_instrument(&quote, &dirty_ctx).unwrap();
    assert_eq!(dirty.protection_leg.settlement_delay, 1);
    assert_eq!(dirty.upfront.unwrap().0, date!(2025 - 04 - 22));
}

#[test]
fn clean_cds_anchors_follow_adjusted_step_in_and_tranches_keep_trade_date_rolls() {
    use time::Month::{December, June, March, September};

    // Trade windows and expected anchors on either side of every 2026 roll.
    // The CDS and tranche roll on different trade dates in March and June.
    for (month, days, cds_start, tranche_start) in [
        (March, 15..=18, date!(2025 - 12 - 22), date!(2025 - 12 - 20)),
        (March, 19..=19, date!(2026 - 03 - 20), date!(2025 - 12 - 20)),
        (March, 20..=25, date!(2026 - 03 - 20), date!(2026 - 03 - 20)),
        (June, 15..=19, date!(2026 - 03 - 20), date!(2026 - 03 - 20)),
        (June, 20..=20, date!(2026 - 03 - 20), date!(2026 - 06 - 20)),
        (June, 21..=25, date!(2026 - 06 - 22), date!(2026 - 06 - 20)),
        (
            September,
            15..=19,
            date!(2026 - 06 - 22),
            date!(2026 - 06 - 20),
        ),
        (
            September,
            20..=25,
            date!(2026 - 09 - 21),
            date!(2026 - 09 - 20),
        ),
        (
            December,
            15..=19,
            date!(2026 - 09 - 21),
            date!(2026 - 09 - 20),
        ),
        (
            December,
            20..=25,
            date!(2026 - 12 - 21),
            date!(2026 - 12 - 20),
        ),
    ] {
        for day in days {
            let trade = Date::from_calendar_date(2026, month, day).unwrap();
            let mut curve_ids = FxHashMap::default();
            curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
            curve_ids.insert("credit".to_string(), "CDX.NA.IG".to_string());
            let ctx = BuildCtx::new(trade, 1_000_000.0, curve_ids);
            let convention = CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            };
            let cds_quote = CdsQuote::CdsUpfront {
                id: "CDS-ROLL".into(),
                entity: "CDX.NA.IG".to_string(),
                convention: convention.clone(),
                pillar: Pillar::Tenor(Tenor::parse("5Y").unwrap()),
                coupon_bp: 100.0,
                upfront_fraction: 0.02,
                upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
                recovery_rate: 0.40,
            };
            let cds = build_cds_instrument(&cds_quote, &ctx).unwrap();
            assert_eq!(cds.premium_leg.start, cds_start, "CDS trade {trade}");
            assert_eq!(cds.protection_start(), cds_start, "CDS trade {trade}");
            let settlement = cds.upfront.unwrap().0;
            assert!(settlement > trade, "CDS trade {trade}");
            let discount = DiscountCurve::flat("USD-OIS", trade, 0.0, DayCount::Act365F).unwrap();
            let schedule = IsdaCdsSchedule::new(&cds, &discount, trade, settlement).unwrap();
            assert_eq!(
                cds.clean_quote_accrual(trade).unwrap(),
                schedule.accrued(),
                "CDS trade {trade}"
            );

            let tranche_quote = CdsTrancheQuote {
                fit_tolerance: 1e-3,
                upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
                settlement_date: settlement,
                credit_events: Vec::new(),
                id: "TRANCHE-ROLL".into(),
                index: "CDX.NA.IG".to_string(),
                series: 46,
                index_version: 1,
                attachment: 0.03,
                detachment: 0.07,
                maturity: Date::from_calendar_date(2031, December, 20).unwrap(),
                upfront_fraction: 0.02,
                coupon_bp: 100.0,
                convention,
            };
            let tranche = build_cds_tranche_instrument(
                &tranche_quote,
                &ctx,
                &CdsTrancheBuildOverrides::for_regime(
                    finstack_quant_valuations_credit::CdsDateRegime::Standard,
                ),
            )
            .unwrap();
            assert_eq!(
                tranche.start_date,
                Some(tranche_start),
                "tranche trade {trade}"
            );
            assert_eq!(
                tranche.upfront.unwrap().0,
                settlement,
                "shared cash settlement for trade {trade}"
            );
        }
    }
}

#[test]
fn cds_coupon_anchor_cash_settlement_and_protection_step_in_remain_distinct() {
    use time::Month::{December, March};

    let trade = Date::from_calendar_date(2026, March, 18).unwrap();
    let mut curve_ids = FxHashMap::default();
    curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("credit".to_string(), "XYZ-CREDIT".to_string());
    let ctx = BuildCtx::new(trade, 1_000_000.0, curve_ids);
    let quote = CdsQuote::CdsUpfront {
        id: "CDS-CROSS-ROLL".into(),
        entity: "XYZ-CREDIT".to_string(),
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        },
        pillar: Pillar::Tenor(Tenor::parse("5Y").unwrap()),
        coupon_bp: 100.0,
        upfront_fraction: 0.02,
        upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
        recovery_rate: 0.40,
    };
    for (convention, expected_step_in, start_day, protection_delay) in [
        (CdsValuationConvention::BloombergCdswClean, trade, 22, 0),
        (
            CdsValuationConvention::BloombergCdswCleanFullPremium,
            trade,
            22,
            0,
        ),
        (CdsValuationConvention::QuantLibIsdaParity, trade, 20, 3),
        (
            CdsValuationConvention::IsdaDirty,
            Date::from_calendar_date(2026, March, 19).unwrap(),
            20,
            3,
        ),
    ] {
        let ctx = ctx.clone().with_cds_valuation_convention(Some(convention));
        let instrument = build_cds_instrument(&quote, &ctx).unwrap();
        let cds = instrument;
        assert_eq!(
            cds.premium_leg.start,
            Date::from_calendar_date(2025, December, start_day).unwrap()
        );
        assert_eq!(cds.protection_leg.settlement_delay, protection_delay);
        assert_eq!(
            cds.upfront.unwrap().0,
            Date::from_calendar_date(2026, March, 23).unwrap()
        );
        assert_eq!(cds.valuation_convention, convention);
        let step_in = cds
            .valuation_convention
            .protection_leg_start(trade, cds.protection_start());
        assert_eq!(step_in, expected_step_in);
    }
}
