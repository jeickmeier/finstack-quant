//! Immutable schedule and dated conditional loss inputs for correlation trials.
use super::expected_loss::PreparedExpectedLoss;
use super::pricer::{CdsTranchePricer, ElWdPoint, ProjectedDiscountedRow};
use crate::cds_tranche::{CdsTranche, TrancheWork};
use finstack_quant_cashflows::builder::SchedulePeriod;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, CreditIndexData};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use std::sync::{Arc, Mutex};

/// Immutable daily contract, marginal probabilities and market snapshot.
/// One attachment vector and the most recent successful trial are retained.
pub struct PreparedTranche {
    pricer: CdsTranchePricer,
    currency: finstack_quant_core::currency::Currency,
    state: PreparedState,
}

enum PreparedState {
    Live {
        projection: Box<PreparedProjection>,
        source: CurveId,
        fit: Option<Arc<BaseCorrelationCurve>>,
        calibration: bool,
        discount: Arc<dyn Discounting>,
        last: Mutex<Option<([u64; 2], f64)>>,
    },
    Fixed(f64),
}

impl std::fmt::Debug for PreparedTranche {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedTranche").finish_non_exhaustive()
    }
}

impl PreparedTranche {
    /// Price the snapshotted trade at the trial correlation curve.
    ///
    /// # Arguments
    /// * `correlation` - Trial decimal correlations indexed by original strikes
    ///   in percent points, using the preselected ID and fit identity. Fixed
    ///   correlation and expired trades ignore the curve.
    pub fn price(&self, correlation: &BaseCorrelationCurve) -> Result<Money> {
        Money::from_model_value(self.price_raw(correlation)?, self.currency)
    }

    pub(crate) fn price_raw(&self, correlation: &BaseCorrelationCurve) -> Result<f64> {
        match &self.state {
            PreparedState::Fixed(value) => Ok(*value),
            PreparedState::Live {
                projection,
                source,
                fit,
                calibration,
                discount,
                last,
            } => {
                let key = if let Some(rho) = self.pricer.fixed_correlation {
                    [rho.to_bits(); 2]
                } else {
                    if correlation.id() != source {
                        return Err(Error::Validation(format!(
                            "Expected prepared tranche correlation source {source}, received {}",
                            correlation.id()
                        )));
                    }
                    let valid_scope = match correlation.get_fit_fingerprint() {
                        None => *calibration || fit.is_none(),
                        Some(fingerprint) => fit.as_ref().is_some_and(|curve| {
                            curve.get_fit_fingerprint() == Some(fingerprint)
                                && curve.detachment_points() == correlation.detachment_points()
                        }),
                    };
                    if !valid_scope {
                        return Err(Error::Validation(format!(
                            "Prepared tranche source {source} requires its original fit identity"
                        )));
                    }
                    [
                        correlation
                            .get_correlation(projection.tranche.attach_pct)?
                            .to_bits(),
                        correlation
                            .get_correlation(projection.tranche.detach_pct)?
                            .to_bits(),
                    ]
                };
                if let Some((previous, raw)) = *last
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    && previous == key
                {
                    return Ok(raw);
                }

                let rows = self.pricer.project_prepared_rows(
                    projection,
                    correlation,
                    projection.tranche.coupon_bp / BASIS_POINTS_PER_UNIT,
                )?;
                let raw = self.pricer.discount_projected_rows(
                    &rows,
                    discount.as_ref(),
                    projection.as_of,
                )?;
                *last
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((key, raw));
                Ok(raw)
            }
        }
    }
}

pub(super) struct PreparedProjection {
    pub(super) tranche: CdsTranche,
    pub(super) index: Arc<CreditIndexData>,
    pub(super) as_of: Date,
    pub(super) periods: Vec<SchedulePeriod>,
    pub(super) days: Vec<ProjectionDay>,
    pub(super) losses: PreparedExpectedLoss,
}

#[derive(Debug, Clone)]
pub(super) struct ProjectionDay {
    pub(super) date: Date,
    pub(super) payment: Date,
    pub(super) period: usize,
    pub(super) accrual: f64,
}

impl PreparedProjection {
    pub(super) fn el_curve(
        &self,
        pricer: &CdsTranchePricer,
        correlation: &BaseCorrelationCurve,
    ) -> Result<Vec<ElWdPoint>> {
        self.losses.evaluate(pricer, correlation)
    }
}

