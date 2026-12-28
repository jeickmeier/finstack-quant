//! Contractual dates of a CDS trade, resolved by its named date regime.
//!
//! A CDS trade has five distinct contractual dates: premium accrual start,
//! protection start (step-in), upfront cash settlement, maturity and the
//! default payment delay. [`CdsDateRegime::resolve`] derives all five from
//! the trade terms in one place (record CALIBRATION-FRAMEWORK-007, O7); the
//! product stores the result and its `validate` checks the stored dates
//! that hold for every regime.

use crate::cds::IsdaCdsSchedule;
use crate::{CdsDateRegime, PremiumLegSpec};
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, Tenor, TenorUnit, adjust, calendar_by_id_strict,
    is_cds_date, prev_cds_date, prev_cds_semiannual_roll,
};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;

/// Quoted maturity of a CDS trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CdsMaturity {
    /// Contract tenor that the date regime resolves into a scheduled
    /// termination date from the trade date (for example `5Y`).
    Tenor(Tenor),
    /// Literal contractual maturity, used as given without rolling to a CDS
    /// date.
    Date(Date),
}

/// Trade terms from which a [`CdsDateRegime`] resolves the contract dates.
#[derive(Debug, Clone, Copy)]
pub struct CdsDateTerms<'a> {
    /// Trade date. Step-in is the next calendar day; cash settlement counts
    /// business days after it.
    pub trade_date: Date,
    /// Quoted maturity as a tenor or a literal date.
    pub maturity: CdsMaturity,
    /// Stated premium accrual start. Required by the bespoke regime; the
    /// standard regime derives the accrual start and rejects a stated one.
    pub accrual_start: Option<Date>,
    /// Holiday calendar identifier for cash settlement and coupon-date
    /// adjustment, e.g. `usny`.
    pub calendar_id: &'a str,
    /// Business-day convention that adjusts coupon roll dates and the
    /// regional cash settlement date.
    pub business_day_convention: BusinessDayConvention,
    /// Regional settlement lag in business days. Under a dirty valuation
    /// convention it is both the upfront cash lag and the default payment
    /// delay; clean conventions settle cash at T+3 and pay at default.
    pub settlement_days: u16,
    /// Valuation convention of the product: clean conventions select the
    /// adjusted step-in roll and T+3 cash, dirty ones the unadjusted
    /// trade-date roll and the regional lag.
    pub valuation_convention: CdsValuationConvention,
}

/// The five contractual dates of a CDS trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CdsContractDates {
    /// First day of premium accrual (the premium leg's `start`).
    pub accrual_start: Date,
    /// First protected day at the trade date under the valuation convention:
    /// the trade date itself for the Bloomberg and QuantLib conventions, the
    /// calendar day after it for ISDA dirty, never before the accrual start.
    /// A spot product stores no `protection_effective_date` for it, because
    /// the convention derives the same day from the stored accrual start.
    pub protection_start: Date,
    /// Upfront and accrued-rebate cash settlement date.
    pub upfront_settlement: Date,
    /// Scheduled termination date (the premium leg's `end`).
    pub maturity: Date,
    /// Business days from default to the protection payment (the protection
    /// leg's `settlement_delay`); zero pays at default.
    pub default_payment_delay: u16,
}

