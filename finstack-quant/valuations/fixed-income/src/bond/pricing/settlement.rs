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

/// Select current coupon claims for one fixed-income settlement quote.
///
/// Include a detached claim even before its accrual starts. Retain delayed
/// payments through settlement and reject an early-paid coupon throughout
/// its contractual interval, including dates on or after its payment.
pub(crate) fn settlement_accrual(
    schedule: &CashFlowSchedule,
    settlement: Date,
    currency: finstack_quant_core::currency::Currency,
    first_ex_dates: &[Option<Date>],
) -> Result<Money> {
    finstack_quant_cashflows::accrual::AccrualIndex::build_for(
        schedule,
        currency,
        first_ex_dates,
        |period, payment, first_ex| {
            let first = period.get_start().min(first_ex.unwrap_or(payment));
            first <= settlement && settlement < period.get_end().max(payment)
        },
    )?
    .get_accrued(settlement)
}

/// Resolve a bond settlement date strictly without silent payment-calendar
/// substitution or silent clamping to `issue_date` (VALUATIONS-BONDS-02 §1).
///
/// Applies business-day adjustment even when `settlement_days == 0`, and
/// rejects settlements preceding `issue_date` (pre-issue trades require
/// explicit when-issued settlement dates).
///
/// # Arguments
///
/// * `settlement_days` - Non-negative settlement lag in business days (0 applies BDC adjustment directly).
/// * `calendar_id` - Registered settlement holiday calendar identifier (unknown calendars error).
/// * `business_day_convention` - Business-day adjustment convention applied after advancing.
/// * `issue_date` - Bond issue date; resolved settlements strictly earlier than `issue_date` error.
/// * `as_of` - Trade/valuation date from which settlement is advanced.
///
/// # Errors
///
/// Returns `Err` when `calendar_id` is unknown, `settlement_days` overflows, or
/// the adjusted settlement date precedes `issue_date`.
pub fn resolve_settlement_date_strict(
    settlement_days: u32,
    calendar_id: &str,
    business_day_convention: BusinessDayConvention,
    issue_date: Date,
    as_of: Date,
) -> Result<Date> {
    let sd = i32::try_from(settlement_days).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "settlement_days {settlement_days} exceeds the supported range"
        ))
    })?;
    let cal = finstack_quant_core::dates::calendar_by_id_strict(calendar_id)?;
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
    if adjusted < issue_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "resolved settlement date {adjusted} precedes bond issue_date {issue_date}; \
             pre-issue trades require an explicit when-issued settlement date"
        )));
    }
    Ok(adjusted)
}

/// Advance `as_of` by `settlement_days` on an explicit settlement calendar and
/// apply `business_day_convention` (including at 0-lag), rejecting settlements
/// earlier than `issue_date` (VALUATIONS-BONDS-02 §1).
pub(crate) fn resolve_settlement_date(
    settlement_days: Option<u32>,
    calendar_id: &str,
    business_day_convention: BusinessDayConvention,
    issue_date: Date,
    as_of: Date,
) -> Result<Date> {
    resolve_settlement_date_strict(
        settlement_days.unwrap_or(0),
        calendar_id,
        business_day_convention,
        issue_date,
        as_of,
    )
}

