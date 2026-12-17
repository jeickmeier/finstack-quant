//! Builders for credit instruments from market quotes.

use crate::build::BuildCtx;
use crate::build::spot_date::resolve_spot_date;
use crate::quotes::Pillar;
use crate::quotes::{CdsQuote, CdsUpfrontBasis};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{
    Date, DateExt, Tenor, TenorUnit, adjust, calendar_by_id_strict, is_cds_date, prev_cds_date,
    prev_cds_semiannual_roll,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::{CdsConventionSpec, ConventionRegistry};
use finstack_quant_valuations_credit::cds::{CreditDefaultSwap, IsdaCdsSchedule};
use finstack_quant_valuations_credit::{PremiumLegSpec, ProtectionLegSpec};

/// Resolved CDS dates used by both builders and calibration prepared quotes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CdsResolvedDates {
    pub(crate) spot: Date,
    pub(crate) start: Date,
    pub(crate) maturity: Date,
}

/// Return the unadjusted quarterly coupon anchor on or before a reference date.
///
/// # Arguments
///
/// * `reference_date` - Calendar step-in for clean quotes or trade date for
///   unadjusted schedules. An exact quarterly roll is included.
pub(crate) fn cds_accrual_start(reference_date: Date) -> Result<Date> {
    if is_cds_date(reference_date) {
        Ok(reference_date)
    } else {
        prev_cds_date(reference_date)
    }
}

/// Resolve a tenor quote to its scheduled termination date under the
/// post-2015 single-name regime (record CALIBRATION-FRAMEWORK-007, O7).
///
/// The maturity is the latest March/September 20 roll on or before the trade
/// date, plus three months, plus the tenor: a 2015-12-22 trade matures on
/// 2016-03-20 for 3M and 2016-09-20 for 9M, and whole-year tenors on June or
/// December 20.
///
/// # Arguments
///
/// * `trade_date` - Trade date selecting the semiannual March/September roll
///   on or before the trade, independently of cash settlement.
/// * `tenor` - Positive contract tenor in whole quarters (months or years).
///
/// # Errors
///
/// Returns an error for a tenor the regime does not determine (days, weeks,
/// or a month count that is not a positive multiple of three) and for a date
/// outside the supported range.
pub(crate) fn resolve_cds_tenor_maturity(trade_date: Date, tenor: &Tenor) -> Result<Date> {
    let months = match tenor.unit() {
        TenorUnit::Months => i64::from(tenor.count()),
        TenorUnit::Years => i64::from(tenor.count()) * 12,
        TenorUnit::Days | TenorUnit::Weeks => 0,
    };
    if months <= 0 || months % 3 != 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "the post-2015 single-name CDS regime determines maturities only for positive \
             whole-quarter tenors; got {tenor}"
        )));
    }
    let months = i32::try_from(months + 3).map_err(|_| {
        finstack_quant_core::Error::Validation(format!("CDS tenor {tenor} is out of range"))
    })?;
    let maturity = prev_cds_semiannual_roll(trade_date)?.add_months(months)?;
    debug_assert!(maturity > trade_date);
    Ok(maturity)
}

/// Scheduled CDS termination date for a quote pillar.
///
/// Tenor pillars follow the post-2015 single-name regime
/// ([`resolve_cds_tenor_maturity`]); an explicit date pillar is the literal
/// contractual maturity (record CALIBRATION-FRAMEWORK-007, O7).
///
/// # Arguments
///
/// * `trade_date` - Trade (as-of) date anchoring tenor pillars.
/// * `pillar` - Quote maturity as a tenor or an explicit date.
pub(crate) fn cds_pillar_maturity(trade_date: Date, pillar: &Pillar) -> Result<Date> {
    match pillar {
        Pillar::Tenor(t) => resolve_cds_tenor_maturity(trade_date, t),
        Pillar::Date(d) => Ok(*d),
    }
}

