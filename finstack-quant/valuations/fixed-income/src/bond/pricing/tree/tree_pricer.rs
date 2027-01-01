//! Pricing-engine components for fixed-income bonds.
//!

#[cfg(test)]
#[path = "../../../../tests/performance/cashflow_accrual_bond_owner.rs"]
mod cashflow_accrual_owner;

use super::bond_valuator::BondValuator;
use super::config::{TreeModelChoice, TreePricerConfig, resolve_rates_credit_config};
use super::lsmc::{BondLsmcConfig, price_bond_lsmc, price_bond_lsmc_held_today};
use crate::bond::Bond;
use crate::rates_credit::{
    CreditFactor, build_daily_bond_rates_credit_targets, report_spread_factor,
};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
use finstack_quant_models::trees::tree_framework::LatticeSpread;
use finstack_quant_models::trees::two_factor_rates_credit::RatesCreditTree;
use std::borrow::Cow;

/// Tree-based pricer for bonds with embedded options and OAS calculations.
///
/// Provides methods for calculating option-adjusted spread (OAS) for bonds with
/// embedded call/put options.
///
/// # Model routing
///
/// Construction selects either the rates-only or joint rates-credit family.
/// The selected family never changes because a hazard curve happens to be
/// attached to the bond. Curve-naming conventions are never used to infer the
/// routing.
///
/// On the rates-credit path all model inputs come from
/// `resolve_rates_credit_config`, so the four volatility regimes are
/// selected purely by `ModelConfig` (`hw1f_sigma`, `hazard_sigma`, the
/// two mean reversions, and `rate_credit_correlation`), and an unset
/// volatility means a deterministic factor rather than an engine default.
/// Neither family reads the option quote `implied_volatility` as a
/// short-rate volatility; the joint path rejects it outright.
///
/// Direct PV and the OAS objective share one calibrated tree, so the zero-OAS
/// point and a direct valuation cannot disagree about the model.
///
/// On the joint path, positive `hw1f_sigma` makes future term and overnight
/// floating coupons re-fix from the sampled rate path. Known fixings remain
/// deterministic, and overnight observation conventions are replayed through
/// mid-period exercise. The legacy rates-only tree rejects stochastic floating
/// coupons because its valuator carries a projected scalar cashflow schedule.
pub(crate) struct TreePricer {
    /// Pricer configuration (tree steps, volatility, convergence settings)
    config: TreePricerConfig,
    /// Explicit rates-only or joint rates-credit family.
    model: BondTreeModel,
}

/// Factor family used by the bond tree kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BondTreeModel {
    /// Short-rate tree with no default factor.
    RatesOnly,
    /// Joint tree of the short rate and a credit factor.
    RatesCredit(CreditFactor),
}

/// Direct tree price plus diagnostics from the same stochastic run, when one
/// was required.
#[derive(Debug, Clone)]
pub(crate) struct TreePriceOutcome {
    /// Raw present value in the bond currency.
    pub(crate) amount: f64,
    /// LSMC estimate and simulation counts for a stochastic rates-credit run.
    pub(crate) lsmc: Option<super::lsmc::BondLsmcResult>,
}

impl TreePriceOutcome {
    fn deterministic(amount: f64) -> Self {
        Self { amount, lsmc: None }
    }
}

