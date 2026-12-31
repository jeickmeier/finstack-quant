//! Terminal structural equity and target-default calibrations.
use super::{AssetDynamics, MertonBarrierType, MertonModel};
use crate::closed_form::{bs_greeks, bs_price};
use crate::types::{OptionMarketParams, OptionType};
use finstack_quant_core::math::special_functions::{log_norm_cdf, standard_normal_inv_cdf};
use finstack_quant_core::math::{scale_mul_exp, scaled::ScaledFloat};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Acceptance limits for the two observed equity quantities.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonEquityControls {
    /// Positive count of allowed candidate repricings.
    pub max_iterations: usize,
    /// Inclusive absolute value error divided by observed market capitalization.
    pub value_rel_tol: f64,
    /// Inclusive absolute volatility error divided by observed equity volatility.
    pub vol_rel_tol: f64,
}

/// Acceptance evidence from the actual fitted asset state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonEquityDiagnostics {
    /// Count of candidate repricings, including the accepted one.
    pub iterations: usize,
    /// Absolute price error relative to observed equity.
    pub value_relative_error: f64,
    /// Absolute volatility error relative to observed equity volatility.
    pub vol_relative_error: f64,
}

/// Drift used to infer a terminal default barrier.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MertonPdMeasure {
    /// Use the model's continuously compounded risk-free rate.
    RiskNeutral,
    /// Use the firm's expected return while retaining its pricing rate.
    Physical {
        /// Annual decimal asset return before continuous payouts.
        asset_drift: f64,
    },
}

/// Measure and acceptance limit for terminal default inversion.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonPdControls {
    /// Law under which the target is quoted.
    pub measure: MertonPdMeasure,
    /// Inclusive finite nonnegative absolute log-probability error on the smaller tail.
    pub log_tail_tolerance: f64,
}

/// Acceptance evidence for a represented debt barrier.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonPdDiagnostics {
    /// Measure used for both inversion and repricing.
    pub measure: MertonPdMeasure,
    /// Absolute error in log PD up to 50% PD, otherwise in log survival.
    pub log_tail_error: f64,
}

fn numerical(error: Error) -> Error {
    Error::Computation(format!("Merton calibration: {error}"))
}

fn positive(value: f64, field: &str) -> Result<f64> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(Error::Computation(format!(
            "Merton {field} cannot be represented as a finite positive number"
        )))
    }
}

fn valid_tolerance(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}

impl MertonModel {
    fn equity_market(&self, horizon: f64) -> OptionMarketParams {
        OptionMarketParams {
            spot: self.asset_value,
            strike: self.debt_barrier,
            rate: self.risk_free_rate,
            dividend_yield: self.payout_rate,
            volatility: self.asset_vol,
            time_to_expiry: horizon,
            option_type: OptionType::Call,
        }
    }

    fn equity_delta(market: &OptionMarketParams) -> Result<f64> {
        let greeks = bs_greeks(market)
            .map_err(numerical)?
            .ok_or_else(|| Error::Computation("Merton equity delta is undefined".into()))?;
        positive(greeks.get_delta(), "equity delta")
    }

    /// Reprice equity as a Black–Scholes call on assets with the selected debt barrier.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Finite positive years to the terminal debt payment.
    ///
    /// Returns market capitalization in asset units and annualized decimal equity volatility.
    /// Both require terminal geometric Brownian assets and a representable positive price and delta.
    pub fn implied_equity(&self, horizon: f64) -> Result<(f64, f64)> {
        if !(horizon.is_finite() && horizon > 0.0) {
            return Err(Error::Validation(
                "implied_equity: horizon must be > 0 and finite".into(),
            ));
        }
        if !matches!(self.barrier_type, MertonBarrierType::Terminal)
            || !matches!(self.dynamics, AssetDynamics::GeometricBrownian)
        {
            return Err(Error::Validation("implied_equity requires geometric Brownian dynamics with a terminal default barrier".into()));
        }
        let market = self.equity_market(horizon);
        let price = positive(bs_price(&market).map_err(numerical)?, "equity price")?;
        let delta = Self::equity_delta(&market)?;
        let volatility = ScaledFloat::new(self.asset_vol)
            .mul_scaled(ScaledFloat::new(self.asset_value))
            .mul_scaled(ScaledFloat::new(delta))
            .div_scaled(ScaledFloat::new(price))
            .checked_value()
            .map_err(numerical)?;
        Ok((price, positive(volatility, "equity volatility")?))
    }

