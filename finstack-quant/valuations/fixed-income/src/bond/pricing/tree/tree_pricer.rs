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
use finstack_quant_models::trees::short_rate_tree::TreeCalibrationResult;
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
            if let Some(spec) = bond.cashflow_spec.floating_coupon_spec() {
                let calendar = finstack_quant_core::dates::calendar_by_id_strict(
                    spec.rate_spec
                        .fixing_calendar_id
                        .as_deref()
                        .unwrap_or(&spec.schedule.calendar_id),
                )?;
                if spec
                    .rate_spec
                    .compounding
                    .is_some_and(|method| method.is_overnight())
                {
                    use finstack_quant_core::dates::DateExt;
                    if let Some(last) = schedule
                        .get_meta()
                        .projected_fixings
                        .iter()
                        .map(|fixing| fixing.date)
                        .filter(|&d| d >= origin)
                        .max()
                    {
                        horizon = horizon.max(last.add_business_days(1, calendar)?);
                    }
                } else {
                    for flow in schedule.get_flows() {
                        let (Some(reset), Some(accrual)) =
                            (flow.get_reset_date(), flow.get_accrual().as_ref())
                        else {
                            continue;
                        };
                        if reset < origin || flow.get_date() < origin {
                            continue;
                        }
                        let (_, maturity, _) =
                            finstack_quant_cashflows::builder::term_index_interval(
                                spec.rate_spec.index_id.as_str(),
                                spec.rate_spec.index_tenor,
                                spec.rate_spec.index_day_count,
                                reset,
                                (
                                    accrual.get_start(),
                                    accrual.get_end(),
                                    flow.get_accrual_factor(),
                                ),
                                calendar,
                            )?;
                        horizon = horizon.max(maturity);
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
        let contractual = bond.call_put.as_ref().is_some_and(|schedule| {
            schedule
                .calls
                .iter()
                .chain(&schedule.puts)
                .any(|option| option.start <= date && date <= option.end)
        });
        let floored = bond.return_floor.as_ref().is_some_and(|floor| {
            if date >= bond.maturity {
                return false;
            }
            match floor.window {
                crate::bond::ProtectionWindow::Full => date > bond.issue_date,
                crate::bond::ProtectionWindow::From(start) => date >= start,
                crate::bond::ProtectionWindow::Between { start, end } => {
                    start <= date && date <= end
                }
            }
        });
        contractual || floored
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
            | TreeModelChoice::BlackKarasinski { sigma, .. }
            | TreeModelChoice::HoLee { sigma } => *sigma == 0.0,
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

    fn effective_steps_for_model(
        &self,
        bond: &Bond,
        as_of: Date,
        day_count: finstack_quant_core::dates::DayCount,
        model: &TreeModelChoice,
    ) -> usize {
        if !matches!(
            model,
            TreeModelChoice::BlackDermanToy { .. } | TreeModelChoice::BlackKarasinski { .. }
        ) {
            return self.config.tree_steps;
        }

        let Some(call_put) = bond.call_put.as_ref() else {
            return self.config.tree_steps;
        };
        if !call_put.has_options() {
            return self.config.tree_steps;
        }

        // Window endpoints drive the step-count alignment, at the dates on
        // which those exercises settle. Interior coupon dates are also
        // exercise dates (see `BondValuator::exercise_candidates`) but fall on
        // the regular coupon grid, which uniform steps already approximate well.
        let exercise_times: Vec<f64> = call_put
            .calls
            .iter()
            .flat_map(|call| [call.start, call.end])
            .chain(call_put.puts.iter().flat_map(|put| [put.start, put.end]))
            .filter(|date| *date > as_of && *date < bond.maturity)
            .filter_map(|date| BondValuator::exercise_settlement(bond, date).ok())
            .filter_map(|date| {
                day_count
                    .year_fraction(
                        as_of,
                        date,
                        finstack_quant_core::dates::DayCountContext::default(),
                    )
                    .ok()
            })
            .collect();
        if exercise_times.is_empty() {
            return self.config.tree_steps;
        }

        let Ok(time_to_maturity) = day_count.year_fraction(
            as_of,
            bond.maturity,
            finstack_quant_core::dates::DayCountContext::default(),
        ) else {
            return self.config.tree_steps;
        };
        if time_to_maturity <= 0.0 {
            return self.config.tree_steps;
        }

        // Search up to 4x the configured steps, capped at 1,000 but never
        // below the configured count.
        let max_steps = self
            .config
            .tree_steps
            .saturating_mul(4)
            .min(1000)
            .max(self.config.tree_steps);
        (self.config.tree_steps..=max_steps)
            .min_by(|a, b| {
                let score = |steps: usize| {
                    exercise_times
                        .iter()
                        .map(|time| {
                            let raw = time / time_to_maturity * steps as f64;
                            (raw - raw.round()).abs()
                        })
                        .fold(0.0_f64, f64::max)
                };
                score(*a)
                    .partial_cmp(&score(*b))
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.cmp(b))
            })
            .unwrap_or(self.config.tree_steps)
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
                    discount_curve.day_count(),
                )?,
            )));
        }
        let time_to_maturity = discount_curve.day_count().year_fraction(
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
            let mut targets = build_daily_bond_rates_credit_targets(
                discount_curve.as_ref(),
                hc.as_ref(),
                as_of,
                horizon_date,
                self.config.tree_steps,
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
        if self.uses_deterministic_short_rate() {
            let schedule = tree_bond.full_cashflow_schedule(market_context, as_of)?;
            return Ok(pricer(PreparedTree::Deterministic(
                Self::deterministic_short_rate_valuator(
                    &tree_bond,
                    market_context,
                    as_of,
                    &schedule,
                    discount_curve.day_count(),
                )?,
            )));
        }

        let calibration_curve = if discount_curve.base_date() < as_of {
            Cow::Owned(discount_curve.condition(as_of)?)
        } else {
            Cow::Borrowed(discount_curve.as_ref())
        };

        let prepared = match self.config.tree_model.clone() {
            TreeModelChoice::HullWhite { kappa, sigma } => {
                let hw_config = HullWhiteTreeConfig {
                    kappa,
                    sigma,
                    steps: self.config.tree_steps,
                    volatility: None,
                    compounding: self.config.tree_compounding,
                };
                // Thread coupon and call/put dates into the tree grid so
                // exercise decisions and cashflows land exactly on nodes,
                // and build the valuator on the tree's (non-uniform) grid.
                let schedule = tree_bond.full_cashflow_schedule(market_context, as_of)?;
                let (mandatory, prepared_schedule) = BondValuator::mandatory_grid_times_and_data(
                    &tree_bond,
                    &schedule,
                    as_of,
                    discount_curve.day_count(),
                )?;
                let tree = HullWhiteTree::calibrate(
                    hw_config,
                    calibration_curve.as_ref(),
                    time_to_maturity,
                    &mandatory,
                )?;
                let time_grid = tree.time_grid().to_vec();
                let valuator = BondValuator::new_with_prepared_schedule(
                    tree_bond.into_owned(),
                    market_context,
                    as_of,
                    time_grid,
                    discount_curve.day_count(),
                    &schedule,
                    prepared_schedule,
                )?;
                PreparedTree::HullWhite(tree, valuator)
            }
            model @ TreeModelChoice::BlackDermanToy { sigma } => {
                let tree_steps = self.effective_steps_for_model(
                    &tree_bond,
                    as_of,
                    discount_curve.day_count(),
                    &model,
                );
                let tree_config = ShortRateTreeConfig::bdt(tree_steps, sigma)
                    .with_compounding(self.config.tree_compounding);
                let mut tree = ShortRateTree::new(tree_config);
                tree.calibrate(calibration_curve.as_ref(), time_to_maturity)?;
                validate_calibration_quality("BDT", tree.calibration_result())?;
                let valuator = BondValuator::new(
                    tree_bond.into_owned(),
                    market_context,
                    as_of,
                    time_to_maturity,
                    tree_steps,
                )?;
                PreparedTree::ShortRate { tree, valuator }
            }
            model @ TreeModelChoice::BlackKarasinski { sigma, kappa } => {
                // Same uniform grid and exercise-date step alignment as BDT;
                // only the lattice differs.
                let tree_steps = self.effective_steps_for_model(
                    &tree_bond,
                    as_of,
                    discount_curve.day_count(),
                    &model,
                );
                let tree_config = ShortRateTreeConfig::black_karasinski(tree_steps, sigma, kappa)
                    .with_compounding(self.config.tree_compounding);
                let mut tree = ShortRateTree::new(tree_config);
                tree.calibrate(calibration_curve.as_ref(), time_to_maturity)?;
                validate_calibration_quality("Black-Karasinski", tree.calibration_result())?;
                let valuator = BondValuator::new(
                    tree_bond.into_owned(),
                    market_context,
                    as_of,
                    time_to_maturity,
                    tree_steps,
                )?;
                PreparedTree::ShortRate { tree, valuator }
            }
            TreeModelChoice::HoLee { sigma } => {
                let tree_config = ShortRateTreeConfig {
                    steps: self.config.tree_steps,
                    volatility: sigma,
                    mean_reversion: 0.0,
                    compounding: self.config.tree_compounding,
                    ..Default::default()
                };
                let mut tree = ShortRateTree::new(tree_config);
                tree.calibrate(calibration_curve.as_ref(), time_to_maturity)?;
                let valuator = BondValuator::new(
                    tree_bond.into_owned(),
                    market_context,
                    as_of,
                    time_to_maturity,
                    self.config.tree_steps,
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
                let oas = LatticeSpread {
                    bp: oas_bp,
                    compounding,
                    in_factor: *spread_in_factor,
                };
                let config = BondLsmcConfig::for_bond(bond, oas, self.credit_factor)?;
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
            PreparedTree::ShortRate { tree, valuator } => {
                tree.price(oas_bp, compounding, valuator)?
            }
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

/// Reject a lognormal short-rate tree whose calibration missed the curve.
///
/// `model` names the lattice ("BDT", "Black-Karasinski") in the error.
fn validate_calibration_quality(
    model: &str,
    quality: Option<&TreeCalibrationResult>,
) -> Result<()> {
    let quality = quality.ok_or_else(|| {
        Error::Internal(format!(
            "{model} calibration quality is unavailable after calibration"
        ))
    })?;

    if quality.is_acceptable() {
        return Ok(());
    }

    Err(Error::Validation(format!(
        "{model} calibration quality is unacceptable: max_error_bp={:.6}, max_error_step={}",
        quality.max_error_bp, quality.max_error_step
    )))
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
    use finstack_quant_models::trees::short_rate_tree::TreeCalibrationResult;

    #[test]
    fn bdt_calibration_quality_rejects_large_error() {
        let poor = TreeCalibrationResult {
            max_error_bp: 1.25,
            max_error_step: 4,
        };

        let err = validate_calibration_quality("BDT", Some(&poor))
            .expect_err("poor BDT calibration should be rejected");
        let msg = err.to_string();

        assert!(
            msg.contains("BDT calibration quality is unacceptable"),
            "unexpected error: {msg}"
        );
    }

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
            .build()
            .expect("rolled-maturity test bond");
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
        quoted
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(99.97555079214155);
        let implied = finstack_quant_valuations_core::instruments::Instrument::price_with_metrics(
            &quoted,
            &market,
            as_of,
            &[finstack_quant_valuations_core::metrics::MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(finstack_quant_valuations_core::pricer::ModelKey::Tree),
        )
        .expect("rolled-maturity OAS")
        .measures["oas"];
        assert!(
            (implied - 0.0125).abs() < 1e-9,
            "rolled-maturity OAS {implied}"
        );
    }
}
