use super::compute::clear_price_driving_overrides;
use crate::bond::Bond;
use crate::bond::pricing::settlement::QuoteDateContext;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::pricer::ModelKey;

/// Price from Z-spread added to zero rates in the bond's compounding convention.
///
/// # Settlement origin
///
/// `as_of` is the **valuation/trade date**. The Z-spread is, by market
/// convention, a settlement-anchored quantity: [`ZSpreadCalculator`] solves it
/// with discounting and year-fractions measured from the bond's settlement
/// (`quote_date`), not from `as_of`. This inverter mirrors that exactly — it
/// derives the same `quote_date` internally via `QuoteDateContext` and
/// anchors all discounting there. As a result the documented round-trip
///
/// ```text
/// price_from_z_spread(bond, market, as_of, ZSpreadCalculator.solve(...)) == dirty
/// ```
///
/// holds for bullet bonds and for callable/putable bonds with a quoted clean
/// price that selects an explicit yield-to-worst workout path. An
/// option-bearing bond without that quoted workout price is rejected; use OAS
/// for model-based optional pricing. Bonds with a non-zero `settlement_days`
/// lag (`quote_date != as_of`) remain settlement-anchored. Callers must pass
/// the valuation date as `as_of`; workout selection and settlement are handled
/// here.
///
/// [`ZSpreadCalculator`]: crate::bond::ZSpreadCalculator
///
/// # Arguments
///
/// * `bond` - Bond whose future pricing cashflows, settlement convention, and
///   stated `quote_compounding` are used.
/// * `market` - Market context supplying the bond discount curve and schedule
///   dependencies.
/// * `as_of` - Valuation/trade date; the helper derives settlement internally.
/// * `z` - Annual z-spread as a decimal zero-rate shift under the bond's
///   contractual compounding convention.
///
/// # Errors
///
/// Returns an error when required curves or cashflows are unavailable, or
/// when an option-bearing bond has no quoted clean price from which to select
/// an explicit workout path.
pub fn price_from_z_spread(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    z: f64,
) -> finstack_quant_core::Result<f64> {
    BondZSpreadPricingKernel::new(bond, market, as_of)?.price(z)
}

/// Price from Option-Adjusted Spread using an explicit bond model.
///
/// The public API takes **decimal spread units** (`oas_decimal`), where
/// `0.01` corresponds to **100 basis points**. Internally, the tree
/// pricer continues to work in basis points for compatibility, so we
/// convert:
///
/// - `oas_bp = oas_decimal * 10_000.0`
///
/// This keeps all bond spread-style metrics on a consistent decimal
/// convention at the API surface while preserving existing internal
/// tree semantics.
///
/// # Arguments
///
/// * `bond` - Bond whose embedded tree-pricing configuration and contractual
///   cashflows are used for OAS valuation.
/// * `market` - Market context supplying the discount curve and tree inputs.
/// * `as_of` - Valuation date supplied to the short-rate tree pricer.
/// * `model` - Caller-selected bond model. `discounting` and `hazard_rate`
///   require a non-callable bond; `tree` and `rates_credit` value embedded
///   rights under their respective factor families.
/// * `oas_decimal` - Option-adjusted spread as a decimal, such as `0.01` for
///   100 basis points.
///
/// Deterministic return floors are first lowered into their daily effective
/// call schedule. Stochastic rates-credit pricing retains the floor
/// specification because its required redemption depends on the simulated
/// distribution path.
pub fn price_from_oas(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    model: ModelKey,
    oas_decimal: f64,
) -> finstack_quant_core::Result<f64> {
    Ok(bond
        .price_at_oas_for_model_outcome(model, market, as_of, oas_decimal)?
        .amount)
}

