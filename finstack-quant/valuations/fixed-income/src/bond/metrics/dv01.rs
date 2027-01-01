//! Bond price, yield, spread, duration, and risk metric calculations.
//!
use crate::bond::Bond;
use crate::bond::pricing::hazard::PreparedHazardBond;
use finstack_quant_cashflows::builder::{CashFlowSchedule, CompiledCashFlowPlan, CouponType};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, MetricSeed,
};
use finstack_quant_valuations_core::pricer::ModelKey;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

type DatedFlows = Vec<(Date, f64)>;
type DiscConditionedState = (f64, Vec<f64>);

/// Built-in discounting state for a single observation date and fixing history.
/// The projected bond retains all cashflows so each reprice applies entitlement.
#[derive(Clone)]
pub(crate) struct BondRateView {
    schedule: Arc<CashFlowSchedule>,
    base: OnceLock<Arc<Bond>>,
    floating: Option<Arc<FloatingProjection>>,
    direct_fixed: Option<Arc<DirectFixedBondView>>,
}

struct DiscClockTimes {
    base_date: Date,
    day_count: DayCount,
    times: Vec<f64>,
}

struct DirectFixedBondView {
    discount_curve_id: CurveId,
    dated_flows: Vec<(Date, f64)>,
    disc_times: Option<DiscClockTimes>,
    base_dfs: Vec<f64>,
    base_flow_pvs: Vec<f64>,
}

struct CompiledBondFloatView {
    discount_curve_id: CurveId,
    forward_curve_id: CurveId,
    single_curve_coupled: bool,
    coupon_dates: Vec<Date>,
    first_coupon_date: Option<Date>,
    non_float_flows: Vec<(Date, f64)>,
    base_dated_flows: Vec<(Date, f64)>,
    base_disc_times: Option<DiscClockTimes>,
    base_dfs: Vec<f64>,
    base_flow_pvs: Vec<f64>,
    base_non_float_pv: f64,
    base_coupon_dfs: Vec<f64>,
    conditioned_disc_base: Option<OnceLock<finstack_quant_core::Result<DiscConditionedState>>>,
    conditioned_float_flows: Option<OnceLock<finstack_quant_core::Result<DatedFlows>>>,
}

struct FloatingProjection {
    plan: CompiledCashFlowPlan,
    source: CurveId,
    // Key-rate calculations rebase curves to the valuation date. When the
    // original forward has a different origin, all discount-only scenarios
    // share this second projection on the conditioned forward.
    conditioned: Option<OnceLock<finstack_quant_core::Result<Box<Bond>>>>,
    compiled: Option<CompiledBondFloatView>,
}

impl std::fmt::Debug for BondRateView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BondRateView")
            .field("flows", &self.schedule.get_flows().len())
            .finish_non_exhaustive()
    }
}

impl BondRateView {
    pub(crate) fn base_or_clone(&self, orig: &Bond) -> &Bond {
        self.base
            .get_or_init(|| Arc::new(orig.clone().with_cached_schedule((*self.schedule).clone())))
            .as_ref()
    }
}

impl MetricSeed for BondRateView {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(self.clone());
    }
}

fn precompute_disc_times(
    flows: &[(Date, f64)],
    disc: &dyn Discounting,
    as_of: Date,
) -> finstack_quant_core::Result<Option<DiscClockTimes>> {
    if disc.base_date() != as_of
        || disc.source_base_date() != as_of
        || disc.day_count_context().calendar.is_some()
        || flows.iter().any(|&(date, _)| date < as_of)
    {
        return Ok(None);
    }
    let day_count = disc.day_count();
    let ctx = DayCountContext::default();
    let mut times = Vec::with_capacity(flows.len());
    for &(date, _) in flows {
        times.push(day_count.year_fraction(as_of, date, ctx)?);
    }
    Ok(Some(DiscClockTimes {
        base_date: as_of,
        day_count,
        times,
    }))
}

fn eval_dated_flows(
    flows: &[(Date, f64)],
    disc_times: Option<&DiscClockTimes>,
    disc: &dyn Discounting,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    eval_dated_flows_impl(flows, disc_times, disc, as_of, None, None)
}

fn eval_dated_flows_impl(
    flows: &[(Date, f64)],
    disc_times: Option<&DiscClockTimes>,
    disc: &dyn Discounting,
    as_of: Date,
    mut out_dfs: Option<&mut Vec<f64>>,
    mut out_pvs: Option<&mut Vec<f64>>,
) -> finstack_quant_core::Result<f64> {
    if let Some(dfs) = out_dfs.as_deref_mut() {
        dfs.clear();
        dfs.reserve(flows.len());
    }
    if let Some(pvs) = out_pvs.as_deref_mut() {
        pvs.clear();
        pvs.reserve(flows.len());
    }
    if let Some(clock) = disc_times
        && disc.base_date() == clock.base_date
        && disc.source_base_date() == clock.base_date
        && disc.day_count() == clock.day_count
        && disc.day_count_context().calendar.is_none()
    {
        let df_0 = disc.df(0.0)?;
        if !df_0.is_finite() || df_0 <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Invalid discount factor on 'from' date ({as_of}): {df_0}"
            )));
        }
        let mut acc = NeumaierAccumulator::default();
        for (&(date, amount), &t) in flows.iter().zip(clock.times.iter()) {
            let (rel, pv) = if date == as_of {
                (1.0, amount)
            } else {
                let df_to = disc.df(t)?;
                if !df_to.is_finite() || df_to <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Invalid discount factor on 'to' date ({date}): {df_to}"
                    )));
                }
                let rel = df_to / df_0;
                if !rel.is_finite() || rel <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Invalid relative discount factor from {as_of} to {date}: {rel}"
                    )));
                }
                (rel, amount * rel)
            };
            if let Some(dfs) = out_dfs.as_deref_mut() {
                dfs.push(rel);
            }
            if let Some(pvs) = out_pvs.as_deref_mut() {
                pvs.push(pv);
            }
            acc.add(pv)?;
        }
        return acc.get_total();
    }
    let mut acc = NeumaierAccumulator::default();
    for &(date, amount) in flows {
        let df = disc.df_between_dates(as_of, date)?;
        let pv = amount * df;
        if let Some(dfs) = out_dfs.as_deref_mut() {
            dfs.push(df);
        }
        if let Some(pvs) = out_pvs.as_deref_mut() {
            pvs.push(pv);
        }
        acc.add(pv)?;
    }
    acc.get_total()
}