impl ProjectedDiscountedRow {
    pub(super) fn discount_date(&self, _as_of: Date) -> Date {
        self.cashflow.get_date()
    }
}

pub(super) enum ProjectionPurpose {
    Report,
    Price,
    Residual,
}

impl CdsTranchePricer {
    /// Fix the daily schedule, hazard inputs and discount source for correlation trials.
    ///
    /// # Arguments
    /// * `tranche` - Contract, recognition history, settlement terms and loss controls.
    /// * `market` - Snapshot containing the active credit index and discount source.
    /// * `as_of` - Valuation close from which future default probabilities are measured.
    pub fn prepare(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<PreparedTranche> {
        self.prepare_bound(tranche, market, as_of, None)
    }

    /// Prepare a quote against an explicitly named calibration target.
    ///
    /// The target can be new. Its trial knots must use the selected ID.
    /// The quote fixes the pool, series, version, maturity and model at this close.
    ///
    /// # Arguments
    /// * `tranche` - Active contractual quote with the same explicit copula as this pricer.
    /// * `market` - Market snapshot containing the original pool, hazard and discount sources.
    /// * `as_of` - Calibration market origin and valuation close.
    /// * `curve_id` - Nonblank calibration output ID used by every trial curve.
    pub fn prepare_calibration(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        curve_id: &CurveId,
    ) -> Result<PreparedTranche> {
        if curve_id.as_str().trim().is_empty()
            || self.fixed_correlation.is_some()
            || !matches!(&tranche.copula, crate::cds_tranche::TrancheCopula::Explicit {spec} if spec == &self.copula_spec)
        {
            return Err(Error::Validation(
                "calibration requires an explicit target and matching copula".into(),
            ));
        }
        self.prepare_bound(tranche, market, as_of, Some(curve_id))
    }

    fn prepare_bound(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        target: Option<&CurveId>,
    ) -> Result<PreparedTranche> {
        tranche.validate_at(as_of)?;
        let state = if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            if target.is_some() {
                return Err(Error::Validation(
                    "calibration requires a live tranche".into(),
                ));
            }
            PreparedState::Fixed(self.price_tranche_raw(tranche, market, as_of)?)
        } else {
            let mut projection = if target.is_some() {
                self.prepare_on_index(
                    tranche,
                    market.get_credit_index(&tranche.credit_index_id)?,
                    as_of,
                )?
            } else {
                self.prepare_projection_inputs(tranche, market, as_of)?
            };
            projection.losses.enable_attachment_cache();
            let source = target.unwrap_or_else(|| projection.index.base_correlation_curve().id());
            // A calibration can replay its published residuals or try new
            // numeric levels. Published trials always need an exact election.
            let fit = if self.fixed_correlation.is_none()
                && self
                    .selected_binding(&projection.index, tranche, as_of, source)?
                    .is_some_and(|binding| !binding.quote_ids.is_empty())
            {
                Some(market.get_base_correlation(source)?)
            } else {
                None
            };
            PreparedState::Live {
                fit,
                calibration: target.is_some(),
                source: source.clone(),
                projection: Box::new(projection),
                discount: market.get_discounting(&tranche.discount_curve_id)?,
                last: Mutex::new(None),
            }
        };
        Ok(PreparedTranche {
            pricer: self.clone(),
            currency: tranche.notional.currency(),
            state,
        })
    }

    pub(super) fn eroded_rows(
        &self,
        tranche: &CdsTranche,
        as_of: Date,
        coupon: f64,
    ) -> Result<Vec<ProjectedDiscountedRow>> {
        let periods = tranche.coupon_periods()?;
        project_rows(tranche, as_of, coupon, &periods, &[], &[])
    }

    pub(super) fn project_prepared_rows(
        &self,
        inputs: &PreparedProjection,
        correlation: &BaseCorrelationCurve,
        coupon: f64,
    ) -> Result<Vec<ProjectedDiscountedRow>> {
        let curve = inputs.el_curve(self, correlation)?;
        project_rows(
            &inputs.tranche,
            inputs.as_of,
            coupon,
            &inputs.periods,
            &inputs.days,
            &curve,
        )
    }
}

