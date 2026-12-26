//! Settlement and quote-date utilities for bond pricing and metrics.
//!
//! This module provides helpers for computing settlement dates and
//! quote-date-anchored values used by the quote engine and yield/spread metrics.
//!
//! # Conventions
//!
//! - **PV (present value)** is always anchored at `as_of` (valuation date).
//! - **Quote-derived metrics** (YTM, Z-spread, DM, OAS, duration) are computed
//!   relative to the **quote date** (= settlement date when `settlement_days`
//!   is set, otherwise `as_of`).
//! - Accrued interest for market quotes is computed at the quote date.

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, adjust};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;

use crate::bond::Bond;

/// Advance `as_of` by optional `settlement_days` on the settlement calendar and
/// apply the given business-day convention, clamping the result to `issue_date`.
///
/// A configured but unknown calendar is an error; settlement never silently
/// falls back to a weekday-only calendar.
pub(crate) fn resolve_settlement_date(
    settlement_days: Option<u32>,
    calendar_id: &str,
    business_day_convention: BusinessDayConvention,
    issue_date: Date,
    as_of: Date,
) -> Result<Date> {
    let Some(sd_u32) = settlement_days else {
        return Ok(as_of.max(issue_date));
    };

    let sd = i32::try_from(sd_u32).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "settlement_days {sd_u32} exceeds the supported range"
        ))
    })?;
    let cal = finstack_quant_core::dates::calendar_by_id_strict(calendar_id)?;
    // GSD accepts regular-way trades from a shortened cash-market session
    // on its next processing day. See CME BrokerTec's March 30, 2026 notice.
    let start = if sd == 1
        && calendar_id.trim().eq_ignore_ascii_case("ficc_gsd")
        && !as_of.is_weekend()
        && !cal.is_business_day(as_of)?
        && finstack_quant_core::dates::calendar_by_id_strict("sifma")?.is_business_day(as_of)?
    {
        as_of.add_business_days(1, cal)?
    } else {
        as_of
    };
    let advanced = start.add_business_days(sd, cal)?;
    let adjusted = adjust(advanced, business_day_convention, cal)?;
    Ok(adjusted.max(issue_date))
}

/// Compute the settlement date from a trade/valuation date.
///
/// Advances on the settlement calendar when supplied or the payment calendar
/// otherwise, then clamps the result to the issue date. A configured but
/// unknown calendar is an error; settlement never silently falls back to a
/// weekday-only calendar.
pub(crate) fn settlement_date(bond: &Bond, as_of: Date) -> Result<Date> {
    let schedule = bond.cashflow_spec.schedule();
    let calendar_id = bond
        .settlement_convention
        .as_ref()
        .and_then(|convention| convention.settlement_calendar_id.as_deref())
        .unwrap_or(&schedule.calendar_id);
    resolve_settlement_date(
        bond.settlement_days(),
        calendar_id,
        schedule.business_day_convention,
        bond.issue_date,
        as_of,
    )
}

/// Quote-date context for yield/spread metric calculations.
///
/// Contains pre-computed values needed by metrics that interpret market quotes:
/// - `quote_date`: The date at which the quote is interpreted (settlement date)
/// - `accrued_at_quote_date`: Accrued interest in currency at the quote date
/// - the principal a price per 100 applies to at the quote date
///
/// # Usage
///
/// Use this struct when computing YTM, Z-spread, DM, OAS, and other quote-derived
/// metrics to ensure consistent handling of settlement conventions.
#[derive(Debug, Clone, Copy)]
pub(crate) struct QuoteDateContext {
    /// The date at which the market quote is interpreted.
    /// Equals `settlement_date(bond, as_of)` when `settlement_days` is set,
    /// otherwise equals `as_of`.
    pub(crate) quote_date: Date,
    /// Accrued interest (in currency) computed at `quote_date`.
    pub(crate) accrued_at_quote_date: f64,
    /// Principal (in currency) a buyer settling on `quote_date` is still owed:
    /// the unit of par of a price per 100. Amortization paid by then is out and
    /// capitalized interest is in. `None` when the cash schedule tracks no
    /// principal.
    quote_face: Option<f64>,
}