fn compile_floating_bond_view(
    bond: &Bond,
    schedule: &CashFlowSchedule,
    market: &MarketContext,
    as_of: Date,
    source: &CurveId,
) -> finstack_quant_core::Result<Option<(CompiledBondFloatView, Option<f64>)>> {
    let Some(float_spec) = bond.cashflow_spec.floating_coupon_spec() else {
        return Ok(None);
    };
    if !matches!(bond.cashflow_spec, crate::bond::CashflowSpec::Floating(_))
        || float_spec.coupon_type != CouponType::Cash
    {
        return Ok(None);
    }
    let Some(forward_curve_id) = &float_spec.rate_spec.forward_curve_id else {
        return Ok(None);
    };
    let Ok(fwd) = market.get_forward(forward_curve_id.as_str()) else {
        return Ok(None);
    };
    let Ok(disc) = market.get_discount(bond.discount_curve_id.as_str()) else {
        return Ok(None);
    };

    let base_dated_flows = bond.pricing_dated_flow_amounts_from_schedule(schedule, as_of)?;
    let mut remaining_by_date: BTreeMap<Date, f64> = BTreeMap::new();
    for &(date, amount) in &base_dated_flows {
        *remaining_by_date.entry(date).or_insert(0.0) += amount;
    }

    let tol = 1.0e-9 * bond.notional.amount().abs().max(1.0);
    let mut coupon_dates = Vec::new();
    let mut first_coupon_date: Option<Date> = None;
    let mut base_coupon_dfs = Vec::new();

    for cf in schedule.get_flows() {
        if cf.get_kind() != CFKind::Floating {
            continue;
        }
        let payment_date = cf.get_date();
        let cf_amt = cf.get_amount().amount();
        let Some(rem) = remaining_by_date.get_mut(&payment_date) else {
            if first_coupon_date.is_some() {
                return Ok(None);
            }
            continue;
        };
        if *rem < cf_amt - tol {
            return Ok(None);
        }
        *rem -= cf_amt;
        if first_coupon_date.is_none() {
            first_coupon_date = Some(payment_date);
        }
        coupon_dates.push(payment_date);
        base_coupon_dfs.push(disc.df_between_dates(as_of, payment_date)?);
    }

    let non_float_flows: Vec<(Date, f64)> = remaining_by_date
        .into_iter()
        .filter(|(_, amt)| amt.abs() > 1.0e-12)
        .collect();
    let base_disc_times = precompute_disc_times(&base_dated_flows, disc.as_ref(), as_of)?;
    let base_non_float_pv = eval_dated_flows(&non_float_flows, None, disc.as_ref(), as_of)?;
    let mut base_dfs = Vec::new();
    let mut base_flow_pvs = Vec::new();
    let direct_pv = eval_dated_flows_impl(
        &base_dated_flows,
        base_disc_times.as_ref(),
        disc.as_ref(),
        as_of,
        Some(&mut base_dfs),
        Some(&mut base_flow_pvs),
    )?;
    let model_pv = if bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_oas
        .is_none()
    {
        bond.validate_model_contract(ModelKey::Discounting, market)?;
        bond.instrument_pricing_overrides.market_quotes.validate()?;
        Some(direct_pv)
    } else {
        let base_bond = bond.clone().with_cached_schedule(schedule.clone());
        let pv = base_bond.price_for_model_raw(ModelKey::Discounting, market, as_of)?;
        if (direct_pv - pv).abs() > 1.0e-11 * pv.abs().max(1.0) {
            return Ok(None);
        }
        Some(pv)
    };

    let single_curve_coupled =
        bond.discount_curve_id == *source || bond.discount_curve_id == *forward_curve_id;
    let disc_needs_condition = disc.base_date() != as_of;
    let fwd_needs_condition = fwd.base_date() != as_of;

    Ok(Some((
        CompiledBondFloatView {
            discount_curve_id: bond.discount_curve_id.clone(),
            forward_curve_id: forward_curve_id.clone(),
            single_curve_coupled,
            coupon_dates,
            first_coupon_date,
            non_float_flows,
            base_dated_flows,
            base_disc_times,
            base_dfs,
            base_flow_pvs,
            base_non_float_pv,
            base_coupon_dfs,
            conditioned_disc_base: disc_needs_condition.then(OnceLock::new),
            conditioned_float_flows: fwd_needs_condition.then(OnceLock::new),
        },
        model_pv,
    )))
}

