//! Builders for credit instruments from market quotes.

use crate::build::CreditBuildCtx;
use crate::quotes::Pillar;
use crate::quotes::{CdsQuote, CdsUpfrontBasis};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, adjust, calendar_by_id_strict};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::{
    CdsConventionSpec, CdsValuationConvention, ConventionRegistry,
};
use finstack_quant_valuations_credit::cds::{
    CdsContractDates, CdsDateTerms, CdsMaturity, CreditDefaultSwap,
};
use finstack_quant_valuations_credit::{CdsDateRegime, PremiumLegSpec, ProtectionLegSpec};

/// Quoted CDS maturity of a quote pillar.
pub(crate) fn cds_maturity(pillar: &Pillar) -> CdsMaturity {
    match pillar {
        Pillar::Tenor(tenor) => CdsMaturity::Tenor(*tenor),
        Pillar::Date(date) => CdsMaturity::Date(*date),
    }
}

fn contract_dates(
    trade_date: Date,
    pillar: &Pillar,
    conv: &CdsConventionSpec,
    valuation_convention: CdsValuationConvention,
) -> Result<CdsContractDates> {
    CdsDateRegime::Standard.resolve(&CdsDateTerms {
        trade_date,
        maturity: cds_maturity(pillar),
        accrual_start: None,
        calendar_id: &conv.calendar_id,
        business_day_convention: conv.business_day_convention,
        settlement_days: conv.settlement_days,
        valuation_convention,
    })
}

/// Last date needed by the rebuilt premium, protection and settlement legs.
pub(crate) fn last_pricing_date(
    trade_date: Date,
    quote: &CdsQuote,
    valuation_convention: CdsValuationConvention,
) -> Result<Date> {
    let conv = ConventionRegistry::try_global()?.resolve_cds(quote.convention())?;
    let dates = contract_dates(trade_date, quote.pillar(), conv, valuation_convention)?;
    let calendar = calendar_by_id_strict(&conv.calendar_id)?;
    let coupon = adjust(dates.maturity, conv.business_day_convention, calendar)?;
    let default_payment = if dates.default_payment_delay == 0 {
        dates.maturity
    } else {
        dates
            .maturity
            .add_business_days(i32::from(dates.default_payment_delay), calendar)?
    };
    Ok(coupon.max(default_payment).max(dates.upfront_settlement))
}