/// Compute the settlement date strictly from a trade/valuation date
/// (VALUATIONS-BONDS-02 §1).
///
/// Requires an explicit `settlement_calendar_id` on `bond.settlement_convention`
/// (no silent payment-calendar substitution), applies `business_day_convention`
/// even at zero lag, and rejects settlements preceding `issue_date`.
pub(crate) fn settlement_date(bond: &Bond, as_of: Date) -> Result<Date> {
    let calendar_id = bond
        .settlement_convention
        .as_ref()
        .and_then(|convention| convention.settlement_calendar_id.as_deref())
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Bond '{}' settlement requires an explicit settlement_convention.settlement_calendar_id \
                 (payment-calendar substitution is disabled)",
                bond.id.as_str()
            ))
        })?;
    let business_day_convention = bond
        .cashflow_spec
        .business_day_convention()
        .unwrap_or(BusinessDayConvention::Unadjusted);
    resolve_settlement_date(
        bond.settlement_days(),
        calendar_id,
        business_day_convention,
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
#[derive(Debug, Clone)]
pub(crate) struct QuoteDateContext {
    /// The date at which the market quote is interpreted.
    /// Equals `settlement_date(bond, as_of)` when `settlement_days` is set,
    /// otherwise equals `as_of`.
    pub(crate) quote_date: Date,
    /// Preserve the quotation result for clean conversions. A dirty model
    /// price or spread from entitled cashflows can stand on its own.
    accrued_at_quote_date: Result<f64>,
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
        let accrued_at_quote_date = settlement_accrual(
            schedule,
            quote_date,
            bond.notional.currency(),
            &bond.first_ex_dates(schedule)?,
        )
        .map(|amount| amount.amount());
        let quote_face = if schedule.get_opening().is_none() {
            None
        } else {
            // Cash dates, not economic ones: a redemption rolled past the quote
            // date still belongs to the buyer.
            Some(
                crate::balance_path::balance_on(
                    &recovery_principal_path(schedule)?,
                    quote_date,
                    schedule
                        .get_opening()
                        .ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "tracked principal required".into(),
                            )
                        })?
                        .balance,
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
    /// schedule build (or zero builds when `bond` already has a custom schedule).
    pub(crate) fn new_with_entitled_flows(
        bond: &Bond,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<(Self, Vec<(Date, finstack_quant_core::money::Money)>)> {
        let schedule = bond.full_cashflow_schedule(curves, as_of)?;
        let ctx = Self::from_schedule(bond, &schedule, as_of)?;
        let quote_date = ctx.quote_date;
        let flows = if bond.has_custom_cashflows() {
            bond.pricing_dated_cashflows_at(curves, as_of, quote_date)?
        } else {
            let cached = bond.clone().with_cached_schedule(schedule);
            cached.pricing_dated_cashflows_at(curves, as_of, quote_date)?
        };
        Ok((ctx, flows))
    }

    /// Whether the active discount curve starts strictly after `as_of`
    /// (Owner Decision #29 Part 3: e.g. vendor OAS screens stripped at
    /// settlement `S > V` whose curves do not cover `as_of`).
    pub(crate) fn curve_starts_after_as_of(
        bond: &Bond,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        curves: &MarketContext,
        as_of: Date,
    ) -> bool {
        let curve_id = if model == finstack_quant_valuations_core::pricer::ModelKey::Tree {
            bond.instrument_pricing_overrides
                .model_config
                .tree_discount_curve_id
                .as_ref()
                .unwrap_or(&bond.discount_curve_id)
        } else {
            &bond.discount_curve_id
        };
        curves
            .get_discount(curve_id.as_str())
            .is_ok_and(|c| c.base_date() > as_of)
    }

    /// Preserve `as_of` fixing knowledge when a vendor curve starts at
    /// `quote_date > as_of` (Owner Decision #29 Part 3).
    pub(crate) fn vendor_settlement_origin_market(
        &self,
        bond: &Bond,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<MarketContext> {
        if self.quote_date <= as_of {
            return Ok(market.clone());
        }
        let schedule = bond.full_cashflow_schedule(market, as_of)?;
        finstack_quant_cashflows::fixings::roll_valuation_fixings(
            market,
            &schedule.get_meta().projected_fixings,
            as_of,
            self.quote_date,
        )
    }

    /// Cash adjustment for a clean quote. Unsupported payment profiles
    /// propagate their original error whenever a conversion needs them.
    pub(crate) fn accrued_at_quote_date(&self) -> Result<f64> {
        self.accrued_at_quote_date.clone()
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
    /// Returns an error for an unsupported current coupon or missing principal.
    pub(crate) fn dirty_from_clean_pct(&self, clean_price_pct: f64) -> Result<f64> {
        Ok(clean_price_pct * self.face()? / 100.0 + self.accrued_at_quote_date()?)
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
    /// Returns an error for an unsupported current coupon or invalid quote face.
    pub(crate) fn clean_pct_from_dirty(&self, dirty: f64) -> Result<f64> {
        self.price_pct(dirty - self.accrued_at_quote_date()?)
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

/// Select the financing discount curve for settlement carry.
///
/// Uses `bond.repo_curve_id` when explicitly supplied, falling back to
/// `bond.discount_curve_id` when no separate financing curve is configured.
fn financing_curve(
    bond: &Bond,
    curves: &MarketContext,
) -> Result<std::sync::Arc<finstack_quant_core::market_data::term_structures::DiscountCurve>> {
    let id = bond
        .repo_curve_id
        .as_deref()
        .unwrap_or(bond.discount_curve_id.as_str());
    curves.get_discount(id)
}

/// Financing discount factor `F = D_fin(as_of, quote_date)` for settlement carry
/// (VALUATIONS-BONDS-02 §4 & VALUATIONS-BONDS-09 §3).
///
/// Uses `bond.repo_curve_id` when explicitly supplied, falling back to
/// `bond.discount_curve_id`. Equal or earlier quote dates return `1.0`.
pub(crate) fn financing_df(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    quote_date: Date,
) -> Result<f64> {
    if quote_date <= as_of {
        return Ok(1.0);
    }
    let fin_curve = financing_curve(bond, curves)?;
    let df = fin_curve.df_between_dates(as_of, quote_date)?;
    if !df.is_finite() || df <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "settlement financing discount factor must be finite and positive, got {df}"
        )));
    }
    Ok(df)
}

/// Compute the financing discount factor and any cashflows detached between
/// the valuation and quote-date entitlement sets (VALUATIONS-BONDS-02 §4).
///
/// Equal dates (`quote_date == as_of`) yield `F = 1.0` and zero entitlement
/// difference when both cuts share the same valuation entitlement; when
/// `quote_date < as_of`, `F = 1.0` while any actual entitlement difference
/// `Δ = H − J` is still evaluated explicitly rather than forced to zero.
fn quote_carry(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    quote_date: Date,
) -> Result<QuoteCarry> {
    if quote_date == as_of {
        return Ok(QuoteCarry {
            settlement_df: 1.0,
            detached_pv_as_of: 0.0,
        });
    }

    let settlement_df = financing_df(bond, curves, as_of, quote_date)?;
    // Rec 02 §4: financing curve governs `F = D_fin(V, S)`, while detached
    // buyer-claim cashflows `Δ = H − J` discount on the security curve.
    let security_curve = curves.get_discount(bond.discount_curve_id.as_str())?;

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
            detached_pv_as_of.add(amount * security_curve.df_between_dates(as_of, date)?)?;
        }
    }

    Ok(QuoteCarry {
        settlement_df,
        detached_pv_as_of: detached_pv_as_of.get_total()?,
    })
}

/// Forward-value a deterministic `Discounting` model NPV from `as_of` to the
/// quote/settlement date using the additive financing-and-entitlement bridge
/// `Q = (H − Δ_disc) / F`.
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

/// Whether the risk-free `Tree` holder claim at `as_of` and buyer claim at
/// `quote_date` contain the exact same future cashflows and exercise rights.
///
/// When both claim sets are identical (no intervening payment or ex-coupon
/// detachment in `(as_of, quote_date]` and no option exercise on or before
/// `quote_date`), `H_tree(s) == J_tree(s)` identically for every spread `s`,
/// so `H_tree(s*) == F * Q` and `Q == H_tree(s) / F` hold by exact identity
/// without calibrating a lattice.
pub(crate) fn tree_claims_identical_across_settlement(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    quote_date: Date,
) -> Result<bool> {
    if let Some(cp) = bond.call_put.as_ref() {
        for right in cp.calls.iter().chain(cp.puts.iter()) {
            if right.end >= as_of && right.start <= quote_date {
                return Ok(false);
            }
        }
    }
    if let Some(rf) = bond.return_floor.as_ref() {
        let overlaps_settlement_window = match rf.window {
            crate::bond::ProtectionWindow::From(start) => start <= quote_date,
            crate::bond::ProtectionWindow::Between { start, end } => {
                end >= as_of && start <= quote_date
            }
            crate::bond::ProtectionWindow::Full => true,
        };
        if overlaps_settlement_window {
            return Ok(false);
        }
    }
    let holder_flows = bond.pricing_dated_cashflows_at(curves, as_of, as_of)?;
    let buyer_flows = bond.pricing_dated_cashflows_at(curves, as_of, quote_date)?;
    Ok(holder_flows == buyer_flows)
}

/// Forward-value a model NPV from `as_of` to `quote_date` using the selected
/// model's own buyer-claim bridge (VALUATIONS-BONDS-02 §5).
///
/// - `quote_date == as_of`: returns `pv_as_of` directly for all models.
/// - `Discounting`: additive financing bridge `(H - Δ_disc) / F`.
/// - `HazardRate`: evaluates model-owned `J_hazard(s) / F` directly at `as_of`.
/// - `Tree`: evaluates model-owned `J_tree(s) / F` directly at `as_of` (rejecting
///   exercises on or before `quote_date`), or exact `H / F` when holder and buyer
///   claims are identical across `(as_of, quote_date]`.
/// - `RatesCredit` / `MertonMc`: rejects when `quote_date > as_of` (no generic
///   additive bridge for contingent joint/structural models).
pub(crate) fn model_dirty_at_quote_date_for_model(
    bond: &Bond,
    model: finstack_quant_valuations_core::pricer::ModelKey,
    curves: &MarketContext,
    as_of: Date,
    quote_date: Date,
    pv_as_of: f64,
) -> Result<f64> {
    use finstack_quant_valuations_core::pricer::ModelKey;

    if quote_date == as_of {
        return Ok(pv_as_of);
    }
    match model {
        ModelKey::Discounting => {
            model_dirty_at_quote_date(bond, curves, as_of, quote_date, pv_as_of)
        }
        ModelKey::HazardRate => {
            let f_df = financing_df(bond, curves, as_of, quote_date)?;
            let spread = bond.curve_fit_spread.unwrap_or(0.0);
            let buyer_claim =
                crate::bond::pricing::hazard::PreparedHazardBond::prepare_buyer_claim(
                    bond, curves, as_of, quote_date,
                )?
                .price_with_spread(curves, spread)?;
            Ok(buyer_claim / f_df)
        }
        ModelKey::Tree => {
            if QuoteDateContext::curve_starts_after_as_of(bond, model, curves, as_of) {
                return model_dirty_at_quote_date(bond, curves, as_of, quote_date, pv_as_of);
            }
            let f_df = financing_df(bond, curves, as_of, quote_date)?;
            if tree_claims_identical_across_settlement(bond, curves, as_of, quote_date)? {
                return Ok(pv_as_of / f_df);
            }
            let cfg = crate::bond::pricing::tree::bond_tree_config(bond, curves)?;
            let oas_bp = bond
                .instrument_pricing_overrides
                .market_quotes
                .quoted_oas
                .unwrap_or(0.0)
                * 10_000.0;
            let buyer_claim = crate::bond::pricing::tree::TreePricer::with_config(cfg)
                .prepare_buyer_claim(bond, curves, as_of, quote_date)?
                .price(oas_bp)?
                .amount;
            Ok(buyer_claim / f_df)
        }
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "Bond '{}' contingent settlement quote bridge is unavailable for model '{}' when settlement_date ({quote_date}) != as_of ({as_of})",
            bond.id.as_str(),
            model.as_str()
        ))),
    }
}