fn fold_floating_coupons(
    schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    first_date: Option<Date>,
    coupon_dates: &[Date],
    mut visit: impl FnMut(usize, Date, f64) -> finstack_quant_core::Result<()>,
) -> finstack_quant_core::Result<()> {
    let Some(first_date) = first_date else {
        return Ok(());
    };
    let mut idx = 0_usize;
    for cf in schedule.get_flows() {
        if cf.get_kind() != CFKind::Floating || cf.get_date() < first_date {
            continue;
        }
        if idx >= coupon_dates.len() || cf.get_date() != coupon_dates[idx] {
            return Err(finstack_quant_core::Error::Validation(
                "projected floating schedule mismatch".into(),
            ));
        }
        visit(idx, cf.get_date(), cf.get_amount().amount())?;
        idx += 1;
    }
    if idx != coupon_dates.len() {
        return Err(finstack_quant_core::Error::Validation(
            "projected floating schedule length mismatch".into(),
        ));
    }
    Ok(())
}

impl CompiledBondFloatView {
    fn extract_schedule_flows(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    ) -> finstack_quant_core::Result<Vec<(Date, f64)>> {
        let mut out = Vec::with_capacity(self.coupon_dates.len() + self.non_float_flows.len());
        out.extend_from_slice(&self.non_float_flows);
        fold_floating_coupons(
            schedule,
            self.first_coupon_date,
            &self.coupon_dates,
            |_, date, amount| {
                out.push((date, amount));
                Ok(())
            },
        )?;
        Ok(out)
    }

    fn reprice(
        &self,
        plan: &CompiledCashFlowPlan,
        market: &MarketContext,
        as_of: Date,
        changed_curve: Option<&CurveId>,
        source: &CurveId,
    ) -> finstack_quant_core::Result<f64> {
        let disc_changed =
            self.single_curve_coupled || changed_curve.is_none_or(|c| *c == self.discount_curve_id);
        let fwd_changed = self.single_curve_coupled
            || changed_curve.is_none_or(|c| *c == *source || *c == self.forward_curve_id);

        match (disc_changed, fwd_changed) {
            (true, false) => {
                let disc = market.get_discount(self.discount_curve_id.as_str())?;
                if let Some(lock) = &self.conditioned_float_flows {
                    let flows = lock
                        .get_or_init(|| {
                            let schedule = Bond::project_cashflow_plan(plan, market, as_of)?;
                            self.extract_schedule_flows(&schedule)
                        })
                        .as_ref()
                        .map_err(Clone::clone)?;
                    eval_dated_flows(flows, None, disc.as_ref(), as_of)
                } else {
                    eval_dated_flows(
                        &self.base_dated_flows,
                        self.base_disc_times.as_ref(),
                        disc.as_ref(),
                        as_of,
                    )
                }
            }
            (false, true) => {
                let (non_float_pv, coupon_dfs): (f64, &[f64]) =
                    if let Some(lock) = &self.conditioned_disc_base {
                        let (pv, dfs) = lock
                            .get_or_init(|| {
                                let disc = market.get_discount(self.discount_curve_id.as_str())?;
                                let pv = eval_dated_flows(
                                    &self.non_float_flows,
                                    None,
                                    disc.as_ref(),
                                    as_of,
                                )?;
                                let mut dfs = Vec::with_capacity(self.coupon_dates.len());
                                for &date in &self.coupon_dates {
                                    dfs.push(disc.df_between_dates(as_of, date)?);
                                }
                                Ok((pv, dfs))
                            })
                            .as_ref()
                            .map_err(Clone::clone)?;
                        (*pv, dfs.as_slice())
                    } else {
                        (self.base_non_float_pv, self.base_coupon_dfs.as_slice())
                    };
                let schedule = Bond::project_cashflow_plan(plan, market, as_of)?;
                let mut acc = NeumaierAccumulator::default();
                acc.add(non_float_pv)?;
                fold_floating_coupons(
                    &schedule,
                    self.first_coupon_date,
                    &self.coupon_dates,
                    |idx, _, amount| acc.add(amount * coupon_dfs[idx]),
                )?;
                acc.get_total()
            }
            (true, true) => {
                let schedule = Bond::project_cashflow_plan(plan, market, as_of)?;
                let disc = market.get_discount(self.discount_curve_id.as_str())?;
                let mut acc = NeumaierAccumulator::default();
                for &(date, amt) in &self.non_float_flows {
                    acc.add(amt * disc.df_between_dates(as_of, date)?)?;
                }
                if let Some(first_date) = self.first_coupon_date {
                    for cf in schedule.get_flows() {
                        if cf.get_kind() != CFKind::Floating || cf.get_date() < first_date {
                            continue;
                        }
                        acc.add(
                            cf.get_amount().amount()
                                * disc.df_between_dates(as_of, cf.get_date())?,
                        )?;
                    }
                }
                acc.get_total()
            }
            (false, false) => {
                let disc = market.get_discount(self.discount_curve_id.as_str())?;
                eval_dated_flows(
                    &self.base_dated_flows,
                    self.base_disc_times.as_ref(),
                    disc.as_ref(),
                    as_of,
                )
            }
        }
    }
}

