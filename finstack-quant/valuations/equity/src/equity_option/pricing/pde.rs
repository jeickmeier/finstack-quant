//! Equity option PDE pricer using 1D Crank-Nicolson finite differences.
//!
//! Solves the Black-Scholes PDE in log-spot coordinates on a sinh-concentrated
//! grid. Supports both European and American exercise via post-step projection.

use crate::equity_option::pricing::{ModelInputs, has_future_discrete_dividends, model_inputs};
use crate::equity_option::types::EquityOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

use finstack_quant_models::pde::{BlackScholesPde, Grid1D, PdeSolution, Solver1D};
use finstack_quant_models::types::OptionType;

/// Price, delta and gamma of a whole trade, read from one solved grid.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PdeGreeks {
    pub(crate) price: f64,
    pub(crate) delta: f64,
    pub(crate) gamma: f64,
}

impl PdeGreeks {
    /// Convert a unit price and its first two log-spot derivatives.
    pub(super) fn from_log_spot(
        price: f64,
        (first, second): (f64, f64),
        spot: f64,
        quantity: f64,
    ) -> Self {
        Self {
            price: price * quantity,
            delta: first / spot * quantity,
            gamma: (second - first) / (spot * spot) * quantity,
        }
    }
}

/// A trade and the log-spot grid solved for it.
pub(crate) struct SolvedGrid {
    solution: PdeSolution,
    premium: f64,
    parity_spot: f64,
    payment_scale: f64,
    spot: f64,
    quantity: f64,
}

impl SolvedGrid {
    /// Grid of the solution, for solving another state on the same nodes.
    pub(crate) fn grid(&self) -> &Grid1D {
        self.solution.get_grid()
    }

    fn unit_price(&self) -> f64 {
        self.premium
    }

    /// Price, delta and gamma at the trade's spot.
    pub(crate) fn greeks(&self) -> finstack_quant_core::Result<PdeGreeks> {
        let (first, second) = self.solution.derivatives(self.spot.ln())?;
        Ok(PdeGreeks::from_log_spot(
            self.unit_price(),
            (
                first * self.payment_scale + self.parity_spot,
                second * self.payment_scale + self.parity_spot,
            ),
            self.spot,
            self.quantity,
        ))
    }
}

/// Result of the pricer: a value that needs no grid, or a solved grid.
enum PdeOutcome {
    /// Observed exercise, or zero volatility.
    Known(f64),
    Solved(SolvedGrid),
}

/// Equity option pricer using 1D PDE (Crank-Nicolson) with Black-Scholes dynamics.
///
/// Solves the BS PDE on a log-spot grid concentrated near the strike. Supports
/// European and American exercise styles (American via extrapolated projections).
pub(crate) struct EquityOptionPdePricer {
    /// Number of spatial grid points.
    space_points: usize,
    /// Number of time steps.
    time_steps: usize,
}

impl Default for EquityOptionPdePricer {
    fn default() -> Self {
        Self {
            space_points: 200,
            time_steps: 100,
        }
    }
}

impl EquityOptionPdePricer {
    /// Raw full-precision present value via the 1D Black-Scholes PDE.
    fn price_raw_internal(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        match self.solve(inst, market, as_of, None)? {
            PdeOutcome::Known(value) => Ok(value),
            PdeOutcome::Solved(solved) => Ok(solved.unit_price() * inst.quantity),
        }
    }

