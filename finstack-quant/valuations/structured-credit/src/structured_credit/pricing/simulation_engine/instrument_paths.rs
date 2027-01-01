//! Stochastic paths over instrument collateral.
//!
//! One [`InstrumentPathFlowSource`] drives one scenario path of a pool of
//! real instruments. Each period it takes the engine's period shock (the
//! pool-wide prepayment and recovery assumptions, the systematic credit
//! factor `Z` and any rate-path shift), resolves each name's default from
//! its own hazard curve or the deal model — through the per-name copula when
//! the deal has one — and advances every stochastic revolver's spread and
//! utilization before handing the period to the shared instrument engine
//! ([`run_period`]).
//!
//! # Per-name shocks
//!
//! For a revolver `i` with the deal's asset correlation `ρ` and the
//! facility's utilization–credit correlation `c`, the period draws two
//! idiosyncratic normals `η^s_i`, `η^u_i` (negated on the antithetic
//! partner) and forms
//!
//! ```text
//! ε^s_i = −(√ρ · Z + √(1 − ρ) · η^s_i)          spread shock (stress ⇒ wider)
//! ε^u_i = c · ε^s_i + √(1 − c²) · η^u_i          utilization shock
//! ```
//!
//! so wider spreads and higher utilization arrive together on stress paths,
//! the adverse selection the standalone facility already embeds. The spread
//! follows the facility's CIR process (market-anchored on its hazard curve)
//! with the QE step, and the utilization the exact OU step toward the
//! spread-linked target `clamp(θ + β(s/s₀ − 1), 0, 1)`. Zero utilization
//! volatility retains deterministic OU mean reversion (Record 16 item 2).

use super::pool_flows::PoolFlows;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;

use super::exercise::RateView;
use super::instrument_flows::{
    NamePeriod, NameState, PeriodDefaultSource, PeriodModel, PreparedInstrumentSchedules,
    SpreadTerms, hazard_period_default, run_period,
};
use super::pool_flow_source::{PerNameResolution, PeriodShockSource, period_mortality};
use super::*;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::monte_carlo::discretization::credit_line::{
    ou_exact_step, spread_linked_target,
};
use finstack_quant_models::monte_carlo::discretization::qe_cir::QeCir;
use finstack_quant_models::monte_carlo::traits::Discretization;
use finstack_quant_valuations_fixed_income::revolving_credit::MC_CLOCK_DAY_COUNT;

/// [`PoolFlowSource`] for one scenario path over instrument collateral.
pub(crate) struct InstrumentPathFlowSource<'a, S: PeriodShockSource> {
    prepared: &'a PreparedInstrumentSchedules,
    names: Vec<NameState>,
    shocks: S,
    /// When `true`, this run is the reference-margin replay for draw spread
    /// attribution (Record 16 items 5–6): it tags its OWN funded discretionary
    /// draws `draw × (spread_at_funding − initial_spread)`, scales outstanding
    /// tags by `(D − r) / D` on fungible principal retirements, and accrues
    /// the held tag onto contractual interest each period.
    reference_attribution: bool,
    /// Per-name outstanding tagged spread exposure (`Σ draw_j × Δs_j` scaled
    /// by `(D − r)/D` on principal retirements), used when
    /// `reference_attribution` is `true`.
    tagged_spread_exposure: Vec<f64>,
    /// Per-name copula engine; `None` when the deal default model is not a
    /// copula, in which case names follow their hazard curve or the period's
    /// realized pool-wide default rate.
    per_name: Option<PerNameDefaultEngine>,
    /// Deal asset correlation `ρ` loading each name's spread shock on fresh
    /// common credit innovations `G`.
    asset_correlation: Option<f64>,
    /// Path-local stream for the revolver process draws.
    rng: PhiloxRng,
    /// `true` ⇒ antithetic partner: idiosyncratic process draws are negated.
    antithetic: bool,
    next_period: usize,
    inputs: Vec<NamePeriod>,
    alive: Vec<usize>,
    marginal_scratch: Vec<f64>,
    default_scratch: Vec<bool>,
    conditional_scratch: Vec<f64>,
    cir: QeCir,
}