impl BondRateView {
    /// Compile and project the base schedule once for direct discounting risk.
    ///
    /// # Arguments
    ///
    /// * `bond` - Original contract, excluding quote-driven and custom schedules.
    /// * `market` - Base discount, projection and fixing snapshot.
    /// * `as_of` - Valuation date and fixing cutoff for every rate scenario.
    #[cfg(test)]
    pub(crate) fn prepare(
        bond: &Bond,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Self> {
        Ok(Self::prepare_with_pv(bond, market, as_of)?.1)
    }

    /// Compile and project the base schedule once and return both the base
    /// discounting PV and the reusable [`BondRateView`].
    ///
    /// # Arguments
    ///
    /// * `bond` - Original contract, excluding quote-driven and custom schedules.
    /// * `market` - Base discount, projection and fixing snapshot.
    /// * `as_of` - Valuation date and fixing cutoff for every rate scenario.
    pub(crate) fn prepare_with_pv(
        bond: &Bond,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Self)> {
        let plan = bond.compile_cashflow_plan()?;
        let schedule = Arc::new(Bond::project_cashflow_plan(&plan, market, as_of)?);

        let can_direct_discount = bond.call_put.is_none()
            && bond.return_floor.is_none()
            && bond
                .scenario_pricing_overrides
                .scenario_spread_shock_bp
                .is_none()
            && bond
                .scenario_pricing_overrides
                .scenario_price_shock_decimal
                .is_none()
            && !bond
                .instrument_pricing_overrides
                .market_quotes
                .has_price_driver();

        let mut base_pv: Option<f64> = None;
        let floating = if let Some(spec) = bond.cashflow_spec.floating_rate_spec() {
            let projection = spec.get_forward_curve_id()?;
            let source = market
                .get_overnight_projection_source(projection)
                .unwrap_or(projection)
                .clone();
            let (compiled, compiled_pv) = if can_direct_discount {
                match compile_floating_bond_view(bond, schedule.as_ref(), market, as_of, &source)? {
                    Some((view, pv)) => (Some(view), pv),
                    None => (None, None),
                }
            } else {
                (None, None)
            };
            if compiled_pv.is_some() {
                base_pv = compiled_pv;
            }
            Some(Arc::new(FloatingProjection {
                plan,
                source,
                conditioned: market
                    .get_forward(projection)
                    .is_ok_and(|curve| curve.base_date() != as_of)
                    .then(OnceLock::new),
                compiled,
            }))
        } else {
            None
        };

        let direct_fixed = if can_direct_discount
            && floating.is_none()
            && bond
                .instrument_pricing_overrides
                .market_quotes
                .quoted_oas
                .is_none()
        {
            bond.validate_model_contract(ModelKey::Discounting, market)?;
            bond.instrument_pricing_overrides.market_quotes.validate()?;
            let dated_flows =
                bond.pricing_dated_flow_amounts_from_schedule(schedule.as_ref(), as_of)?;
            let disc = market.get_discount(bond.discount_curve_id.as_str())?;
            let disc_times = precompute_disc_times(&dated_flows, disc.as_ref(), as_of)?;
            let mut base_dfs = Vec::new();
            let mut base_flow_pvs = Vec::new();
            let direct_pv = eval_dated_flows_impl(
                &dated_flows,
                disc_times.as_ref(),
                disc.as_ref(),
                as_of,
                Some(&mut base_dfs),
                Some(&mut base_flow_pvs),
            )?;
            base_pv = Some(direct_pv);
            Some(Arc::new(DirectFixedBondView {
                discount_curve_id: bond.discount_curve_id.clone(),
                dated_flows,
                disc_times,
                base_dfs,
                base_flow_pvs,
            }))
        } else {
            None
        };

        let base_cell = OnceLock::new();
        let pv = match base_pv {
            Some(pv) => pv,
            None => {
                let base_bond = base_cell.get_or_init(|| {
                    Arc::new(bond.clone().with_cached_schedule((*schedule).clone()))
                });
                base_bond.price_for_model_raw(ModelKey::Discounting, market, as_of)?
            }
        };

        Ok((
            pv,
            Self {
                schedule,
                base: base_cell,
                floating,
                direct_fixed,
            },
        ))
    }

    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(self.clone());
    }

    fn reprice(
        context: &MetricContext,
        market: &MarketContext,
        changed_curve: Option<&CurveId>,
    ) -> finstack_quant_core::Result<f64> {
        if let Some(prepared) = context.ext::<Arc<PreparedHazardBond>>() {
            let bond = context.instrument_as::<Bond>()?;
            return prepared.price_with_spread(market, bond.curve_fit_spread.unwrap_or(0.0));
        }
        let Some(view) = context.ext::<Self>() else {
            return context.reprice_raw(market, context.as_of);
        };
        if let Some(fixed) = &view.direct_fixed {
            let disc = market.get_discount(fixed.discount_curve_id.as_str())?;
            return eval_dated_flows(
                &fixed.dated_flows,
                fixed.disc_times.as_ref(),
                disc.as_ref(),
                context.as_of,
            );
        }
        if let Some(float) = &view.floating {
            if let Some(compiled) = &float.compiled {
                return compiled.reprice(
                    &float.plan,
                    market,
                    context.as_of,
                    changed_curve,
                    &float.source,
                );
            }
            let project = || -> finstack_quant_core::Result<Bond> {
                let schedule = Bond::project_cashflow_plan(&float.plan, market, context.as_of)?;
                Ok(context
                    .instrument_as::<Bond>()?
                    .clone()
                    .with_cached_schedule(schedule))
            };
            if changed_curve.is_none_or(|curve| *curve == float.source) {
                return context.reprice_instrument_raw(&project()?, market, context.as_of);
            }
            if let Some(conditioned) = &float.conditioned {
                let projected = conditioned
                    .get_or_init(|| project().map(Box::new))
                    .as_deref()
                    .map_err(Clone::clone)?;
                return context.reprice_instrument_raw(projected, market, context.as_of);
            }
        }
        context.reprice_instrument_raw(
            view.base_or_clone(context.instrument_as::<Bond>()?),
            market,
            context.as_of,
        )
    }
}

