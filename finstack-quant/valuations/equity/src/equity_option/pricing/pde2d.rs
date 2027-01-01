//! Equity option Heston PDE pricer using 2D Modified Craig-Sneyd ADI finite
//! differences.
//!
//! Solves the Heston PDE in (log-spot, variance) coordinates on a tensor-product
//! grid using the Modified Craig-Sneyd (MCS) ADI splitting scheme. Heston model
//! parameters are sourced from required market scalars.

use crate::equity_option::pricing::{ModelInputs, PdeGreeks, stochastic_vol_inputs};
use crate::equity_option::types::EquityOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

use finstack_quant_models::pde::{Grid1D, Grid2D, HestonPde, McsStepper, PdeSolution2D, Solver2D};
use finstack_quant_models::types::{OptionContractParams, OptionType};
use finstack_quant_models::volatility::heston::HestonParams;

/// Check the unscaled option on the same fixing clock as the PDE.
fn checked_pde_value(
    value: f64,
    contract: &OptionContractParams,
) -> finstack_quant_core::Result<f64> {
    let t = contract.time_to_expiry;
    let prepaid = contract.spot * (-contract.dividend_yield * t).exp();
    let discounted_strike = contract.strike * (-contract.rate * t).exp();
    if !prepaid.is_finite()
        || prepaid <= 0.0
        || !discounted_strike.is_finite()
        || discounted_strike <= 0.0
    {
        return Err(finstack_quant_core::Error::Validation(
            "Heston option bounds are unrepresentable".into(),
        ));
    }
    let lower = contract.option_type.intrinsic(prepaid, discounted_strike);
    let upper = match contract.option_type {
        OptionType::Call => prepaid,
        OptionType::Put => discounted_strike,
    };
    if !(lower..=upper).contains(&value) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Heston PDE result {value} violates European option bounds [{lower}, {upper}]"
        )));
    }
    Ok(value)
}

/// Sinh-concentrated axis on `[lower, upper]` with a node exactly at `node`.
///
/// The nodes follow the map of [`Grid1D::sinh_concentrated`],
/// `center + d * sinh(xi)` with `d = intensity * (upper - lower)`, but `xi` is
/// spaced evenly on each side of `node` separately, so `node` is itself a
/// grid point. The price is read off the solution at such a node: a bilinear
/// read-off between nodes carries an error of the same order as the scheme
/// that moves with the position of the point inside its cell from one grid
/// to the next. The two spacings differ by one part in `n`, which keeps the
/// axis as smooth as the plain map.
///
/// # Errors
///
/// Returns the [`Grid1D::from_points`] error when the nodes are not finite
/// and strictly increasing, which includes a `node` outside `[lower, upper)`.
fn sinh_axis_through(
    (lower, upper): (f64, f64),
    n: usize,
    (center, intensity): (f64, f64),
    node: f64,
) -> finstack_quant_core::Result<(Grid1D, usize)> {
    if n < 3 || !lower.is_finite() || !upper.is_finite() || !(lower..upper).contains(&node) {
        return Err(finstack_quant_core::Error::Validation(
            "invalid Heston PDE axis or query node".into(),
        ));
    }
    let d = intensity * (upper - lower);
    let to_xi = |x: f64| ((x - center) / d).asinh();
    let (xi_lower, xi_node, xi_upper) = (to_xi(lower), to_xi(node), to_xi(upper));
    let last = n - 1;
    // Index of `node`: its share of the transformed range, kept off both
    // edges unless it is the lower edge itself.
    let split = if node > lower {
        let share = (xi_node - xi_lower) / (xi_upper - xi_lower);
        ((share * last as f64).round() as usize).clamp(1, last - 1)
    } else {
        0
    };
    let mut points = Vec::with_capacity(n);
    for i in 0..n {
        let xi = if i < split {
            xi_lower + (xi_node - xi_lower) * (i as f64 / split as f64)
        } else {
            xi_node + (xi_upper - xi_node) * ((i - split) as f64 / (last - split) as f64)
        };
        points.push(center + d * xi.sinh());
    }
    if let Some(first) = points.first_mut() {
        *first = lower;
    }
    if let Some(end) = points.last_mut() {
        *end = upper;
    }
    if let Some(at_node) = points.get_mut(split) {
        *at_node = node;
    }
    Ok((Grid1D::from_points(points)?, split))
}

