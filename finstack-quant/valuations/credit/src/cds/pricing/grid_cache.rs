//! Contract-local discount windows for the last hazard knot topology.
use super::conventions::{
    date_from_hazard_time, discount_knot_dates, haz_t,
    isda_standard_model_boundaries_from_disc_haz_times, settlement_date,
};
use super::engine::{CouponPeriod, DiscountWindow, IsdaGrid, act360_inclusive_year_fraction};
use crate::cds::CreditDefaultSwap;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, HolidayCalendar};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::ZERO_TOLERANCE;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, FxHashMap, Result};
use std::sync::{Arc, Mutex};

const MAX_INLINE_U64: usize = 32;
const PROTECTION_LEG_SUB_STEPS_PER_YEAR: f64 = 25.0;

#[inline]
fn aod_window_index(len: usize) -> Result<u32> {
    u32::try_from(len)
        .map_err(|_| Error::Validation(format!("CDS AoD window count {len} exceeds u32::MAX")))
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct SmallU64List {
    len: usize,
    inline: [u64; MAX_INLINE_U64],
    overflow: Option<Box<[u64]>>,
}

impl SmallU64List {
    pub(super) fn from_iter(iter: impl ExactSizeIterator<Item = u64>) -> Self {
        let len = iter.len();
        let mut inline = [0_u64; MAX_INLINE_U64];
        if len <= MAX_INLINE_U64 {
            for (slot, val) in inline.iter_mut().zip(iter) {
                *slot = val;
            }
            Self {
                len,
                inline,
                overflow: None,
            }
        } else {
            let overflow: Vec<u64> = iter.collect();
            Self {
                len,
                inline,
                overflow: Some(overflow.into_boxed_slice()),
            }
        }
    }

    pub(super) fn as_slice(&self) -> &[u64] {
        match &self.overflow {
            Some(buf) => buf.as_ref(),
            None => &self.inline[..self.len],
        }
    }
}

pub(super) struct PreparedScheduleData {
    pub(super) periods: Arc<Vec<(CouponPeriod, f64, f64)>>,
    pub(super) disc_knot_dates: Arc<Vec<Date>>,
    pub(super) clean_accrual_fraction: f64,
}

pub(super) fn build_schedule_data(
    cds: &CreditDefaultSwap,
    disc: &Arc<dyn Discounting>,
    as_of: Date,
) -> Result<PreparedScheduleData> {
    let periods_raw = super::metrics::coupon_periods(cds)?;
    let clean_accrual_fraction = if cds.uses_clean_price() {
        super::metrics::clean_quote_accrual_fraction_from_periods(cds, as_of, &periods_raw)?
    } else {
        0.0
    };
    let mut periods = Vec::with_capacity(periods_raw.len());
    for period in periods_raw {
        if !crate::cds::cash_is_eligible(
            period.payment_date,
            as_of,
            cds.include_valuation_date_cashflows,
        ) {
            continue;
        }
        let accrual = super::metrics::coupon_accrual(cds, &period)?;
        let df = disc.as_ref().df_between_dates(as_of, period.payment_date)?;
        periods.push((period, accrual, df));
    }
    let disc_knot_dates = discount_knot_dates(disc.as_ref())?;
    Ok(PreparedScheduleData {
        periods: Arc::new(periods),
        disc_knot_dates: Arc::new(disc_knot_dates),
        clean_accrual_fraction,
    })
}

#[derive(Default)]
pub(super) struct IsdaWindowCache {
    last: Mutex<Option<CachedTopology>>,
    #[cfg(test)]
    builds: std::sync::atomic::AtomicUsize,
}

pub(super) type PrefixCheckpoints = Arc<Vec<CachedPrefixEval>>;

struct CachedTopology {
    base_date: Date,
    day_count: DayCount,
    knot_times: SmallU64List,
    grids: FxHashMap<(u64, u64), Arc<PreparedIsdaGrid>>,
    prepared_topology: Option<Arc<PreparedCdsTopology>>,
    prefix_checkpoints: Option<PrefixCheckpoints>,
}

pub(super) struct CachedPrefixEval {
    pub(super) prefix_rates: SmallU64List,
    pub(super) sp_asof_bits: u64,
    pub(super) prot_window_start: usize,
    pub(super) prot_integral: NeumaierAccumulator,
    pub(super) prot_sp_start: f64,
    pub(super) period_start: usize,
    pub(super) premium_pv: NeumaierAccumulator,
}

impl CachedTopology {
    fn matches(&self, curve: &HazardCurve) -> bool {
        self.base_date == curve.base_date()
            && self.day_count == curve.day_count()
            && self.knot_times.as_slice().len() == curve.len()
            && self
                .knot_times
                .as_slice()
                .iter()
                .zip(curve.knots())
                .all(|(&saved, &t)| saved == t.to_bits())
    }
}

pub(super) enum GridDiscounts {
    AllOk(Vec<DiscountWindow>),
    Mixed(Vec<Result<DiscountWindow>>),
}

impl GridDiscounts {
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        match self {
            Self::AllOk(v) => v.len(),
            Self::Mixed(v) => v.len(),
        }
    }
}