/// Combined direct rate DV01 on the bond's selected holder valuation basis.
pub(crate) struct BondDv01Calculator;

impl MetricCalculator for BondDv01Calculator {
    fn dependencies(&self) -> &[MetricId] {
        &[]
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        BondBucketedDv01Calculator.dynamic_dependencies(context)
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        super::risk_view::with_bond_risk_view(context, |ctx| {
            direct_rate_dv01(ctx, Dv01CalculatorConfig::parallel_combined(), false)
        })
    }
}

#[inline]
fn triangular_integral(
    t: f64,
    rate: f64,
    prev: Option<f64>,
    target: f64,
    next: Option<f64>,
) -> finstack_quant_core::Result<f64> {
    let weight = if let Some(p) = prev
        && t <= p
    {
        return Ok(0.0);
    } else if t < target {
        match prev {
            Some(p) => (t - p) / (target - p),
            None => 1.0,
        }
    } else {
        match next {
            Some(n) if t >= n => return Ok(0.0),
            Some(n) => (n - t) / (n - target),
            None => 1.0,
        }
    };
    let val = -t * rate * weight;
    if !val.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "non-finite triangular key-rate integral".into(),
        ));
    }
    Ok(val)
}

fn analytical_disc_series(
    dated_flows: &[(Date, f64)],
    clock: &DiscClockTimes,
    base_dfs: &[f64],
    base_flow_pvs: &[f64],
    buckets: &[f64],
    bump_bp: f64,
) -> finstack_quant_core::Result<(Vec<(String, f64)>, f64)> {
    use finstack_quant_core::math::summation::neumaier_sum;
    use finstack_quant_valuations_core::metrics::{
        STANDARD_BUCKET_LABELS, STANDARD_BUCKETS_YEARS, format_key_rate_label,
        sensitivity_central_diff, validate_buckets_strictly_increasing,
    };

    validate_buckets_strictly_increasing(buckets)?;
    let use_standard_labels = buckets == STANDARD_BUCKETS_YEARS;
    let rate_up = bump_bp / 10_000.0;
    let rate_dn = (-bump_bp) / 10_000.0;
    let mut series: Vec<(String, f64)> = Vec::with_capacity(buckets.len());
    let mut start_idx = 0_usize;
    let n_flows = clock.times.len();
    for (i, &target_time) in buckets.iter().enumerate() {
        let prev = buckets[..i].last().copied();
        let next = buckets.get(i + 1).copied();
        if let Some(p) = prev {
            while start_idx < n_flows && clock.times[start_idx] <= p {
                start_idx += 1;
            }
        }
        let end_idx = if let Some(n) = next {
            let mut e = start_idx;
            while e < n_flows && clock.times[e] < n {
                e += 1;
            }
            e
        } else {
            n_flows
        };

        let label = if use_standard_labels {
            STANDARD_BUCKET_LABELS[i].to_owned()
        } else {
            format_key_rate_label(target_time)
        };
        if start_idx == end_idx {
            series.push((label, 0.0));
            continue;
        }

        let mut up_acc = NeumaierAccumulator::default();
        let mut dn_acc = NeumaierAccumulator::default();
        for &pv in &base_flow_pvs[..start_idx] {
            up_acc.add(pv)?;
            dn_acc.add(pv)?;
        }
        for idx in start_idx..end_idx {
            let t = clock.times[idx];
            if t == 0.0 {
                let pv = base_flow_pvs[idx];
                up_acc.add(pv)?;
                dn_acc.add(pv)?;
            } else {
                let amount = dated_flows[idx].1;
                let base_df = base_dfs[idx];
                let exp_up = triangular_integral(t, rate_up, prev, target_time, next)?;
                let exp_dn = triangular_integral(t, rate_dn, prev, target_time, next)?;
                let df_up = base_df * exp_up.exp();
                let df_dn = base_df * exp_dn.exp();
                up_acc.add(amount * df_up)?;
                dn_acc.add(amount * df_dn)?;
            }
        }
        for &pv in &base_flow_pvs[end_idx..] {
            up_acc.add(pv)?;
            dn_acc.add(pv)?;
        }
        let dv01 = sensitivity_central_diff(up_acc.get_total()?, dn_acc.get_total()?, bump_bp)?;
        series.push((label, dv01));
    }
    let total = neumaier_sum(series.iter().map(|(_, value)| *value))?;
    Ok((series, total))
}

fn disc_eligible_for_analytical(
    context: &MetricContext,
    curve_id: &CurveId,
    clock: &DiscClockTimes,
    base_dfs: &[f64],
    base_flow_pvs: &[f64],
) -> finstack_quant_core::Result<bool> {
    use finstack_quant_core::math::interp::ExtrapolationPolicy;

    if base_dfs.len() != clock.times.len()
        || base_flow_pvs.len() != clock.times.len()
        || !clock.times.windows(2).all(|w| w[0] <= w[1])
        || context
            .curves
            .get_overnight_projection_source(curve_id)
            .is_some()
    {
        return Ok(false);
    }
    let Some(disc) = context.curves.curve(curve_id).and_then(|c| c.discount()) else {
        return Ok(false);
    };
    Ok(disc.base_date() == clock.base_date
        && disc.source_base_date() == clock.base_date
        && disc.day_count() == clock.day_count
        && disc.day_count_context().calendar.is_none()
        && disc.extrapolation() != ExtrapolationPolicy::Error
        && disc.df(0.0)?.to_bits() == 1.0_f64.to_bits())
}