    /// Infer terminal GBM assets and report both observed-equity residuals at acceptance.
    ///
    /// # Arguments
    ///
    /// * `equity_value` - Positive observed market capitalization in firm currency.
    /// * `equity_vol` - Positive annualized decimal equity volatility.
    /// * `total_debt` - Explicit positive terminal liability barrier in the same currency.
    /// * `risk_free_rate` - Continuously compounded annual risk-free rate as a decimal.
    /// * `payout_rate` - Continuous annual decimal payout yield on firm assets.
    /// * `maturity` - Positive years to the debt payment.
    /// * `controls` - Positive iteration budget and finite nonnegative relative error limits.
    pub fn from_equity(
        equity_value: f64,
        equity_vol: f64,
        total_debt: f64,
        risk_free_rate: f64,
        payout_rate: f64,
        maturity: f64,
        controls: MertonEquityControls,
    ) -> Result<(Self, MertonEquityDiagnostics)> {
        if ![equity_value, equity_vol, total_debt, maturity]
            .into_iter()
            .all(|x| x.is_finite() && x > 0.0)
            || !risk_free_rate.is_finite()
            || !payout_rate.is_finite()
            || controls.max_iterations == 0
            || !valid_tolerance(controls.value_rel_tol)
            || !valid_tolerance(controls.vol_rel_tol)
        {
            return Err(Error::Validation("Equity, volatility, debt, maturity and iterations must be positive, tolerances must be non-negative and all inputs finite".into()));
        }
        let e = ScaledFloat::new(equity_value);
        let exposure = e.mul_scaled(ScaledFloat::new(equity_vol));
        let candidate = |value: f64, delta: f64| -> Result<Self> {
            let value = positive(value, "asset value")?;
            let sigma = exposure
                .div_scaled(ScaledFloat::new(value))
                .div_scaled(ScaledFloat::new(delta))
                .checked_value()
                .map_err(numerical)?;
            Self::new(
                value,
                positive(sigma, "asset volatility")?,
                total_debt,
                risk_free_rate,
                payout_rate,
                MertonBarrierType::Terminal,
                AssetDynamics::GeometricBrownian,
            )
            .map_err(numerical)
        };
        let mut model = candidate(equity_value + total_debt, 1.0)?;
        let mut iterations = 0;
        loop {
            iterations += 1;
            let delta = Self::equity_delta(&model.equity_market(maturity))?;
            let d2 = model.distance_to_default(maturity).map_err(numerical)?;
            let log_factor =
                (-risk_free_rate).mul_add(maturity, log_norm_cdf(d2).map_err(numerical)?);
            let debt_leg =
                ScaledFloat::new(scale_mul_exp(total_debt, log_factor).map_err(numerical)?);
            let value = e
                .add_scaled(debt_leg)
                .div_scaled(ScaledFloat::new(delta))
                .checked_value()
                .map_err(numerical)?;
            model = candidate(value, delta)?;
            let (price, vol) = model.implied_equity(maturity)?;
            let value_relative_error = (price - equity_value).abs() / equity_value;
            let vol_relative_error = (vol - equity_vol).abs() / equity_vol;
            if value_relative_error <= controls.value_rel_tol
                && vol_relative_error <= controls.vol_rel_tol
            {
                return Ok((
                    model,
                    MertonEquityDiagnostics {
                        iterations,
                        value_relative_error,
                        vol_relative_error,
                    },
                ));
            }
            if iterations == controls.max_iterations {
                return Err(Error::Computation(format!(
                    "Merton equity fit exhausted {iterations} iterations with value relative error {value_relative_error} and volatility relative error {vol_relative_error}"
                )));
            }
        }
    }