impl QuoteDateContext {
    /// Create a quote-date context for a bond at a given valuation date.
    ///
    /// # Arguments
    ///
    /// * `bond` - The bond to compute context for
    /// * `curves` - Market context containing curves for floating coupon fixings
    /// * `as_of` - Valuation date (trade date)
    ///
    /// # Returns
    ///
    /// A `QuoteDateContext` with the quote date and accrued interest.
    pub(crate) fn new(bond: &Bond, curves: &MarketContext, as_of: Date) -> Result<Self> {
        Self::from_schedule(bond, &bond.full_cashflow_schedule(curves, as_of)?, as_of)
    }

    pub(crate) fn from_schedule(
        bond: &Bond,
        schedule: &CashFlowSchedule,
        as_of: Date,
    ) -> Result<Self> {
        let quote_date = settlement_date(bond, as_of)?;
        let accrued_at_quote_date = finstack_quant_cashflows::accrual::accrued_interest_amount(
            schedule,
            quote_date,
            &bond.accrual_config(),
        )?
        .amount();
        let quote_face = if schedule.get_meta().untracked_principal {
            None
        } else {
            // Cash dates, not economic ones: a redemption rolled past the quote
            // date still belongs to the buyer.
            Some(
                crate::balance_path::balance_on(
                    &recovery_principal_path(schedule)?,
                    quote_date,
                    schedule.get_notional().initial,
                )
                .amount(),
            )
        };
        Ok(Self {
            quote_date,
            accrued_at_quote_date,
            quote_face,
        })
    }

    /// Build a [`QuoteDateContext`] and holder entitled cashflows using a single
    /// schedule build (or zero builds when `bond` already has `custom_cashflows`).
    pub(crate) fn new_with_entitled_flows(
        bond: &Bond,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<(Self, Vec<(Date, finstack_quant_core::money::Money)>)> {
        let schedule = bond.full_cashflow_schedule(curves, as_of)?;
        let ctx = Self::from_schedule(bond, &schedule, as_of)?;
        let quote_date = ctx.quote_date;
        let flows = if bond.custom_cashflows.is_some() {
            bond.pricing_dated_cashflows_at(curves, as_of, quote_date)?
        } else {
            let cached = bond.clone().with_custom_cashflows(schedule);
            cached.pricing_dated_cashflows_at(curves, as_of, quote_date)?
        };
        Ok((ctx, flows))
    }

    /// Keep trade-date information when the OAS model prices on the settlement date.
    pub(crate) fn oas_market(
        &self,
        bond: &Bond,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<MarketContext> {
        if self.quote_date == as_of {
            return Ok(market.clone());
        }
        let schedule = bond.full_cashflow_schedule(market, as_of)?;
        finstack_quant_cashflows::fixings::project_fixings(
            market,
            &schedule.get_meta().projected_fixings,
            as_of,
            self.quote_date,
        )
    }

    /// Whole-position dirty amount of a clean price quoted per 100 of the
    /// principal outstanding at the quote date.
    ///
    /// # Arguments
    ///
    /// * `clean_price_pct` - Clean price as percentage of outstanding principal
    ///   (e.g., 99.5).
    ///
    /// # Returns
    ///
    /// `clean_price_pct × outstanding / 100 + accrued`, in currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the cash schedule tracks no principal.
    pub(crate) fn dirty_from_clean_pct(&self, clean_price_pct: f64) -> Result<f64> {
        Ok(clean_price_pct * self.face()? / 100.0 + self.accrued_at_quote_date)
    }

    /// Clean price per 100 of a dirty amount, the inverse of
    /// [`Self::dirty_from_clean_pct`].
    ///
    /// # Arguments
    ///
    /// * `dirty` - Whole-position dirty amount at the quote date, in currency.
    ///
    /// # Errors
    ///
    /// Same as [`Self::price_pct`].
    pub(crate) fn clean_pct_from_dirty(&self, dirty: f64) -> Result<f64> {
        self.price_pct(dirty - self.accrued_at_quote_date)
    }

    /// Price per 100 of the principal outstanding at the quote date.
    ///
    /// # Arguments
    ///
    /// * `amount` - Whole-position clean or dirty amount at the quote date, in
    ///   currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error when no principal is outstanding or the cash
    /// schedule tracks none.
    pub(crate) fn price_pct(&self, amount: f64) -> Result<f64> {
        finstack_quant_valuations_core::metrics::price_per_100(amount, self.face()?)
    }

    fn face(&self) -> Result<f64> {
        self.quote_face.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "a bond price per 100 needs the principal outstanding at settlement, but the \
                 cash schedule tracks no principal; use a dirty amount in currency"
                    .into(),
            )
        })
    }

    /// Holder cashflows with coupon entitlement tested at the quote date.
    ///
    /// Wraps [`Bond::pricing_dated_cashflows_at`] with
    /// `entitlement_date = self.quote_date`, so quote-derived metrics drop a
    /// coupon whose ex-window contains the settlement date even when the
    /// trade/valuation date is still cum-coupon. When the bond has no
    /// ex-coupon rule or no settlement lag this is identical to
    /// [`Bond::pricing_dated_cashflows`].
    ///
    /// # Arguments
    ///
    /// * `bond` - Bond whose schedule and ex-coupon rule are used.
    /// * `curves` - Market context for schedule construction.
    /// * `as_of` - Valuation date; flows on or before it are excluded.
    pub(crate) fn entitled_flows(
        &self,
        bond: &Bond,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<Vec<(Date, finstack_quant_core::money::Money)>> {
        bond.pricing_dated_cashflows_at(curves, as_of, self.quote_date)
    }
}