    /// Price the equity option via the 1D Black-Scholes PDE.
    fn price_internal(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<Money, PricingError> {
        let raw = self.price_raw_internal(inst, market, as_of)?;
        Money::from_model_value(raw, inst.currency).map_err(|error| {
            PricingError::from_core(
                error,
                PricingErrorContext::from_instrument(inst).model(ModelKey::PdeCrankNicolson1D),
            )
        })
    }

    /// Solve the option's grid, or return `None` when its value needs none.
    ///
    /// `grid` replaces the option's own log-spot grid. Differences between
    /// solves on one grid do not carry the error of moving the nodes.
    pub(crate) fn solve_grid(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
        grid: Option<&Grid1D>,
    ) -> finstack_quant_core::Result<Option<SolvedGrid>> {
        Ok(match self.solve(inst, market, as_of, grid)? {
            PdeOutcome::Known(_) => None,
            PdeOutcome::Solved(solved) => Some(solved),
        })
    }

    fn solve(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
        grid: Option<&Grid1D>,
    ) -> std::result::Result<PdeOutcome, PricingError> {
        let model = ModelKey::PdeCrankNicolson1D;
        let inputs = match model_inputs(inst, market, as_of, model, || {
            if matches!(inst.exercise_style, ExerciseStyle::Bermudan) {
                return Err(PricingError::model_failure_with_context(
                    "EquityOption PDE1D does not support Bermudan exercise; use a tree model",
                    PricingErrorContext::from_instrument(inst).model(model),
                ));
            }
            if matches!(inst.exercise_style, ExerciseStyle::American)
                && has_future_discrete_dividends(inst, as_of)
            {
                return Err(PricingError::model_failure_with_context(
                    "EquityOption PDE1D does not support American exercise with discrete \
                     dividends; use the discrete-dividend tree model",
                    PricingErrorContext::from_instrument(inst).model(model),
                ));
            }
            Ok(())
        })? {
            ModelInputs::Settled(pv) => return Ok(PdeOutcome::Known(pv.amount())),
            ModelInputs::Live(inputs) => inputs,
        };
        let spot = inputs.spot;
        let r = inputs.r;
        let q = inputs.q;
        let sigma = inputs.sigma;
        let t = inputs.t_vol;
        let payment_scale = inputs.payment_scale();

        let is_call = matches!(inst.option_type, OptionType::Call);

        let american = matches!(inst.exercise_style, ExerciseStyle::American);
        let wrap = |err| {
            PricingError::from_core(err, PricingErrorContext::from_instrument(inst).model(model))
        };
        if american && inputs.payment_date != inst.expiry {
            return Err(wrap(finstack_quant_core::Error::Validation(
                "American 1D PDE does not support a separate payment_date after expiry".into(),
            )));
        }
        if !(t > 0. && t.is_finite() && spot > 0. && spot.is_finite()) {
            return Err(wrap(finstack_quant_core::Error::Validation(
                "live PDE needs positive finite spot and model horizon".into(),
            )));
        }
        let prepaid = spot * (-q * t).exp();
        let discounted_strike = inst.strike * (-r * t).exp();
        if ![prepaid, discounted_strike]
            .iter()
            .all(|x| x.is_finite() && *x > 0.)
        {
            return Err(wrap(finstack_quant_core::Error::Validation(
                "unresolved PDE premium bounds".into(),
            )));
        }
        let immediate = inst.option_type.intrinsic(spot, inst.strike);
        let lower = inst.option_type.intrinsic(prepaid, discounted_strike);
        let upper = if is_call { prepaid } else { discounted_strike };
        // Solve the European OTM leg. Evaluate the deterministic part
        // exactly so discretizing carry cannot erode a tiny time value.
        // Both log-spot derivatives of the parity term are the signed
        // prepaid spot, hence it contributes no spot gamma.
        let parity = !american && lower > 0.;
        let pde = BlackScholesPde::new(sigma, r, q, inst.strike, is_call ^ parity).map_err(wrap)?;
        let parity_spot = if parity {
            if is_call { prepaid } else { -prepaid }
        } else {
            0.
        };
        let check = |price: f64| {
            let (lower, upper) = if american {
                (
                    lower.max(immediate),
                    upper.max(if is_call { spot } else { inst.strike }),
                )
            } else {
                (lower, upper)
            };
            if !price.is_finite() || !(lower..=upper).contains(&price) {
                return Err(wrap(finstack_quant_core::Error::Validation(format!(
                    "PDE unit premium {price} outside [{lower}, {upper}]"
                ))));
            }
            Ok(price)
        };

        if sigma == 0.0 {
            let price = deterministic_price(
                spot,
                inst.strike,
                r,
                q,
                t,
                is_call,
                matches!(inst.exercise_style, ExerciseStyle::American),
            );
            return Ok(PdeOutcome::Known(
                check(price)? * payment_scale * inst.quantity,
            ));
        }

        // Grid: span both ln(spot) and ln(strike), including deterministic
        // drift as well as a 5σ√t + σ²t/2 margin even when volatility is very
        // small, concentrated near the strike (payoff kink).
        let spread = log_spot_domain_spread(sigma, r, q, t);
        let ln_spot = spot.ln();
        let ln_strike = inst.strike.ln();
        let x_min = ln_spot.min(ln_strike) - spread;
        let x_max = ln_spot.max(ln_strike) + spread;

        let grid = grid
            .cloned()
            .map_or_else(
                || Grid1D::sinh_concentrated(x_min, x_max, self.space_points, ln_strike, 0.1),
                Ok,
            )
            .map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    PricingErrorContext::from_instrument(inst).model(ModelKey::PdeCrankNicolson1D),
                )
            })?;

        if !(grid.x_min() < ln_spot.min(ln_strike) && grid.x_max() > ln_spot.max(ln_strike)) {
            return Err(wrap(finstack_quant_core::Error::Validation(
                "PDE axis must strictly contain spot and strike".into(),
            )));
        }

        // Build solver, optionally with American exercise
        let solver = match inst.exercise_style {
            ExerciseStyle::American => {
                // Interior payoff values for strict post-step comparison
                let payoff_values: Vec<f64> = grid.points()[1..grid.n() - 1]
                    .iter()
                    .map(|&x| finstack_quant_models::pde::PdeProblem1D::terminal_condition(&pde, x))
                    .collect();

                // Project after each receiving step on N, 2N and 4N
                // intervals, restarting four-step damping at maturity
                // independently for each layer.
                Solver1D::builder()
                    .grid(grid)
                    .damped_crank_nicolson(4, self.time_steps)
                    .american(payoff_values)
                    .build()
            }
            // European: Damped Crank-Nicolson start-up (4 fully-implicit steps, then CN)
            // damps the high-frequency error component injected by the payoff
            // kink at the strike (Rannacher 1984; Giles & Carter 2006), which
            // plain CN propagates undamped. Measured at the production
            // defaults (200 sinh points, 100 steps) the effect on PV and gamma
            // is small, but the damped scheme is the configuration the
            // tight-tolerance reference tests already use, at negligible cost.
            _ => Solver1D::builder()
                .grid(grid)
                .damped_crank_nicolson(4, self.time_steps)
                .build(),
        }
        .map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(inst).model(ModelKey::PdeCrankNicolson1D),
            )
        })?;

        let solution = solver.solve(&pde, t).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(inst).model(ModelKey::PdeCrankNicolson1D),
            )
        })?;
        let premium = solution.interpolate(ln_spot).map_err(|err| {
            PricingError::from_core(err, PricingErrorContext::from_instrument(inst).model(model))
        })?;
        let premium = if parity {
            if premium < 0. || premium > prepaid.min(discounted_strike) {
                return Err(wrap(finstack_quant_core::Error::Validation(
                    "PDE OTM parity leg violates price bounds".into(),
                )));
            }
            lower + premium
        } else {
            premium
        };
        let premium = check(if american && immediate > premium {
            immediate
        } else {
            premium
        })?;
        Ok(PdeOutcome::Solved(SolvedGrid {
            premium: premium * payment_scale,
            parity_spot: parity_spot * payment_scale,
            payment_scale,
            solution,
            spot,
            quantity: inst.quantity,
        }))
    }
}

