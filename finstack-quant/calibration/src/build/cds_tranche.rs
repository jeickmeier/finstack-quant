//! Builders for CDS Tranche instruments from market quotes.

use crate::build::CreditBuildCtx;
use crate::quotes::CdsTrancheQuote;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
use finstack_quant_valuations_credit::cds_tranche::{CdsTranche, CdsTrancheParams};

/// Build a CDS Tranche instrument from a [`CdsTrancheQuote`].
///
/// Premium and protection dates are authored on the quote. The convention
/// key identifies the currency and documentation clause only.
pub(crate) fn build_cds_tranche_instrument(
    quote: &CdsTrancheQuote,
    ctx: &CreditBuildCtx,
) -> Result<CdsTranche> {
    tracing::debug!(quote_id = %quote.id(), "building CDS tranche instrument");
    let (interval, width) = quote.validated_interval()?;
    let registry = ConventionRegistry::try_global()?;

    let id = &quote.id;
    let convention_key = &quote.convention;
    let index = &quote.index;
    let series = quote.series;
    let maturity = quote.maturity;
    let coupon_bp = quote.coupon_bp;
    let upfront_fraction = quote.upfront_fraction;

    registry.resolve_cds(convention_key)?;
    let pool = Money::new(ctx.notional, convention_key.currency)?;
    if pool.amount_decimal() <= rust_decimal::Decimal::ZERO {
        return Err(Error::Validation(
            "tranche pool notional must be positive".into(),
        ));
    }
    let notional = pool.checked_mul(width)?;

    if quote.settlement_date < ctx.as_of {
        return Err(Error::Validation(format!(
            "tranche quote {} settled before the valuation date",
            quote.id
        )));
    }
    let mut tranche_params = CdsTrancheParams::gaussian(
        index.clone(),
        series,
        interval.attachment_pct(),
        interval.detachment_pct(),
        notional,
        maturity,
        coupon_bp,
    )?
    .with_credit_events(quote.credit_events.clone())?;

    tranche_params.index_version = quote.index_version;

    // Quote-built tranches are constructed as buy-protection (pay premium),
    // the standard orientation for calibration instruments.
    let side = PayReceive::Pay;

    let mut instrument = CdsTranche::new(
        InstrumentId::new(id.as_str()),
        &tranche_params,
        quote.schedule.clone(),
        quote.terms.clone(),
        ctx.discount_curve_id.clone(),
        ctx.credit_curve_id.clone(),
        side,
    )?;
    let elapsed = instrument.clean_quote_accrual(ctx.as_of)?;
    let cash = match quote.upfront_basis {
        crate::quotes::CdsUpfrontBasis::Clean => upfront_fraction - coupon_bp / 10_000.0 * elapsed,
        crate::quotes::CdsUpfrontBasis::ActualCash => upfront_fraction,
    };
    instrument.upfront = if cash == 0.0 {
        None
    } else {
        Some((quote.settlement_date, notional.checked_mul_f64(cash)?))
    };

    instrument.validate()?;
    Ok(instrument)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quotes::CdsTrancheQuote;
    use crate::quotes::QuoteId;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_valuations_core::market::conventions::ids::{
        CdsConventionKey, CdsDocClause,
    };
    use finstack_quant_valuations_credit::cds_tranche::{ProtectionSettlement, TrancheSettlement};
    use time::Month;

    #[test]
    fn build_non_imm_tranche_allows_custom_schedule() {
        let as_of = Date::from_calendar_date(2024, Month::January, 2).expect("valid date");
        let ctx = CreditBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "CDX.NA.IG");

        let convention_key = CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        };
        let maturity = Date::from_calendar_date(2029, Month::January, 15).expect("valid date");

        let quote = CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Bespoke {
                slices: vec![
                    finstack_quant_valuations_credit::cds_tranche::TrancheSlice {
                        start: time::macros::date!(2024 - 01 - 05),
                        end: time::macros::date!(2029 - 01 - 16),
                        payment: time::macros::date!(2029 - 01 - 15),
                        day_count: finstack_quant_core::dates::DayCount::Act360,
                        context: finstack_quant_core::dates::DayCountContextState::default(),
                    },
                ],
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2024 - 01 - 08),
                settlement: TrancheSettlement {
                    protection: ProtectionSettlement::BusinessDays {
                        lag: 3,
                        calendar_id: "usny".into(),
                    },
                    ..TrancheSettlement::same_day()
                },
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2024 - 01 - 05),
            credit_events: Vec::new(),
            id: QuoteId::new("CDX-IG-3-7"),
            index: "CDX.NA.IG".to_string(),
            series: 1,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity,
            upfront_fraction: -0.025, // -2.5% as decimal fraction
            coupon_bp: 500.0,
            convention: convention_key,
        };

        let instrument = build_cds_tranche_instrument(&quote, &ctx)
            .expect("non-IMM tranche build should succeed");
        let tranche = instrument;

        assert_eq!(tranche.schedule, quote.schedule);
        assert_eq!(
            tranche.first_covered_day,
            time::macros::date!(2024 - 01 - 08)
        );
        assert_eq!(tranche.settlement, quote.terms.settlement);
        assert_eq!(tranche.maturity, maturity);
    }

    #[test]
    fn clean_tranche_upfront_uses_dated_outstanding_and_original_face() {
        use finstack_quant_valuations_credit::cds_tranche::TrancheCreditEvent;
        use time::macros::date;
        let ctx = CreditBuildCtx::new(date!(2025 - 01 - 18), 100_000_000.0, "USD-OIS", "CDX.NA.IG");
        let quote = CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2024 - 12 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2024 - 12 - 20),
                settlement: TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
            settlement_date: date!(2025 - 01 - 23),
            credit_events: vec![TrancheCreditEvent {
                date: date!(2024 - 12 - 29),
                exited_issuers: Vec::new(),
                loss: 0.045,
                recovered: 0.015,
            }],
            id: QuoteId::new("CDX-IG-3-7"),
            index: "CDX.NA.IG".to_owned(),
            series: 1,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity: date!(2029 - 06 - 20),
            upfront_fraction: -0.025,
            coupon_bp: 500.0,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        };
        let tranche = build_cds_tranche_instrument(&quote, &ctx).expect("seasoned tranche");
        // Hand ledger in USD. Dec 20–29 earns ten full days and Dec 30–Jan 18
        // earns twenty days at 62.5% outstanding. The clean credit of 100,000
        // on original face of 4m and 12,500 earned premium settle together.
        let (date, amount) = tranche.upfront.expect("settlement cash");
        assert_eq!(date, quote.settlement_date);
        assert_eq!(amount.currency(), Currency::USD);
        assert!((amount.amount() + 112_500.0).abs() < 1e-8);
    }

    /// Regression test: verify upfront_fraction uses decimal fraction semantics.
    /// `-0.025` should produce an upfront payment of -2.5% of tranche notional.
    #[test]
    fn test_upfront_decimal_fraction_semantics() {
        let as_of = Date::from_calendar_date(2024, Month::January, 2).expect("valid date");
        // Base notional of 100M -> tranche notional = 100M * (0.07 - 0.03) = 4M
        let ctx = CreditBuildCtx::new(as_of, 100_000_000.0, "USD-OIS", "CDX.NA.IG");

        let convention_key = CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        };
        let maturity = Date::from_calendar_date(2029, Month::June, 20).expect("valid date");

        let quote = CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2023 - 12 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2023 - 12 - 20),
                settlement: TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2024 - 01 - 05),
            credit_events: Vec::new(),
            id: QuoteId::new("CDX-IG-3-7"),
            index: "CDX.NA.IG".to_string(),
            series: 1,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity,
            upfront_fraction: -0.025, // -2.5% as decimal fraction
            coupon_bp: 500.0,
            convention: convention_key,
        };

        let instrument =
            build_cds_tranche_instrument(&quote, &ctx).expect("tranche build should succeed");
        let tranche = instrument;

        // Tranche notional = 100M * 0.04 = 4M
        // Upfront = 4M * (-0.025) = -100,000 USD
        assert_eq!((tranche.attach_pct, tranche.detach_pct), (3.0, 7.0));
        assert_eq!(
            tranche.notional,
            Money::from((4_000_000_i64, Currency::USD))
        );
        let (_, upfront_money) = tranche.upfront.expect("should have upfront payment");
        assert_eq!(upfront_money, Money::from((-100_000_i64, Currency::USD)));

        let first_loss = CdsTrancheQuote {
            attachment: 0.0,
            detachment: 0.005,
            ..quote.clone()
        };
        let small =
            build_cds_tranche_instrument(&first_loss, &ctx).expect("half-percent first loss");
        assert_eq!((small.attach_pct, small.detach_pct), (0.0, 0.5));
        assert_eq!(small.notional, Money::from((500_000_i64, Currency::USD)));

        let thin = CdsTrancheQuote {
            detachment: 0.0300000005,
            ..quote.clone()
        };
        let thin = build_cds_tranche_instrument(&thin, &ctx).expect("resolvable thin layer");
        assert_eq!(
            thin.notional,
            Money::from_decimal_str("0.05", Currency::USD).expect("amount")
        );
        let collapsed = CdsTrancheQuote {
            detachment: 0.03_f64.next_up(),
            ..quote
        };
        assert!(collapsed.validate().is_err());
        assert!(build_cds_tranche_instrument(&collapsed, &ctx).is_err());
    }

    /// Regression test: verify that upfront_fraction > 1.0 is rejected (prevents old percentage-point notation)
    #[test]
    fn test_upfront_rejects_percentage_point_notation() {
        let as_of = Date::from_calendar_date(2024, Month::January, 2).expect("valid date");
        let ctx = CreditBuildCtx::new(as_of, 100_000_000.0, "USD-OIS", "CDX.NA.IG");

        let convention_key = CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        };
        let maturity = Date::from_calendar_date(2029, Month::June, 20).expect("valid date");

        // Use old percentage-point notation (-2.5 instead of -0.025)
        let quote = CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2023 - 12 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2023 - 12 - 20),
                settlement: TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2024 - 01 - 05),
            credit_events: Vec::new(),
            id: QuoteId::new("CDX-IG-3-7"),
            index: "CDX.NA.IG".to_string(),
            series: 1,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity,
            upfront_fraction: -2.5, // WRONG: this is percentage-point notation
            coupon_bp: 500.0,
            convention: convention_key,
        };

        let result = build_cds_tranche_instrument(&quote, &ctx);

        assert!(
            result.is_err(),
            "Should reject upfront_fraction with abs > 1.0"
        );

        let err_str = result.expect_err("should be error").to_string();
        assert!(
            err_str.contains("decimal fraction") || err_str.contains("upfront_fraction"),
            "Error should mention decimal fraction format: {}",
            err_str
        );
    }

    /// Test that zero upfront is handled correctly
    #[test]
    fn test_zero_upfront_no_payment() {
        let as_of = Date::from_calendar_date(2024, Month::January, 2).expect("valid date");
        let ctx = CreditBuildCtx::new(as_of, 100_000_000.0, "USD-OIS", "CDX.NA.IG");

        let convention_key = CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        };
        let maturity = Date::from_calendar_date(2029, Month::June, 20).expect("valid date");

        let quote = CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2023 - 12 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2023 - 12 - 20),
                settlement: TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2024 - 01 - 05),
            credit_events: Vec::new(),
            id: QuoteId::new("CDX-IG-3-7"),
            index: "CDX.NA.IG".to_string(),
            series: 1,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity,
            upfront_fraction: 0.0, // No upfront
            coupon_bp: 500.0,
            convention: convention_key,
        };

        let instrument =
            build_cds_tranche_instrument(&quote, &ctx).expect("tranche build should succeed");
        let tranche = instrument;

        assert!(
            tranche.upfront.is_none(),
            "Zero upfront should result in no upfront payment"
        );
        let clean_quote = CdsTrancheQuote {
            upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
            ..quote
        };
        let clean = build_cds_tranche_instrument(&clean_quote, &ctx).expect("clean upfront");
        let (date, payment) = clean.upfront.expect("zero clean quote settles accrued");
        assert_eq!(date, clean_quote.settlement_date);
        // Dec 20 through Jan 2 inclusive, on four million original tranche notional.
        assert!((payment.amount() + 7_777.777_777_777_778).abs() < 1e-8);
    }
}