/// Build a Credit Default Swap instrument from a [`CdsQuote`].
///
/// This function resolves CDS conventions, calculates IMM roll dates, and constructs a CDS
/// instrument with premium and protection legs configured according to market standards.
/// The quoted-spread contract carries its fixed coupon. The hazard target
/// separately computes its clean upfront PV using the discount curve.
///
/// # Arguments
///
/// * `quote` - The par, conventional-spread or upfront CDS quote.
/// * `ctx` - Build context with valuation date, notional, and curve mappings
///
/// # Returns
///
/// `Ok(CreditDefaultSwap)` with the constructed CDS instrument, or `Err` if:
/// - Convention lookup fails (missing CDS convention key)
/// - Calendar resolution fails
/// - Date calculations fail (invalid pillar, IMM roll date resolution)
/// - Instrument construction fails (invalid parameters)
///
/// # CDS Date Conventions
///
/// The contract dates come from the standard CDS date regime
/// ([`CdsDateRegime::resolve`]) with the valuation date as trade date and the
/// registry convention's calendar, business-day convention and settlement
/// lag. The builder stores the resolved accrual start, maturity, default
/// payment delay and upfront settlement date.
///
/// # See Also
///
/// - [`CdsQuote`] for supported quote types
/// - [`CreditBuildCtx`] for build context configuration
pub(crate) fn build_cds_instrument(
    quote: &CdsQuote,
    ctx: &CreditBuildCtx,
) -> Result<CreditDefaultSwap> {
    tracing::debug!(quote_id = %quote.id(), "building CDS instrument");
    quote.validate()?;
    let registry = ConventionRegistry::try_global()?;

    let spread_bp = quote.coupon_bp();
    let convention_key = quote.convention();
    let pillar = quote.pillar();
    let upfront = match quote {
        CdsQuote::CdsParSpread { .. } | CdsQuote::CdsQuotedSpread { .. } => None,
        CdsQuote::CdsUpfront {
            upfront_fraction,
            upfront_basis,
            ..
        } => Some((*upfront_fraction, *upfront_basis)),
    };

    let conv = registry.resolve_cds(convention_key)?;
    let valuation_convention = ctx.cds_valuation_convention.unwrap_or_default();
    let clean = valuation_convention.uses_clean_price();
    let dates = contract_dates(ctx.as_of, pillar, conv, valuation_convention)?;

    let mut cds = CreditDefaultSwap {
        include_valuation_date_cashflows: false,
        id: InstrumentId::new(quote.id().as_str()),
        notional: Money::new(ctx.notional, convention_key.currency)?,
        // Calibration instruments buy protection and pay premium.
        side: PayReceive::Pay,
        convention: conv.family,
        premium_leg: PremiumLegSpec {
            date_regime: CdsDateRegime::Standard,
            start: dates.accrual_start,
            end: dates.maturity,
            frequency: conv.frequency,
            stub: conv.stub,
            business_day_convention: conv.business_day_convention,
            calendar_id: Some(conv.calendar_id.clone().into()),
            day_count: conv.day_count,
            coupon_bp: finstack_quant_core::decimal::f64_to_decimal(spread_bp)?,
            discount_curve_id: ctx.discount_curve_id.clone(),
        },
        protection_leg: ProtectionLegSpec {
            credit_curve_id: ctx.credit_curve_id.clone(),
            recovery_rate: quote.recovery_rate(),
            settlement_delay: dates.default_payment_delay,
        },
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        valuation_convention,
        upfront: None,
        doc_clause: Some(convention_key.doc_clause),
        protection_effective_date: None,
        margin_spec: None,
        attributes: Attributes::new().with_meta("entity", quote.entity()),
    };

    if let Some((fraction, basis)) = upfront {
        let booked_fraction = match (clean, basis) {
            // `npv_full` already adds back `clean_accrued` when `cds.uses_clean_price()`
            // is true, so `cds.upfront` sits on the clean-principal basis there and
            // on the actual-cash basis under `IsdaDirty`.
            (true, CdsUpfrontBasis::Clean) | (false, CdsUpfrontBasis::ActualCash) => fraction,
            (true, CdsUpfrontBasis::ActualCash) => {
                fraction + spread_bp / 10_000.0 * cds.clean_quote_accrual(ctx.as_of)?
            }
            (false, CdsUpfrontBasis::Clean) => {
                fraction - spread_bp / 10_000.0 * cds.clean_quote_accrual(ctx.as_of)?
            }
        };
        cds.upfront = Some((
            dates.upfront_settlement,
            Money::new(ctx.notional * booked_fraction, convention_key.currency)?,
        ));
    }

    Ok(cds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quotes::CdsQuote;
    use crate::quotes::{Pillar, QuoteId};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_valuations_core::market::conventions::ids::{
        CdsConventionKey, CdsDocClause,
    };
    use time::Month;

    fn cds_build_ctx() -> CreditBuildCtx {
        let as_of =
            Date::from_calendar_date(2024, Month::January, 2).expect("valid CDS build date");
        CreditBuildCtx::new(as_of, 10_000_000.0, "USD-OIS", "ABC-CORP")
    }

    /// Regression test: CDS maturity roll alignment should not jump to the next quarter
    /// when the 20th of the target month falls on a weekend.
    ///
    /// Example: June 20, 2026 is a Saturday. The CDS maturity should still be 2026-06-20,
    /// not 2026-09-20 (which would happen if we business-day adjusted before roll selection).
    #[test]
    fn test_cds_maturity_roll_does_not_jump_quarter_on_weekend() -> Result<()> {
        let ctx = cds_build_ctx();

        // June 20, 2026 is a Saturday - pick this as our explicit maturity date
        let explicit_maturity =
            Date::from_calendar_date(2026, Month::June, 20).expect("valid CDS maturity date");

        let quote = CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-TEST-5Y"),
            entity: "Test Corp".to_string(),
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
            pillar: Pillar::Date(explicit_maturity),
            spread_bp: 100.0,
            recovery_rate: 0.40,
        };

        let instrument = build_cds_instrument(&quote, &ctx)?;

        let cds = instrument;

        // The maturity should be June 20, 2026 (the IMM date), NOT September 20, 2026
        // next_cds_date(June 19) returns June 20
        assert_eq!(
            cds.premium_leg.end.month(),
            Month::June,
            "CDS maturity should be in June, not jumped to September"
        );
        assert_eq!(
            cds.premium_leg.end, explicit_maturity,
            "CDS maturity should be exactly 2026-06-20"
        );

        Ok(())
    }

    /// On-the-run tenor pillars must land on the semi-annual maturity grid:
    /// 20 June or 20 December only, never March or September (post-2015
    /// ISDA semi-annual roll).
    #[test]
    fn test_cds_tenor_pillar_aligns_to_semiannual_maturity() -> Result<()> {
        let ctx = cds_build_ctx();

        let quote = CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-TEST-5Y"),
            entity: "Test Corp".to_string(),
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
            pillar: Pillar::Tenor("5Y".parse().expect("valid 5Y CDS tenor")),
            spread_bp: 100.0,
            recovery_rate: 0.40,
        };

        let instrument = build_cds_instrument(&quote, &ctx)?;

        let cds = instrument;

        assert_eq!(
            cds.premium_leg.end.day(),
            20,
            "CDS maturity should be on the 20th"
        );
        assert!(
            matches!(cds.premium_leg.end.month(), Month::June | Month::December),
            "on-the-run CDS maturity must be 20-Jun or 20-Dec, got {:?}",
            cds.premium_leg.end.month()
        );

        Ok(())
    }

    #[test]
    fn test_cds_tenor_pillar_runs_from_spot_not_prior_imm_start() -> Result<()> {
        let as_of = Date::from_calendar_date(2026, Month::May, 2)
            .expect("valid CDS spot-date regression date");
        let ctx = CreditBuildCtx::new(as_of, 10_000_000.0, "USD-OIS", "IBM-USD-SENIOR");

        let quote = CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-IBM-5Y"),
            entity: "IBM".to_string(),
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
            pillar: Pillar::Tenor("5Y".parse().expect("valid 5Y CDS tenor")),
            spread_bp: 60.5,
            recovery_rate: 0.40,
        };

        let instrument = build_cds_instrument(&quote, &ctx)?;
        let cds = instrument;

        assert_eq!(
            cds.premium_leg.end,
            Date::from_calendar_date(2031, Month::June, 20).expect("valid expected CDS maturity")
        );

        Ok(())
    }

    #[test]
    fn test_cds_rejects_recovery_rate_above_one() {
        let ctx = cds_build_ctx();
        let quote = CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-TEST"),
            entity: "Test Corp".to_string(),
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
            pillar: Pillar::Tenor("5Y".parse().expect("valid 5Y CDS tenor")),
            spread_bp: 100.0,
            recovery_rate: 1.5,
        };
        let result = build_cds_instrument(&quote, &ctx);
        assert!(result.is_err(), "recovery_rate > 1.0 should be rejected");
    }

    #[test]
    fn test_cds_rejects_negative_recovery_rate() {
        let ctx = cds_build_ctx();
        let quote = CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-TEST"),
            entity: "Test Corp".to_string(),
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
            pillar: Pillar::Tenor("5Y".parse().expect("valid 5Y CDS tenor")),
            spread_bp: 100.0,
            recovery_rate: -0.1,
        };
        let result = build_cds_instrument(&quote, &ctx);
        assert!(result.is_err(), "negative recovery_rate should be rejected");
    }
}