fn project_rows(
    tranche: &CdsTranche,
    as_of: Date,
    coupon: f64,
    periods: &[SchedulePeriod],
    days: &[ProjectionDay],
    curve: &[ElWdPoint],
) -> Result<Vec<ProjectedDiscountedRow>> {
    if curve.len() != days.len() {
        return Err(Error::Internal(
            "tranche civil-close projection length mismatch".into(),
        ));
    }
    let terms = &tranche.settlement;
    let sign = tranche.side.sign();
    let original = tranche.notional.amount();
    let currency = tranche.notional.currency();
    let mut rows = Vec::with_capacity(periods.len() + curve.len());
    let erosion = tranche.erosion()?;
    let mut loss = erosion.prior_loss;
    let mut recovery = erosion.prior_wd;
    let mut accruals = vec![NeumaierAccumulator::new(); periods.len()];
    for (day, close) in days.iter().zip(curve) {
        // Today's credit events become effective at the next opening.
        let opening = 1.0 - (loss + recovery);
        accruals[day.period].add(opening * day.accrual)?;
        let amount = -sign * original * (close.el_fraction - loss);
        if amount != 0.0 {
            rows.push(ProjectedDiscountedRow {
                cashflow: CashFlowParams::new(
                    day.payment,
                    None,
                    Money::from_model_value(amount, currency)?,
                    CFKind::ProtectionPayment,
                    0.0,
                    None,
                )
                .build()?,
                amount,
                erosion_day: Some(day.date),
                period: Some(day.period),
                confirmed: false,
                id: format!("loss/{}", day.date),
                elapsed: 0.0,
            });
        }
        loss = close.el_fraction;
        recovery = close.wd_fraction;
    }
    for (i, period) in periods.iter().enumerate() {
        let start = period.get_accrual_start();
        let payment = period.get_payment_date();
        if !terms.includes(payment, as_of) {
            continue;
        }
        let end = period.get_accrual_end();
        let elapsed_end = as_of.next_day().unwrap_or(as_of).min(end);
        let confirmed = elapsed_end >= end || erosion.exhausted();
        if confirmed && !terms.claims.scheduled_coupon(start) {
            continue;
        }
        let elapsed = if elapsed_end > start {
            tranche.historical_accrual(period, elapsed_end)?
        } else {
            0.0
        };
        let basis = elapsed + accruals[i].get_total()?;
        if !basis.is_finite() || basis < 0.0 {
            return Err(Error::Validation("invalid accrued tranche balance".into()));
        }
        // A completed coupon is fixed even when projecting an alternative
        // coupon for the live residual quote.
        let rate = if confirmed {
            tranche.coupon_bp / BASIS_POINTS_PER_UNIT
        } else {
            coupon
        };
        let amount = sign * original * basis * rate;
        if amount != 0.0 {
            rows.push(ProjectedDiscountedRow {
                cashflow: CashFlowParams::new(
                    payment,
                    None,
                    Money::from_model_value(amount, currency)?,
                    CFKind::Fixed,
                    period.get_accrual_year_fraction(),
                    Some(rate),
                )
                .build()?,
                amount,
                erosion_day: None,
                period: Some(i),
                confirmed,
                id: format!("coupon/{start}"),
                elapsed: original * elapsed,
            });
        }
    }
    if let Some((date, amount)) = tranche.upfront
        && terms.includes(date, as_of)
        && terms.claims.scheduled_upfront()
    {
        let signed = if sign < 0.0 {
            amount.checked_neg()
        } else {
            amount
        };
        rows.push(confirmed_row("upfront".into(), date, signed, CFKind::Fee)?);
    }
    for (id, date, amount, kind) in terms.claims.eligible(tranche, as_of)? {
        let period = terms
            .claims
            .period_start(&id)
            .and_then(|start| periods.iter().position(|p| p.get_accrual_start() == start));
        let mut row = confirmed_row(id, date, amount, kind)?;
        row.period = period;
        rows.push(row);
    }
    rows.sort_by(|a, b| finstack_quant_cashflows::builder::compare_flows(&a.cashflow, &b.cashflow));
    Ok(rows)
}

fn confirmed_row(
    id: String,
    date: Date,
    amount: Money,
    kind: CFKind,
) -> Result<ProjectedDiscountedRow> {
    Ok(ProjectedDiscountedRow {
        cashflow: CashFlowParams::new(date, None, amount, kind, 0.0, None).build()?,
        amount: amount.amount(),
        erosion_day: None,
        period: None,
        confirmed: true,
        id,
        elapsed: 0.0,
    })
}