pub(super) struct PreparedIsdaGrid {
    pub(super) boundaries: Vec<f64>,
    // Preserve lazy error observation: a discount failure matters only when
    // this window carries positive default probability in the current trial.
    pub(super) discounts: GridDiscounts,
}

pub(super) struct PreparedAodPeriod {
    pub(super) t_accrual_start: f64,
    pub(super) t_end: f64,
    pub(super) tau_per_haz: f64,
    pub(super) accrual_bias: f64,
    pub(super) accrual_period_length_haz: f64,
    pub(super) tau_remaining: f64,
    pub(super) grid: Arc<PreparedIsdaGrid>,
}

#[derive(Clone, Copy)]
pub(super) struct FlatWindow {
    pub(super) t1: f64,
    pub(super) t2: f64,
    pub(super) dt: f64,
    pub(super) df1: f64,
    pub(super) interest_rate: f64,
    pub(super) df_ratio: f64,
    pub(super) has_pos_dfs: bool,
}

#[derive(Clone, Copy)]
pub(super) struct FlatPeriodEntry {
    pub(super) accrual: f64,
    pub(super) df: f64,
    pub(super) end_t: f64,
    pub(super) settled_or_before_asof: bool,
    pub(super) has_aod: bool,
    pub(super) aod_win_start: u32,
    pub(super) aod_win_end: u32,
    pub(super) t_accrual_start: f64,
    pub(super) tau_per_haz: f64,
    pub(super) accrual_bias: f64,
    pub(super) accrual_period_length_haz: f64,
    pub(super) tau_remaining: f64,
}

pub(super) struct PreparedCdsTopology {
    pub(super) t_asof: f64,
    pub(super) max_t: f64,
    pub(super) prot_grid: Option<Arc<PreparedIsdaGrid>>,
    pub(super) prot_windows_ok: Option<Vec<FlatWindow>>,
    pub(super) period_end_t: Vec<f64>,
    pub(super) period_aod: Vec<Option<PreparedAodPeriod>>,
    pub(super) flat_periods: Vec<FlatPeriodEntry>,
    pub(super) flat_aod_windows: Vec<FlatWindow>,
    pub(super) all_aod_ok: bool,
    #[cfg(test)]
    pub(super) unique_grid_windows: usize,
}

pub(super) struct TopologySpec<'a> {
    pub(super) cds: &'a CreditDefaultSwap,
    pub(super) disc: &'a Arc<dyn Discounting>,
    pub(super) disc_knot_dates: &'a [Date],
    pub(super) calendar: Option<&'static dyn HolidayCalendar>,
    pub(super) as_of: Date,
    pub(super) periods: &'a Arc<Vec<(CouponPeriod, f64, f64)>>,
}

#[inline]
fn cached_boundary_df(
    t: f64,
    surv: &HazardCurve,
    disc: &dyn Discounting,
    as_of: Date,
    settlement_delay: u16,
    calendar: Option<&dyn HolidayCalendar>,
    df_by_settle: &mut FxHashMap<Date, Result<f64>>,
) -> Result<f64> {
    let settle = settlement_date(date_from_hazard_time(surv, t)?, settlement_delay, calendar)?;
    if let Some(existing) = df_by_settle.get(&settle) {
        return existing.clone();
    }
    let res = disc.df_between_dates(as_of, settle);
    df_by_settle.insert(settle, res.clone());
    res
}