impl<'a, S: PeriodShockSource> InstrumentPathFlowSource<'a, S> {
    /// Create the flow source for one scenario path.
    ///
    /// # Arguments
    ///
    /// * `prepared` - Shared bucketed instrument schedules.
    /// * `shocks` - Per-period scenario inputs of this path.
    /// * `per_name` - Per-name copula engine when the deal default model is a copula.
    /// * `asset_correlation` - Explicit spread correlation `ρ` in `[0, 1]` loading
    ///   revolver spread shocks on fresh period credit innovations.
    /// * `rng` - Path-local stream for revolver process draws; antithetic
    ///   partners share their pair's stream.
    /// * `antithetic` - `true` for the second member of an antithetic pair.
    pub(crate) fn new(
        prepared: &'a PreparedInstrumentSchedules,
        shocks: S,
        per_name: Option<PerNameDefaultEngine>,
        asset_correlation: Option<f64>,
        rng: PhiloxRng,
        antithetic: bool,
    ) -> Self {
        let n = prepared.schedules.len();
        Self {
            prepared,
            names: prepared.initial_names(),
            shocks,
            reference_attribution: false,
            tagged_spread_exposure: vec![0.0; n],
            per_name,
            asset_correlation,
            rng,
            antithetic,
            next_period: 0,
            inputs: Vec::with_capacity(n),
            alive: Vec::with_capacity(n),
            marginal_scratch: Vec::with_capacity(n),
            default_scratch: Vec::with_capacity(n),
            conditional_scratch: Vec::with_capacity(n),
            cir: QeCir::new(),
        }
    }

    /// Turn this source into the reference-margin replay of a path (Record 16
    /// items 5–6): identical streams and shocks, tagging each reference path's
    /// own funded discretionary draws and scaling held tags by `(D − r)/D` on
    /// principal retirements.
    pub(crate) fn with_reference_attribution(mut self) -> Self {
        self.reference_attribution = true;
        self
    }

    /// Reference-path interest add-on per name for period `k`: each revolver's
    /// held tagged spread exposure accrues over the contractual accrual slice
    /// `[period_start, min(pay_date, maturity)]`.
    fn apply_reference_addons(&mut self, period_start: Date, pay_date: Date) -> Result<()> {
        if !self.reference_attribution {
            return Ok(());
        }
        for (i, schedule) in self.prepared.schedules.iter().enumerate() {
            let tag = self.tagged_spread_exposure[i];
            if tag == 0.0 {
                continue;
            }
            let name = &self.names[i];
            if name.retired || period_start >= schedule.maturity {
                continue;
            }
            let Some(terms) = schedule.revolver.as_ref() else {
                continue;
            };
            let end = pay_date.min(schedule.maturity);
            if end <= period_start {
                continue;
            }
            let accrual =
                terms
                    .day_count
                    .year_fraction(period_start, end, DayCountContext::default())?;
            self.inputs[i].interest_addon += tag * accrual;
        }
        Ok(())
    }

    /// Update each revolver's tagged spread exposure after period `k` settles
    /// on the reference path (Record 16 item 5):
    /// - On principal retirement `r` (repayment or default) from opening
    ///   balance `D > 0`, scale outstanding tags by `(D − r)/D` (clearing
    ///   exactly on full retirement).
    /// - On each funded discretionary draw `draw > 0`, add
    ///   `draw × (spread_at_funding − frozen_initial_spread)`.
    fn update_reference_tags(&mut self, opening_balances: &[f64], ending_balances: &[f64]) {
        if !self.reference_attribution {
            return;
        }
        for (i, schedule) in self.prepared.schedules.iter().enumerate() {
            let Some(utilization) = schedule
                .revolver
                .as_ref()
                .and_then(|r| r.utilization.as_ref())
            else {
                continue;
            };
            let name = &self.names[i];
            let d_open = opening_balances[i].max(0.0);
            let d_end = ending_balances[i].max(0.0);
            let draw = name.period_draw.max(0.0);
            if name.retired || d_end <= 0.0 {
                self.tagged_spread_exposure[i] = 0.0;
                continue;
            }
            // Principal retired this period = opening balance + funded draw - ending balance.
            let retired = (d_open + draw - d_end).max(0.0);
            if d_open > 0.0 && retired > 0.0 {
                let remaining_ratio = ((d_open - retired).max(0.0)) / d_open;
                self.tagged_spread_exposure[i] *= remaining_ratio;
            } else if d_open <= 0.0 {
                self.tagged_spread_exposure[i] = 0.0;
            }
            if draw > 0.0 {
                let spread_excess = name.spread - utilization.spread.initial();
                self.tagged_spread_exposure[i] += draw * spread_excess;
            }
        }
    }