/// Equity option pricer using 2D ADI PDE (Modified Craig-Sneyd) with Heston
/// stochastic volatility dynamics.
///
/// Solves the Heston PDE on a tensor-product (log-spot x variance) grid.
/// Heston parameters are read from market scalars using the same convention
/// as `EquityOptionHestonFourierPricer`.
pub(crate) struct EquityOptionHestonPdePricer {
    /// Number of spatial grid points along the x (log-spot) axis.
    space_points_x: usize,
    /// Number of spatial grid points along the v (variance) axis.
    space_points_v: usize,
    /// Number of time steps.
    time_steps: usize,
}

impl Default for EquityOptionHestonPdePricer {
    fn default() -> Self {
        Self {
            space_points_x: 200,
            space_points_v: 80,
            time_steps: 100,
        }
    }
}

/// A settled value, or the unit option and its Heston parameters.
enum UnitProblem {
    Settled(Money),
    Live(OptionContractParams, HestonParams, f64),
}

/// Unit value of the option: known without a grid, or a solved one.
enum UnitSolution {
    /// Zero volatility of variance: the closed form.
    Known(f64),
    Solved(Box<SolvedHeston>),
}

/// Solution in carry-adjusted log-spot and the node of the query state.
struct SolvedHeston {
    solution: PdeSolution2D,
    /// Index of the initial log-spot on the x axis.
    spot_node: usize,
    /// Index of the initial variance on the y axis.
    variance_node: usize,
    /// `exp(-q T)`, which turns the solved function into the price.
    carry: f64,
}

impl SolvedHeston {
    fn unit_price(&self) -> f64 {
        let ny = self.solution.get_grid().ny();
        self.solution.get_values()[self.spot_node * ny + self.variance_node] * self.carry
    }

    /// First and second log-spot derivative of the unit price at the query
    /// state, with the variance held at its initial value.
    fn log_spot_derivatives(&self) -> finstack_quant_core::Result<(f64, f64)> {
        let grid = self.solution.get_grid();
        let (first, second) = self.solution.derivatives(
            grid.x().points()[self.spot_node],
            grid.y().points()[self.variance_node],
        )?;
        Ok((first * self.carry, second * self.carry))
    }
}

impl EquityOptionHestonPdePricer {
    /// Raw full-precision present value via the 2D Heston PDE.
    fn price_raw_internal(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let context = PricingErrorContext::from_instrument(inst).model(ModelKey::PdeAdi2D);
        let (contract, params, payment_scale) = match Self::unit_problem(inst, market, as_of)? {
            UnitProblem::Settled(value) => return Ok(value.amount()),
            UnitProblem::Live(contract, params, payment_scale) => (contract, params, payment_scale),
        };
        let price = self
            .price_unit(&contract, &params)
            .map_err(|error| PricingError::from_core(error, context))?
            * payment_scale;
        Ok(price * inst.quantity)
    }