/// Carry a settlement-date dirty quote back to `as_of` under deterministic
/// `Discounting` (`H = F·Q + Δ_disc`).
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

/// Carry a settlement-date dirty quote `Q` back to the valuation date `as_of`
/// using the selected model's own buyer-claim bridge (VALUATIONS-BONDS-02 §5 &
/// VALUATIONS-BONDS-03 §2).
pub(crate) fn quote_dirty_at_as_of_for_model(
    bond: &Bond,
    model: finstack_quant_valuations_core::pricer::ModelKey,
    curves: &MarketContext,
    as_of: Date,
    quote_date: Date,
    dirty_at_quote: f64,
) -> Result<f64> {
    use finstack_quant_valuations_core::pricer::ModelKey;

    if quote_date == as_of {
        return Ok(dirty_at_quote);
    }
    match model {
        ModelKey::Discounting => {
            quote_dirty_at_as_of(bond, curves, as_of, quote_date, dirty_at_quote)
        }
        ModelKey::HazardRate => {
            let f_df = financing_df(bond, curves, as_of, quote_date)?;
            let target_j = f_df * dirty_at_quote;
            let buyer = crate::bond::pricing::hazard::PreparedHazardBond::prepare_buyer_claim(
                bond, curves, as_of, quote_date,
            )?;
            let spread_bp = crate::oas_solve::solve_oas_bp(
                |s_bp| buyer.price_with_spread(curves, s_bp / 10_000.0),
                target_j,
            )?;
            crate::bond::pricing::hazard::PreparedHazardBond::prepare(bond, curves, as_of)?
                .price_with_spread(curves, spread_bp / 10_000.0)
        }
        ModelKey::Tree => {
            if QuoteDateContext::curve_starts_after_as_of(bond, model, curves, as_of) {
                return quote_dirty_at_as_of(bond, curves, as_of, quote_date, dirty_at_quote);
            }
            let f_df = financing_df(bond, curves, as_of, quote_date)?;
            let target_j = f_df * dirty_at_quote;
            if tree_claims_identical_across_settlement(bond, curves, as_of, quote_date)? {
                return Ok(target_j);
            }
            let cfg = crate::bond::pricing::tree::bond_tree_config(bond, curves)?;
            let pricer = crate::bond::pricing::tree::TreePricer::with_config(cfg);
            let buyer = pricer.prepare_buyer_claim(bond, curves, as_of, quote_date)?;
            let oas_bp =
                crate::oas_solve::solve_oas_bp(|s_bp| Ok(buyer.price(s_bp)?.amount), target_j)?;
            Ok(pricer.prepare(bond, curves, as_of)?.price(oas_bp)?.amount)
        }
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "Bond '{}' contingent settlement quote bridge is unavailable for model '{}' when settlement_date ({quote_date}) != as_of ({as_of})",
            bond.id.as_str(),
            model.as_str()
        ))),
    }
}