/// Carry terms connecting an `as_of` holder value to a settlement quote.
struct QuoteCarry {
    settlement_df: f64,
    detached_pv_as_of: f64,
}

/// Compute the financing discount factor and any cashflows detached between
/// the valuation and quote-date entitlement sets.
fn quote_carry(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    quote_date: Date,
) -> Result<QuoteCarry> {
    if quote_date <= as_of {
        return Ok(QuoteCarry {
            settlement_df: 1.0,
            detached_pv_as_of: 0.0,
        });
    }

    let curve = curves.get_discount(bond.discount_curve_id.as_str())?;
    let settlement_df = curve.df_between_dates(as_of, quote_date)?;

    // Aggregate the valuation-date holder flows, then subtract every flow
    // retained by a buyer settling on `quote_date`. The residual includes
    // payments before settlement and coupons detached by an ex-coupon rule.
    let schedule = bond.full_cashflow_schedule(curves, as_of)?;
    let mut detached_by_date = std::collections::BTreeMap::<Date, f64>::new();
    for (date, amount) in bond.pricing_dated_cashflows_from_schedule(&schedule, as_of, as_of)? {
        *detached_by_date.entry(date).or_default() += amount.amount();
    }
    for (date, amount) in
        bond.pricing_dated_cashflows_from_schedule(&schedule, as_of, quote_date)?
    {
        if date > quote_date {
            *detached_by_date.entry(date).or_default() -= amount.amount();
        }
    }

    let mut detached_pv_as_of = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for (date, amount) in detached_by_date {
        if amount != 0.0 {
            detached_pv_as_of.add(amount * curve.df_between_dates(as_of, date)?)?;
        }
    }

    Ok(QuoteCarry {
        settlement_df,
        detached_pv_as_of: detached_pv_as_of.get_total()?,
    })
}

/// Forward-value a model NPV from `as_of` to the quote/settlement date.
///
/// The conversion removes cashflows owned by the `as_of` holder but not by
/// the settlement-date buyer, then divides the residual by
/// `DF(as_of → quote_date)`. This handles intervening payments and ex-coupon
/// entitlement changes rather than assuming the settlement window is empty.
pub(crate) fn model_dirty_at_quote_date(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    quote_date: Date,
    pv_as_of: f64,
) -> Result<f64> {
    let carry = quote_carry(bond, curves, as_of, quote_date)?;
    Ok((pv_as_of - carry.detached_pv_as_of) / carry.settlement_df)
}