    /// One standard normal draw, negated on the antithetic partner.
    fn draw(&mut self) -> Result<f64> {
        let raw = self.rng.next_std_normal()?;
        Ok(if self.antithetic { -raw } else { raw })
    }

    /// Advance every live stochastic revolver's spread and utilization over
    /// `[period_start, pay_date]` using fresh common credit innovations `G`
    /// on each matching interval (Record 16 item 3) and record its
    /// end-of-period utilization.
    fn step_revolvers(&mut self, period_start: Date, pay_date: Date) -> Result<()> {
        if pay_date < period_start {
            return Err(finstack_quant_core::Error::Validation(
                "reversed revolver accrual period".into(),
            ));
        }
        let dt = if pay_date > period_start {
            MC_CLOCK_DAY_COUNT.year_fraction(period_start, pay_date, DayCountContext::default())?
        } else {
            0.0
        };
        // Fresh common credit innovation `G ~ N(0, 1)` for this matching
        // interval (Record 16 item 3: never reuse a horizon-persistent factor
        // level Z, which alters the conditional innovation law).
        let common_innovation = self.draw()?;
        for slot in 0..self.alive.len() {
            let i = self.alive[slot];
            let schedule = &self.prepared.schedules[i];
            let Some(terms) = schedule
                .revolver
                .as_ref()
                .and_then(|r| r.utilization.as_ref())
            else {
                continue;
            };
            if period_start >= schedule.maturity {
                continue;
            }
            let rho = self.asset_correlation.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "stochastic revolver utilization requires explicit flat spread correlation"
                        .into(),
                )
            })?;
            let spread_bop = self.names[i].spread;
            if !spread_bop.is_finite() || spread_bop < 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "invalid revolver spread factor".into(),
                ));
            }
            let theta = spread_linked_target(
                terms.theta,
                terms.spread_sensitivity,
                spread_bop,
                terms.spread.initial(),
            )?;
            // Two idiosyncratic draws per live revolver per period, always
            // consumed so the stream stays order-stable whatever the states do.
            let eta_spread = self.draw()?;
            let eta_util = self.draw()?;
            let spread_shock = -(rho.sqrt() * common_innovation + (1.0 - rho).sqrt() * eta_spread);
            let c = terms.util_credit_corr;
            let util_shock = c * spread_shock + ((1.0 - c) * (1.0 + c)).sqrt() * eta_util;

            let name = &mut self.names[i];
            if dt > 0.0
                && let SpreadTerms::Cir { process, .. } = &terms.spread
            {
                let mut x = [spread_bop];
                let mut work = [0.0_f64; 0];
                self.cir
                    .step(process, 0.0, dt, &mut x, &[spread_shock], &mut work)?;
                name.spread = x[0];
            }
            if dt > 0.0 {
                name.utilization = ou_exact_step(
                    name.utilization,
                    theta,
                    terms.kappa,
                    terms.sigma,
                    dt,
                    util_shock,
                )?;
            }
            self.inputs[i].utilization = Some(if pay_date >= schedule.maturity {
                0.0
            } else {
                name.utilization
            });
        }
        Ok(())
    }
}