fn build_discounts_per_boundary(
    boundaries: &[f64],
    surv: &HazardCurve,
    disc: &dyn Discounting,
    as_of: Date,
    settlement_delay: u16,
    calendar: Option<&dyn HolidayCalendar>,
    df_by_settle: Option<&mut FxHashMap<Date, Result<f64>>>,
) -> GridDiscounts {
    let mut dfs: Vec<Result<f64>> = Vec::with_capacity(boundaries.len());
    let mut all_ok = true;
    match df_by_settle {
        Some(cache) => {
            for &t in boundaries {
                let df_res =
                    cached_boundary_df(t, surv, disc, as_of, settlement_delay, calendar, cache);
                if df_res.is_err() {
                    all_ok = false;
                }
                dfs.push(df_res);
            }
        }
        None => {
            for &t in boundaries {
                let df_res = (|| {
                    let settle = settlement_date(
                        date_from_hazard_time(surv, t)?,
                        settlement_delay,
                        calendar,
                    )?;
                    disc.df_between_dates(as_of, settle)
                })();
                if df_res.is_err() {
                    all_ok = false;
                }
                dfs.push(df_res);
            }
        }
    }

    let n_windows = boundaries.len().saturating_sub(1);
    if all_ok {
        let mut ok_windows = Vec::with_capacity(n_windows);
        for (idx, w) in boundaries.windows(2).enumerate() {
            let dt = w[1] - w[0];
            if let (Ok(df1), Ok(df2)) = (&dfs[idx], &dfs[idx + 1]) {
                let (df1, df2) = (*df1, *df2);
                let (interest_rate, df_ratio, has_pos_dfs) = if df1 > 0.0 && df2 > 0.0 {
                    let ratio = df2 / df1;
                    (-ratio.ln() / dt, ratio, true)
                } else {
                    (0.0, 1.0, false)
                };
                ok_windows.push(DiscountWindow {
                    df1,
                    interest_rate,
                    df_ratio,
                    has_pos_dfs,
                });
            }
        }
        return GridDiscounts::AllOk(ok_windows);
    }

    let mut discounts = Vec::with_capacity(n_windows);
    for (idx, w) in boundaries.windows(2).enumerate() {
        let dt = w[1] - w[0];
        let win_res = (|| {
            let df1 = *dfs[idx].as_ref().map_err(Clone::clone)?;
            let df2 = *dfs[idx + 1].as_ref().map_err(Clone::clone)?;
            let (interest_rate, df_ratio, has_pos_dfs) = if df1 > 0.0 && df2 > 0.0 {
                let ratio = df2 / df1;
                (-ratio.ln() / dt, ratio, true)
            } else {
                (0.0, 1.0, false)
            };
            Ok(DiscountWindow {
                df1,
                interest_rate,
                df_ratio,
                has_pos_dfs,
            })
        })();
        discounts.push(win_res);
    }
    GridDiscounts::Mixed(discounts)
}

fn fill_period_boundaries(
    t_start: f64,
    t_end: f64,
    surv_knots: &[f64],
    disc_haz_times: &[f64],
    boundaries: &mut Vec<f64>,
) -> Result<()> {
    boundaries.clear();
    boundaries.push(t_start);
    boundaries.push(t_end);

    let k_lo = surv_knots.partition_point(|&k| k <= t_start);
    let k_hi = surv_knots.partition_point(|&k| k < t_end);
    boundaries.extend_from_slice(&surv_knots[k_lo..k_hi]);

    for &hazard_time in disc_haz_times {
        if hazard_time > t_start && hazard_time < t_end {
            boundaries.push(hazard_time);
        }
    }

    let dt = 1.0 / PROTECTION_LEG_SUB_STEPS_PER_YEAR;
    let n_steps = ((t_end - t_start) * PROTECTION_LEG_SUB_STEPS_PER_YEAR).ceil() as usize;
    if n_steps > 0 {
        for i in 1..n_steps {
            let t = t_start + (i as f64) * dt;
            if t > t_start && t < t_end {
                boundaries.push(t);
            }
        }
    }

    if !boundaries.iter().all(|t| t.is_finite()) {
        return Err(finstack_quant_core::Error::Validation(
            "CDS integration boundaries must be finite".into(),
        ));
    }
    boundaries.sort_by(f64::total_cmp);
    boundaries.dedup_by(|a, b| (*a - *b).abs() <= ZERO_TOLERANCE);
    Ok(())
}

