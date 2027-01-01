//! Quote-to-instrument construction coverage for every quote class.
#![allow(clippy::unwrap_used, clippy::panic)]

use crate::build::cds::build_cds_instrument;
use crate::build::cds_tranche::build_cds_tranche_instrument;
use crate::build::prepared::build_rate_instrument;
use crate::build::{CreditBuildCtx, RatesBuildCtx};
use crate::quotes::CdsQuote;
use crate::quotes::CdsTrancheQuote;
use crate::quotes::InflationQuote;
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::quotes::{Pillar, QuoteId};
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::IndexId;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::ids::{
    CdsConventionKey, CdsDocClause, InflationSwapConventionId,
};
use finstack_quant_valuations_rates::inflation_swap::InflationSwap;
use time::Month;

// Comprehensive quote-to-instrument construction test for canonical calibration engine.
// Verifies that all quote types can be successfully converted to calibration instruments.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DateExt; // Imports DateExt
use rust_decimal::Decimal;

// Helper to create date validly
fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap()
}

#[test]
fn test_all_quote_types_instrument_construction() {
    let base_date = date(2025, Month::February, 5);
    let currency = Currency::USD;

    // 1. Discount Quotes (OIS)
    let discount_quotes = vec![
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: "USD-Deposit".into(),
            pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
            rate: 0.05,
        }),
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-6M"),
            index: "USD-Deposit".into(),
            pillar: Pillar::Tenor(Tenor::parse("6M").unwrap()),
            rate: 0.051,
        }),
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-1Y"),
            index: "USD-Deposit".into(),
            pillar: Pillar::Tenor(Tenor::parse("1Y").unwrap()),
            rate: 0.052,
        }),
    ];

    // 2. Forward Quotes (FRAs)
    let forward_quotes = vec![MarketQuote::Rates(RateQuote::Fra {
        id: QuoteId::new(format!(
            "FRA-{:?}-{:?}",
            base_date.add_months(3).expect("valid fixture date"),
            base_date.add_months(6).expect("valid fixture date")
        )),
        index: IndexId::new("USD-LIBOR-3M"),
        start: Pillar::Date(base_date.add_months(3).expect("valid fixture date")),
        end: Pillar::Date(base_date.add_months(6).expect("valid fixture date")),
        rate: 0.052,
    })];

    // 3. Hazard Quotes (CDS) -> Use "NA-HY-Curve" ID to avoid conflict with "NA-HY" Index during bootstrap
    let hazard_quotes = vec![
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                base_date.add_months(12).expect("valid fixture date")
            )),
            entity: "NA-HY-Curve".to_string(), // Matches Hazard Curve ID
            pillar: Pillar::Date(base_date.add_months(12).expect("valid fixture date")),
            spread_bp: 100.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                base_date.add_months(36).expect("valid fixture date")
            )),
            entity: "NA-HY-Curve".to_string(),
            pillar: Pillar::Date(base_date.add_months(36).expect("valid fixture date")),
            spread_bp: 120.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
    ];

    // 4. Inflation Quotes (ZCIS)
    let inflation_quotes = vec![
        MarketQuote::Inflation(InflationQuote::InflationSwap {
            id: QuoteId::new("USA-CPI-U-ZCIS-1Y"),
            maturity: base_date.add_months(12).expect("valid fixture date"),
            rate: 0.02,
            index: "USA-CPI-U".to_string(),
            convention: InflationSwapConventionId::new("USD"),
        }),
        MarketQuote::Inflation(InflationQuote::InflationSwap {
            id: QuoteId::new("USA-CPI-U-ZCIS-5Y"),
            maturity: base_date.add_months(60).expect("valid fixture date"),
            rate: 0.025,
            index: "USA-CPI-U".to_string(),
            convention: InflationSwapConventionId::new("USD"),
        }),
    ];

    // 5. Base Correlation Quotes (Tranches)
    let correlation_quotes = vec![
        MarketQuote::CdsTranche(CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2024 - 12 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2024 - 12 - 20),
                settlement:
                    finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2025 - 02 - 10),
            credit_events: Vec::new(),
            id: QuoteId::new("TR-0-3-2029-12-20"),
            index: "NA-HY".to_string(),
            series: 40,
            index_version: 1,
            attachment: 0.0,
            detachment: 0.03, // 0-3% Equity
            // Explicit December roll for the February 2025 five-year quote.
            maturity: time::macros::date!(2029 - 12 - 20),
            upfront_fraction: 0.10,
            coupon_bp: 500.0,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::CdsTranche(CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2024 - 12 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2024 - 12 - 20),
                settlement:
                    finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2025 - 02 - 10),
            credit_events: Vec::new(),
            id: QuoteId::new("TR-3-7-2029-12-20"),
            index: "NA-HY".to_string(),
            series: 40,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07, // 3-7% Mezz
            maturity: time::macros::date!(2029 - 12 - 20),
            upfront_fraction: 0.0,
            coupon_bp: 300.0,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
    ];

    // Build instruments using current builders to ensure quote compatibility.
    let credit_ctx = CreditBuildCtx::new(base_date, 1_000_000.0, "USD-OIS", "NA-HY-Curve");
    let build_ctx = RatesBuildCtx::new(base_date, 1_000_000.0, "USD-OIS", "USD-LIBOR-3M");

    for q in &discount_quotes {
        if let MarketQuote::Rates(rq) = q {
            build_rate_instrument(rq, &build_ctx).expect("discount instrument build");
        }
    }

    for q in &forward_quotes {
        if let MarketQuote::Rates(rq) = q {
            build_rate_instrument(rq, &build_ctx).expect("forward instrument build");
        }
    }

    for q in &hazard_quotes {
        if let MarketQuote::Cds(cds_q) = q {
            build_cds_instrument(cds_q, &credit_ctx).expect("cds instrument build");
        }
    }

    for q in &inflation_quotes {
        if let MarketQuote::Inflation(_) = q
            && let MarketQuote::Inflation(InflationQuote::InflationSwap {
                maturity,
                rate,
                index,
                ..
            }) = q
        {
            let swap = InflationSwap::builder()
                .id(format!("INF-{}", maturity).into())
                .notional(Money::from((1_000_000_i64, currency)))
                .start_date(base_date)
                .maturity(*maturity)
                .fixed_rate(Decimal::try_from(*rate).expect("valid decimal"))
                .inflation_index_id(index.clone().into())
                .inflation_series(
                    finstack_quant_core::market_data::scalars::InflationSeries::new(
                        "US-CPI-U",
                        "fixture=100",
                        false,
                        finstack_quant_core::currency::Currency::USD,
                        "first",
                    ),
                )
                .discount_curve_id("USD-OIS".into())
                .day_count(DayCount::Act365F)
                .business_day_convention(
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                )
                .side(PayReceive::Pay)
                .build()
                .expect("inflation swap build");
            swap.validate().expect("inflation swap validate");
        }
    }

    for q in &correlation_quotes {
        if let MarketQuote::CdsTranche(CdsTrancheQuote {
            attachment,
            detachment,
            ..
        }) = q
        {
            assert!(detachment > attachment, "detachment must exceed attachment");
            assert!(*detachment <= 1.0, "detachment should be capped at 100%");
        }
        if let MarketQuote::CdsTranche(tranche) = q {
            build_cds_tranche_instrument(tranche, &credit_ctx)
                .expect("cds tranche instrument build");
        }
    }
}