/// Carry a settlement-date dirty quote back to the valuation date.
///
/// The returned value is the `as_of` NPV required by
/// [`finstack_quant_valuations_core::instruments::Instrument::value`]:
/// the financed settlement amount plus any cashflows owned by the current
/// holder but detached before the settlement buyer's entitlement begins.
pub(crate) fn quote_dirty_at_as_of(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    quote_date: Date,
    dirty_at_quote: f64,
) -> Result<f64> {
    let carry = quote_carry(bond, curves, as_of, quote_date)?;
    Ok(dirty_at_quote * carry.settlement_df + carry.detached_pv_as_of)
}

/// Replay principal claims on cash dates, retaining economic PIK/default dates.
///
/// Recovery exposure runs until actual cash repayment, so amortization,
/// prepayment, notional and revolving rows move the claim on their cash
/// settlement date instead of their economic principal date.
pub(crate) fn recovery_principal_path(schedule: &CashFlowSchedule) -> Result<Vec<(Date, Money)>> {
    let flows = schedule
        .get_flows()
        .iter()
        .map(|flow| {
            let mut row = CashFlowParams::from(flow);
            if matches!(
                row.kind,
                CFKind::Amortization
                    | CFKind::PrePayment
                    | CFKind::Notional
                    | CFKind::RevolvingDraw
                    | CFKind::RevolvingRepayment
            ) {
                row.principal_date = Some(row.date);
            }
            row.build()
        })
        .collect::<Result<_>>()?;
    CashFlowSchedule::from_flows(
        flows,
        schedule.get_notional().clone(),
        schedule.get_day_count(),
        schedule.get_meta().clone(),
    )?
    .outstanding_by_date()
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use time::macros::date;

    fn t2_bond() -> Bond {
        let mut bond = Bond::fixed(
            "SETTLE-T2",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            date!(2025 - 01 - 01),
            date!(2030 - 01 - 01),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 2,
            ..Default::default()
        });
        bond
    }

    /// Forward and reverse carry use the same two ACT/365F days.
    /// Same-day settlement leaves the model PV unchanged.
    #[test]
    fn model_dirty_forward_values_by_settlement_df() {
        let as_of = date!(2025 - 01 - 01);
        let bond = t2_bond();
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");

        let quote_date = settlement_date(&bond, as_of).expect("settlement date");
        assert_eq!(quote_date, date!(2025 - 01 - 03));

        // Independent decimal calculation with a five-year discount factor
        // of 0.80 and constant continuous forwards between the two knots.
        let pv_as_of = 987_654.321;
        let settlement_value = 987_895.872_388_359;
        let carried =
            model_dirty_at_quote_date(&bond, &market, as_of, quote_date, pv_as_of).expect("carry");
        assert!((carried - settlement_value).abs() < 1e-9, "{carried}");
        let restored = quote_dirty_at_as_of(&bond, &market, as_of, quote_date, settlement_value)
            .expect("reverse carry");
        assert!((restored - pv_as_of).abs() < 1e-9);

        let unchanged =
            model_dirty_at_quote_date(&bond, &market, as_of, as_of, pv_as_of).expect("no-op carry");
        assert_eq!(unchanged, pv_as_of);
    }

    #[test]
    fn settlement_never_precedes_issue_date() {
        let bond = t2_bond();
        let before_issue = date!(2024 - 12 - 20);
        assert_eq!(
            settlement_date(&bond, before_issue).expect("settlement"),
            date!(2025 - 01 - 01)
        );
    }

    #[test]
    fn treasury_and_agency_pay_good_friday_while_regular_way_trades_settle_monday() {
        use finstack_quant_cashflows::CashflowProvider;

        // The New York Fed received Treasury payments on Good Friday 2022.
        let before_coupon = date!(2022 - 04 - 14);
        let good_friday = date!(2022 - 04 - 15);
        for convention in [
            crate::BondConvention::UsTreasury,
            crate::BondConvention::UsAgency,
        ] {
            let bond = Bond::with_convention(
                "USD-FED-BOOK-ENTRY",
                Money::from((1_000_i64, Currency::USD)),
                finstack_quant_core::types::Rate::from_percent(4.0).expect("coupon rate"),
                date!(2021 - 10 - 15),
                date!(2032 - 10 - 15),
                convention,
                "USD-OIS",
            )
            .expect("USD bond");
            let flows = bond
                .dated_cashflows(&MarketContext::new(), before_coupon)
                .expect("payments");
            assert!(flows.contains(&(good_friday, Money::from((20_i64, Currency::USD)))));
            assert!(flows.iter().any(|(date, _)| date.year() == 2032));
            assert_eq!(
                settlement_date(&bond, date!(2026 - 04 - 02)).expect("Thursday trade"),
                date!(2026 - 04 - 06)
            );
            // BrokerTec accepted trades on Good Friday 2026, sent them to
            // FICC on Monday and specified Tuesday for regular-way settlement.
            assert_eq!(
                settlement_date(&bond, date!(2026 - 04 - 03)).expect("Good Friday trade"),
                date!(2026 - 04 - 07)
            );
        }
    }

    #[test]
    fn settlement_rejects_unknown_calendar() {
        let mut bond = t2_bond();
        if let crate::bond::CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec {
            spec.schedule.calendar_id = "missing-calendar".into();
        }
        let err = settlement_date(&bond, date!(2025 - 01 - 02))
            .expect_err("unknown settlement calendar must fail");
        assert!(err.to_string().contains("missing-calendar"));
    }

    /// `entitled_flows` must test the ex-window at the quote/settlement date,
    /// not the trade date (gilt-style: T+1 settlement, 7-day ex-window).
    #[test]
    fn entitled_flows_use_quote_date_for_ex_window() {
        let coupon_date = date!(2025 - 07 - 01); // Tuesday
        let mut bond = Bond::fixed(
            "GILT-STYLE",
            Money::from((100_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            date!(2025 - 01 - 01),
            date!(2030 - 01 - 01),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 1,
            ex_coupon_days: 7,
            ..Default::default()
        });
        let market = MarketContext::new();

        // Trade on the last cum-coupon day before the inclusive ex-coupon date:
        // the trade-date view retains the coupon, while T+1 settlement lands
        // on `ex_date` (`coupon_date - 7 days`) and forfeits it.
        let as_of = date!(2025 - 06 - 23);
        let quote_ctx = QuoteDateContext::new(&bond, &market, as_of).expect("quote ctx");
        assert_eq!(quote_ctx.quote_date, date!(2025 - 06 - 24));

        let entitled = quote_ctx
            .entitled_flows(&bond, &market, as_of)
            .expect("entitled flows");
        assert!(
            !entitled.iter().any(|(d, _)| *d == coupon_date),
            "ex-window settlement must drop the imminent coupon"
        );

        // The trade-date-anchored builder still keeps the coupon: the fix is
        // specific to the quote/settlement view.
        let trade_anchored = bond.pricing_dated_cashflows(&market, as_of).expect("flows");
        assert!(trade_anchored.iter().any(|(d, _)| *d == coupon_date));

        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let dirty_at_quote = 100.0;
        let pv_as_of =
            quote_dirty_at_as_of(&bond, &market, as_of, quote_ctx.quote_date, dirty_at_quote)
                .expect("quote carry");
        // Independent ACT/365F present value of USD 100 due June 24 and
        // the detached USD 2.50 coupon due July 1 at a flat continuous rate.
        let holder_value = 102.485_329_490_398_35;
        assert!((pv_as_of - holder_value).abs() < 1e-12, "{pv_as_of}");
        let model_dirty =
            model_dirty_at_quote_date(&bond, &market, as_of, quote_ctx.quote_date, holder_value)
                .expect("model carry");
        assert!((model_dirty - dirty_at_quote).abs() < 1e-12);
    }
}