    /// Price the equity option via the 2D Heston PDE.
    fn price_internal(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<Money, PricingError> {
        let context = PricingErrorContext::from_instrument(inst).model(ModelKey::PdeAdi2D);
        let raw = self.price_raw_internal(inst, market, as_of)?;
        Money::from_model_value(raw, inst.currency)
            .map_err(|error| PricingError::from_core(error, context))
    }

    /// Price, delta and gamma from one solved grid, or `None` when the option's
    /// value needs no grid.
    pub(crate) fn greeks(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<PdeGreeks>> {
        let UnitProblem::Live(contract, params, payment_scale) =
            Self::unit_problem(inst, market, as_of)?
        else {
            return Ok(None);
        };
        let UnitSolution::Solved(solved) = self.solve_unit(&contract, &params)? else {
            return Ok(None);
        };
        let (d1, d2) = solved.log_spot_derivatives()?;
        Ok(Some(PdeGreeks::from_log_spot(
            checked_pde_value(solved.unit_price(), &contract)? * payment_scale,
            (d1 * payment_scale, d2 * payment_scale),
            contract.spot,
            inst.quantity,
        )))
    }

    fn unit_problem(
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<UnitProblem, PricingError> {
        let (spot, r, q, t, payment_scale) =
            match stochastic_vol_inputs(inst, market, as_of, ModelKey::PdeAdi2D, "Heston PDE")? {
                ModelInputs::Settled(pv) => return Ok(UnitProblem::Settled(pv)),
                ModelInputs::Live(inputs) => (
                    inputs.spot,
                    inputs.r,
                    inputs.q,
                    inputs.t_vol,
                    inputs.payment_scale(),
                ),
            };
        let context = PricingErrorContext::from_instrument(inst).model(ModelKey::PdeAdi2D);
        let contract = OptionContractParams {
            spot,
            rate: r,
            dividend_yield: q,
            time_to_expiry: t,
            strike: inst.strike,
            option_type: inst.option_type,
        };
        finstack_quant_valuations_core::instruments::pricing::heston_market::validate_stochastic_vol_clock(
            market,
            finstack_quant_core::market_data::context::StochasticVolModelKind::Heston,
            &inst.underlying_ticker,
            as_of,
            inst.day_count,
        )
        .map_err(|e| PricingError::from_core(e, context.clone()))?;
        let params = finstack_quant_valuations_core::instruments::pricing::heston_market::heston_params_from_market_strict(
            market,
            &inst.underlying_ticker,
        )
            .map_err(|error| PricingError::from_core(error, context))?;
        Ok(UnitProblem::Live(contract, params, payment_scale))
    }

    fn price_unit(
        &self,
        contract: &OptionContractParams,
        params: &HestonParams,
    ) -> finstack_quant_core::Result<f64> {
        let value = match self.solve_unit(contract, params)? {
            UnitSolution::Known(value) => value,
            UnitSolution::Solved(solved) => solved.unit_price(),
        };
        checked_pde_value(value, contract)
    }

    fn solve_unit(
        &self,
        contract: &OptionContractParams,
        params: &HestonParams,
    ) -> finstack_quant_core::Result<UnitSolution> {
        use finstack_quant_core::Error;
        contract.validate()?;
        params.validate()?;
        let t = contract.time_to_expiry;
        if t <= 0.0 {
            return Err(Error::Validation(
                "live Heston PDE requires positive fixing time".into(),
            ));
        }
        if params.get_vol_of_vol() == 0.0 {
            // The common Heston entry point evaluates the deterministic
            // integrated-variance Black expectation without Fourier inversion.
            return Ok(UnitSolution::Known(
                finstack_quant_models::closed_form::heston_price(contract, params)?,
            ));
        }

        let (v0, theta, kappa, vol_of_vol) = (
            params.get_v0(),
            params.get_theta(),
            params.get_kappa(),
            params.get_vol_of_vol(),
        );
        let r = contract.rate;
        let q = contract.dividend_yield;
        let x = kappa * t;
        let d = -(-x).exp_m1();
        let integrated = HestonPde::integrated_variance(params, t)?;
        let drift = (r - q) * t;
        let margin = drift.abs() + 0.5 * integrated;
        let log_tail = 6.0 * integrated.sqrt();
        let log_spot = contract.spot.ln();
        let log_strike = contract.strike.ln();
        let x_min = log_spot.min(log_strike) - 20.0_f64.ln().max(log_tail) - margin;
        let x_max = log_spot.max(log_strike) + 10.0_f64.ln().max(log_tail) + margin;
        if !integrated.is_finite()
            || integrated <= 0.0
            || !margin.is_finite()
            || [log_spot, log_strike, log_spot + drift]
                .iter()
                .any(|&x| !(x_min < x && x < x_max))
        {
            return Err(Error::Validation(
                "unrepresentable Heston PDE log-spot domain".into(),
            ));
        }
        let x_intensity = 0.1 * 200.0_f64.ln() / (x_max - x_min);
        let (gx, spot_node) = sinh_axis_through(
            (x_min, x_max),
            self.space_points_x,
            (log_spot, x_intensity),
            log_spot,
        )?;

        // Separate maxima of the two CIR variance terms. Form the standard
        // deviation directly to avoid squaring a large volatility.
        let a = if d <= 0.5 { d * (1.0 - d) } else { 0.25 };
        let sd = vol_of_vol
            * (v0.sqrt() * (a / kappa).sqrt())
                .hypot((0.5 * theta).sqrt() * (d / kappa).sqrt() * d.sqrt());
        let v_max = 1.5_f64
            .max(5.0 * theta)
            .max(1.5 * v0)
            .max(v0.max(theta) + 6.0 * sd);
        if !sd.is_finite() || !v_max.is_finite() || v_max <= v0 {
            return Err(Error::Validation(
                "unrepresentable Heston PDE variance domain".into(),
            ));
        }
        let (gv, variance_node) = sinh_axis_through(
            (0.0, v_max),
            self.space_points_v,
            (theta.min(v0), 0.025),
            v0,
        )?;

        // Work in log(S_t) - (r-q)t. This keeps the initial query at log(S)
        // and removes deterministic transport exactly, avoiding large drift
        // error on wide grids. The terminal strike and price scale transform
        // by exp(-(r-q)T) and exp(-qT), respectively.
        let strike = contract.strike * (-drift).exp();
        if !strike.is_finite() || strike <= 0.0 || !(x_min < strike.ln() && strike.ln() < x_max) {
            return Err(Error::Validation(
                "unrepresentable carry-adjusted Heston strike".into(),
            ));
        }

        // Retain the zero-variance equation qualified on 2026-11-25 in
        // goldens/generators/quantlib/pde.py. Linear extrapolation there lost
        // second-order convergence for the Feller-violating reference case.
        let pde = HestonPde::new(
            *params,
            0.0,
            0.0,
            strike,
            contract.option_type == OptionType::Call,
        )?;
        let solver = Solver2D::new(
            Grid2D::new(gx, gv)?,
            McsStepper::with_damping(2, self.time_steps),
        );
        Ok(UnitSolution::Solved(Box::new(SolvedHeston {
            solution: solver.solve(&pde, t)?,
            spot_node,
            variance_node,
            carry: (-q * t).exp(),
        })))
    }
}

impl Pricer for EquityOptionHestonPdePricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::EquityOption, ModelKey::PdeAdi2D)
    }