impl IsdaWindowCache {
    pub(super) fn get(&self, grid: &IsdaGrid<'_>) -> Result<Arc<PreparedIsdaGrid>> {
        let mut cached = match self.last.lock() {
            Ok(lock) => lock,
            Err(poisoned) => poisoned.into_inner(),
        };
        if cached.as_ref().is_some_and(|last| !last.matches(grid.surv)) {
            *cached = None;
        }
        let last = cached.get_or_insert_with(|| CachedTopology {
            base_date: grid.surv.base_date(),
            day_count: grid.surv.day_count(),
            knot_times: SmallU64List::from_iter(grid.surv.knots().iter().map(|t| t.to_bits())),
            grids: FxHashMap::default(),
            prepared_topology: None,
            prefix_checkpoints: None,
        });
        let key = (grid.t_start.to_bits(), grid.t_end.to_bits());
        if let Some(prepared) = last.grids.get(&key) {
            return Ok(Arc::clone(prepared));
        }
        let boundaries = super::conventions::isda_standard_model_boundaries(
            grid.t_start,
            grid.t_end,
            grid.surv,
            grid.disc,
        )?;
        let discounts = build_discounts_per_boundary(
            &boundaries,
            grid.surv,
            grid.disc,
            grid.as_of,
            grid.settlement_delay,
            grid.calendar,
            None,
        );
        #[cfg(test)]
        self.builds
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let prepared = Arc::new(PreparedIsdaGrid {
            boundaries,
            discounts,
        });
        last.grids.insert(key, Arc::clone(&prepared));
        Ok(prepared)
    }