/// A civil close on the original tranche basis.
#[derive(Clone, Debug)]
pub struct TrancheClose {
    /// Date of the modeled event, inclusive of maturity.
    pub date: Date,
    /// Cumulative modeled loss as a fraction of original tranche notional.
    pub loss: f64,
    /// Cumulative modeled top-down principal writedown on the same basis.
    pub recovery_writedown: f64,
    /// Opening fraction earning that day's premium.
    pub opening: f64,
    /// Historical and modeled loss through this close, as a fraction of original tranche face.
    pub cumulative_loss: f64,
    /// Historical and modeled recovery erosion through this close, in the same units.
    pub cumulative_writedown: f64,
    /// Remaining fraction of original tranche face after both close reductions.
    pub closing: f64,
    /// Zero-based contractual premium period, including completed periods.
    pub period: usize,
    /// Increment of the original day-count clock earned on the opening balance, in years.
    pub accrual: f64,
    /// Contractual coupon payment date for this daily increment.
    pub premium_payment: Date,
    /// Date of payment for this day's modeled protection.
    pub payment: Date,
}

/// Native daily mark and the inputs to its numerical qualification.
#[derive(Debug)]
pub struct TrancheProjection {
    /// Civil valuation close used to condition all live marginal probabilities.
    pub as_of: Date,
    /// Credit index identifier of the original pool and hazard roles.
    pub credit_index_id: CurveId,
    /// Discount source for future eligible native cash.
    pub discount_curve_id: CurveId,
    /// Actual dependence law including any resolved model parameters.
    pub copula: finstack_quant_models::correlation::CopulaSpec,
    /// Active curve binding. Absent for scalar correlation and fixed cash only.
    pub correlation_source:
        Option<finstack_quant_core::market_data::term_structures::TrancheCorrelationBinding>,
    /// Fixed scalar decimal correlation if selected for a live projection.
    pub fixed_correlation: Option<f64>,
    /// Contractual payment rule applied to each modeled loss date.
    pub protection: crate::cds_tranche::ProtectionSettlement,
    /// Whether unpaid same-day obligations are included.
    pub include_today: bool,
    /// Payment calendars used by the trade.
    pub calendar_ids: Vec<String>,
    /// Requested resolution and aggregate work limits.
    pub limits: crate::cds_tranche::TrancheLimits,
    /// Historical loss at valuation in fractions of original tranche face.
    pub prior_loss: f64,
    /// Historical recovery erosion at valuation in fractions of original tranche face.
    pub prior_writedown: f64,
    /// Remaining fraction of original tranche face at valuation, including on an exhausted trade.
    pub initial_outstanding: f64,
    /// Signed value in reporting Money.
    pub pv: Money,
    /// Raw holder value before Money finalization.
    pub raw_pv: f64,
    /// Civil closes of the live loss projection, in ascending order.
    pub closes: Vec<TrancheClose>,
    /// Eligible rows including confirmed claims.
    pub rows: Vec<ProjectedDiscountedRow>,
    /// Relative discount factors in the order of `rows`.
    pub discounts: Vec<f64>,
    /// Raw discounted holder amounts in the order of `rows`.
    pub contributions: Vec<f64>,
    /// Numerical and state work of this request.
    pub work: TrancheWork,
    /// Absolute allowance for modeled protection PV in trade currency.
    pub protection_allowance: f64,
    /// Absolute allowance for the premium PV at the projected coupon.
    pub premium_allowance: f64,
    /// Operational PV allowance propagated from the loss and premium legs.
    pub projection_allowance: f64,
    /// Allowance for row multiplication and compensated summation in native currency.
    pub arithmetic_allowance: f64,
    /// Absolute difference caused by Money finalization.
    pub money_difference: f64,
    premium_dates: Vec<Date>,
}