impl<S: PeriodShockSource> PoolFlowSource for InstrumentPathFlowSource<'_, S> {
    fn calculate_pool_flows(&mut self, request: PoolFlowRequest<'_, '_>) -> Result<PoolFlows> {
        let k = self.next_period;
        self.next_period += 1;
        if k == 0 {
            self.prepared.seed_opening_balances(request.state)?;
        }
        let period = self.shocks.period_shock(&request)?;
        let shock = period.shock;
        request.state.floating_rate_shift = period.rate_shift;
        let months = request.months_per_period;
        let period_smm = period_mortality(shock.smm.clamp(0.0, 1.0), months);
        // Deal-model names: the copula plan carries the unconditional period
        // marginal (the copula conditions it on Z); without a copula the
        // period's realized pool-wide rate already embeds the scenario.
        let pool_pd = match shock.per_name {
            Some(plan) => plan.marginal_pd,
            None => period_mortality(shock.mdr.clamp(0.0, 1.0), months),
        };
        let prev_date = request.prev_date;
        let pay_date = request.pay_date;

        // Unconditional per-name marginals and recoveries, in pool order.
        self.inputs.clear();
        self.alive.clear();
        self.marginal_scratch.clear();
        for (i, schedule) in self.prepared.schedules.iter().enumerate() {
            let alive = !self.names[i].retired && !request.state.pool_state.defaulted[i];
            let (pd, recovery_rate) = if !alive {
                (0.0, 0.0)
            } else {
                match &schedule.default_source {
                    PeriodDefaultSource::HazardCurve(id) => hazard_period_default(
                        request.context,
                        id,
                        prev_date,
                        pay_date,
                        schedule.recovery_rate,
                    )?,
                    PeriodDefaultSource::DealModel => (
                        pool_pd,
                        schedule.recovery_rate.unwrap_or(shock.recovery_rate),
                    ),
                }
            };
            if alive {
                self.alive.push(i);
                self.marginal_scratch.push(pd);
            }
            self.inputs.push(NamePeriod {
                pd,
                recovery_rate: super::recovery::RecoveryFactor::Rate(recovery_rate),
                utilization: None,
                interest_addon: 0.0,
            });
        }

        // Copula resolution of the marginals against the systematic factor.
        if self.per_name.is_some() != shock.per_name.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "copula engine and period plan must be supplied together".into(),
            ));
        }
        if let (Some(engine), Some(plan)) = (self.per_name.as_ref(), shock.per_name) {
            let ids: Vec<_> = self
                .alive
                .iter()
                .map(|&i| self.prepared.schedules[i].id.as_str())
                .collect();
            match engine.resolve(
                k,
                plan.systematic_z,
                &self.marginal_scratch,
                &ids,
                &mut self.default_scratch,
                &mut self.conditional_scratch,
            )? {
                PerNameResolution::Realized => {
                    for (slot, &i) in self.alive.iter().enumerate() {
                        self.inputs[i].pd = if self.default_scratch[slot] { 1.0 } else { 0.0 };
                        let recovery =
                            engine.sample_recovery(k, ids[slot], shock.recovery_factor)?;
                        // Explicit instrument/hazard recovery remains authoritative.
                        if matches!(
                            self.prepared.schedules[i].default_source,
                            PeriodDefaultSource::DealModel
                        ) && self.prepared.schedules[i].recovery_rate.is_none()
                        {
                            self.inputs[i].recovery_rate =
                                super::recovery::RecoveryFactor::Rate(recovery);
                        }
                    }
                }
                PerNameResolution::Conditional => {
                    for (slot, &i) in self.alive.iter().enumerate() {
                        self.inputs[i].pd = self.conditional_scratch[slot];
                    }
                }
            }
        }

        let period_start = prev_date.max(self.prepared.as_of);
        self.step_revolvers(period_start, pay_date)?;
        self.apply_reference_addons(period_start, pay_date)?;

        let opening_balances = if self.reference_attribution {
            request.state.pool_state.balances.clone()
        } else {
            Vec::new()
        };

        let discount_curve = self
            .prepared
            .discount_curve(request.instrument, request.context)?;
        let curve = discount_curve.as_deref().map(|c| c as &dyn Discounting);
        let rate_view = RateView {
            curve,
            shift: period.rate_shift,
        };
        let flows = run_period(
            self.prepared,
            &mut self.names,
            request.state,
            PeriodModel {
                k,
                prev_date,
                pay_date,
                period_smm,
                rate_view,
                names: &self.inputs,
            },
        )?;
        if self.reference_attribution {
            self.update_reference_tags(&opening_balances, &request.state.pool_state.balances);
        }
        Ok(flows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured_credit::StructuredCredit;
    use crate::structured_credit::types::{
        AssetPool, CallExercisePolicy, DealType, InstrumentCollateral, PutExercisePolicy, Tranche,
        TrancheSeniority, TrancheStructure,
    };
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_fixed_income::bond::{
        Bond, CallPut, CallPutSchedule, CashflowSpec,
    };
    use rust_decimal::Decimal;
    use time::macros::date;

    const AS_OF: Date = date!(2024 - 01 - 15);

    /// Flat 3% OIS discounting, a flat 4% term index and its past fixings.
    fn market() -> MarketContext {
        let discount =
            DiscountCurve::flat("USD-OIS", AS_OF, 0.03, DayCount::Act365F).expect("discount curve");
        let forward = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(AS_OF)
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (10.0, 0.670_320_046_035_639_3)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
        let fixings: Vec<(Date, f64)> = (0..25)
            .rev()
            .map(|days| (AS_OF - time::Duration::days(days), 0.04))
            .collect();
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(forward)
            .expect("insert market curve")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    fixings,
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .expect("fixings"),
            )
    }

    fn usd(amount: f64) -> Money {
        Money::new(amount, Currency::USD).expect("money")
    }

    /// Pass-through deal over `bonds` with a thin equity tranche and no
    /// behavioural prepayment or default.
    fn pool_deal(
        bonds: Vec<Bond>,
        call_exercise: CallExercisePolicy,
        maturity: Date,
    ) -> StructuredCredit {
        pool_deal_from(
            InstrumentCollateral {
                bonds,
                call_exercise,
                ..Default::default()
            },
            maturity,
        )
    }

    fn pool_deal_from(collateral: InstrumentCollateral, maturity: Date) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.instruments = Some(collateral);
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "EQ",
                0.0,
                10.0,
                TrancheSeniority::Equity,
                usd(100_000.0),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity,
            )
            .expect("equity"),
            Tranche::new(
                "A",
                10.0,
                100.0,
                TrancheSeniority::Senior,
                usd(900_000.0),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(3, 2),
                },
                maturity,
            )
            .expect("senior"),
        ])
        .expect("tranches");
        let mut deal = StructuredCredit::new_standard(
            crate::structured_credit::DealType::Clo,
            crate::structured_credit::StandardDealParams {
                id: "POOL-PATH".into(),
                pool,
                tranches,
                closing_date: AS_OF,
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        deal
    }

    /// A rate path that sits a constant `shift` above the forward curve, with
    /// no prepayment or default.
    struct ConstantShift(f64);

    impl PeriodShockSource for ConstantShift {
        fn period_shock(
            &mut self,
            _request: &PoolFlowRequest<'_, '_>,
        ) -> Result<super::super::pool_flow_source::PeriodShock> {
            Ok(super::super::pool_flow_source::PeriodShock {
                shock: PeriodPoolShock::pool_wide(0.0, 0.0, 0.4),
                rate_shift: self.0,
            })
        }
    }

    fn run_with_shift(
        deal: &StructuredCredit,
        market: &MarketContext,
        shift: f64,
    ) -> SimulationRun {
        let resolved = deal.resolved_for_pricing().expect("resolved deal");
        let prepared = prepare_deal_simulation(&resolved, AS_OF)
            .expect("prepared")
            .expect("live pool");
        let schedules = PreparedInstrumentSchedules::prepare(&resolved, market, &prepared)
            .expect("instrument schedules");
        let mut source = InstrumentPathFlowSource::new(
            &schedules,
            ConstantShift(shift),
            None,
            None,
            PhiloxRng::with_stream(7, 0),
            false,
        );
        simulate_prepared(&resolved, market, &prepared, &mut source, None).expect("path run")
    }

    fn first_principal_date(run: &SimulationRun, id: &str) -> Date {
        run.tranches[id]
            .principal_flows
            .iter()
            .find(|(_, amount)| amount.amount() > 0.0)
            .map(|(date, _)| *date)
            .expect("principal paid")
    }

    /// A floating bond with a 3% all-in floor re-projected on a path 300bp
    /// below the forward curve earns the floor on every unfixed coupon.
    #[test]
    fn falling_rate_path_earns_the_floor_on_floating_collateral() {
        let mut bond = Bond::example_floating().expect("floating bond");
        let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
            panic!("expected a floating bond");
        };
        spec.rate_spec.all_in_floor_bp = Some(Decimal::from(300));
        let deal = pool_deal(
            vec![bond],
            CallExercisePolicy::Contractual,
            date!(2029 - 01 - 15),
        );
        let market = market();

        // Gross USD cash paid to both notes, including the USD 1m bullet.
        let paid = |shift| {
            let run = run_with_shift(&deal, &market, shift);
            let flows: Vec<_> = run
                .tranches
                .values()
                .flat_map(|t| t.cashflows.iter().copied())
                .collect();
            finstack_quant_cashflows::aggregation::cash_total(&flows, Currency::USD)
                .expect("total distributions")
                .amount()
        };
        let flat = paid(0.0);
        let low = paid(-0.03);
        let high = paid(0.01);
        // Independent Act/360 estimates for 1,827 days. The first 91 days
        // pay 5.5% on every path, then 5.5%, 3% or 6.5% respectively.
        // Allow USD 2k for the continuous-to-simple quarterly quote basis.
        assert!((flat - 1_279_125.0).abs() < 2_000.0, "flat path {flat}");
        assert!(
            (low - 1_158_569.444_444).abs() < 2_000.0,
            "floor path {low}"
        );
        assert!(
            (high - 1_327_347.222_222).abs() < 2_000.0,
            "rising path {high}"
        );
    }

    /// Under the refinancing-incentive rule an 8% callable bond is called at
    /// its first window only when the path's refinancing rate is far enough
    /// below the coupon: the flat curve leaves it outstanding to maturity, a
    /// 300bp-lower path calls it.
    #[test]
    fn refinancing_incentive_calls_only_on_the_low_rate_path() {
        let mut bond = Bond::example().expect("fixed bond");
        bond.cashflow_spec =
            CashflowSpec::fixed(0.08, Tenor::semi_annual(), DayCount::Thirty360).expect("coupon");
        bond.quote_compounding = finstack_quant_core::math::Compounding::SEMI_ANNUAL;
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2026 - 01 - 15),
                end: date!(2034 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        let deal = pool_deal(
            vec![bond],
            CallExercisePolicy::RefinancingIncentive {
                threshold_bp: 600.0,
            },
            date!(2034 - 01 - 15),
        );
        let market = market();

        // Flat curve: par refinancing ≈ 3.4%, 460bp below the coupon.
        let flat = run_with_shift(&deal, &market, 0.0);
        assert!(
            first_principal_date(&flat, "A") >= date!(2033 - 12 - 01),
            "the bond must stay outstanding on the flat path, principal on {}",
            first_principal_date(&flat, "A")
        );
        // 300bp lower: ≈ 0.4%, 760bp below the coupon, called at first call.
        let low = run_with_shift(&deal, &market, -0.03);
        let called = first_principal_date(&low, "A");
        assert!(
            (date!(2026 - 01 - 15)..=date!(2026 - 05 - 01)).contains(&called),
            "the bond must be called at its first window on the low path, principal on {called}"
        );
    }

    #[test]
    fn reinvestment_incentive_puts_only_on_the_high_rate_path() {
        let mut bond = Bond::example().expect("fixed bond");
        bond.cashflow_spec =
            CashflowSpec::fixed(0.04, Tenor::semi_annual(), DayCount::Thirty360).expect("coupon");
        bond.quote_compounding = finstack_quant_core::math::Compounding::SEMI_ANNUAL;
        bond.call_put = Some(CallPutSchedule {
            calls: Vec::new(),
            puts: vec![CallPut {
                start: date!(2026 - 01 - 15),
                end: date!(2034 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
        });
        let deal = pool_deal_from(
            InstrumentCollateral {
                bonds: vec![bond],
                put_exercise: PutExercisePolicy::ReinvestmentIncentive {
                    threshold_bp: 300.0,
                },
                ..Default::default()
            },
            date!(2034 - 01 - 15),
        );
        let market = market();

        // Flat curve: par reinvestment ≈ 3.4%, 60bp below the coupon.
        let flat = run_with_shift(&deal, &market, 0.0);
        assert!(
            first_principal_date(&flat, "A") >= date!(2033 - 12 - 01),
            "the bond must stay outstanding on the flat path, principal on {}",
            first_principal_date(&flat, "A")
        );
        // 400bp higher: ≈ 7.4%, 340bp above the coupon, put at the first window.
        let high = run_with_shift(&deal, &market, 0.04);
        let put = first_principal_date(&high, "A");
        assert!(
            (date!(2026 - 01 - 15)..=date!(2026 - 05 - 01)).contains(&put),
            "the bond must be put at its first window on the high path, principal on {put}"
        );
    }
}