    fn is_canonical_kernel(&self) -> bool {
        true
    }

    #[tracing::instrument(
        name = "equity_option.heston_pde2d.price_dyn",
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
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::VolSurface;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::{ExerciseStyle, OptionType};
    use finstack_quant_valuations_core::instruments::SettlementType;
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("month"), day)
            .expect("valid date")
    }

    fn market(as_of: Date) -> MarketContext {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, 0.740_818_220_681_717_9)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let surface = VolSurface::builder("SPX-VOL")
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&[0.20])
            .build()
            .expect("surface");
        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
    }

    fn option(expiry: Date) -> EquityOption {
        EquityOption::builder()
            .id(InstrumentId::new("EQ-OPT-PDE-TEST"))
            .underlying_ticker("SPX".to_string())
            .strike(100.0)
            .option_type(OptionType::Call)
            .exercise_style(ExerciseStyle::European)
            .expiry(expiry)
            .quantity(100.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .settlement(SettlementType::Cash)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("equity option")
    }

    #[test]
    fn heston_pde_rejects_future_discrete_dividend() {
        let as_of = date(2025, 1, 1);
        let mut inst = option(date(2026, 1, 1));
        inst.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 7, 1),
                date(2025, 7, 1),
                finstack_quant_core::money::Money::new(
                    2.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];

        let err = EquityOptionHestonPdePricer::default()
            .price_internal(&inst, &market(as_of), as_of)
            .expect_err("Heston PDE must reject discrete dividends");
        let msg = err.to_string();
        assert!(
            msg.contains("discrete dividends"),
            "unexpected error message: {msg}"
        );
    }

    #[test]
    fn heston_pde_rejects_any_violation_of_the_unit_price_bounds() {
        let contract = OptionContractParams {
            spot: 100.0,
            strike: 80.0,
            rate: 0.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
            time_to_expiry: 1.0,
        };
        for value in [
            f64::NAN,
            f64::INFINITY,
            20.0_f64.next_down(),
            100.0_f64.next_up(),
        ] {
            assert!(checked_pde_value(value, &contract).is_err());
        }
        for value in [20.0, 75.0, 100.0] {
            assert_eq!(checked_pde_value(value, &contract).unwrap(), value);
        }
    }

    #[test]
    fn heston_pde_domain_covers_high_carry_and_the_put_mirror() {
        let params = HestonParams::new(0.01, 1.0, 0.01, 0.1, 0.0).unwrap();
        let pricer = EquityOptionHestonPdePricer::default();
        // Discounted intrinsic lower bounds and independent QuantLib 1.43
        // AnalyticHestonEngine prices (192-node Gauss-Laguerre) in USD.
        for (option_type, strike, rate, lower, reference) in [
            (
                OptionType::Call,
                1200.0,
                0.30,
                40.25551795856327,
                40.82148727953654,
            ),
            (
                OptionType::Put,
                4.0,
                -0.36,
                46.392937774711896,
                48.52914174540544,
            ),
        ] {
            let contract = OptionContractParams {
                spot: 100.0,
                strike,
                rate,
                dividend_yield: 0.0,
                time_to_expiry: 10.0,
                option_type,
            };
            let price = pricer.price_unit(&contract, &params).unwrap();
            assert!(
                price >= lower && lower > 40.0,
                "price={price}, lower={lower}"
            );
            assert!(
                (price - reference).abs() < 0.05,
                "price={price}, reference={reference}"
            );
        }
    }

    #[test]
    fn heston_pde_uses_the_deterministic_integrated_variance_limit_before_grid_setup() {
        let params = HestonParams::new(0.0, 1.0, 0.04, 0.0, -0.7).unwrap();
        let contract = OptionContractParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.02,
            dividend_yield: 0.01,
            time_to_expiry: 1.0,
            option_type: OptionType::Put,
        };
        let pricer = EquityOptionHestonPdePricer {
            time_steps: 0,
            ..Default::default()
        };
        // QuantLib BlackCalculator with integrated deterministic variance
        // 0.01471517764685769. The direct deterministic limit is analytic.
        let price = pricer
            .price_unit(&contract, &params)
            .expect("deterministic variance");
        assert!((price - 4.288105031670086).abs() < 1e-12, "put {price}");
    }

    fn variance_market(v0: f64) -> MarketContext {
        let as_of = date(2025, 1, 1);
        market(as_of)
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "SPX".into(),
                    base_date: as_of,
                    day_count: DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                            v0,
                            kappa: 2.0,
                            theta: 0.04,
                            vol_of_vol: 0.3,
                            rho: -0.7,
                        },
                },
            )
            .expect("Heston block")
    }

    #[test]
    fn heston_pde_zero_start_matches_independent_fourier_prices() {
        // MODELS-NUMERICAL-017 Fourier references for the two correlation
        // signs with attainable zero. One basis point of spot in unit USD.
        let contract = OptionContractParams {
            spot: 100.,
            strike: 100.,
            time_to_expiry: 1.,
            rate: 0.03,
            dividend_yield: 0.01,
            option_type: OptionType::Call,
        };
        for (rho, target) in [(-0.7, 5.946_991_261_045), (0.7, 5.693_517_412_518)] {
            let params = HestonParams::new(0., 1.5, 0.04, 0.5, rho).expect("zero-start Heston");
            let price = EquityOptionHestonPdePricer::default()
                .price_unit(&contract, &params)
                .expect("zero variance query");
            assert!((price - target).abs() < 0.01, "rho={rho} price={price}");
        }
    }

    #[test]
    fn heston_pde_includes_low_and_high_initial_variance() {
        let as_of = date(2025, 1, 1);
        let mut inst = option(date(2026, 1, 1));
        inst.quantity = 1.0;
        let mut previous = 0.0;
        // QuantLib 1.43 AnalyticHestonEngine, 192 Gauss-Laguerre nodes,
        // one-year call, USD per share, 3% continuous rate.
        for (v0, expected) in [
            (0.0001, 7.4169071828355415),
            (0.0009, 7.458396614074749),
            (0.0011, 7.468730051093531),
            (0.04, 9.242521073959066),
            (1.4, 31.320047649988567),
            (1.6, 33.19933161396894),
            (2.0, 36.59056835416767),
        ] {
            let actual = EquityOptionHestonPdePricer::default()
                .price_internal(&inst, &variance_market(v0), as_of)
                .expect("PDE price")
                .amount();
            // A money tolerance plus a relative stress allowance on a unit
            // option. This detects the old state substitution (4+ at v0=2).
            assert!(
                (actual - expected).abs() < 0.10 + 0.005 * expected,
                "v0={v0}: PDE={actual}, Fourier={expected}"
            );
            assert!(
                actual > previous + 1e-6,
                "initial variance must not be silently clamped: v0={v0}, PV={actual}, previous={previous}"
            );
            previous = actual;
        }
    }

    // QuantLib 1.43 AnalyticHestonEngine, 192 Gauss-Laguerre nodes,
    // USD for 100 SPX calls. The primary PDE tolerance is 0.1 bp of spot
    // exposure, quartered at each doubling for second-order convergence.
    const SPX_PREMIUM: f64 = 44_214.359_003_161_546;

    fn reference_case_price(pricer: EquityOptionHestonPdePricer) -> f64 {
        let as_of = date(2026, 4, 30);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (30.0, 0.301_194_211_912_202_1)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_price("SPX-SPOT", MarketScalar::unitless(5000.0).expect("spot"))
            .insert_price(
                "SPX-DIVYIELD",
                MarketScalar::unitless(0.015).expect("div yield"),
            )
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "SPX".into(),
                    base_date: as_of,
                    day_count: DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                            v0: 0.04,
                            kappa: 1.5,
                            theta: 0.05,
                            vol_of_vol: 0.5,
                            rho: -0.7,
                        },
                },
            )
            .expect("Heston block");
        let mut inst = option(date(2027, 4, 30));
        inst.strike = 5000.0;
        inst.div_yield_id = Some("SPX-DIVYIELD".into());
        pricer
            .price_internal(&inst, &market, as_of)
            .expect("SPX PDE price")
            .amount()
    }

    #[test]
    fn heston_pde_production_and_doubled_grids_match_quantlib() {
        let production = reference_case_price(EquityOptionHestonPdePricer::default());
        let doubled = reference_case_price(EquityOptionHestonPdePricer {
            space_points_x: 400,
            space_points_v: 160,
            time_steps: 200,
        });
        assert!(
            (production - SPX_PREMIUM).abs() < 5.0,
            "production {production}"
        );
        assert!((doubled - SPX_PREMIUM).abs() < 1.25, "doubled {doubled}");
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn heston_pde_converges_at_second_order_from_production_grid() {
        let production = reference_case_price(EquityOptionHestonPdePricer::default());
        let doubled = reference_case_price(EquityOptionHestonPdePricer {
            space_points_x: 400,
            space_points_v: 160,
            time_steps: 200,
        });
        let quadrupled = reference_case_price(EquityOptionHestonPdePricer {
            space_points_x: 800,
            space_points_v: 320,
            time_steps: 400,
        });
        let err_prod = (production - SPX_PREMIUM).abs();
        let err_doubled = (doubled - SPX_PREMIUM).abs();
        let err_quad = (quadrupled - SPX_PREMIUM).abs();
        assert!(err_prod < 5.0, "production {production} vs {SPX_PREMIUM}");
        assert!(err_doubled < 1.25, "doubled {doubled} vs {SPX_PREMIUM}");
        assert!(
            err_quad < 0.3125,
            "quadrupled {quadrupled} vs {SPX_PREMIUM}"
        );

        let error_ratio_1 = err_prod / err_doubled;
        let error_ratio_2 = err_doubled / err_quad;
        assert!(
            error_ratio_1 >= 3.2 && error_ratio_2 >= 3.2,
            "expected >=3.2x error reduction per doubling against QuantLib {SPX_PREMIUM}: \
             errors [{err_prod}, {err_doubled}, {err_quad}], ratios ({error_ratio_1}, {error_ratio_2})"
        );
        let richardson_ratio = (production - doubled) / (doubled - quadrupled);
        assert!(
            (3.2..4.8).contains(&richardson_ratio),
            "prices [{production}, {doubled}, {quadrupled}] change by Richardson ratio {richardson_ratio}"
        );
    }

    #[test]
    fn heston_pde_low_and_high_variance_mesh_refinement() {
        let as_of = date(2025, 1, 1);
        let mut inst = option(date(2026, 1, 1));
        inst.quantity = 1.0;
        // Include attainable-zero-variance dynamics (sigma=.6 violates the
        // Feller condition) as well as a high-initial-variance stress.
        // Positive v0 uses the same QuantLib engine as the initial variance panel.
        // QuantLib 1.44.1 rejects v0=0. At that exact edge the references
        // are independent Lewis half-shift Fourier integrals evaluated offline
        // in NumPy over [0, 1024] with 192 Gauss-Legendre nodes per 16-wide
        // panel. The 128-node [0, 512] estimates agree within 1e-12.
        for (v0, sigma, expected) in [
            (0.0, 0.3, 7.411703362814521),
            (0.0, 0.6, 7.03181927109388),
            (0.0001, 0.3, 7.4169071828355415),
            (0.0001, 0.6, 7.036563021522993),
            (2.0, 0.3, 36.59056835416767),
        ] {
            let market = variance_market(v0)
                .insert_stochastic_vol_model(
                    finstack_quant_core::market_data::context::StochasticVolModel {
                        underlying: "SPX".into(),
                        base_date: as_of,
                        day_count: DayCount::Act365F,
                        parameters:
                            finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                                v0,
                                kappa: 2.0,
                                theta: 0.04,
                                vol_of_vol: sigma,
                                rho: -0.7,
                            },
                    },
                )
                .expect("Heston block");
            let evaluate = |nx, nv, nt| {
                EquityOptionHestonPdePricer {
                    space_points_x: nx,
                    space_points_v: nv,
                    time_steps: nt,
                }
                .price_internal(&inst, &market, as_of)
                .expect("refined PDE")
                .amount()
            };
            let coarse = evaluate(160, 80, 100);
            let time_refined = evaluate(160, 80, 200);
            let space_refined = evaluate(320, 160, 200);
            assert!(
                (time_refined - coarse).abs() < 0.05,
                "time refinement v0={v0}: {coarse} -> {time_refined}"
            );
            assert!(
                (space_refined - time_refined).abs() < 0.15,
                "space refinement v0={v0}: {time_refined} -> {space_refined}"
            );
            assert!(
                (space_refined - expected).abs() < 0.10,
                "refined v0={v0}: PDE={space_refined}, Fourier={expected}"
            );
        }
    }

    /// Ten years at slow mean reversion with the spot at the strike. The
    /// references are Fourier integrals of the Heston characteristic function
    /// evaluated offline in NumPy, per share. Doubling every grid dimension
    /// must cut both errors by well over half, as a second-order scheme does.
    #[test]
    fn heston_pde_delta_and_gamma_converge_at_second_order() {
        let contract = OptionContractParams {
            spot: 100.0,
            rate: 0.04,
            dividend_yield: 0.015,
            time_to_expiry: 10.0,
            strike: 100.0,
            option_type: OptionType::Call,
        };
        let params = HestonParams::new(0.16, 0.05, 0.09, 0.4, -0.4).expect("valid parameters");
        let errors = |pricer: EquityOptionHestonPdePricer| {
            let UnitSolution::Solved(solved) = pricer.solve_unit(&contract, &params).unwrap()
            else {
                panic!("positive volatility of variance needs a grid");
            };
            let greeks = PdeGreeks::from_log_spot(
                solved.unit_price(),
                solved.log_spot_derivatives().unwrap(),
                contract.spot,
                1.0,
            );
            [
                (greeks.delta - 0.736437870376).abs(),
                (greeks.gamma - 0.00300797526812).abs(),
            ]
        };
        let production = errors(EquityOptionHestonPdePricer::default());
        let doubled = errors(EquityOptionHestonPdePricer {
            space_points_x: 400,
            space_points_v: 160,
            time_steps: 200,
        });
        for (production, doubled) in production.into_iter().zip(doubled) {
            assert!(
                3.0 * doubled < production,
                "production {production}, doubled {doubled}"
            );
        }
    }
}