/// Exact discounted payoff when spot follows deterministic risk-neutral carry.
/// For American exercise the maximum occurs at an endpoint or at the single
/// stationary point of S exp(-q t) - K exp(-r t).
fn deterministic_price(
    spot: f64,
    strike: f64,
    rate: f64,
    dividend: f64,
    maturity: f64,
    is_call: bool,
    american: bool,
) -> f64 {
    let direction = if is_call { 1.0 } else { -1.0 };
    let exercise_value = |time: f64| {
        (direction * (spot * (-dividend * time).exp() - strike * (-rate * time).exp())).max(0.0)
    };
    let mut price = exercise_value(maturity);
    if american {
        price = price.max(exercise_value(0.0));
        let rate_spread = rate - dividend;
        if dividend != 0.
            && rate_spread != 0.
            && rate != 0.
            && rate.is_sign_positive() == dividend.is_sign_positive()
        {
            let log_ratio = (rate.abs().ln() - dividend.abs().ln()) + (strike.ln() - spot.ln());
            let stationary_time = log_ratio / rate_spread;
            if stationary_time > 0.0 && stationary_time < maturity {
                price = price.max(exercise_value(stationary_time));
            }
        }
    }
    price
}

fn log_spot_domain_spread(sigma: f64, r: f64, q: f64, t: f64) -> f64 {
    5.0 * sigma * t.sqrt() + ((r - q) * t).abs() + 0.5 * sigma * sigma * t
}