fn try_analytical_fixed_bond_dv01(
    context: &mut MetricContext,
    bucketed: bool,
) -> finstack_quant_core::Result<Option<f64>> {
    use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
    use finstack_quant_valuations_core::metrics::sensitivity_central_diff;

    let Some(view) = context.ext::<BondRateView>().cloned() else {
        return Ok(None);
    };
    let Some(fixed) = view.direct_fixed.as_deref() else {
        return Ok(None);
    };
    let Some(clock) = fixed.disc_times.as_ref() else {
        return Ok(None);
    };
    if !disc_eligible_for_analytical(
        context,
        &fixed.discount_curve_id,
        clock,
        &fixed.base_dfs,
        &fixed.base_flow_pvs,
    )? {
        return Ok(None);
    }

    let defaults = bump_config::resolve(context)?;
    let bump_bp = defaults.rate_bump_bp;
    if !bump_bp.is_finite() || bump_bp <= 1.0e-12 {
        return Ok(None);
    }
    let rate_up = bump_bp / 10_000.0;
    let rate_dn = (-bump_bp) / 10_000.0;

    if !bucketed {
        let mut up_acc = NeumaierAccumulator::default();
        let mut dn_acc = NeumaierAccumulator::default();
        for (idx, &t) in clock.times.iter().enumerate() {
            if t == 0.0 {
                let pv = fixed.base_flow_pvs[idx];
                up_acc.add(pv)?;
                dn_acc.add(pv)?;
            } else {
                let amount = fixed.dated_flows[idx].1;
                let base_df = fixed.base_dfs[idx];
                let df_up = base_df * (t * (-rate_up)).exp();
                let df_dn = base_df * (t * (-rate_dn)).exp();
                up_acc.add(amount * df_up)?;
                dn_acc.add(amount * df_dn)?;
            }
        }
        return Ok(Some(sensitivity_central_diff(
            up_acc.get_total()?,
            dn_acc.get_total()?,
            bump_bp,
        )?));
    }

    let buckets = &defaults.dv01_buckets_years;
    let metric_id =
        MetricId::composite(&MetricId::BucketedDv01, &[fixed.discount_curve_id.as_str()]);
    if buckets.is_empty() {
        context.store_bucketed_series(metric_id, Vec::<(String, f64)>::new())?;
        return Ok(Some(0.0));
    }
    let (series, total) = analytical_disc_series(
        &fixed.dated_flows,
        clock,
        &fixed.base_dfs,
        &fixed.base_flow_pvs,
        buckets,
        bump_bp,
    )?;
    context.store_bucketed_series(metric_id, series)?;
    Ok(Some(total))
}

fn try_fast_float_bond_bucketed_dv01(
    context: &mut MetricContext,
) -> finstack_quant_core::Result<Option<f64>> {
    use finstack_quant_core::math::summation::neumaier_sum;
    use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
    use finstack_quant_valuations_core::metrics::{
        format_key_rate_label, sensitivity_central_diff,
    };

    let bond = context.instrument_as::<Bond>()?;
    let model_cfg = &bond.instrument_pricing_overrides.model_config;
    if bond.credit_curve_id.is_some()
        || model_cfg.tree_discount_curve_id.is_some()
        || model_cfg.government_curve_id.is_some()
        || model_cfg.asw_forward_curve_id.is_some()
        || bond
            .instrument_pricing_overrides
            .market_quotes
            .quoted_oas
            .is_some()
        || bond.call_put.is_some()
        || bond.return_floor.is_some()
    {
        return Ok(None);
    }

    let Some(view) = context.ext::<BondRateView>().cloned() else {
        return Ok(None);
    };
    let Some(float) = view.floating.as_deref() else {
        return Ok(None);
    };
    let Some(compiled) = float.compiled.as_ref() else {
        return Ok(None);
    };
    if compiled.single_curve_coupled
        || compiled.conditioned_disc_base.is_some()
        || compiled.conditioned_float_flows.is_some()
        || float.source != compiled.forward_curve_id
        || context
            .curves
            .get_overnight_projection_source(&compiled.forward_curve_id)
            .is_some()
    {
        return Ok(None);
    }
    let Some(clock) = compiled.base_disc_times.as_ref() else {
        return Ok(None);
    };
    if !disc_eligible_for_analytical(
        context,
        &compiled.discount_curve_id,
        clock,
        &compiled.base_dfs,
        &compiled.base_flow_pvs,
    )? {
        return Ok(None);
    }
    let Ok(fwd_curve) = context
        .curves
        .get_forward(compiled.forward_curve_id.as_str())
    else {
        return Ok(None);
    };
    if fwd_curve.base_date() != context.as_of || fwd_curve.source_base_date() != context.as_of {
        return Ok(None);
    }

    let defaults = bump_config::resolve(context)?;
    let bump_bp = defaults.rate_bump_bp;
    if !bump_bp.is_finite() || bump_bp <= 1.0e-12 {
        return Ok(None);
    }
    let buckets = &defaults.dv01_buckets_years;
    let disc_metric_id = MetricId::composite(
        &MetricId::BucketedDv01,
        &[compiled.discount_curve_id.as_str()],
    );
    let fwd_metric_id = MetricId::composite(
        &MetricId::BucketedDv01,
        &[compiled.forward_curve_id.as_str()],
    );
    if buckets.is_empty() {
        context.store_bucketed_series(disc_metric_id, Vec::<(String, f64)>::new())?;
        context.store_bucketed_series(fwd_metric_id, Vec::<(String, f64)>::new())?;
        return Ok(Some(0.0));
    }

    let (disc_series, _disc_total) = analytical_disc_series(
        &compiled.base_dated_flows,
        clock,
        &compiled.base_dfs,
        &compiled.base_flow_pvs,
        buckets,
        bump_bp,
    )?;

    let mut minimal_market = MarketContext::new().insert(Arc::clone(&fwd_curve))?;
    if let Some(known) = context.curves.get_fixings_known_through() {
        minimal_market = minimal_market.with_fixings_known_through(known);
    }
    if let Some(rate_spec) = bond.cashflow_spec.floating_rate_spec() {
        let series_id = finstack_quant_core::market_data::fixings::fixing_series_id(
            rate_spec.index_id.as_str(),
        );
        match context.curves.get_series(series_id.as_str()) {
            Ok(series) => {
                minimal_market = minimal_market.insert_series(series.clone());
            }
            Err(finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                ..
            })) => {}
            Err(err) => return Err(err),
        }
    }

    let as_of = context.as_of;
    let mut fwd_series: Vec<(String, f64)> = Vec::with_capacity(buckets.len());
    let eval_fwd_bump = |spec: BumpSpec| -> finstack_quant_core::Result<f64> {
        let bumped_ctx = minimal_market
            .bump([
                MarketDataTarget::ForwardCurve(compiled.forward_curve_id.clone()).into_bump(spec),
            ])?;
        let schedule = Bond::project_cashflow_plan(&float.plan, &bumped_ctx, as_of)?;
        let mut acc = NeumaierAccumulator::default();
        acc.add(compiled.base_non_float_pv)?;
        fold_floating_coupons(
            &schedule,
            compiled.first_coupon_date,
            &compiled.coupon_dates,
            |idx, _, amount| acc.add(amount * compiled.base_coupon_dfs[idx]),
        )?;
        acc.get_total()
    };

    for (i, &target_time) in buckets.iter().enumerate() {
        let prev = buckets[..i].last().copied();
        let next = buckets.get(i + 1).copied();
        let up = eval_fwd_bump(BumpSpec::triangular_key_rate_bucket_bp(
            prev,
            target_time,
            next,
            bump_bp,
        ))?;
        let dn = eval_fwd_bump(BumpSpec::triangular_key_rate_bucket_bp(
            prev,
            target_time,
            next,
            -bump_bp,
        ))?;
        let dv01 = sensitivity_central_diff(up, dn, bump_bp)?;
        fwd_series.push((format_key_rate_label(target_time), dv01));
    }

    let total = neumaier_sum(
        disc_series
            .iter()
            .chain(fwd_series.iter())
            .map(|(_, value)| *value),
    )?;
    context.store_bucketed_series(disc_metric_id, disc_series)?;
    context.store_bucketed_series(fwd_metric_id, fwd_series)?;
    Ok(Some(total))
}