impl TreePricer {
    /// Lower a return floor into calls, unless the simulation evaluates it on
    /// each path. `hazard` is the bond's curve under the rates-credit model.
    fn pricing_bond_for_return_floor<'a>(
        &self,
        bond: &'a Bond,
        market_context: &MarketContext,
        as_of: Date,
        hazard: Option<&HazardCurve>,
    ) -> Result<Cow<'a, Bond>> {
        let model = &bond.instrument_pricing_overrides.model_config;
        // With full recovery a hazard volatility moves no spread.
        let moves_spread = self.model != BondTreeModel::RatesCredit(CreditFactor::Spread)
            || hazard.is_some_and(|curve| curve.recovery_rate() < 1.0);
        let stochastic_rates_credit = hazard.is_some()
            && (model.hw1f_sigma.unwrap_or(0.0) > 0.0
                || (model.hazard_sigma.unwrap_or(0.0) > 0.0 && moves_spread));
        if bond.return_floor.is_some() && !stochastic_rates_credit {
            Ok(Cow::Owned(
                bond.effective_for_pricing(market_context, as_of)?,
            ))
        } else {
            Ok(Cow::Borrowed(bond))
        }
    }

    fn rates_credit_horizon(
        bond: &Bond,
        schedule: &CashFlowSchedule,
        origin: Date,
    ) -> Result<Option<Date>> {
        if let Some(mut horizon) = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_date() > origin && flow.get_kind().is_cash_settlement())
            .map(|flow| flow.get_date())
            .max()
        {
            if bond.cashflow_spec.floating_coupon_spec().is_some() {
                // A composite coupon or a PIK-only parent has no single cash
                // reset row. Use the clocks resolved by the schedule owner.
                for parent in &schedule.get_meta().coupon_calculations {
                    horizon = horizon.max(parent.accrual.get_end());
                    if let Some(term) = &parent.term
                        && term.fixing_date >= origin
                    {
                        horizon = horizon.max(term.end);
                    }
                }
                for parent in &schedule.get_meta().overnight_coupons {
                    for row in &parent.observations {
                        if !row.published && row.model.is_none() && row.observation_date >= origin {
                            horizon = horizon.max(row.observation_end);
                        }
                    }
                }
            }
            return Ok(Some(horizon));
        }
        // Same-day scheduled cash is excluded by the public settlement
        // convention. A synthetic one-day grid is needed only to represent a
        // live same-day exercise decision, whose inclusive entitlement is
        // handled by the LSMC replay itself.
        if Self::has_exercise_on(bond, origin) {
            return origin.next_day().map(Some).ok_or_else(|| {
                Error::Validation(
                    "rates-credit same-day claim exceeds the supported date range".to_string(),
                )
            });
        }
        Ok(None)
    }

    fn has_exercise_on(bond: &Bond, date: Date) -> bool {
        // Return floors only lift separately authorized issuer calls and are
        // never standalone exercise rights (VALUATIONS-BONDS-05).
        bond.call_put.as_ref().is_some_and(|schedule| {
            schedule
                .calls
                .iter()
                .chain(&schedule.puts)
                .any(|option| option.start <= date && date <= option.end)
        })
    }

    fn uses_path_dependent_lsmc(tree: &RatesCreditTree, bond: &Bond) -> bool {
        bond.has_exercise_rights()
            && (tree.get_config().rate_vol > 0.0 || tree.get_config().hazard_vol > 0.0)
    }

    fn uses_sampled_bullet(tree: &RatesCreditTree, bond: &Bond) -> bool {
        !bond.has_exercise_rights()
            && (tree.get_config().rate_vol > 0.0 || tree.get_config().hazard_vol > 0.0)
    }

    fn uses_deterministic_short_rate(&self) -> bool {
        match &self.config.tree_model {
            TreeModelChoice::HullWhite { sigma, .. }
            | TreeModelChoice::BlackDermanToy { sigma, .. }
            | TreeModelChoice::BlackKarasinski { sigma, .. } => *sigma == 0.0,
        }
    }

    fn validate_selected_model_capabilities(&self, bond: &Bond) -> Result<()> {
        if self.model == BondTreeModel::RatesOnly
            && !self.uses_deterministic_short_rate()
            && bond.has_floating_coupons()
        {
            return Err(Error::Validation(format!(
                "Bond '{}' selects stochastic rates-only tree pricing for a floating coupon, but that tree preprojects coupons. Set instrument_pricing_overrides.model_config.hw1f_sigma = 0 (with hw1f_mean_reversion) for deterministic rates, or set credit_curve_id to a hazard curve and price with 'rates_credit' for pathwise term and overnight reset replay.",
                bond.id.as_str()
            )));
        }
        Ok(())
    }

    fn deterministic_short_rate_valuator(
        bond: &Bond,
        market_context: &MarketContext,
        as_of: Date,
        schedule: &CashFlowSchedule,
        grid_day_count: DayCount,
    ) -> Result<BondValuator> {
        let (mut time_steps, prepared) =
            BondValuator::mandatory_grid_times_and_data(bond, schedule, as_of, grid_day_count)?;
        if time_steps.first().is_none_or(|time| time.abs() > 1.0e-12) {
            time_steps.insert(0, 0.0);
        }
        BondValuator::new_with_prepared_schedule(
            bond.clone(),
            market_context,
            as_of,
            time_steps,
            grid_day_count,
            schedule,
            prepared,
        )
    }

    /// Resolve the explicitly required hazard curve for joint rates-credit
    /// pricing. Missing opt-in or market data is an error.
    fn resolve_required_hazard_curve(
        bond: &Bond,
        market_context: &MarketContext,
    ) -> Result<std::sync::Arc<HazardCurve>> {
        match bond.credit_curve_id.as_ref() {
            None => Err(finstack_quant_core::Error::Validation(format!(
                "Bond '{}' requires credit_curve_id under the rates_credit model",
                bond.id.as_str()
            ))),
            Some(hid) => market_context.get_hazard(hid.as_str()).map_err(|_| {
                finstack_quant_core::Error::Validation(format!(
                    "Bond '{}' selects rates_credit via credit_curve_id \
                         '{}', but no hazard curve with that id exists in the market context.",
                    bond.id.as_str(),
                    hid.as_str()
                ))
            }),
        }
    }

    /// Verify exact integer uniform-grid event placement `N * d = j * D`
    /// (VALUATIONS-BONDS-04 §4) for every mandatory cashflow and exercise
    /// settlement date on a BDT or Black-Karasinski uniform lattice.
    ///
    /// Returns `(horizon_time_years, literal_tree_steps)` when every strictly
    /// future mandatory event at elapsed days `d` over horizon days `D`
    /// satisfies `(N * d) % D == 0`, or a validation error otherwise.
    fn validate_uniform_lognormal_grid(
        &self,
        bond: &Bond,
        as_of: Date,
        schedule: &CashFlowSchedule,
        buyer_cutoff: Option<Date>,
    ) -> Result<(
        f64,
        usize,
        crate::bond::pricing::tree::bond_valuator::grid::PreparedTreeScheduleData,
    )> {
        let steps = self.config.tree_steps;
        if steps == 0 {
            return Err(Error::Validation(format!(
                "Bond '{}' uniform lognormal tree requires positive tree_steps",
                bond.id.as_str()
            )));
        }
        let (_, prepared) = BondValuator::mandatory_grid_times_and_data_with_cutoff(
            bond,
            schedule,
            as_of,
            DayCount::Act365F,
            buyer_cutoff,
        )?;
        let mut required_dates: Vec<Date> = prepared
            .flows
            .iter()
            .map(|&(d, _)| d)
            .chain(prepared.exercise_dates.iter().copied())
            .filter(|&d| d > as_of)
            .collect();
        if bond.maturity > as_of {
            required_dates.push(bond.maturity);
        }
        required_dates.sort_unstable();
        required_dates.dedup();
        let horizon_date = required_dates.last().copied().ok_or_else(|| {
            Error::Validation(format!(
                "Bond '{}' uniform lognormal tree has no future event dates after {as_of}",
                bond.id.as_str()
            ))
        })?;
        let horizon_days = (horizon_date - as_of).whole_days();
        if horizon_days <= 0 {
            return Err(Error::Validation(format!(
                "Bond '{}' uniform lognormal tree requires positive horizon days (got {horizon_days})",
                bond.id.as_str()
            )));
        }
        let n = u128::try_from(steps)
            .map_err(|_| Error::Validation("Bond uniform lognormal tree_steps overflow".into()))?;
        let big_d = u128::try_from(horizon_days).map_err(|_| {
            Error::Validation("Bond uniform lognormal horizon_days overflow".into())
        })?;
        for event_date in &required_dates {
            let d = (*event_date - as_of).whole_days();
            let d_u = u128::try_from(d).map_err(|_| {
                Error::Validation(format!(
                    "Bond '{}' event date {event_date} precedes valuation date {as_of}",
                    bond.id.as_str()
                ))
            })?;
            let prod = n.checked_mul(d_u).ok_or_else(|| {
                Error::Validation(format!(
                    "Bond '{}' uniform grid integer check N*d overflowed (N={steps}, d={d})",
                    bond.id.as_str()
                ))
            })?;
            if prod % big_d != 0 {
                return Err(Error::Validation(format!(
                    "Bond '{}' uniform lognormal tree with tree_steps={steps} over horizon {horizon_date} \
                     (D={horizon_days} days) does not place event date {event_date} (d={d} days) on an exact \
                     uniform grid node (N*d mod D = {} != 0); choose an exact step count (such as {horizon_days}) \
                     or select Hull-White for an event-aligned grid",
                    bond.id.as_str(),
                    prod % big_d
                )));
            }
        }
        let horizon_time = DayCount::Act365F.year_fraction(
            as_of,
            horizon_date,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        Ok((horizon_time, steps, prepared))
    }

    /// Create a tree pricer with custom configuration.
    ///
    /// # Arguments
    ///
    /// * `config` - Custom tree pricer configuration
    ///
    /// # Returns
    ///
    /// A `TreePricer` with the specified configuration.
    ///
    pub(crate) fn with_config(config: TreePricerConfig) -> Self {
        Self {
            config,
            model: BondTreeModel::RatesOnly,
        }
    }

    /// Create an explicit joint rates-credit pricer.
    ///
    /// # Arguments
    ///
    /// * `config` - Tree, OAS, and Monte Carlo configuration used by the
    ///   joint short-rate and hazard-rate model.
    /// * `factor` - What the second factor is, and so what the priced spread
    ///   means. [`CreditFactor::Spread`] takes an OAS, the whole spread over the
    ///   risk-free curve, on the bond's OAS compounding.
    ///   [`CreditFactor::Default`] takes a continuously compounded spread on top
    ///   of the hazard curve's default losses.
    ///
    /// # Returns
    ///
    /// A pricer that requires the bond to identify a hazard curve through
    /// `credit_curve_id` and values embedded rights in the joint model.
    pub(crate) fn rates_credit(config: TreePricerConfig, factor: CreditFactor) -> Self {
        Self {
            config,
            model: BondTreeModel::RatesCredit(factor),
        }
    }

    /// Price a bond with the configured tree at a fixed spread in basis points.
    #[cfg(test)]
    pub(crate) fn price_at_oas(
        &self,
        bond: &Bond,
        market_context: &MarketContext,
        as_of: Date,
        oas_bp: f64,
    ) -> Result<f64> {
        Ok(self
            .prepare(bond, market_context, as_of)?
            .price(oas_bp)?
            .amount)
    }

    /// Calibrate the configured model for `bond` once and return a pricer
    /// that revalues it at any OAS without rebuilding the tree or valuator.
    ///
    /// Direct pricing and the OAS metric's root search both go through this,
    /// so they cannot disagree about the model.
    ///
    /// # Arguments
    ///
    /// * `bond` - Bond to value; a return floor is lowered into its issuer
    ///   call schedule first.
    /// * `market_context` - Market data holding the discount (or tree
    ///   discount) curve and, for the rates-credit model, the hazard curve.
    /// * `as_of` - Valuation date at the tree root.
    pub(crate) fn prepare<'a>(
        &self,
        bond: &Bond,
        market_context: &'a MarketContext,
        as_of: Date,
    ) -> Result<OasPricer<'a>> {
        self.prepare_with_buyer_cutoff(bond, market_context, as_of, None)
    }

    /// Calibrate the tree at `as_of` for the settlement buyer's claim `J(s)`
    /// settling on `quote_date` (VALUATIONS-BONDS-02 §5 & -12 §7).
    pub(crate) fn prepare_buyer_claim<'a>(
        &self,
        bond: &Bond,
        market_context: &'a MarketContext,
        as_of: Date,
        quote_date: Date,
    ) -> Result<OasPricer<'a>> {
        let cutoff = (quote_date > as_of).then_some(quote_date);
        self.prepare_with_buyer_cutoff(bond, market_context, as_of, cutoff)
    }

    fn prepare_with_buyer_cutoff<'a>(
        &self,
        bond: &Bond,
        market_context: &'a MarketContext,
        as_of: Date,
        buyer_cutoff: Option<Date>,
    ) -> Result<OasPricer<'a>> {
        if buyer_cutoff.is_some() && matches!(self.model, BondTreeModel::RatesCredit(_)) {
            return Err(Error::Validation(format!(
                "Bond '{}' contingent settlement buyer-claim bridge is unavailable for rates_credit when settlement_date > as_of",
                bond.id.as_str()
            )));
        }
        self.validate_selected_model_capabilities(bond)?;
        let (hazard_curve, credit_factor) = match self.model {
            BondTreeModel::RatesOnly => (None, CreditFactor::Default),
            BondTreeModel::RatesCredit(factor) => (
                Some(Self::resolve_required_hazard_curve(bond, market_context)?),
                factor,
            ),
        };
        let effective_bond = self.pricing_bond_for_return_floor(
            bond,
            market_context,
            as_of,
            hazard_curve.as_deref(),
        )?;
        let bond = effective_bond.as_ref();
        let tree_discount_curve_id = self
            .config
            .tree_discount_curve_id
            .as_ref()
            .unwrap_or(&bond.discount_curve_id);
        let discount_curve = market_context.get_discount(tree_discount_curve_id.as_str())?;
        let tree_bond: Cow<'_, Bond> = if tree_discount_curve_id == &bond.discount_curve_id {
            Cow::Borrowed(bond)
        } else {
            let mut b = bond.clone();
            b.discount_curve_id = tree_discount_curve_id.clone();
            Cow::Owned(b)
        };
        let quote_compounding = match self.model {
            // A spread on top of the hazard curve is never a quote.
            BondTreeModel::RatesCredit(CreditFactor::Default) => Compounding::Continuous,
            _ => bond.oas_compounding()?,
        };
        let pricer = |model| OasPricer {
            market: market_context,
            as_of,
            currency: bond.notional.currency(),
            quote_compounding,
            credit_factor,
            model,
            exercise_today: true,
        };

        if as_of >= bond.maturity && hazard_curve.is_none() {
            // The contractual maturity can roll to a later business-day
            // payment date. A live maturity-date option is exercised before
            // that adjusted future payment, so retain the valuator's payment
            // and exercise ordering while applying OAS on the short interval.
            let schedule = tree_bond.full_cashflow_schedule(market_context, as_of)?;
            let flows = tree_bond.pricing_dated_cashflows_from_schedule(&schedule, as_of, as_of)?;
            if flows.is_empty() {
                return Ok(pricer(PreparedTree::Zero));
            }
            return Ok(pricer(PreparedTree::Deterministic(
                Self::deterministic_short_rate_valuator(
                    &tree_bond,
                    market_context,
                    as_of,
                    &schedule,
                    DayCount::Act365F,
                )?,
            )));
        }
        let time_to_maturity = DayCount::Act365F.year_fraction(
            as_of,
            bond.maturity,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        if time_to_maturity <= 0.0 && hazard_curve.is_none() {
            return Ok(pricer(PreparedTree::Zero));
        }

        if let Some(hc) = hazard_curve.as_ref() {
            let schedule = tree_bond.full_cashflow_schedule(market_context, as_of)?;
            let Some(horizon_date) = Self::rates_credit_horizon(&tree_bond, &schedule, as_of)?
            else {
                return Ok(pricer(PreparedTree::Zero));
            };
            let substeps_per_day = bond
                .instrument_pricing_overrides
                .model_config
                .substeps_per_day
                .unwrap_or(1);
            let mut targets = build_daily_bond_rates_credit_targets(
                discount_curve.as_ref(),
                hc.as_ref(),
                as_of,
                horizon_date,
                substeps_per_day,
            )?;
            let effective_steps = targets.times.len() - 1;
            let mut cfg =
                resolve_rates_credit_config(&bond.instrument_pricing_overrides, effective_steps)?;
            let spread_in_factor = credit_factor.configure(&mut cfg, &mut targets);
            let mut tree = RatesCreditTree::new(cfg);
            tree.calibrate(&targets)?;
            if Self::uses_path_dependent_lsmc(&tree, &tree_bond)
                || Self::uses_sampled_bullet(&tree, &tree_bond)
            {
                return Ok(pricer(PreparedTree::RatesCreditLsmc {
                    tree,
                    schedule: Box::new(schedule),
                    bond: Box::new(tree_bond.into_owned()),
                    spread_in_factor,
                }));
            }
            let valuator = BondValuator::new_with_time_steps_and_day_count(
                tree_bond.into_owned(),
                market_context,
                as_of,
                targets.times.clone(),
                DayCount::Act365F,
                &schedule,
            )?;
            return Ok(pricer(PreparedTree::RatesCredit(tree, valuator)));
        }
        let calibration_curve = finstack_quant_models::rates::clock::ModelDiscountCurve::new(
            discount_curve.as_ref(),
            as_of,
        )?;

        let prepared = match self.config.tree_model.clone() {
            TreeModelChoice::HullWhite { kappa, sigma } => {
                let hw_config = HullWhiteTreeConfig {
                    compounding: self.config.tree_compounding,
                    ..HullWhiteTreeConfig::new(kappa, sigma, self.config.tree_steps)
                };
                // Thread coupon and call/put dates into the tree grid so
                // exercise decisions and cashflows land exactly on nodes,
                // and build the valuator on the tree's (non-uniform) grid.
                let schedule = tree_bond.full_cashflow_schedule(market_context, as_of)?;
                let (mandatory, prepared_schedule) =
                    BondValuator::mandatory_grid_times_and_data_with_cutoff(
                        &tree_bond,
                        &schedule,
                        as_of,
                        DayCount::Act365F,
                        buyer_cutoff,
                    )?;
                let tree = HullWhiteTree::calibrate(
                    hw_config,
                    &calibration_curve,
                    mandatory
                        .last()
                        .copied()
                        .unwrap_or(time_to_maturity)
                        .max(time_to_maturity),
                    &mandatory,
                )?;
                let time_grid = tree.time_grid().to_vec();
                let valuator = BondValuator::new_with_prepared_schedule(
                    tree_bond.into_owned(),
                    market_context,
                    as_of,
                    time_grid,
                    DayCount::Act365F,
                    &schedule,
                    prepared_schedule,
                )?;
                PreparedTree::HullWhite(tree, valuator)
            }
            model => {
                let schedule = tree_bond.full_cashflow_schedule(market_context, as_of)?;
                let (horizon_time, exact_steps, prepared_schedule) = if tree_bond.tree_grid_policy
                    == Some(crate::bond::TreeGridPolicy::SnappedSteps)
                {
                    let (_, prepared) = BondValuator::mandatory_grid_times_and_data_with_cutoff(
                        &tree_bond,
                        &schedule,
                        as_of,
                        DayCount::Act365F,
                        buyer_cutoff,
                    )?;
                    (time_to_maturity, self.config.tree_steps, prepared)
                } else {
                    self.validate_uniform_lognormal_grid(
                        &tree_bond,
                        as_of,
                        &schedule,
                        buyer_cutoff,
                    )?
                };
                let tree_config = match model {
                    TreeModelChoice::BlackDermanToy { sigma } => {
                        ShortRateTreeConfig::bdt(exact_steps, sigma)
                    }
                    TreeModelChoice::BlackKarasinski { sigma, kappa } => {
                        ShortRateTreeConfig::black_karasinski(exact_steps, sigma, kappa)
                    }
                    TreeModelChoice::HullWhite { .. } => {
                        return Err(Error::Internal("Hull-White requires an event grid".into()));
                    }
                };
                let mut tree =
                    ShortRateTree::new(tree_config.with_compounding(self.config.tree_compounding));
                tree.calibrate(&calibration_curve, horizon_time)?;
                let valuator = BondValuator::new_with_prepared_schedule(
                    tree_bond.into_owned(),
                    market_context,
                    as_of,
                    tree.time_grid().to_vec(),
                    DayCount::Act365F,
                    &schedule,
                    prepared_schedule,
                )?;
                PreparedTree::ShortRate { tree, valuator }
            }
        };
        Ok(pricer(prepared))
    }
}