fn resolve_cds_dates(
    trade: Date,
    conv: &CdsConventionSpec,
    pillar: &Pillar,
    clean: bool,
) -> Result<CdsResolvedDates> {
    let maturity = cds_pillar_maturity(trade, pillar)?;
    let (spot, start) = if clean {
        let calendar = calendar_by_id_strict(&conv.calendar_id)?;
        let spot = IsdaCdsSchedule::spot_settlement(trade, calendar)?;
        // A new spot contract starts at the latest adjusted quarterly roll
        // on or before step-in. Cash settlement may cross a later coupon.
        let step_in = trade.add_days(1)?;
        let anchor = cds_accrual_start(step_in)?;
        let adjusted = adjust(anchor, conv.business_day_convention, calendar)?;
        // A final coupon includes maturity. Step-in on the last protected
        // day still belongs to that period when repricing a dated pillar.
        let start = if adjusted > step_in || adjusted >= maturity {
            adjust(
                prev_cds_date(anchor)?,
                conv.business_day_convention,
                calendar,
            )?
        } else {
            adjusted
        };
        (spot, start)
    } else {
        let spot = resolve_spot_date(
            trade,
            &conv.calendar_id,
            i32::from(conv.settlement_days),
            conv.business_day_convention,
        )?;
        (spot, cds_accrual_start(trade)?)
    };

    Ok(CdsResolvedDates {
        spot,
        start,
        maturity,
    })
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
/// Clean quotes accrue from the adjusted quarterly roll on or before the
/// calendar day after trade. Protection pays at default. The upfront and
/// accrued rebate settle together three business days after trade.
/// Dirty quotes retain the unadjusted trade-date roll and regional lag.
/// For tenor pillars, the scheduled termination date follows the post-2015
/// ISDA semi-annual roll: the
/// semi-annual roll anchor (20-Mar/20-Sep) on or before the trade date, plus
/// the tenor, extended to the next standard maturity (20-Jun/20-Dec). Explicit
/// date pillars keep their literal maturity.
///
/// # See Also
///
/// - [`CdsQuote`] for supported quote types
/// - [`BuildCtx`] for build context configuration
pub(crate) fn build_cds_instrument(quote: &CdsQuote, ctx: &BuildCtx) -> Result<CreditDefaultSwap> {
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
    let valuation_convention = ctx.cds_valuation_convention().unwrap_or_default();
    let clean = valuation_convention.uses_clean_price();
    let dates = resolve_cds_dates(ctx.as_of(), conv, pillar, clean)?;

    let discount_id = ctx.require_curve_id("discount")?.to_string();

    // Credit curve ID: usually defaulted to entity name if not mapped
    let credit_id = ctx.require_curve_id("credit")?.to_string();

    let mut cds = CreditDefaultSwap {
        include_valuation_date_cashflows: false,
        id: InstrumentId::new(quote.id().as_str()),
        notional: Money::new(ctx.notional(), convention_key.currency)?,
        // Calibration instruments buy protection and pay premium.
        side: PayReceive::Pay,
        convention: conv.family,
        premium_leg: PremiumLegSpec {
            date_regime: finstack_quant_valuations_credit::CdsDateRegime::Standard,
            start: dates.start,
            end: dates.maturity,
            frequency: conv.frequency,
            stub: conv.stub,
            business_day_convention: conv.business_day_convention,
            calendar_id: Some(conv.calendar_id.clone().into()),
            day_count: conv.day_count,
            coupon_bp: finstack_quant_core::decimal::f64_to_decimal(spread_bp)?,
            discount_curve_id: CurveId::new(discount_id),
        },
        protection_leg: ProtectionLegSpec {
            credit_curve_id: CurveId::new(credit_id),
            recovery_rate: quote.recovery_rate(),
            settlement_delay: if clean { 0 } else { conv.settlement_days },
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
                fraction + spread_bp / 10_000.0 * cds.clean_quote_accrual(ctx.as_of())?
            }
            (false, CdsUpfrontBasis::Clean) => {
                fraction - spread_bp / 10_000.0 * cds.clean_quote_accrual(ctx.as_of())?
            }
        };
        cds.upfront = Some((
            dates.spot,
            Money::new(ctx.notional() * booked_fraction, convention_key.currency)?,
        ));
    }

    Ok(cds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quotes::CdsQuote;
    use crate::quotes::{Pillar, QuoteId};
    use finstack_quant_core::FxHashMap;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_valuations_core::market::conventions::ids::{
        CdsConventionKey, CdsDocClause,
    };
    use time::Month;

    fn cds_build_ctx() -> BuildCtx {
        let as_of =
            Date::from_calendar_date(2024, Month::January, 2).expect("valid CDS build date");
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
        curve_ids.insert("credit".to_string(), "ABC-CORP".to_string());
        BuildCtx::new(as_of, 10_000_000.0, curve_ids)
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

    /// Post-2015 single-name regime against the official December 2015 table
    /// (record CALIBRATION-FRAMEWORK-007, O7).
    #[test]
    fn post_2015_single_name_tenors_match_the_official_fixtures() -> Result<()> {
        let trade = Date::from_calendar_date(2015, Month::December, 22).expect("trade date");
        let tenor = |text: &str| -> Tenor { text.parse().expect("tenor") };
        assert_eq!(
            resolve_cds_tenor_maturity(trade, &tenor("3M"))?,
            Date::from_calendar_date(2016, Month::March, 20).expect("date")
        );
        assert_eq!(
            resolve_cds_tenor_maturity(trade, &tenor("9M"))?,
            Date::from_calendar_date(2016, Month::September, 20).expect("date")
        );
        for text in ["1M", "2W", "10D"] {
            assert!(
                resolve_cds_tenor_maturity(trade, &tenor(text)).is_err(),
                "{text}"
            );
        }
        Ok(())
    }

    /// An explicit maturity is literal; it is not rolled to a CDS date.
    #[test]
    fn explicit_cds_maturity_stays_literal() -> Result<()> {
        let trade = Date::from_calendar_date(2024, Month::January, 2).expect("trade date");
        let literal = Date::from_calendar_date(2027, Month::May, 3).expect("maturity");
        assert_eq!(cds_pillar_maturity(trade, &Pillar::Date(literal))?, literal);
        Ok(())
    }

    /// Semi-annual maturity roll across all four calendar windows.
    #[test]
    fn test_cds_5y_maturity_all_four_quarters() -> Result<()> {
        let cases = [
            // (trade date, expected 5Y scheduled termination)
            ((2024, Month::January, 15), (2028, Month::December, 20)),
            ((2026, Month::May, 2), (2031, Month::June, 20)),
            ((2026, Month::July, 1), (2031, Month::June, 20)),
            ((2024, Month::October, 1), (2029, Month::December, 20)),
            ((2025, Month::March, 20), (2030, Month::June, 20)),
            ((2025, Month::March, 19), (2029, Month::December, 20)),
        ];

        for ((ty, tm, td), (ey, em, ed)) in cases {
            let as_of =
                Date::from_calendar_date(ty, tm, td).expect("valid CDS trade-date test case");
            let mut curve_ids = FxHashMap::default();
            curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
            curve_ids.insert("credit".to_string(), "ABC-CORP".to_string());
            let ctx = BuildCtx::new(as_of, 10_000_000.0, curve_ids);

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

            let expected =
                Date::from_calendar_date(ey, em, ed).expect("valid expected CDS maturity");
            assert_eq!(
                cds.premium_leg.end, expected,
                "trade {as_of}: expected 5Y maturity {expected}, got {}",
                cds.premium_leg.end
            );
        }

        Ok(())
    }

    #[test]
    fn test_cds_tenor_pillar_runs_from_spot_not_prior_imm_start() -> Result<()> {
        let as_of = Date::from_calendar_date(2026, Month::May, 2)
            .expect("valid CDS spot-date regression date");
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
        curve_ids.insert("credit".to_string(), "IBM-USD-SENIOR".to_string());
        let ctx = BuildCtx::new(as_of, 10_000_000.0, curve_ids);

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
