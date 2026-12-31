//! Quote-to-CDS-instrument construction tests.
#![allow(clippy::unwrap_used, clippy::panic)]

use crate::build::CreditBuildCtx;
use crate::build::cds::build_cds_instrument;
use crate::build::cds_tranche::build_cds_tranche_instrument;
use crate::quotes::CdsQuote;
use crate::quotes::CdsTrancheQuote;
use crate::quotes::Pillar;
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
    let ctx = CreditBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "XYZ-CORP-SNR");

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
        // Verify discount/credit curve ids come from the build context
        assert_eq!(cds.premium_leg.discount_curve_id.as_str(), "USD-OIS");
        assert_eq!(cds.protection_leg.credit_curve_id.as_str(), "XYZ-CORP-SNR");
    }
}

#[test]
fn test_build_cds_upfront() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 10).unwrap();
    let ctx = CreditBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "XYZ-CREDIT");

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

    let dirty_ctx = ctx.with_cds_valuation_convention(Some(CdsValuationConvention::IsdaDirty));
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
fn tranches_keep_trade_date_rolls_and_share_the_cds_cash_settlement() {
    use time::Month::{December as Dec, June as Jun, March as Mar, September as Sep};

    // Independent civil-calendar worksheet. T+3 skips USNY weekends, Jun 19
    // and Dec 25. CDS ACT/360 runs from the latest Following roll through
    // valuation close, resetting at step-in on Mar 20, Jun 22, Sep 21, Dec 21.
    // Tranche premiums retain the authored unadjusted twentieth in every row.
    for (month, day, cash_day, tranche_start, accrued) in [
        (Mar, 15, 18, date!(2025 - 12 - 20), 0.23333333333333334),
        (Mar, 16, 19, date!(2025 - 12 - 20), 0.2361111111111111),
        (Mar, 17, 20, date!(2025 - 12 - 20), 0.2388888888888889),
        (Mar, 18, 23, date!(2025 - 12 - 20), 0.24166666666666667),
        (Mar, 19, 24, date!(2025 - 12 - 20), 0.0),
        (Mar, 20, 25, date!(2026 - 03 - 20), 0.002777777777777778),
        (Mar, 21, 25, date!(2026 - 03 - 20), 0.005555555555555556),
        (Mar, 22, 25, date!(2026 - 03 - 20), 0.008333333333333333),
        (Mar, 23, 26, date!(2026 - 03 - 20), 0.011111111111111112),
        (Mar, 24, 27, date!(2026 - 03 - 20), 0.013888888888888888),
        (Mar, 25, 30, date!(2026 - 03 - 20), 0.016666666666666666),
        (Jun, 15, 18, date!(2026 - 03 - 20), 0.24444444444444444),
        (Jun, 16, 22, date!(2026 - 03 - 20), 0.24722222222222223),
        (Jun, 17, 23, date!(2026 - 03 - 20), 0.25),
        (Jun, 18, 24, date!(2026 - 03 - 20), 0.25277777777777777),
        (Jun, 19, 24, date!(2026 - 03 - 20), 0.25555555555555554),
        (Jun, 20, 24, date!(2026 - 06 - 20), 0.25833333333333336),
        (Jun, 21, 24, date!(2026 - 06 - 20), 0.0),
        (Jun, 22, 25, date!(2026 - 06 - 20), 0.002777777777777778),
        (Jun, 23, 26, date!(2026 - 06 - 20), 0.005555555555555556),
        (Jun, 24, 29, date!(2026 - 06 - 20), 0.008333333333333333),
        (Jun, 25, 30, date!(2026 - 06 - 20), 0.011111111111111112),
        (Sep, 15, 18, date!(2026 - 06 - 20), 0.2388888888888889),
        (Sep, 16, 21, date!(2026 - 06 - 20), 0.24166666666666667),
        (Sep, 17, 22, date!(2026 - 06 - 20), 0.24444444444444444),
        (Sep, 18, 23, date!(2026 - 06 - 20), 0.24722222222222223),
        (Sep, 19, 23, date!(2026 - 06 - 20), 0.25),
        (Sep, 20, 23, date!(2026 - 09 - 20), 0.0),
        (Sep, 21, 24, date!(2026 - 09 - 20), 0.002777777777777778),
        (Sep, 22, 25, date!(2026 - 09 - 20), 0.005555555555555556),
        (Sep, 23, 28, date!(2026 - 09 - 20), 0.008333333333333333),
        (Sep, 24, 29, date!(2026 - 09 - 20), 0.011111111111111112),
        (Sep, 25, 30, date!(2026 - 09 - 20), 0.013888888888888888),
        (Dec, 15, 18, date!(2026 - 09 - 20), 0.2388888888888889),
        (Dec, 16, 21, date!(2026 - 09 - 20), 0.24166666666666667),
        (Dec, 17, 22, date!(2026 - 09 - 20), 0.24444444444444444),
        (Dec, 18, 23, date!(2026 - 09 - 20), 0.24722222222222223),
        (Dec, 19, 23, date!(2026 - 09 - 20), 0.25),
        (Dec, 20, 23, date!(2026 - 12 - 20), 0.0),
        (Dec, 21, 24, date!(2026 - 12 - 20), 0.002777777777777778),
        (Dec, 22, 28, date!(2026 - 12 - 20), 0.005555555555555556),
        (Dec, 23, 29, date!(2026 - 12 - 20), 0.008333333333333333),
        (Dec, 24, 30, date!(2026 - 12 - 20), 0.011111111111111112),
        (Dec, 25, 30, date!(2026 - 12 - 20), 0.013888888888888888),
    ] {
        let trade = Date::from_calendar_date(2026, month, day).unwrap();
        let settlement = Date::from_calendar_date(2026, month, cash_day).unwrap();
        let ctx = CreditBuildCtx::new(trade, 1_000_000.0, "USD-OIS", "CDX.NA.IG");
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
        assert_eq!(cds.upfront.unwrap().0, settlement, "CDS trade {trade}");
        let discount = DiscountCurve::flat("USD-OIS", trade, 0.0, DayCount::Act365F).unwrap();
        let schedule = IsdaCdsSchedule::new(&cds, &discount, trade, settlement).unwrap();
        assert_eq!(
            cds.clean_quote_accrual(trade).unwrap(),
            accrued,
            "CDS trade {trade}"
        );

        assert_eq!(schedule.accrued(), accrued, "CDS schedule {trade}");
        let tranche_quote = CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: tranche_start,
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: tranche_start,
                settlement:
                    finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(),
            },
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
            maturity: date!(2031 - 12 - 20),
            upfront_fraction: 0.02,
            coupon_bp: 100.0,
            convention,
        };
        let tranche = build_cds_tranche_instrument(&tranche_quote, &ctx).unwrap();
        assert_eq!(
            tranche.schedule, tranche_quote.schedule,
            "tranche trade {trade}"
        );
        assert_eq!(
            tranche.upfront.unwrap().0,
            settlement,
            "shared cash settlement for trade {trade}"
        );
    }
}