/// Price from Discount Margin for FRNs by adding DM (decimal) to the **discount rate**.
///
/// Cashflows are projected **unchanged** at the contractual quoted margin
/// (forward index + `spread_bp` from `FloatingCouponSpec`); the discount
/// margin is then applied as a constant spread on the discount side,
/// following the standard definition (Fabozzi; Bloomberg YAS): PV is
/// strictly **decreasing** in DM, and an FRN priced at par on a flat,
/// consistent curve has DM equal to its quoted margin.
///
/// The discounting mechanics are identical to [`price_from_z_spread`]: the
/// periodically-compounded zero rate is derived from the bond's discount
/// curve and each flow is re-discounted at `rate + dm` (see
/// `Compounding::spread_discount_factor`). This is therefore a **curve DM** — a spread
/// over the bond's *discount* curve. If the discount curve differs from the
/// projection index curve, the solved DM includes that discount/projection
/// basis.
///
/// This helper prices against the model PV, independent of any
/// price-from-quote override on the bond. It is used by the DM metric solver
/// that seeks a DM reproducing a quoted price, so it must not short-circuit
/// via the quote.
///
/// # Arguments
///
/// * `bond` - Floating-rate bond whose contractual cashflows are projected at
///   the quoted margin and re-discounted at the shifted rate.
/// * `market` - Market context supplying discounting and floating-rate reset
///   data.
/// * `as_of` - Valuation/trade date used for projection. Settlement is derived
///   internally once, and the returned dirty price is valued at settlement.
/// * `dm` - Annual discount margin as a decimal added to the discount rate
///   (`0.01` = 100 bp).
pub fn price_from_dm(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    dm: f64,
) -> finstack_quant_core::Result<f64> {
    let mut b = bond.clone();
    let saved_clean_px = b
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct;
    clear_price_driving_overrides(&mut b);
    // Preserve `quoted_clean_price_pct` so option-bearing FRNs can resolve their
    // workout path without short-circuiting PV (Z-spread kernel solves flows only).
    b.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = saved_clean_px;

    // DM discounting semantics apply only to bonds with floating coupons
    // (plain FRNs and amortizing floaters).
    if !b.has_floating_coupons() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "discount margin pricing requires a floating-rate bond; bond '{}' has no floating coupons",
            b.id.as_str()
        )));
    }
    // Coupons stay at the contractual quoted margin; the DM shifts the
    // discount rate via the shared Z-spread discounting mechanics.
    price_from_z_spread(&b, market, as_of, dm)
}

/// Price from par asset swap spread (decimal) for bullet or amortizing
/// fixed-rate bonds without custom cashflows (Decision #2 A1, Rec 13 §6):
///
/// ```text
/// P = N_0 + C_pv − F_amort − s · Ann_amort
/// ```
///
/// # Arguments
///
/// * `bond` - Fixed-coupon bullet or amortizing bond without custom cashflows.
/// * `curves` - Market context supplying discount and forward curves.
/// * `as_of` - Valuation date used to derive settlement and entitled flows.
/// * `asw_par` - Par asset swap spread as a decimal (e.g. `0.01` for 100 bp).
pub fn price_from_asw_par(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    asw_par: f64,
) -> Result<f64> {
    if bond.custom_cashflows.is_some() || !super::annuity::is_asw_fixed_spec(&bond.cashflow_spec) {
        return Err(finstack_quant_core::Error::Validation(
            "ASW par quotes require a deterministic fixed-coupon bond (bullet or amortizing) without custom cashflows"
                .to_string(),
        ));
    }
    if bond.has_exercise_rights() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "ASW par pricing for option-bearing bond '{}' requires an explicit quoted clean price to select a workout path; use OAS for model-based optional pricing",
            bond.id.as_str()
        )));
    }
    let quote_ctx = QuoteDateContext::new(bond, curves, as_of)?;
    let terms = super::annuity::build_asset_swap_terms(
        bond,
        curves,
        quote_ctx.quote_date,
        as_of,
        None,
        None,
        None,
    )?;
    terms.dirty_from_par_spread(asw_par)
}

/// Price from market (proceeds) asset swap spread (decimal) for bullet or
/// amortizing fixed-rate bonds without custom cashflows (Decision #2 B1):
///
/// ```text
/// P = (C_pv + A_pv) / [(A_pv + F_amort + s · Ann_amort) / N_0]
/// ```
///
/// PIK bonds are rejected (Decision #2 C1). Option-bearing bonds are rejected
/// because the workout path depends on the price being solved for.
pub(super) fn price_from_asw_market(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    asw_market: f64,
) -> Result<f64> {
    if bond.custom_cashflows.is_some() || !super::annuity::is_asw_fixed_spec(&bond.cashflow_spec) {
        return Err(finstack_quant_core::Error::Validation(
            "ASW market quotes require a deterministic fixed-coupon bond (bullet or amortizing) without custom cashflows"
                .to_string(),
        ));
    }
    if bond.has_exercise_rights() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "ASW market pricing for option-bearing bond '{}' requires an explicit quoted clean price to select a workout path; use OAS for model-based optional pricing",
            bond.id.as_str()
        )));
    }
    let quote_ctx = QuoteDateContext::new(bond, curves, as_of)?;
    let terms = super::annuity::build_asset_swap_terms(
        bond,
        curves,
        quote_ctx.quote_date,
        as_of,
        None,
        None,
        None,
    )?;
    terms.dirty_from_market_spread(asw_market)
}