impl CdsTranchePricer {
    /// Project, discount and qualify the signed daily rows on one native path.
    ///
    /// # Arguments
    /// * `tranche` - Original terms, cash elections, confirmed claims and numerical limits.
    /// * `market` - Snapshot supplying active credit and discount sources.
    /// * `as_of` - Civil valuation close, excluded from future modeled protection.
    pub fn project(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<TrancheProjection> {
        self.project_with_correlation(tranche, market, as_of, None)
    }

    pub(crate) fn project_with_correlation(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        trial: Option<&BaseCorrelationCurve>,
    ) -> Result<TrancheProjection> {
        self.qualified_projection(tranche, market, as_of, trial, ProjectionPurpose::Report)
    }

    pub(super) fn qualified_projection(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        trial: Option<&BaseCorrelationCurve>,
        purpose: ProjectionPurpose,
    ) -> Result<TrancheProjection> {
        let residual = matches!(purpose, ProjectionPurpose::Residual);
        tranche.validate_at(as_of)?;
        let coupon = if residual {
            1.0
        } else {
            tranche.coupon_bp / BASIS_POINTS_PER_UNIT
        };
        let erosion = tranche.erosion()?;
        let mut closes = Vec::new();
        let mut work = TrancheWork::default();
        let mut correlation_source = None;
        let mut fixed_correlation = None;
        let mut premium_dates = Vec::new();
        let mut rows = if as_of >= tranche.maturity || erosion.exhausted() {
            self.eroded_rows(tranche, as_of, coupon)?
        } else {
            let scoped = self.for_projection(tranche)?;
            let inputs = scoped.prepare_projection_inputs(tranche, market, as_of)?;
            fixed_correlation = self.fixed_correlation;
            if fixed_correlation.is_none() {
                correlation_source = self
                    .selected_binding(
                        &inputs.index,
                        tranche,
                        as_of,
                        inputs.index.base_correlation_curve().id(),
                    )?
                    .cloned();
            }
            let curve = match purpose {
                ProjectionPurpose::Report => inputs.el_curve(
                    &scoped,
                    trial.unwrap_or_else(|| inputs.index.base_correlation_curve()),
                )?,
                ProjectionPurpose::Price | ProjectionPurpose::Residual => {
                    inputs.raw_curve(&scoped)?
                }
            };
            premium_dates = inputs
                .periods
                .iter()
                .map(|p| p.get_payment_date())
                .collect();
            let rows = project_rows(
                tranche,
                as_of,
                coupon,
                &inputs.periods,
                &inputs.days,
                &curve,
            )?;
            let mut opening = erosion.outstanding;
            for (day, close) in inputs.days.iter().zip(curve) {
                let closing = 1.0 - (close.el_fraction + close.wd_fraction);
                closes.push(TrancheClose {
                    date: day.date,
                    period: day.period,
                    accrual: day.accrual,
                    premium_payment: premium_dates[day.period],
                    cumulative_loss: close.el_fraction,
                    cumulative_writedown: close.wd_fraction,
                    closing,
                    payment: day.payment,
                    loss: close.el_fraction - erosion.prior_loss,
                    recovery_writedown: close.wd_fraction - erosion.prior_wd,
                    opening,
                });
                opening = closing;
            }
            if let Some(b) = &scoped.budget {
                work = *b
                    .work
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                work.channel_allowance += 2.0 * work.grid_allowance / erosion.interval.width();
            }
            rows
        };
        if residual {
            rows.retain(|row| !row.confirmed);
        }
        let legs = discount_legs(
            tranche,
            market,
            as_of,
            &rows,
            &closes,
            &premium_dates,
            coupon,
        )?;
        let raw_pv = legs.raw_pv;
        let pv = Money::from_model_value(raw_pv, tranche.notional.currency())?;
        let premium_allowance = work.channel_allowance * legs.premium_weight;
        let protection_allowance = work.channel_allowance * legs.protection_weight;
        let projection_allowance = premium_allowance + protection_allowance;
        if !projection_allowance.is_finite() {
            return Err(Error::Validation("unresolved tranche PV allowance".into()));
        }
        Ok(TrancheProjection {
            as_of,
            credit_index_id: tranche.credit_index_id.clone(),
            discount_curve_id: tranche.discount_curve_id.clone(),
            copula: self.copula_spec.clone(),
            correlation_source,
            fixed_correlation,
            protection: tranche.settlement.protection.clone(),
            include_today: tranche.settlement.include_today,
            calendar_ids: tranche.calendar_ids(),
            limits: tranche.settlement.limits,
            prior_loss: erosion.prior_loss,
            prior_writedown: erosion.prior_wd,
            initial_outstanding: erosion.outstanding,
            pv,
            raw_pv,
            rows,
            closes,
            premium_dates,
            discounts: legs.discounts,
            contributions: legs.contributions,
            work,
            premium_allowance,
            protection_allowance,
            projection_allowance,
            arithmetic_allowance: legs.arithmetic_allowance,
            money_difference: (pv.amount() - raw_pv).abs(),
        })
    }
}

impl TrancheProjection {
    pub(crate) fn rediscount(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, f64)> {
        let legs = discount_legs(
            tranche,
            market,
            as_of,
            &self.rows,
            &self.closes,
            &self.premium_dates,
            tranche.coupon_bp / BASIS_POINTS_PER_UNIT,
        )?;
        let allowance = self.work.channel_allowance
            * (legs.premium_weight + legs.protection_weight)
            + legs.arithmetic_allowance;
        if !allowance.is_finite() {
            return Err(Error::Validation(
                "unresolved tranche discount allowance".into(),
            ));
        }
        Ok((legs.raw_pv, allowance))
    }
}

struct DiscountedLegs {
    raw_pv: f64,
    discounts: Vec<f64>,
    contributions: Vec<f64>,
    premium_weight: f64,
    protection_weight: f64,
    arithmetic_allowance: f64,
}

fn discount_legs(
    tranche: &CdsTranche,
    market: &MarketContext,
    as_of: Date,
    rows: &[ProjectedDiscountedRow],
    days: &[TrancheClose],
    premium_dates: &[Date],
    coupon: f64,
) -> Result<DiscountedLegs> {
    let mut discount = None;
    let mut discounts = Vec::with_capacity(rows.len());
    let mut contributions = Vec::with_capacity(rows.len());
    let mut protection_weights = vec![0.0; days.len()];
    let mut premium_weights = vec![0.0; premium_dates.len()];
    let mut pv = NeumaierAccumulator::new();
    let mut gross = NeumaierAccumulator::new();
    for row in rows {
        let date = row.cashflow.get_date();
        let df = if date == as_of || row.amount == 0.0 {
            1.0
        } else {
            let source = match &discount {
                Some(source) => source,
                None => discount.insert(market.get_discounting(&tranche.discount_curve_id)?),
            };
            source.df_between_dates(as_of, date)?
        };
        if !df.is_finite() || df <= 0.0 {
            return Err(Error::Validation(format!(
                "invalid tranche discount on {date}"
            )));
        }
        let contribution = row.amount * df;
        pv.add(contribution)?;
        gross.add(contribution.abs())?;
        discounts.push(df);
        contributions.push(contribution);
        if let Some(date) = row.erosion_day {
            let index = (date - as_of).whole_days() as usize - 1;
            protection_weights[index] = df;
        } else if !row.confirmed
            && let Some(period) = row.period
        {
            premium_weights[period] = df;
        }
    }
    // Loss increments share their interior nodes. Net adjacent discount
    // coefficients first, then take absolute values. An opening balance
    // uses both channels from the preceding close, except the known first.
    let mut protection_coefficients = NeumaierAccumulator::new();
    let mut premium_coefficients = NeumaierAccumulator::new();
    // A zero increment between two modeled payments still participates
    // in the net coefficient at both adjacent nodes.
    if let Some(source) = &discount {
        let active = protection_weights.iter().any(|&x| x > 0.0);
        for (i, day) in days.iter().enumerate() {
            if active && protection_weights[i] == 0.0 {
                protection_weights[i] = source.df_between_dates(as_of, day.payment)?;
            }
            if coupon != 0.0 && premium_weights[day.period] == 0.0 {
                premium_weights[day.period] =
                    source.df_between_dates(as_of, premium_dates[day.period])?;
            }
        }
    }
    for (i, day) in days.iter().enumerate() {
        let next = protection_weights.get(i + 1).copied().unwrap_or(0.0);
        protection_coefficients.add((protection_weights[i] - next).abs())?;
        if i > 0
            && let Some(&df) = premium_weights.get(day.period)
        {
            premium_coefficients.add(2.0 * coupon.abs() * day.accrual * df)?;
        }
    }
    Ok(DiscountedLegs {
        raw_pv: pv.get_total()?,
        discounts,
        contributions,
        premium_weight: tranche.notional.amount() * premium_coefficients.get_total()?,
        protection_weight: tranche.notional.amount() * protection_coefficients.get_total()?,
        arithmetic_allowance: 8.0 * f64::EPSILON * gross.get_total()?,
    })
}

// Repeated raw discount shocks can rebuild the instrument and market context.
// Reuse only the last successful homogeneous loss vector. A key contains the
// exact numerical inputs *after* instrument, market, fit and curve validation.
// Settlement, coupon, claims and discounting are always evaluated anew.
#[derive(PartialEq)]
struct RawLossKey {
    as_of: Date,
    source: [String; 3],
    series: u16,
    index_version: u16,
    history: Vec<crate::cds_tranche::TrancheCreditEvent>,
    copula: finstack_quant_models::correlation::CopulaSpec,
    limits: crate::cds_tranche::TrancheLimits,
    geometry: [u64; 12],
    marginals: Vec<(usize, u64, u64)>,
}

struct CachedLosses {
    key: RawLossKey,
    points: Vec<ElWdPoint>,
    work: TrancheWork,
}

thread_local! {
    static LAST_RAW_LOSSES: std::cell::RefCell<Option<CachedLosses>> =
        const {std::cell::RefCell::new(None)};
}
impl PreparedProjection {
    pub(super) fn raw_rows(
        &self,
        pricer: &CdsTranchePricer,
    ) -> Result<Vec<ProjectedDiscountedRow>> {
        let curve = self.raw_curve(pricer)?;
        project_rows(
            &self.tranche,
            self.as_of,
            self.tranche.coupon_bp / BASIS_POINTS_PER_UNIT,
            &self.periods,
            &self.days,
            &curve,
        )
    }