impl CdsDateRegime {
    /// Resolve a quoted maturity into the scheduled termination date.
    ///
    /// Under the standard regime a tenor follows the post-2015 single-name
    /// rule: the latest March/September 20 roll on or before the trade date,
    /// plus three months, plus the tenor. A 2015-12-22 trade matures on
    /// 2016-03-20 for 3M, 2016-09-20 for 9M and on June or December 20 for
    /// whole years. A literal date is returned unchanged under either regime.
    ///
    /// # Arguments
    ///
    /// * `trade_date` - Trade date selecting the semiannual roll on or before
    ///   it, independently of cash settlement.
    /// * `maturity` - Quoted maturity: a positive whole-quarter tenor (months
    ///   or years) or a literal contractual date.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a tenor the regime does not determine
    /// (days, weeks, a month count that is not a positive multiple of three,
    /// or any tenor under the bespoke regime) and for a date outside the
    /// supported range.
    pub fn maturity(self, trade_date: Date, maturity: CdsMaturity) -> Result<Date> {
        let tenor = match maturity {
            CdsMaturity::Date(date) => return Ok(date),
            CdsMaturity::Tenor(tenor) => tenor,
        };
        if self == Self::Bespoke {
            return Err(Error::Validation(format!(
                "the bespoke CDS date regime states a literal maturity; got tenor {tenor}"
            )));
        }
        let months = match tenor.unit() {
            TenorUnit::Months => i64::from(tenor.count()),
            TenorUnit::Years => i64::from(tenor.count()) * 12,
            TenorUnit::Days | TenorUnit::Weeks => 0,
        };
        if months <= 0 || months % 3 != 0 {
            return Err(Error::Validation(format!(
                "the post-2015 single-name CDS regime determines maturities only for positive \
                 whole-quarter tenors; got {tenor}"
            )));
        }
        let months = i32::try_from(months + 3)
            .map_err(|_| Error::Validation(format!("CDS tenor {tenor} is out of range")))?;
        prev_cds_semiannual_roll(trade_date)?.add_months(months)
    }

    /// Resolve the five contractual dates of a trade under this regime.
    ///
    /// The standard regime derives every date:
    ///
    /// - maturity by [`CdsDateRegime::maturity`];
    /// - under a clean valuation convention, accrual starts on the adjusted
    ///   quarterly roll on or before step-in (trade date plus one calendar
    ///   day), stepping back one roll when that adjusted roll is after
    ///   step-in or on or after maturity; cash settles three business days
    ///   after the trade ([`IsdaCdsSchedule::spot_settlement`]) and
    ///   protection pays at default;
    /// - under a dirty convention, accrual starts on the unadjusted quarterly
    ///   roll on or before the trade date, and cash settles and protection
    ///   pays `settlement_days` business days after the trade and the default
    ///   respectively.
    ///
    /// The bespoke regime states its premium boundaries: the accrual start
    /// comes from the terms and the maturity must be a literal date. Its
    /// cash settlement, step-in and default payment delay follow the same
    /// valuation-convention rules as the standard regime; it never derives
    /// an accrual start or a maturity.
    ///
    /// In both regimes the protection start is the valuation convention's
    /// first protected day at the trade date
    /// ([`CdsValuationConvention::protection_leg_start`]).
    ///
    /// # Arguments
    ///
    /// * `terms` - Trade date, quoted maturity, stated accrual start (bespoke
    ///   only), settlement calendar and business-day convention, regional
    ///   settlement lag and valuation convention.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the maturity cannot be resolved, when
    /// the standard regime is given an accrual start or the bespoke regime
    /// lacks one, when the bespoke accrual start is after the maturity, when
    /// the calendar is unknown or not a business-day calendar, or when a date
    /// leaves the supported range.
    pub fn resolve(self, terms: &CdsDateTerms<'_>) -> Result<CdsContractDates> {
        let trade = terms.trade_date;
        let maturity = self.maturity(trade, terms.maturity)?;
        let calendar = calendar_by_id_strict(terms.calendar_id)?;
        let roll_adjustment = terms.business_day_convention;
        let clean = terms.valuation_convention.uses_clean_price();
        let (upfront_settlement, default_payment_delay) = if clean {
            (IsdaCdsSchedule::spot_settlement(trade, calendar)?, 0)
        } else {
            let lag = trade.add_business_days(i32::from(terms.settlement_days), calendar)?;
            (
                adjust(lag, roll_adjustment, calendar)?,
                terms.settlement_days,
            )
        };
        let accrual_start = match (self, terms.accrual_start) {
            (Self::Standard, Some(stated)) => {
                return Err(Error::Validation(format!(
                    "the standard CDS date regime derives the accrual start; got a stated \
                     accrual start {stated}"
                )));
            }
            (Self::Standard, None) if clean => {
                // A new spot contract starts at the latest adjusted quarterly
                // roll on or before step-in. Cash settlement may cross a
                // later coupon.
                let step_in = trade.add_days(1)?;
                let anchor = roll_on_or_before(step_in)?;
                let adjusted = adjust(anchor, roll_adjustment, calendar)?;
                // A final coupon includes maturity. Step-in on the last
                // protected day still belongs to that period when repricing
                // a dated pillar.
                if adjusted > step_in || adjusted >= maturity {
                    adjust(prev_cds_date(anchor)?, roll_adjustment, calendar)?
                } else {
                    adjusted
                }
            }
            (Self::Standard, None) => roll_on_or_before(trade)?,
            (Self::Bespoke, Some(stated)) => {
                if stated > maturity {
                    return Err(Error::Validation(format!(
                        "bespoke CDS accrual start {stated} is after maturity {maturity}"
                    )));
                }
                stated
            }
            (Self::Bespoke, None) => {
                return Err(Error::Validation(
                    "the bespoke CDS date regime requires a stated accrual start".into(),
                ));
            }
        };
        Ok(CdsContractDates {
            accrual_start,
            protection_start: terms
                .valuation_convention
                .protection_leg_start(trade, accrual_start),
            upfront_settlement,
            maturity,
            default_payment_delay,
        })
    }
}