/// Model state calibrated once by [`TreePricer::prepare`].
enum PreparedTree {
    /// Nothing left to value (expired bond or no remaining flows).
    Zero,
    /// Deterministic short rate: the discount curve plus OAS.
    Deterministic(BondValuator),
    /// Joint rates-credit tree priced by path-dependent LSMC.
    RatesCreditLsmc {
        tree: RatesCreditTree,
        schedule: Box<CashFlowSchedule>,
        bond: Box<Bond>,
        /// Part of the OAS carried by the second factor ([`CreditFactor::configure`]).
        spread_in_factor: f64,
    },
    /// Joint rates-credit lattice with backward induction. Neither factor moves,
    /// so the second one carries no spread.
    RatesCredit(RatesCreditTree, BondValuator),
    /// Hull-White trinomial tree through the bond's mandatory dates.
    HullWhite(HullWhiteTree, BondValuator),
    /// BDT, Black-Karasinski or Ho-Lee short-rate tree on a uniform grid.
    ShortRate {
        tree: ShortRateTree,
        valuator: BondValuator,
    },
}

/// A bond with its tree model calibrated once, revalued at any spread.
///
/// Built by [`TreePricer::prepare`]; the OAS metric's root search reprices
/// through one instance instead of recalibrating per trial.
pub(crate) struct OasPricer<'a> {
    market: &'a MarketContext,
    as_of: Date,
    currency: finstack_quant_core::currency::Currency,
    quote_compounding: Compounding,
    /// Use of the second factor under the rates-credit model.
    credit_factor: CreditFactor,
    model: PreparedTree,
    /// Whether rights exercisable today are live; see [`Self::set_exercise_today`].
    exercise_today: bool,
}