    fn raw_curve(&self, pricer: &CdsTranchePricer) -> Result<Vec<ElWdPoint>> {
        let correlation = self.index.base_correlation_curve();
        let marginals = self
            .losses
            .pools
            .iter()
            .map(|pool| {
                let super::pool::PoolKind::Homogeneous(h) = &pool.kind else {
                    return None;
                };
                if pool.separate_pair {
                    return None;
                }
                Some((
                    h.count,
                    h.marginal.get_probability().to_bits(),
                    h.amount(super::pricer::PoolExposure::Recovery).to_bits(),
                ))
            })
            .collect::<Option<Vec<_>>>();
        let Some(marginals) = marginals else {
            return self.el_curve(pricer, correlation);
        };
        let e = self.tranche.erosion()?;
        let [a, d] = [e.interval.attachment_pct(), e.interval.detachment_pct()];
        let [ra, rd] = match pricer.fixed_correlation {
            Some(rho) => [rho, rho],
            None => [
                correlation.get_correlation(a)?,
                correlation.get_correlation(d)?,
            ],
        };
        let key = RawLossKey {
            as_of: self.as_of,
            source: [
                self.tranche.credit_index_id.to_string(),
                self.index.index_credit_curve().id().to_string(),
                correlation.id().to_string(),
            ],
            series: self.tranche.series,
            index_version: self.tranche.index_version,
            history: self.tranche.credit_events.clone(),
            copula: pricer.copula_spec.clone(),
            limits: self.tranche.settlement.limits,
            geometry: [
                a,
                d,
                ra,
                rd,
                e.prior_loss,
                e.prior_wd,
                e.outstanding,
                e.pool_factor,
                e.remaining_attach_pct,
                e.remaining_detach_pct,
                e.eff_attach,
                e.eff_detach,
            ]
            .map(f64::to_bits),
            marginals,
        };
        let cached = LAST_RAW_LOSSES.with(|slot| {
            slot.borrow()
                .as_ref()
                .filter(|entry| entry.key == key)
                .map(|entry| (entry.points.clone(), entry.work))
        });
        let budget = pricer.budget.as_ref().ok_or_else(|| {
            Error::Internal("absent projection budget for raw tranche price".into())
        })?;
        if let Some((points, mut work)) = cached {
            // The stored qualification still applies. No factor or conditional
            // nodes were visited in this repricing.
            work.factor_evaluations = 0;
            work.state_visits = 0;
            *budget
                .work
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = work;
            return Ok(points);
        }
        let points = self.el_curve(pricer, correlation)?;
        let work = *budget
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        LAST_RAW_LOSSES.with(|slot| {
            slot.replace(Some(CachedLosses {
                key,
                points: points.clone(),
                work,
            }))
        });
        Ok(points)
    }
}