/// Check the stored premium-leg and cash dates of a CDS product.
///
/// Every correctly resolved trade, in either regime and on the clean,
/// dirty and forward-starting paths, accrues from on or before its maturity
/// and settles upfront cash no later than maturity. Two tempting checks do
/// not hold for every trade and are not made: the CDS option's spot
/// underlying accrues from the day after a quarterly roll, and a
/// forward-starting trade settles its upfront before the accrual start.
pub(crate) fn check_stored_dates(
    premium_leg: &PremiumLegSpec,
    upfront_date: Option<Date>,
    label: &str,
) -> Result<()> {
    finstack_quant_core::validation::validate_date_range_non_strict(
        premium_leg.start,
        premium_leg.end,
        &format!("{label} premium"),
    )?;
    if let Some(cash) = upfront_date
        && cash > premium_leg.end
    {
        return Err(Error::Validation(format!(
            "{label} upfront settles on {cash}, after maturity {}",
            premium_leg.end
        )));
    }
    Ok(())
}

/// Quarterly roll on or before `date`, inclusive.
fn roll_on_or_before(date: Date) -> Result<Date> {
    if is_cds_date(date) {
        Ok(date)
    } else {
        prev_cds_date(date)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn tenor(text: &str) -> CdsMaturity {
        CdsMaturity::Tenor(text.parse().expect("tenor"))
    }

    fn usd_terms(trade_date: Date, maturity: CdsMaturity) -> CdsDateTerms<'static> {
        CdsDateTerms {
            trade_date,
            maturity,
            accrual_start: None,
            calendar_id: "usny",
            business_day_convention: BusinessDayConvention::Following,
            settlement_days: 3,
            valuation_convention: CdsValuationConvention::BloombergCdswClean,
        }
    }

    /// Post-2015 single-name regime against the official December 2015 table
    /// (record CALIBRATION-FRAMEWORK-007, O7).
    #[test]
    fn post_2015_single_name_tenors_match_the_official_fixtures() {
        let trade = date!(2015 - 12 - 22);
        for (text, expected) in [
            ("3M", date!(2016 - 03 - 20)),
            ("9M", date!(2016 - 09 - 20)),
            ("1Y", date!(2016 - 12 - 20)),
            ("5Y", date!(2020 - 12 - 20)),
        ] {
            assert_eq!(
                CdsDateRegime::Standard
                    .maturity(trade, tenor(text))
                    .expect("maturity"),
                expected,
                "{text}"
            );
        }
        for text in ["1M", "2W", "10D"] {
            assert!(
                CdsDateRegime::Standard
                    .maturity(trade, tenor(text))
                    .is_err(),
                "{text}"
            );
        }
    }

    /// Semi-annual maturity roll across all four calendar windows.
    #[test]
    fn five_year_maturity_in_every_roll_window() {
        for (trade, expected) in [
            (date!(2024 - 01 - 15), date!(2028 - 12 - 20)),
            (date!(2026 - 05 - 02), date!(2031 - 06 - 20)),
            (date!(2026 - 07 - 01), date!(2031 - 06 - 20)),
            (date!(2024 - 10 - 01), date!(2029 - 12 - 20)),
            (date!(2025 - 03 - 20), date!(2030 - 06 - 20)),
            (date!(2025 - 03 - 19), date!(2029 - 12 - 20)),
        ] {
            let dates = CdsDateRegime::Standard
                .resolve(&usd_terms(trade, tenor("5Y")))
                .expect("resolved dates");
            assert_eq!(dates.maturity, expected, "trade {trade}");
        }
    }

    /// An explicit maturity is literal in both regimes; it is not rolled.
    #[test]
    fn literal_maturity_stays_literal() {
        let literal = date!(2027 - 05 - 03);
        for regime in [CdsDateRegime::Standard, CdsDateRegime::Bespoke] {
            assert_eq!(
                regime
                    .maturity(date!(2024 - 01 - 02), CdsMaturity::Date(literal))
                    .expect("literal"),
                literal
            );
        }
    }

    /// Clean anchors on either side of every 2026 roll: the adjusted roll on
    /// or before step-in (June 20 2026 is a Saturday, September 20 a Sunday,
    /// December 20 a Sunday on `usny`).
    #[test]
    fn clean_accrual_starts_on_the_adjusted_step_in_roll() {
        for (first, last, expected) in [
            (
                date!(2026 - 03 - 15),
                date!(2026 - 03 - 18),
                date!(2025 - 12 - 22),
            ),
            (
                date!(2026 - 03 - 19),
                date!(2026 - 03 - 25),
                date!(2026 - 03 - 20),
            ),
            (
                date!(2026 - 06 - 15),
                date!(2026 - 06 - 20),
                date!(2026 - 03 - 20),
            ),
            (
                date!(2026 - 06 - 21),
                date!(2026 - 06 - 25),
                date!(2026 - 06 - 22),
            ),
            (
                date!(2026 - 09 - 15),
                date!(2026 - 09 - 19),
                date!(2026 - 06 - 22),
            ),
            (
                date!(2026 - 09 - 20),
                date!(2026 - 09 - 25),
                date!(2026 - 09 - 21),
            ),
            (
                date!(2026 - 12 - 15),
                date!(2026 - 12 - 19),
                date!(2026 - 09 - 21),
            ),
            (
                date!(2026 - 12 - 20),
                date!(2026 - 12 - 25),
                date!(2026 - 12 - 21),
            ),
        ] {
            let mut trade = first;
            while trade <= last {
                let dates = CdsDateRegime::Standard
                    .resolve(&usd_terms(trade, tenor("5Y")))
                    .expect("resolved dates");
                assert_eq!(dates.accrual_start, expected, "trade {trade}");
                assert!(dates.upfront_settlement > trade, "trade {trade}");
                trade = trade.next_day().expect("next day");
            }
        }
    }

    /// The coupon anchor, cash settlement, step-in and default payment delay
    /// stay distinct roles under every valuation convention.
    #[test]
    fn five_dates_stay_distinct_under_each_valuation_convention() {
        let trade = date!(2026 - 03 - 18);
        for (convention, accrual_start, protection_start, delay) in [
            (
                CdsValuationConvention::BloombergCdswClean,
                date!(2025 - 12 - 22),
                trade,
                0,
            ),
            (
                CdsValuationConvention::BloombergCdswCleanFullPremium,
                date!(2025 - 12 - 22),
                trade,
                0,
            ),
            (
                CdsValuationConvention::QuantLibIsdaParity,
                date!(2025 - 12 - 20),
                trade,
                3,
            ),
            (
                CdsValuationConvention::IsdaDirty,
                date!(2025 - 12 - 20),
                date!(2026 - 03 - 19),
                3,
            ),
        ] {
            let terms = CdsDateTerms {
                valuation_convention: convention,
                ..usd_terms(trade, tenor("5Y"))
            };
            assert_eq!(
                CdsDateRegime::Standard.resolve(&terms).expect("dates"),
                CdsContractDates {
                    accrual_start,
                    protection_start,
                    upfront_settlement: date!(2026 - 03 - 23),
                    maturity: date!(2030 - 12 - 20),
                    default_payment_delay: delay,
                },
                "{convention:?}"
            );
        }
    }

    /// TARGET closes for Good Friday and Easter Monday 2025. Clean cash
    /// settles at T+3; only the dirty convention takes the one-day EUR lag.
    #[test]
    fn clean_cash_settles_at_t_plus_three_on_the_quote_calendar() {
        let terms = CdsDateTerms {
            trade_date: date!(2025 - 04 - 17),
            maturity: CdsMaturity::Date(date!(2030 - 06 - 20)),
            accrual_start: None,
            calendar_id: "target2",
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            settlement_days: 1,
            valuation_convention: CdsValuationConvention::BloombergCdswClean,
        };
        let clean = CdsDateRegime::Standard.resolve(&terms).expect("clean");
        assert_eq!(clean.upfront_settlement, date!(2025 - 04 - 24));
        assert_eq!(clean.default_payment_delay, 0);
        let dirty = CdsDateRegime::Standard
            .resolve(&CdsDateTerms {
                valuation_convention: CdsValuationConvention::IsdaDirty,
                ..terms
            })
            .expect("dirty");
        assert_eq!(dirty.upfront_settlement, date!(2025 - 04 - 22));
        assert_eq!(dirty.default_payment_delay, 1);
    }

    /// The bespoke regime takes its stated accrual start and a literal
    /// maturity and never derives either.
    #[test]
    fn bespoke_regime_requires_stated_boundaries() {
        let maturity = CdsMaturity::Date(date!(2029 - 01 - 15));
        let stated = CdsDateTerms {
            accrual_start: Some(date!(2024 - 01 - 05)),
            valuation_convention: CdsValuationConvention::IsdaDirty,
            ..usd_terms(date!(2024 - 01 - 02), maturity)
        };
        let dates = CdsDateRegime::Bespoke.resolve(&stated).expect("bespoke");
        assert_eq!(dates.accrual_start, date!(2024 - 01 - 05));
        assert_eq!(dates.protection_start, date!(2024 - 01 - 05));
        assert_eq!(dates.maturity, date!(2029 - 01 - 15));
        assert_eq!(dates.upfront_settlement, date!(2024 - 01 - 05));

        let unstated = CdsDateTerms {
            accrual_start: None,
            ..stated
        };
        assert!(CdsDateRegime::Bespoke.resolve(&unstated).is_err());
        let tenor_quote = CdsDateTerms {
            maturity: tenor("5Y"),
            ..stated
        };
        assert!(CdsDateRegime::Bespoke.resolve(&tenor_quote).is_err());
        let late = CdsDateTerms {
            accrual_start: Some(date!(2029 - 02 - 01)),
            ..stated
        };
        assert!(CdsDateRegime::Bespoke.resolve(&late).is_err());
        assert!(CdsDateRegime::Standard.resolve(&stated).is_err());
    }
}