impl OasPricer<'_> {
    fn valuator_mut(&mut self) -> Option<&mut BondValuator> {
        match &mut self.model {
            PreparedTree::Zero | PreparedTree::RatesCreditLsmc { .. } => None,
            PreparedTree::Deterministic(valuator)
            | PreparedTree::RatesCredit(_, valuator)
            | PreparedTree::HullWhite(_, valuator)
            | PreparedTree::ShortRate { valuator, .. } => Some(valuator),
        }
    }

    /// Whether a call or put can be exercised on the first step.
    pub(crate) fn has_exercise_today(&mut self) -> bool {
        if let PreparedTree::RatesCreditLsmc { bond, .. } = &self.model {
            return TreePricer::has_exercise_on(bond, self.as_of);
        }
        self.valuator_mut().is_some_and(|valuator| {
            [&valuator.call_vec, &valuator.put_vec]
                .into_iter()
                .any(|rights| rights.first().is_some_and(Option::is_some))
        })
    }

    /// Withhold (`false`) or restore (`true`) the rights exercisable today.
    ///
    /// Without them the price is that of a holder who keeps the bond through
    /// today, which has no flat region at the call or put price.
    pub(crate) fn set_exercise_today(&mut self, live: bool) {
        self.exercise_today = live;
        if let Some(valuator) = self.valuator_mut() {
            valuator.exercise_today = live;
        }
    }

    /// Value the bond at a spread.
    ///
    /// # Arguments
    ///
    /// * `oas_bp` - Spread in basis points. It is the bond's OAS on its own
    ///   compounding, except under [`CreditFactor::Default`],
    ///   where it is continuous and comes on top of the default losses. It is
    ///   added to each lattice node's short rate on that basis, so a semiannual
    ///   OAS discounts at `1 + (z + oas) / 2` per half year.
    pub(crate) fn price(&self, oas_bp: f64) -> Result<TreePriceOutcome> {
        let compounding = self.quote_compounding;
        let oas = |in_factor| LatticeSpread {
            bp: oas_bp,
            compounding,
            in_factor,
        };
        let amount = match &self.model {
            PreparedTree::Zero => 0.0,
            PreparedTree::Deterministic(valuator) => {
                valuator.price_deterministic_discount_curve(oas_bp, compounding)?
            }
            PreparedTree::RatesCreditLsmc {
                tree,
                schedule,
                bond,
                spread_in_factor,
            } => {
                let config =
                    BondLsmcConfig::for_bond(bond, oas(*spread_in_factor), self.credit_factor)?;
                let simulate = if self.exercise_today {
                    price_bond_lsmc
                } else {
                    price_bond_lsmc_held_today
                };
                let lsmc = simulate(tree, bond, self.market, self.as_of, &config, schedule)?;
                return Ok(TreePriceOutcome {
                    amount: lsmc.estimate.mean.amount(),
                    lsmc: Some(lsmc),
                });
            }
            PreparedTree::RatesCredit(tree, valuator) => {
                valuator.price_deterministic_rates_credit(tree, oas_bp, compounding)?
            }
            PreparedTree::HullWhite(tree, valuator) => {
                valuator.price_with_hw_tree(tree, oas_bp, compounding)?
            }
            PreparedTree::ShortRate { tree, valuator } => tree.price(oas(0.0), valuator)?,
        };
        finstack_quant_models::capture::update_tree(|data| {
            data.currency = Some(self.currency.to_string());
            data.basis = Some("dirty_position".into());
            if self.credit_factor == CreditFactor::Spread {
                report_spread_factor(data, |_| Some(1.0));
            }
        });
        Ok(TreePriceOutcome::deterministic(amount))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::{CallPut, CallPutSchedule, CashflowSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::CurveId;
    #[test]
    fn rates_only_tree_settles_maturity_exercise_with_rolled_cash_and_inverts_oas() {
        let issue = time::macros::date!(2024 - 03 - 01);
        let maturity = time::macros::date!(2025 - 03 - 01); // Saturday
        let as_of = maturity;
        let mut bullet = Bond::builder()
            .id("ROLLED_MATURITY_TREE".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F)
                    .expect("finite coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_hw1f_sigma(0.01)
                    .with_hw1f_mean_reversion(0.03),
            )
            .attributes(Attributes::new())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            })
            .build()
            .expect("rolled-maturity test bond");
        bullet.instrument_pricing_overrides.model_config.tree_model =
            Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
        bullet.instrument_pricing_overrides.model_config.tree_steps = Some(100);
        bullet
            .instrument_pricing_overrides
            .model_config
            .oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve");
        let rolled_flows = bullet
            .pricing_dated_cashflows(&market, as_of)
            .expect("rolled cashflows");
        assert!(
            rolled_flows.iter().any(|(date, _)| *date > maturity),
            "test premise: final holder cash must roll beyond maturity"
        );

        let with_call = |price_pct_of_par| {
            let mut bond = bullet.clone();
            bond.call_put = Some(CallPutSchedule {
                calls: vec![CallPut {
                    start: maturity,
                    end: maturity,
                    price_pct_of_par,
                    make_whole: None,
                }],
                puts: Vec::new(),
            });
            bond
        };
        let with_put = |price_pct_of_par| {
            let mut bond = bullet.clone();
            bond.call_put = Some(CallPutSchedule {
                calls: Vec::new(),
                puts: vec![CallPut {
                    start: maturity,
                    end: maturity,
                    price_pct_of_par,
                    make_whole: None,
                }],
            });
            bond
        };
        let config =
            crate::bond::pricing::tree::bond_tree_config(&bullet, &market).expect("model settings");
        let pricer = TreePricer::with_config(config);
        let bullet_pv = pricer
            .price_at_oas(&bullet, &market, as_of, 0.0)
            .expect("rolled bullet price");
        let callable_pv = pricer
            .price_at_oas(&with_call(90.0), &market, as_of, 0.0)
            .expect("maturity callable price");
        // USD 105 due two ACT/365F days after contractual maturity, at 3%
        // continuous. Exercise on the Saturday maturity settles on Monday
        // beside the final USD 5 coupon, so it pays the clean strike plus
        // USD 5 two days out: 95 and 115 times exp(-0.03 * 2 / 365)
        // (rolled_maturity.py).
        assert!(
            (bullet_pv - 104.98274114460231).abs() < 1e-10,
            "{bullet_pv}"
        );
        assert!(
            (callable_pv - 94.984_384_845_116_38).abs() < 1e-10,
            "{callable_pv}"
        );
        let puttable_pv = pricer
            .price_at_oas(&with_put(110.0), &market, as_of, 0.0)
            .expect("maturity puttable price");
        assert!(
            (puttable_pv - 114.981_097_444_088_26).abs() < 1e-10,
            "{puttable_pv}"
        );

        // A par call pays USD 105 on the Monday, as the rolled payment does,
        // so both discount at 3% continuous plus 125 bp.
        let mut quoted = with_call(100.0);
        let dirty = pricer
            .price_at_oas(&quoted, &market, as_of, 125.0)
            .expect("rolled dirty price");
        assert!((dirty - 104.97555079214155).abs() < 1e-10, "{dirty}");

        // Under VALUATIONS-BONDS-02 §1, T+0 settlement on Saturday 2025-03-01
        // rolls ModifiedFollowing to Monday 2025-03-03 (the payment date).
        // Invert OAS on Friday 2025-02-28 (a business day with T+0 settlement
        // strictly before the rolled Monday payment).
        let friday = time::macros::date!(2025 - 02 - 28);
        let friday_discount = DiscountCurve::builder("USD-OIS")
            .base_date(friday)
            .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("friday discount curve");
        let friday_market = MarketContext::new()
            .insert(friday_discount)
            .expect("insert friday curve");
        let friday_dirty = pricer
            .price_at_oas(&quoted, &friday_market, friday, 125.0)
            .expect("friday rolled dirty price");
        quoted
            .instrument_pricing_overrides
            .market_quotes
            .quoted_dirty_price_currency = Some(friday_dirty);
        let implied = finstack_quant_valuations_core::instruments::Instrument::price_with_metrics(
            &quoted,
            &friday_market,
            friday,
            &[finstack_quant_valuations_core::metrics::MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(finstack_quant_valuations_core::pricer::ModelKey::Tree),
        )
        .expect("rolled-maturity OAS")
        .get_measures()["oas"];
        assert!(
            (implied - 0.0125).abs() < 1e-9,
            "rolled-maturity OAS {implied}"
        );
    }
}