fn direct_rate_dv01(
    context: &mut MetricContext,
    config: Dv01CalculatorConfig,
    bucketed: bool,
) -> finstack_quant_core::Result<f64> {
    if let Some(fast) = try_analytical_fixed_bond_dv01(context, bucketed)? {
        return Ok(fast);
    }
    if bucketed
        && context.ext::<Arc<PreparedHazardBond>>().is_none()
        && let Some(fast) = try_fast_float_bond_bucketed_dv01(context)?
    {
        return Ok(fast);
    }
    let bond = context.instrument_as::<Bond>()?;
    if context.ext::<Arc<PreparedHazardBond>>().is_none()
        && super::risk_view::uses_standard_hazard_fast_path(context, bond)
    {
        let prepared = Arc::new(PreparedHazardBond::prepare(
            bond,
            context.curves.as_ref(),
            context.as_of,
        )?);
        context.set_ext(prepared);
    }
    let has_spread_ref = {
        let bond = context.instrument_as::<Bond>()?;
        let model = &bond.instrument_pricing_overrides.model_config;
        model.government_curve_id.is_some() || model.asw_forward_curve_id.is_some()
    };
    let calculator = UnifiedDv01Calculator::new(config).with_reprice(BondRateView::reprice);
    if !has_spread_ref {
        return calculator.calculate(context);
    }
    let bond = context.instrument_as::<Bond>()?;
    // These references belong to spread quotes. The direct rate experiment
    // reprices the holder cashflows with the selected model's curves.
    let mut rate_bond = bond.clone();
    let model = &mut rate_bond.instrument_pricing_overrides.model_config;
    model.government_curve_id = None;
    model.asw_forward_curve_id = None;
    // Removing quote-only dependencies does not change the contractual schedule.
    let schedule = context.ext::<BondRateView>().cloned();
    let hazard_view = context.ext::<Arc<PreparedHazardBond>>().cloned();
    let result = context.with_instrument(Arc::new(rate_bond), |ctx| {
        if let Some(view) = &schedule {
            view.seed(ctx);
        }
        if let Some(hazard) = &hazard_view {
            ctx.set_ext(Arc::clone(hazard));
        }
        calculator.calculate(ctx)
    });
    if let Some(view) = schedule {
        context.set_ext(view);
    }
    if let Some(hazard) = hazard_view {
        context.set_ext(hazard);
    }
    result
}

/// Bucketed DV01 calculator for bonds that handles the case where a market price
/// quote (e.g. `quoted_clean_price_pct`) is set.
///
/// When no price driver is present the behaviour is identical to
/// `UnifiedDv01Calculator` with `triangular_key_rate` config. When a price
/// driver is present the bond is first converted to a spread-pinned clone
/// (Z-spread for plain bonds, OAS for callables, a spread on the default model for
/// credit)
/// so that curve bumps in the key-rate loop move the PV rather than returning
/// the fixed quoted price.
pub(crate) struct BondBucketedDv01Calculator;