/// Yield-to-worst at the quoted clean price and the cashflow path it selects.
///
/// Both are measured from the bond's quote/settlement date.
#[derive(Debug, Clone)]
pub(crate) struct WorkoutPath {
    /// Yield-to-worst (Street compounding) at the quoted clean price.
    pub(crate) yield_rate: f64,
    /// Holder cashflows of the worst exit path.
    pub(crate) flows: Vec<(Date, Money)>,
}

/// Workout path of a bond with exercise rights at its quoted clean price.
///
/// Returns `None` when the effective bond (return floor lowered into its call
/// schedule) has no call/put options or the bond carries no quoted clean
/// price.
///
/// # Arguments
///
/// * `bond` - Bond whose quoted clean price and exercise schedule are used.
/// * `curves` - Market context for the cashflow schedule and floor lowering.
/// * `as_of` - Valuation date; the quote date is derived from it.
/// * `flows` - Holder cashflows entitled at the quote date.
#[cfg(test)]
pub(crate) fn quoted_workout_path(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    flows: &[(Date, Money)],
) -> Result<Option<WorkoutPath>> {
    quoted_workout_path_with_dirty(bond, curves, as_of, flows, None)
}

/// Workout path of a bond with exercise rights under a non-circular
/// price-driving quote (clean price, dirty price, YTM, YTW, or precomputed
/// OAS dirty value), removing the clean/dirty-only trigger asymmetry
/// (VALUATIONS-BONDS-11 §1) without recursing through path-dependent spreads
/// (`quoted_z_spread`, `quoted_dm`, `quoted_i_spread`).
pub(crate) fn quoted_workout_path_with_dirty(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    flows: &[(Date, Money)],
    precomputed_dirty: Option<f64>,
) -> Result<Option<WorkoutPath>> {
    let effective_bond = bond.effective_for_pricing(curves, as_of)?;
    if !effective_bond
        .call_put
        .as_ref()
        .is_some_and(|cp| cp.has_options())
    {
        return Ok(None);
    }

    let quote_ctx = QuoteDateContext::new(bond, curves, as_of)?;
    let quotes = &bond.instrument_pricing_overrides.market_quotes;
    let dirty_amount = if let Some(clean_px) = quotes.quoted_clean_price_pct {
        quote_ctx.dirty_from_clean_pct(clean_px)?
    } else if let Some(dirty_px) = quotes.quoted_dirty_price_currency {
        dirty_px
    } else if let Some(dirty_px) = precomputed_dirty {
        dirty_px
    } else if quotes.quoted_ytm.is_some() || quotes.quoted_ytw.is_some() {
        let Some(dirty) = super::settlement_dirty_from_quote_overrides(
            bond,
            curves,
            as_of,
            bond.default_pricing_model(),
            None,
        )?
        else {
            return Ok(None);
        };
        dirty
    } else {
        return Ok(None);
    };

    let dirty_now = Money::from_model_value(dirty_amount, bond.notional.currency())?;
    let schedule = effective_bond.full_cashflow_schedule(curves, as_of)?;
    let (yield_rate, flows) = super::solve_ytw_from_flows(
        &effective_bond,
        curves,
        flows,
        quote_ctx.quote_date,
        dirty_now,
        &schedule,
    )?;

    Ok(Some(WorkoutPath { yield_rate, flows }))
}

/// Maturity-aware initial Brent bracket half-width, in decimal units.
///
/// The bracket scales from `base_bracket_bp` at zero maturity to twice that
/// at 30 years and beyond (`base × (1 + min(years/30, 1))`), capped at
/// `max_bracket_bp`. Years are measured ACT/365F from `as_of` to maturity;
/// this is a numerical heuristic, independent of the coupon day count.
///
/// # Arguments
///
/// * `bond` - Bond whose maturity sets the horizon.
/// * `as_of` - Quote/settlement date the horizon starts from; on or after
///   maturity the base bracket is returned.
/// * `base_bracket_bp` - Half-width in basis points for a zero-length horizon.
/// * `max_bracket_bp` - Maximum half-width in basis points after scaling.
fn maturity_scaled_bracket(
    bond: &Bond,
    as_of: Date,
    base_bracket_bp: f64,
    max_bracket_bp: f64,
) -> finstack_quant_core::Result<f64> {
    if as_of >= bond.maturity {
        return Ok(base_bracket_bp / 10_000.0);
    }
    let years = finstack_quant_core::dates::DayCount::Act365F
        .year_fraction(as_of, bond.maturity, DayCountContext::default())?
        .max(0.0);
    let maturity_scale = 1.0 + (years / 30.0).min(1.0);
    Ok((base_bracket_bp * maturity_scale).min(max_bracket_bp) / 10_000.0)
}