    pub(super) fn get_topology_and_prefix(
        &self,
        spec: TopologySpec<'_>,
        surv: &HazardCurve,
    ) -> Result<(Arc<PreparedCdsTopology>, Option<PrefixCheckpoints>)> {
        {
            let cached = match self.last.lock() {
                Ok(lock) => lock,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some(last) = cached.as_ref()
                && last.matches(surv)
                && let Some(topo) = &last.prepared_topology
            {
                return Ok((Arc::clone(topo), last.prefix_checkpoints.clone()));
            }
        }

        let surv_base = surv.base_date();
        let surv_dc = surv.day_count();
        let surv_ctx = surv.day_count_context();
        let surv_knots = surv.knots();
        let mut disc_haz_times = Vec::with_capacity(spec.disc_knot_dates.len());
        for &knot_date in spec.disc_knot_dates {
            disc_haz_times.push(surv_dc.signed_year_fraction(surv_base, knot_date, surv_ctx)?);
        }

        let t_asof = if spec.as_of == surv_base {
            0.0
        } else {
            haz_t(surv, spec.as_of)?
        };
        let mut df_by_settle: FxHashMap<Date, Result<f64>> =
            FxHashMap::with_capacity_and_hasher(256, Default::default());

        #[cfg(test)]
        let mut built_count = 0_usize;
        #[cfg(test)]
        let mut seen_grids: FxHashMap<(u64, u64), usize> = FxHashMap::default();
        let mut prot_grid_key: Option<(u64, u64)> = None;

        let protection_start = spec
            .cds
            .valuation_convention
            .protection_leg_start(spec.as_of, spec.cds.protection_start());
        let protection_end = spec.cds.premium_leg.end;
        let prot_grid = if protection_end > spec.as_of && protection_start < protection_end {
            let t_start = haz_t(surv, protection_start)?;
            let t_end = haz_t(surv, protection_end)?;
            let boundaries = isda_standard_model_boundaries_from_disc_haz_times(
                t_start,
                t_end,
                surv,
                &disc_haz_times,
            )?;
            let discounts = build_discounts_per_boundary(
                &boundaries,
                surv,
                spec.disc.as_ref(),
                spec.as_of,
                spec.cds.protection_leg.settlement_delay,
                spec.calendar,
                Some(&mut df_by_settle),
            );
            let g = Arc::new(PreparedIsdaGrid {
                boundaries,
                discounts,
            });
            prot_grid_key = Some((t_start.to_bits(), t_end.to_bits()));
            #[cfg(test)]
            {
                built_count += 1;
                seen_grids.insert((t_start.to_bits(), t_end.to_bits()), g.discounts.len());
            }
            Some(g)
        } else {
            None
        };

        let mut bias_days = 0.0;
        if spec.cds.premium_leg.day_count == DayCount::Act360 {
            if spec.cds.valuation_convention.act360_includes_last_day() {
                bias_days += 0.5;
            }
            if spec.cds.valuation_convention.aod_half_day_bias() {
                bias_days += 0.5;
            }
        }
        let accrual_bias = bias_days / 360.0;

        let need_fallback_grids = t_asof != 0.0;
        let mut period_end_t = if need_fallback_grids {
            Vec::with_capacity(spec.periods.len())
        } else {
            Vec::new()
        };
        let mut period_aod: Vec<Option<PreparedAodPeriod>> = if need_fallback_grids {
            Vec::with_capacity(spec.periods.len())
        } else {
            Vec::new()
        };
        let mut flat_periods = Vec::with_capacity(spec.periods.len());
        let mut flat_aod_windows = Vec::with_capacity(spec.periods.len() * 8);
        let mut all_aod_ok = true;
        let mut max_t = t_asof;

        let mut boundaries_buf: Vec<f64> = Vec::with_capacity(32);
        let mut dfs_buf: Vec<Result<f64>> = Vec::with_capacity(32);
        let mut last_haz_date: Option<(Date, f64)> = None;
        let settle_delay = spec.cds.protection_leg.settlement_delay;

        let resolve_haz_t = |date: Date, last: &mut Option<(Date, f64)>| -> Result<f64> {
            if let Some((prev_d, prev_t)) = *last
                && prev_d == date
            {
                return Ok(prev_t);
            }
            let t = if date == surv_base {
                0.0
            } else if date < surv_base {
                -surv_dc.year_fraction(date, surv_base, DayCountContext::default())?
            } else {
                haz_t(surv, date)?
            };
            *last = Some((date, t));
            Ok(t)
        };

        for &(period, accrual, df) in spec.periods.iter() {
            let start_date = period.accrual_start.max(spec.as_of);
            let end_date = period.accrual_end;
            let settled_or_before_asof = end_date <= spec.as_of;
            if end_date <= start_date {
                let end_t = if settled_or_before_asof {
                    t_asof
                } else {
                    resolve_haz_t(end_date, &mut last_haz_date)?
                };
                if need_fallback_grids {
                    period_end_t.push(end_t);
                    period_aod.push(None);
                }
                flat_periods.push(FlatPeriodEntry {
                    accrual,
                    df,
                    end_t,
                    settled_or_before_asof,
                    has_aod: false,
                    aod_win_start: 0,
                    aod_win_end: 0,
                    t_accrual_start: 0.0,
                    tau_per_haz: 0.0,
                    accrual_bias: 0.0,
                    accrual_period_length_haz: 0.0,
                    tau_remaining: 0.0,
                });
                continue;
            }
            let t_accrual_start = resolve_haz_t(period.accrual_start, &mut last_haz_date)?;
            let t_start = if start_date == period.accrual_start {
                t_accrual_start
            } else {
                resolve_haz_t(start_date, &mut last_haz_date)?
            };
            let t_end = resolve_haz_t(end_date, &mut last_haz_date)?;
            if need_fallback_grids {
                period_end_t.push(t_end);
            }
            let tau_remaining = if spec.cds.valuation_convention.act360_includes_last_day()
                && spec.cds.premium_leg.day_count == DayCount::Act360
                && end_date > period.accrual_start
            {
                act360_inclusive_year_fraction(period.accrual_start, end_date)
            } else {
                spec.cds.premium_leg.day_count.year_fraction(
                    period.accrual_start,
                    end_date,
                    DayCountContext::default(),
                )?
            };
            let accrual_period_length_haz = t_end - t_accrual_start;
            if accrual_period_length_haz <= 0.0 || tau_remaining <= 0.0 {
                if need_fallback_grids {
                    period_aod.push(None);
                }
                flat_periods.push(FlatPeriodEntry {
                    accrual,
                    df,
                    end_t: t_end,
                    settled_or_before_asof,
                    has_aod: false,
                    aod_win_start: 0,
                    aod_win_end: 0,
                    t_accrual_start: 0.0,
                    tau_per_haz: 0.0,
                    accrual_bias: 0.0,
                    accrual_period_length_haz: 0.0,
                    tau_remaining: 0.0,
                });
                continue;
            }
            max_t = max_t.max(t_end);
            let tau_per_haz = tau_remaining / accrual_period_length_haz;
            let key = (t_start.to_bits(), t_end.to_bits());

            if !need_fallback_grids
                && prot_grid_key == Some(key)
                && let Some(pg) = &prot_grid
                && let GridDiscounts::AllOk(ok_wins) = &pg.discounts
                && all_aod_ok
            {
                let win_start = aod_window_index(flat_aod_windows.len())?;
                for (w, win) in pg.boundaries.windows(2).zip(ok_wins.iter()) {
                    flat_aod_windows.push(FlatWindow {
                        t1: w[0],
                        t2: w[1],
                        dt: w[1] - w[0],
                        df1: win.df1,
                        interest_rate: win.interest_rate,
                        df_ratio: win.df_ratio,
                        has_pos_dfs: win.has_pos_dfs,
                    });
                }
                let win_end = aod_window_index(flat_aod_windows.len())?;
                flat_periods.push(FlatPeriodEntry {
                    accrual,
                    df,
                    end_t: t_end,
                    settled_or_before_asof,
                    has_aod: true,
                    aod_win_start: win_start,
                    aod_win_end: win_end,
                    t_accrual_start,
                    tau_per_haz,
                    accrual_bias,
                    accrual_period_length_haz,
                    tau_remaining,
                });
                continue;
            }

            fill_period_boundaries(
                t_start,
                t_end,
                surv_knots,
                &disc_haz_times,
                &mut boundaries_buf,
            )?;
            dfs_buf.clear();
            let mut this_all_ok = true;
            for &t in &boundaries_buf {
                let df_res = cached_boundary_df(
                    t,
                    surv,
                    spec.disc.as_ref(),
                    spec.as_of,
                    settle_delay,
                    spec.calendar,
                    &mut df_by_settle,
                );
                if df_res.is_err() {
                    this_all_ok = false;
                }
                dfs_buf.push(df_res);
            }

            #[cfg(test)]
            seen_grids.entry(key).or_insert_with(|| {
                built_count += 1;
                boundaries_buf.len().saturating_sub(1)
            });

            let win_start = aod_window_index(flat_aod_windows.len())?;
            if this_all_ok && all_aod_ok && !need_fallback_grids {
                for (idx, w) in boundaries_buf.windows(2).enumerate() {
                    if let (Ok(df1), Ok(df2)) = (&dfs_buf[idx], &dfs_buf[idx + 1]) {
                        let dt = w[1] - w[0];
                        let (df1, df2) = (*df1, *df2);
                        let (interest_rate, df_ratio, has_pos_dfs) = if df1 > 0.0 && df2 > 0.0 {
                            let ratio = df2 / df1;
                            (-ratio.ln() / dt, ratio, true)
                        } else {
                            (0.0, 1.0, false)
                        };
                        flat_aod_windows.push(FlatWindow {
                            t1: w[0],
                            t2: w[1],
                            dt,
                            df1,
                            interest_rate,
                            df_ratio,
                            has_pos_dfs,
                        });
                    }
                }
                let win_end = aod_window_index(flat_aod_windows.len())?;
                flat_periods.push(FlatPeriodEntry {
                    accrual,
                    df,
                    end_t: t_end,
                    settled_or_before_asof,
                    has_aod: true,
                    aod_win_start: win_start,
                    aod_win_end: win_end,
                    t_accrual_start,
                    tau_per_haz,
                    accrual_bias,
                    accrual_period_length_haz,
                    tau_remaining,
                });
                continue;
            }

            // Fallback path: either t_asof != 0.0 or a boundary df returned an error.
            if !this_all_ok {
                if all_aod_ok && period_aod.is_empty() && !flat_periods.is_empty() {
                    // Populate missing prior entries if an error occurred mid-way.
                    period_end_t = flat_periods.iter().map(|fp| fp.end_t).collect();
                    period_aod.resize_with(flat_periods.len(), || None);
                    for (p_idx, fp) in flat_periods.iter().enumerate() {
                        if fp.has_aod {
                            let wins = &flat_aod_windows
                                [fp.aod_win_start as usize..fp.aod_win_end as usize];
                            let mut b = Vec::with_capacity(wins.len() + 1);
                            let mut d = Vec::with_capacity(wins.len());
                            if let Some(first) = wins.first() {
                                b.push(first.t1);
                                for w in wins {
                                    b.push(w.t2);
                                    d.push(DiscountWindow {
                                        df1: w.df1,
                                        interest_rate: w.interest_rate,
                                        df_ratio: w.df_ratio,
                                        has_pos_dfs: w.has_pos_dfs,
                                    });
                                }
                            }
                            period_aod[p_idx] = Some(PreparedAodPeriod {
                                t_accrual_start: fp.t_accrual_start,
                                t_end: fp.end_t,
                                tau_per_haz: fp.tau_per_haz,
                                accrual_bias: fp.accrual_bias,
                                accrual_period_length_haz: fp.accrual_period_length_haz,
                                tau_remaining: fp.tau_remaining,
                                grid: Arc::new(PreparedIsdaGrid {
                                    boundaries: b,
                                    discounts: GridDiscounts::AllOk(d),
                                }),
                            });
                        }
                    }
                }
                all_aod_ok = false;
            }

            let n_windows = boundaries_buf.len().saturating_sub(1);
            let discounts = if this_all_ok {
                let mut ok_windows = Vec::with_capacity(n_windows);
                for (idx, w) in boundaries_buf.windows(2).enumerate() {
                    let dt = w[1] - w[0];
                    if let (Ok(df1), Ok(df2)) = (&dfs_buf[idx], &dfs_buf[idx + 1]) {
                        let (df1, df2) = (*df1, *df2);
                        let (interest_rate, df_ratio, has_pos_dfs) = if df1 > 0.0 && df2 > 0.0 {
                            let ratio = df2 / df1;
                            (-ratio.ln() / dt, ratio, true)
                        } else {
                            (0.0, 1.0, false)
                        };
                        ok_windows.push(DiscountWindow {
                            df1,
                            interest_rate,
                            df_ratio,
                            has_pos_dfs,
                        });
                    }
                }
                GridDiscounts::AllOk(ok_windows)
            } else {
                let mut mixed = Vec::with_capacity(n_windows);
                for (idx, w) in boundaries_buf.windows(2).enumerate() {
                    let dt = w[1] - w[0];
                    let win_res = (|| {
                        let df1 = *dfs_buf[idx].as_ref().map_err(Clone::clone)?;
                        let df2 = *dfs_buf[idx + 1].as_ref().map_err(Clone::clone)?;
                        let (interest_rate, df_ratio, has_pos_dfs) = if df1 > 0.0 && df2 > 0.0 {
                            let ratio = df2 / df1;
                            (-ratio.ln() / dt, ratio, true)
                        } else {
                            (0.0, 1.0, false)
                        };
                        Ok(DiscountWindow {
                            df1,
                            interest_rate,
                            df_ratio,
                            has_pos_dfs,
                        })
                    })();
                    mixed.push(win_res);
                }
                GridDiscounts::Mixed(mixed)
            };

            let grid = Arc::new(PreparedIsdaGrid {
                boundaries: boundaries_buf.clone(),
                discounts,
            });
            if all_aod_ok && let GridDiscounts::AllOk(ok_wins) = &grid.discounts {
                for (w, win) in grid.boundaries.windows(2).zip(ok_wins.iter()) {
                    flat_aod_windows.push(FlatWindow {
                        t1: w[0],
                        t2: w[1],
                        dt: w[1] - w[0],
                        df1: win.df1,
                        interest_rate: win.interest_rate,
                        df_ratio: win.df_ratio,
                        has_pos_dfs: win.has_pos_dfs,
                    });
                }
            }
            let win_end = aod_window_index(flat_aod_windows.len())?;
            flat_periods.push(FlatPeriodEntry {
                accrual,
                df,
                end_t: t_end,
                settled_or_before_asof,
                has_aod: true,
                aod_win_start: win_start,
                aod_win_end: win_end,
                t_accrual_start,
                tau_per_haz,
                accrual_bias,
                accrual_period_length_haz,
                tau_remaining,
            });
            if need_fallback_grids || !all_aod_ok {
                if period_end_t.len() < flat_periods.len() {
                    period_end_t.push(t_end);
                }
                period_aod.push(Some(PreparedAodPeriod {
                    t_accrual_start,
                    t_end,
                    tau_per_haz,
                    accrual_bias,
                    accrual_period_length_haz,
                    tau_remaining,
                    grid,
                }));
            }
        }

        let prot_windows_ok = if let Some(pg) = &prot_grid {
            if let Some(&last_b) = pg.boundaries.last() {
                max_t = max_t.max(last_b);
            }
            match &pg.discounts {
                GridDiscounts::AllOk(ok_wins) => Some(
                    pg.boundaries
                        .windows(2)
                        .zip(ok_wins.iter())
                        .map(|(w, win)| FlatWindow {
                            t1: w[0],
                            t2: w[1],
                            dt: w[1] - w[0],
                            df1: win.df1,
                            interest_rate: win.interest_rate,
                            df_ratio: win.df_ratio,
                            has_pos_dfs: win.has_pos_dfs,
                        })
                        .collect(),
                ),
                GridDiscounts::Mixed(_) => None,
            }
        } else {
            None
        };

        let topo = Arc::new(PreparedCdsTopology {
            t_asof,
            max_t,
            prot_grid,
            prot_windows_ok,
            period_end_t,
            period_aod,
            flat_periods,
            flat_aod_windows,
            all_aod_ok,
            #[cfg(test)]
            unique_grid_windows: seen_grids.values().sum(),
        });

        let mut cached = match self.last.lock() {
            Ok(lock) => lock,
            Err(poisoned) => poisoned.into_inner(),
        };
        #[cfg(test)]
        if !cached
            .as_ref()
            .is_some_and(|last| last.matches(surv) && last.prepared_topology.is_some())
        {
            self.builds
                .fetch_add(built_count, std::sync::atomic::Ordering::Relaxed);
        }
        *cached = Some(CachedTopology {
            base_date: surv_base,
            day_count: surv_dc,
            knot_times: SmallU64List::from_iter(surv.knots().iter().map(|t| t.to_bits())),
            grids: FxHashMap::default(),
            prepared_topology: Some(Arc::clone(&topo)),
            prefix_checkpoints: None,
        });

        Ok((topo, None))
    }

    pub(super) fn set_prefix_checkpoints(
        &self,
        surv: &HazardCurve,
        checkpoints: PrefixCheckpoints,
    ) {
        let mut cached = match self.last.lock() {
            Ok(lock) => lock,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(last) = cached.as_mut()
            && last.matches(surv)
        {
            last.prefix_checkpoints = Some(checkpoints);
        }
    }
}

#[cfg(test)]
impl IsdaWindowCache {
    pub(super) fn build_count(&self) -> usize {
        self.builds.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub(super) fn retained_windows(&self) -> usize {
        let guard = self.last.lock().expect("test lock");
        let Some(t) = guard.as_ref() else {
            return 0;
        };
        if let Some(topo) = &t.prepared_topology {
            return topo.unique_grid_windows;
        }
        t.grids.values().map(|g| g.discounts.len()).sum()
    }
}