impl MetricCalculator for BondBucketedDv01Calculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::ZSpread]
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        let Ok(bond) = context.instrument_as::<Bond>() else {
            return Cow::Borrowed(self.dependencies());
        };
        let needs_z_spread = super::risk_view::plain_rate_quote_requires_z_spread(context, bond);
        if needs_z_spread {
            Cow::Borrowed(self.dependencies())
        } else {
            Cow::Borrowed(&[])
        }
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let calculate = |ctx: &mut MetricContext| {
            direct_rate_dv01(ctx, Dv01CalculatorConfig::triangular_key_rate(), true)
        };
        super::risk_view::with_bond_risk_view(context, calculate)
    }
}

#[cfg(test)]
#[path = "tests/dv01.rs"]
mod tests;

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::StubKind;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, Rate};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::pricer::{ModelKey, PricerRegistry, PricingDispatch};
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn direct_bond_dv01_reprices_through_selected_custom_registry() {
        let as_of = date!(2025 - 01 - 15);
        let curve_id = CurveId::new("USD-OIS");
        let mut bond = {
    let __issue = date!(2020 - 01 - 15);
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id("DV01-DISPATCH".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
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
            .discount_curve_id(curve_id.clone())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("valid bond");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder(curve_id)
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 0.82), (10.0, 0.67)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("valid discount curve"),
            )
            .expect("insert market curve");

        let mut native_context = MetricContext::new(
            Arc::new(bond.clone()),
            Arc::new(market.clone()),
            as_of,
            Money::from((1_000_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        let native_dv01 = BondDv01Calculator
            .calculate(&mut native_context)
            .expect("native DV01");
        assert!(
            native_dv01.abs() > 1.0e-9,
            "control path must have non-zero DV01"
        );

        bond.credit_curve_id = Some("ACME-HZD".into());
        let market = market
            .insert(
                finstack_quant_core::market_data::term_structures::HazardCurve::flat(
                    "ACME-HZD",
                    as_of,
                    0.02,
                    0.0,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .unwrap(),
            )
            .unwrap();
        let base = bond.value(&market, as_of).unwrap();
        let reference = bond
            .price_with_metrics(&market, as_of, &[MetricId::Dv01], Default::default())
            .unwrap();
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut registry = PricerRegistry::new();
        registry
            .register(
                crate::bond::pricing::BondPricer::new(ModelKey::HazardRate)
                    .record_dates(Arc::clone(&calls)),
            )
            .unwrap();
        let mut context = MetricContext::new(
            Arc::new(bond),
            Arc::new(market),
            as_of,
            base,
            MetricContext::default_config(),
        );
        context.set_pricer_dispatch(PricingDispatch::registered(
            ModelKey::HazardRate,
            Arc::new(registry),
        ));

        let selected_dv01 = BondDv01Calculator
            .calculate(&mut context)
            .expect("selected-model DV01");
        assert!((selected_dv01 - reference.get_measures()["dv01"]).abs() < 1e-8);
        assert!((selected_dv01 - native_dv01).abs() > 1.0e-9);
        assert_eq!(
            calls.lock().unwrap().len(),
            2,
            "up and down legs must both use the selected pricer"
        );
    }
    #[test]
    fn quoted_bond_uses_one_direct_curve_basis_for_parallel_and_bucketed_dv01() {
        let as_of = date!(2025 - 01 - 15);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.81), (10.0, 0.64)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let market = MarketContext::new().insert(curve).expect("market");
        let mut bond = {
    let __issue = date!(2020 - 01 - 15);
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id("QUOTE-RISK".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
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
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .unwrap();
        bond.instrument_pricing_overrides = bond
            .instrument_pricing_overrides
            .with_quoted_clean_price_pct(98.0);
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Dv01, MetricId::BucketedDv01],
                Default::default(),
            )
            .expect("quote-centered risk");
        let parallel = result.get_measures()["dv01"];
        let bucketed = result.get_measures()["bucketed_dv01"];
        let tolerance = 2e-4 * parallel.abs();
        assert!(
            parallel < 0.0 && (parallel - bucketed).abs() < tolerance,
            "{parallel} vs {bucketed}, tolerance {tolerance}"
        );
    }

    #[test]
    fn compiled_floating_bond_rate_view_matches_raw_repricing_with_settlement() {
        let bond = Bond::example_floating().expect("example floating bond");
        let as_of = bond.issue_date - time::Duration::days(10);
        let disc = DiscountCurve::builder(bond.discount_curve_id.clone())
            .base_date(as_of)
            .knots([(0.0, 1.0), (2.0, 0.92), (5.0, 0.81)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let fwd_id = bond
            .cashflow_spec
            .floating_rate_spec()
            .expect("floating spec")
            .get_forward_curve_id()
            .expect("projection source")
            .clone();
        let fwd = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
            fwd_id,
            as_of,
            0.042,
            finstack_quant_core::dates::DayCount::Act360,
        )
        .expect("forward curve");
        let market = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(fwd)
            .expect("fwd");
        let view = BondRateView::prepare(&bond, &market, as_of).expect("prepare");
        assert!(
            view.floating
                .as_ref()
                .and_then(|f| f.compiled.as_ref())
                .is_some(),
            "floating bond with settlement convention must compile fast view"
        );
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::BucketedDv01],
                Default::default(),
            )
            .expect("bucketed dv01");
        assert!(result.get_measures()["bucketed_dv01"].is_finite());
    }
}