impl Pricer for EquityOptionPdePricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::EquityOption, ModelKey::PdeCrankNicolson1D)
    }

    fn is_canonical_kernel(&self) -> bool {
        true
    }

    #[tracing::instrument(
        name = "equity_option.pde1d.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let equity_option = expect_inst::<EquityOption>(instrument, InstrumentType::EquityOption)?;

        let pv = self.price_internal(equity_option, market, as_of)?;

        Ok(ValuationResult::stamped(equity_option.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let equity_option = expect_inst::<EquityOption>(instrument, InstrumentType::EquityOption)?;
        let raw = self.price_raw_internal(equity_option, market, as_of)?;
        Ok((raw, equity_option.currency))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use time::{Duration, macros::date};

    #[test]
    fn low_volatility_pde_mesh_refinement_converges_to_vanilla_limit() {
        let as_of = date!(2025 - 01 - 06);
        let mut option = EquityOption::example().unwrap();
        option.expiry = as_of + Duration::days(365);
        option.strike = 100.0;
        option.quantity = 1.0;
        option.div_yield_id = None;
        let curve = DiscountCurve::builder(option.discount_curve_id.clone())
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_price(
                option.spot_id.as_str(),
                MarketScalar::unitless(100.0).expect("valid scalar"),
            );
        // QuantLib 1.43 BlackCalculator, USD per share at 5% carry.
        for (volatility, reference) in [
            (0.04, 5.07438210183441),
            (0.02, 4.880966697012735),
            (0.01, 4.877057602069679),
        ] {
            option.instrument_pricing_overrides = option
                .instrument_pricing_overrides
                .with_implied_volatility(volatility);
            let coarse = EquityOptionPdePricer {
                space_points: 100,
                time_steps: 100,
            }
            .price_internal(&option, &market, as_of)
            .unwrap()
            .amount();
            let fine = EquityOptionPdePricer {
                space_points: 400,
                time_steps: 400,
            }
            .price_internal(&option, &market, as_of)
            .unwrap()
            .amount();
            let coarse_error = (coarse - reference).abs();
            let fine_error = (fine - reference).abs();
            assert!(
                fine_error < coarse_error,
                "vol={volatility}: coarse={coarse_error}, fine={fine_error}"
            );
            assert!(fine_error < 5e-4, "vol={volatility}: error={fine_error}");
        }
    }

    #[test]
    fn log_spot_domain_spread_includes_half_variance_term() {
        // ADR 09 §3: 5w + |(r - q)T| + w^2/2 with w = 0.5 * sqrt(4) = 1.0 gives 5.62.
        let spread = log_spot_domain_spread(0.5, 0.05, 0.02, 4.0);
        assert!((spread - 5.62).abs() < 1e-12, "spread={spread}");

        let as_of = date!(2025 - 01 - 06);
        let mut option = EquityOption::example().unwrap();
        option.expiry = as_of + Duration::days(1460); // 4.0 Act365F years
        option.strike = 100.0;
        option.quantity = 1.0;
        option.div_yield_id = Some("DIV".into());
        option.instrument_pricing_overrides = option
            .instrument_pricing_overrides
            .with_implied_volatility(0.5);
        let curve = DiscountCurve::builder(option.discount_curve_id.clone())
            .base_date(as_of)
            .knots([(0.0, 1.0), (4.0, 0.818_730_753_077_981_8)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_price(
                option.spot_id.as_str(),
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price("DIV", MarketScalar::unitless(0.02).expect("valid scalar"));

        // Offline Black-Scholes reference: S=K=100, r=5%, q=2%, sigma=50%, T=4.0.
        let reference = 38.789_286_012_359;
        let price = EquityOptionPdePricer {
            space_points: 200,
            time_steps: 100,
        }
        .price_internal(&option, &market, as_of)
        .expect("pde price")
        .amount();
        assert!(
            (price - reference).abs() < 1e-2,
            "price={price}, reference={reference}"
        );
    }

    #[test]
    fn pde1d_greeks_scale_by_payment_date_discount_ratio() {
        let as_of = date!(2025 - 01 - 06);
        let expiry = as_of + Duration::days(365);
        let payment_date = expiry + Duration::days(365);
        let mut at_expiry = EquityOption::example().unwrap();
        at_expiry.expiry = expiry;
        at_expiry.strike = 100.0;
        at_expiry.quantity = 100.0;
        at_expiry.div_yield_id = None;
        at_expiry.instrument_pricing_overrides = at_expiry
            .instrument_pricing_overrides
            .with_implied_volatility(0.20);
        let mut delayed = at_expiry.clone();
        delayed.payment_date = Some(payment_date);

        // Flat 10% continuous rate: D(V,P)/D(V,E) = exp(-0.10) = 0.9048374180359595.
        let payment_scale = 0.904_837_418_035_959_5_f64;
        let curve = DiscountCurve::builder(at_expiry.discount_curve_id.clone())
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.904_837_418_035_959_5),
                (2.0, 0.818_730_753_077_981_8),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_price(
                at_expiry.spot_id.as_str(),
                MarketScalar::unitless(100.0).expect("valid scalar"),
            );

        let pricer = EquityOptionPdePricer::default();
        let g_exp = pricer
            .solve_grid(&at_expiry, &market, as_of, None)
            .unwrap()
            .unwrap()
            .greeks()
            .unwrap();
        let g_del = pricer
            .solve_grid(&delayed, &market, as_of, None)
            .unwrap()
            .unwrap()
            .greeks()
            .unwrap();

        assert!((g_del.price / g_exp.price - payment_scale).abs() < 1e-12);
        assert!((g_del.delta / g_exp.delta - payment_scale).abs() < 1e-12);
        assert!((g_del.gamma / g_exp.gamma - payment_scale).abs() < 1e-12);
    }
}