/// Replay principal claims on cash dates, retaining economic PIK/default dates.
///
/// Recovery exposure runs until actual cash repayment, so amortization,
/// prepayment, notional and revolving rows move the claim on their cash
/// settlement date instead of their economic principal date.
pub(crate) fn recovery_principal_path(schedule: &CashFlowSchedule) -> Result<Vec<(Date, Money)>> {
    let mut claim = schedule.get_opening().copied().ok_or_else(|| {
        finstack_quant_core::Error::Validation("recovery requires tracked principal".into())
    })?;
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
                // A rolled repayment still exposes the creditor until the
                // settlement date. The underlying economic account ends on
                // its original date and is never extended by this view.
                if row
                    .principal_delta
                    .is_some_and(|delta| !delta.amount_decimal().is_zero())
                {
                    claim.through_date = claim.through_date.max(row.date);
                }
                row.principal_date = Some(row.date);
            }
            row.build()
        })
        .collect::<Result<_>>()?;
    CashFlowSchedule::from_flows(flows, Some(claim), schedule.get_meta().clone())?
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
        let mut bond = {
    let __issue = date!(2025 - 01 - 01);
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("SETTLE-T2".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 2,
            settlement_calendar_id: Some("usny".into()),
            ..Default::default()
        });
        bond
    }

    /// Forward and reverse carry use the same two ACT/365F days.
    /// Same-day settlement leaves the model PV unchanged.
    #[test]
    fn delayed_redemption_retains_recovery_exposure_after_principal_retirement() {
        use finstack_quant_cashflows::builder::{CashFlowMeta, CashflowRepresentation, Opening};
        let issue = date!(2024 - 06 - 30);
        let maturity = date!(2025 - 06 - 30);
        let payment = date!(2025 - 07 - 05);
        let face = Money::from((100_i64, Currency::USD));
        let redemption = CashFlowParams::new(payment, None, face, CFKind::Notional, 0.0, None)
            .with_principal(Money::from((-100_i64, Currency::USD)), maturity)
            .build()
            .expect("redemption");
        let schedule = CashFlowSchedule::from_flows(
            vec![redemption],
            Some(Opening {
                opening_date: issue,
                through_date: maturity,
                balance: face,
            }),
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
        .expect("tracked account");
        assert_eq!(
            recovery_principal_path(&schedule).unwrap(),
            [(issue, face), (payment, Money::zero(Currency::USD))]
        );
        assert_eq!(
            schedule.outstanding_at_dates(&[maturity]).unwrap(),
            [Money::zero(Currency::USD)]
        );
        assert!(schedule.outstanding_at_dates(&[payment]).is_err());
    }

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
        // Live settlement_date follows strict Rec 02 §1 rules: rejects pre-issue
        // settlement instead of silently clamping to issue_date.
        assert!(
            settlement_date(&bond, before_issue).is_err(),
            "pre-issue settlement must be rejected"
        );
        // Strict Rec 02 §1 resolver rejects pre-issue settlement instead of clamping
        // and applies BDC adjustment even when `settlement_days == 0`.
        assert!(
            resolve_settlement_date_strict(
                2,
                "usny",
                BusinessDayConvention::ModifiedFollowing,
                date!(2025 - 01 - 01),
                before_issue,
            )
            .is_err()
        );
        assert_eq!(
            resolve_settlement_date_strict(
                0,
                "usny",
                BusinessDayConvention::Following,
                date!(2025 - 01 - 01),
                date!(2025 - 01 - 01),
            )
            .expect("zero-lag holiday rolls under strict BDC"),
            date!(2025 - 01 - 02)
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
            let bond = {
                let __issue = date!(2021 - 10 - 15);
                let __maturity = date!(2032 - 10 - 15);
                let __conv: crate::BondConvention = convention;
                let __rate: finstack_quant_core::types::Rate =
                    finstack_quant_core::types::Rate::from_percent(4.0).expect("coupon rate");
                finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(
                    |__dec_rate| {
                        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                            finstack_quant_cashflows::builder::ScheduleParamsInput {
                                frequency: __conv.frequency(),
                                day_count: __conv.day_count(),
                                business_day_convention: __conv.business_day_convention(),
                                calendar_id: Some(
                                    __conv
                                        .calendar_id()
                                        .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                                        .into(),
                                ),
                                stub: __conv.stub_convention(),
                                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue)
                                    == __issue
                                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                                        == __maturity
                                {
                                    finstack_quant_core::dates::GridMode::EndOfMonth
                                } else {
                                    finstack_quant_core::dates::GridMode::Natural
                                },
                                payment_lag_days: 0,
                                adjust_accrual_dates: false,
                            },
                        )?;
                        crate::bond::Bond::builder()
                            .id("USD-FED-BOOK-ENTRY".into())
                            .notional(Money::from((1_000_i64, Currency::USD)))
                            .issue_date(__issue)
                            .maturity(__maturity)
                            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                                finstack_quant_cashflows::builder::FixedCouponSpec {
                                    coupon_type:
                                        finstack_quant_cashflows::builder::CouponType::Cash,
                                    rate: __dec_rate,
                                    schedule: __schedule,
                                },
                            ))
                            .quote_compounding(__conv.quote_compounding())
                            .discount_curve_id("USD-OIS".into())
                            .settlement_convention(crate::bond::BondSettlementConvention {
                                settlement_days: __conv.settlement_days(),
                                settlement_calendar_id: match __conv {
                                    crate::BondConvention::UsTreasury
                                    | crate::BondConvention::UsAgency => Some("ficc_gsd".into()),
                                    _ => __conv
                                        .calendar_id()
                                        .map(Into::into)
                                        .or_else(|| Some("weekends_only".into())),
                                },
                                ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                                ex_coupon_after_record: __conv == crate::BondConvention::UkGilt,
                                ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                            })
                            .build()
                    },
                )
            }
            .expect("USD bond");
            let flows = bond
                .get_settlements(&MarketContext::new(), before_coupon, before_coupon, true)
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
        let crate::bond::CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec else {
            panic!("expected fixed coupon")
        };
        let err = spec
            .schedule
            .update(|input| input.calendar_id = Some("missing-calendar".into()))
            .expect_err("unknown calendar must fail at update");
        assert!(err.to_string().contains("missing-calendar"));
    }

    /// `entitled_flows` must test the ex-window at the quote/settlement date,
    /// not the trade date (gilt-style: T+1 settlement, 7-day ex-window).
    #[test]
    fn entitled_flows_use_quote_date_for_ex_window() {
        let coupon_date = date!(2025 - 07 - 01); // Tuesday
        let mut bond = {
    let __issue = date!(2025 - 01 - 01);
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("GILT-STYLE".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 1,
            settlement_calendar_id: Some("usny".into()),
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

    #[test]
    fn quote_carry_prefers_repo_curve_over_discount_curve() {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = t2_bond();
        let disc = DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.04,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("discount curve");
        let repo = DiscountCurve::flat(
            "USD-REPO",
            as_of,
            0.02,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("repo curve");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert disc")
            .insert(repo)
            .expect("insert repo");
        let quote_date = settlement_date(&bond, as_of).expect("settlement");
        assert_eq!(quote_date, date!(2025 - 01 - 03));

        // Without repo_curve_id, carry uses USD-OIS (4% continuous, 2/365 ACT/365F).
        let fwd_disc = model_dirty_at_quote_date(&bond, &market, as_of, quote_date, 1_000.0)
            .expect("disc carry");
        let rev_disc = quote_dirty_at_as_of(&bond, &market, as_of, quote_date, 1_000.0)
            .expect("disc reverse carry");
        assert!(
            (fwd_disc - 1_000.219_202_103_462_5).abs() < 1e-9,
            "{fwd_disc}"
        );
        assert!(
            (rev_disc - 999.780_845_935_569_3).abs() < 1e-9,
            "{rev_disc}"
        );

        // With explicit repo_curve_id, carry uses USD-REPO (2% continuous, 2/365 ACT/365F).
        bond.repo_curve_id = Some("USD-REPO".into());
        let fwd_repo = model_dirty_at_quote_date(&bond, &market, as_of, quote_date, 1_000.0)
            .expect("repo carry");
        let rev_repo = quote_dirty_at_as_of(&bond, &market, as_of, quote_date, 1_000.0)
            .expect("repo reverse carry");
        assert!(
            (fwd_repo - 1_000.109_595_046_194_2).abs() < 1e-9,
            "{fwd_repo}"
        );
        assert!(
            (rev_repo - 999.890_416_963_563_8).abs() < 1e-9,
            "{rev_repo}"
        );
    }

    #[test]
    fn quote_carry_discounts_detached_cash_on_security_curve_not_repo() {
        // Rec 02 §4: financing curve governs F = D_fin(V, S) while detached
        // coupon cash Δ = H - J discounts on the security curve.
        let as_of = date!(2025 - 06 - 20);
        let quote_date = date!(2025 - 06 - 24);
        let mut bond = Bond::builder()
            .id("EX-CPN-REPO-SEC".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
            .issue_date(date!(2025 - 01 - 01))
            .maturity(date!(2026 - 01 - 01))
            .cashflow_spec(
                crate::bond::CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("fixed spec"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Continuous)
            .discount_curve_id("USD-OIS".into())
            .build()
            .expect("bond");
        bond.repo_curve_id = Some("USD-REPO".into());
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 2,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 7,
            ..Default::default()
        });
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat(
                    "USD-OIS",
                    as_of,
                    0.10,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("sec"),
            )
            .expect("insert sec")
            .insert(
                DiscountCurve::flat(
                    "USD-REPO",
                    as_of,
                    0.02,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("repo"),
            )
            .expect("insert repo");
        // Verify offline 50-digit Python Decimal reference (security curve 10% for
        // detached ACT/365F 181/365 coupon 24.794520547945205 USD on 2025-07-01;
        // repo curve 2% for 4-day F):
        // 1000 * exp(-0.02*4/365) + 24.794520547945205 * exp(-0.10*11/365) = 1024.500755754500430.
        // Buggy repo-only formula gave 1024.560426343952598 (+0.05967).
        let pv =
            quote_dirty_at_as_of(&bond, &market, as_of, quote_date, 1_000.0).expect("quote carry");
        let expected = 1_024.500_755_754_500_4;
        assert!(
            (pv - expected).abs() < 1e-9,
            "pv={pv} vs expected={expected} (diff={})",
            pv - expected
        );
    }
}