/// Z-spread repricing kernel: the bond's spread cashflows (the quoted workout
/// path for option-bearing bonds) with their year fractions and base discount
/// factors from the quote date, cached once for repeated spread repricing.
pub(crate) struct BondZSpreadPricingKernel {
    pub(crate) quote_date: Date,
    cached_flows: Vec<(f64, f64, f64)>,
    compounding: finstack_quant_core::math::Compounding,
}

impl BondZSpreadPricingKernel {
    pub(crate) fn new(
        bond: &Bond,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Self> {
        Self::new_with_dirty(bond, curves, as_of, None)
    }

    pub(crate) fn new_with_dirty(
        bond: &Bond,
        curves: &MarketContext,
        as_of: Date,
        precomputed_dirty: Option<f64>,
    ) -> finstack_quant_core::Result<Self> {
        if bond.quote_compounding == finstack_quant_core::math::Compounding::Simple {
            return Err(finstack_quant_core::Error::Validation(
                "bond Z-spread requires continuous or periodic quote compounding".into(),
            ));
        }
        let quote_ctx = QuoteDateContext::new(bond, curves, as_of)?;
        let flows = quote_ctx.entitled_flows(bond, curves, as_of)?;
        let quote_date = quote_ctx.quote_date;
        let spread_flows = match quoted_workout_path_with_dirty(
            bond,
            curves,
            as_of,
            &flows,
            precomputed_dirty,
        )? {
            Some(workout) => workout.flows,
            None if bond.has_exercise_rights() => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Z-spread pricing for option-bearing bond '{}' requires an explicit quoted clean price to select a workout path; use OAS for model-based optional pricing",
                    bond.id.as_str()
                )));
            }
            None => flows,
        };
        let disc = curves.get_discount(&bond.discount_curve_id)?;
        let cached_flows = spread_flows
            .iter()
            .filter(|(date, _)| *date > quote_date)
            .map(
                |(date, amount)| -> finstack_quant_core::Result<(f64, f64, f64)> {
                    let t = disc.time_between_dates(quote_date, *date)?;
                    let df_base = disc.df_between_dates(quote_date, *date)?;
                    Ok((t, df_base, amount.amount()))
                },
            )
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        Ok(Self {
            quote_date,
            cached_flows,
            compounding: bond.quote_compounding,
        })
    }

    pub(crate) fn price(&self, z: f64) -> finstack_quant_core::Result<f64> {
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for (t, df_base, amount) in &self.cached_flows {
            let df_z = self.compounding.spread_discount_factor(*df_base, *t, z)?;
            pv.add(*amount * df_z)?;
        }
        pv.get_total()
    }
    pub(crate) fn is_monotone_non_negative(&self) -> bool {
        let mut has_positive = false;
        for &(t, _, amount) in &self.cached_flows {
            if amount < 0.0 {
                return false;
            }
            if t > 0.0 && amount > 0.0 {
                has_positive = true;
            }
        }
        has_positive
    }

    pub(crate) fn spread_domain_lower(&self) -> f64 {
        match self.compounding {
            finstack_quant_core::math::Compounding::Periodic(m) => {
                // For periodic spread_discount_factor: base zero rate z_0 satisfies
                // 1 + (z_0 + s)/m > 0  =>  s > -m - z_0. Compute the strictest bound
                // across all future flows.
                let m_f = f64::from(m.get());
                let mut lower = -10.0_f64;
                for &(t, df_base, _) in &self.cached_flows {
                    if t > 0.0 && df_base > 0.0 {
                        let base_zero = m_f * (df_base.powf(-1.0 / (m_f * t)) - 1.0);
                        lower = lower.max(-m_f - base_zero + 1e-7);
                    }
                }
                lower
            }
            finstack_quant_core::math::Compounding::Continuous
            | finstack_quant_core::math::Compounding::Simple => -10.0,
        }
    }
}