    /// Fit a terminal GBM barrier and check the represented barrier on the quoted measure.
    ///
    /// # Arguments
    ///
    /// * `asset_value` - Positive current asset value in firm currency.
    /// * `asset_vol` - Positive annualized decimal asset volatility.
    /// * `risk_free_rate` - Continuous annual decimal pricing rate, also retained for a physical fit.
    /// * `payout_rate` - Continuous annual decimal payout yield deducted from total return.
    /// * `target_pd` - Cumulative default probability strictly between zero and one.
    /// * `maturity` - Positive years to terminal default testing.
    /// * `controls` - Explicit measure and finite nonnegative log-tail residual limit.
    pub fn from_target_pd(
        asset_value: f64,
        asset_vol: f64,
        risk_free_rate: f64,
        payout_rate: f64,
        target_pd: f64,
        maturity: f64,
        controls: MertonPdControls,
    ) -> Result<(Self, MertonPdDiagnostics)> {
        let drift = match controls.measure {
            MertonPdMeasure::RiskNeutral => risk_free_rate,
            MertonPdMeasure::Physical { asset_drift } => asset_drift,
        };
        if !drift.is_finite()
            || !maturity.is_finite()
            || maturity <= 0.0
            || !(target_pd > 0.0 && target_pd < 1.0)
            || !valid_tolerance(controls.log_tail_tolerance)
        {
            return Err(Error::Validation("Merton barrier fit requires finite drift, positive finite maturity, target_pd in (0,1) and finite nonnegative tolerance".into()));
        }
        let build = |barrier| {
            Self::new(
                asset_value,
                asset_vol,
                barrier,
                risk_free_rate,
                payout_rate,
                MertonBarrierType::Terminal,
                AssetDynamics::GeometricBrownian,
            )
        };
        let log_drift = build(asset_value)?.log_drift(drift).map_err(numerical)?;
        let quantile = standard_normal_inv_cdf(target_pd).map_err(numerical)?;
        let offset = log_drift.mul_add(maturity, asset_vol * maturity.sqrt() * quantile);
        let barrier = scale_mul_exp(asset_value, offset).map_err(numerical)?;
        let model = build(barrier).map_err(numerical)?;
        let (log_pd, log_survival) = model
            .tails_with_return(drift, maturity)
            .map_err(numerical)?;
        let log_tail_error = if target_pd <= 0.5 {
            (log_pd - target_pd.ln()).abs()
        } else {
            (log_survival - (-target_pd).ln_1p()).abs()
        };
        if !log_tail_error.is_finite() || log_tail_error > controls.log_tail_tolerance {
            return Err(Error::Computation(format!(
                "Merton target PD log-tail error {log_tail_error} exceeds {}",
                controls.log_tail_tolerance
            )));
        }
        Ok((
            model,
            MertonPdDiagnostics {
                measure: controls.measure,
                log_tail_error,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIT: MertonEquityControls = MertonEquityControls {
        max_iterations: 100,
        value_rel_tol: 1e-11,
        vol_rel_tol: 1e-11,
    };

    #[test]
    fn positive_tail_equity_has_no_fraction_or_delta_floor() {
        let firm = MertonModel::new(
            100.0,
            0.2,
            500.0,
            0.05,
            0.02,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        let (price, volatility) = firm.implied_equity(1.0).unwrap();
        // Offline 75-digit Decimal Gaussian series, call and elasticity. Both
        // the price fraction and discounted delta lie below the former floors.
        assert!((price - 7.530531456385162e-15).abs() < 1e-25);
        assert!((volatility - 8.23948085313442).abs() < 1e-10);
        assert!(MertonModel::kmv_default_point(f64::MAX, f64::MAX).is_err());
    }

    #[test]
    fn both_equity_residuals_are_checked_on_the_returned_state() {
        // Independent Gaussian fixed-point sequence for the report fixture.
        // The third price residual passes 1e-10 while the volatility misses.
        let controls = MertonEquityControls {
            max_iterations: 3,
            value_rel_tol: 1e-10,
            vol_rel_tol: 1e-10,
        };
        let result = MertonModel::from_equity(50., 0.4, 50., 0.03, 0., 1., controls);
        assert!(matches!(result, Err(Error::Computation(_))));
        let (_, diagnostics) = MertonModel::from_equity(50., 0.4, 50., 0.03, 0., 1., FIT).unwrap();
        assert_eq!(diagnostics.iterations, 4);
        assert!((diagnostics.value_relative_error - 9.748646334628575e-14).abs() < 2e-15);
        assert!((diagnostics.vol_relative_error - 9.847678228425139e-13).abs() < 2e-15);
        for controls in [
            MertonEquityControls {
                max_iterations: 0,
                ..FIT
            },
            MertonEquityControls {
                value_rel_tol: f64::NAN,
                ..FIT
            },
            MertonEquityControls {
                vol_rel_tol: -1.,
                ..FIT
            },
        ] {
            assert!(matches!(
                MertonModel::from_equity(50., 0.4, 50., 0.03, 0., 1., controls),
                Err(Error::Validation(_))
            ));
        }
    }

    #[test]
    fn target_pd_uses_the_selected_measure_for_both_log_tails() {
        let physical = MertonPdMeasure::Physical { asset_drift: 0.08 };
        // CREDIT-04 and independent NormalDist quantiles, with the retained
        // risk-free rate applied in the pricing-measure CDF.
        for (measure, p, barrier, pricing_pd) in [
            (physical, 0.05, 68.90348651299924, 0.06879130125194344),
            (physical, 0.95, 156.82547968812847, 0.96445120497723),
            (MertonPdMeasure::RiskNeutral, 0.05, 66.2017421624642, 0.05),
            (MertonPdMeasure::RiskNeutral, 0.95, 150.67626467435102, 0.95),
        ] {
            let controls = MertonPdControls {
                measure,
                log_tail_tolerance: 1e-11,
            };
            let (model, diagnostics) =
                MertonModel::from_target_pd(100., 0.25, 0.04, 0.01, p, 1., controls).unwrap();
            assert_eq!(diagnostics.measure, measure);
            assert!(diagnostics.log_tail_error <= 1e-11);
            assert_eq!(model.risk_free_rate(), 0.04);
            assert!((model.debt_barrier() - barrier).abs() < 1e-10);
            assert!((model.default_probability(1.).unwrap() - pricing_pd).abs() < 1e-12);
        }
    }

    #[test]
    fn an_unresolvable_barrier_cannot_pass_a_log_tail_budget() {
        let controls = MertonPdControls {
            measure: MertonPdMeasure::RiskNeutral,
            log_tail_tolerance: 1e-11,
        };
        // The required shift is much smaller than a binary64 ulp at par.
        assert!(matches!(
            MertonModel::from_target_pd(100., 1e-25, 0., 0., 0.95, 1., controls),
            Err(Error::Computation(_))
        ));
        assert!(matches!(
            MertonModel::from_target_pd(
                100.,
                0.25,
                0.,
                0.,
                0.95,
                1.,
                MertonPdControls {
                    log_tail_tolerance: f64::INFINITY,
                    ..controls
                }
            ),
            Err(Error::Validation(_))
        ));
    }
}