/// Solve `kernel.price(s) = target` for the additive spread `s` (decimal).
///
/// For monotone non-negative cashflows (VALUATIONS-BONDS-12 §4), constructs an
/// explicit domain-checked sign-changing bracket before invoking Brent; for
/// signed cashflow strips, runs bounded Brent inside the compounding domain.
/// Verifies the returned spread against an explicit dirty-price residual gate.
///
/// # Arguments
///
/// * `bond` - Bond whose maturity scales the initial bracket.
/// * `kernel` - Spread repricing kernel; its PV is decreasing in the spread.
/// * `target` - Dirty target value in currency at the kernel's quote date.
/// * `bracket_from` - Date from which the bracket's maturity horizon is measured.
/// * `base_bracket_bp` - Bracket half-width in basis points at zero horizon.
/// * `max_bracket_bp` - Cap on the scaled bracket half-width, in basis points.
/// * `tolerance` - Brent tolerance on the spread axis (decimal).
pub(crate) fn solve_kernel_spread(
    bond: &Bond,
    kernel: &BondZSpreadPricingKernel,
    target: f64,
    bracket_from: Date,
    base_bracket_bp: f64,
    max_bracket_bp: f64,
    tolerance: f64,
) -> finstack_quant_core::Result<f64> {
    if !target.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "spread target dirty price must be finite, got {target}"
        )));
    }
    let bracket = maturity_scaled_bracket(bond, bracket_from, base_bracket_bp, max_bracket_bp)?;
    // Cap the finite ordered search bracket at -70% (intersected with the
    // exact compounding domain) so unphysical 100x-par targets fail instead
    // of solving at a degenerate near-singularity spread.
    let domain_lower = kernel.spread_domain_lower().max(-0.70);
    let eval_residual =
        |z: f64| -> finstack_quant_core::Result<f64> { Ok(kernel.price(z)? - target) };
    let solved = if kernel.is_monotone_non_negative() {
        if target <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "spread target dirty price for non-negative cashflows must be positive, got {target}"
            )));
        }
        let start = 0.0_f64.max(domain_lower + 1e-6);
        let f_start = eval_residual(start)?;
        if f_start.abs() <= 1e-14 * target.abs().max(1.0) {
            start
        } else {
            let (lo, hi) = if f_start > 0.0 {
                let mut lo = start;
                let mut step = bracket.max(0.01);
                let mut hi = (start + step).min(100.0);
                let mut found = false;
                for _ in 0..40 {
                    if eval_residual(hi)? <= 0.0 {
                        found = true;
                        break;
                    }
                    lo = hi;
                    step *= 2.0;
                    hi = (hi + step).min(100.0);
                    if hi >= 100.0 {
                        found = eval_residual(hi)? <= 0.0;
                        break;
                    }
                }
                if !found {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "spread target dirty price {target} could not be bracketed above {start}"
                    )));
                }
                (lo, hi)
            } else {
                let mut hi = start;
                let mut step = bracket.max(0.01);
                let mut lo = (start - step).max(domain_lower);
                let mut found = false;
                for _ in 0..40 {
                    if eval_residual(lo)? >= 0.0 {
                        found = true;
                        break;
                    }
                    hi = lo;
                    if lo <= domain_lower {
                        break;
                    }
                    step *= 2.0;
                    lo = (lo - step).max(domain_lower);
                }
                if !found {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "spread target dirty price {target} exceeds the achievable price within \
                         the spread domain (s_min={domain_lower:.6})"
                    )));
                }
                (lo, hi)
            };
            BrentSolver::new(tolerance, 100)?.solve_in_bracket(eval_residual, lo, hi)?
        }
    } else {
        BrentSolver::new(tolerance, 100)?.solve(
            eval_residual,
            0.0_f64.max(domain_lower + 1e-6),
            domain_lower,
            100.0,
            bracket,
            25,
        )?
    };
    // Post-solve dirty price residual gate (VALUATIONS-BONDS-12 §4).
    let repriced = kernel.price(solved)?;
    let residual = (repriced - target).abs();
    let tol = 1e-7
        * target
            .abs()
            .max(bond.notional.amount().abs() * 1e-12)
            .max(1.0);
    if !solved.is_finite() || !repriced.is_finite() || residual > tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "spread solver failed dirty-price residual gate: repriced={repriced}, target={target}, residual={residual} > tol={tol}"
        )));
    }
    Ok(solved)
}
