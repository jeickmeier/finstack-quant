//! Merton structural credit model WASM bindings.

use super::paths::JsSimulatedPaths;
use std::sync::Arc;

use crate::api::core::market_hazard::JsHazardCurve;
use crate::utils::input::{
    from_js_json, js_bool, js_f64, js_f64_seq, js_json_value, js_string, js_u64, js_uint,
};
use crate::utils::wire::js_parse;
use crate::utils::{parse_iso_date, to_js_err, to_js_value};
use finstack_quant_core::dates::DayCount;
use finstack_quant_models::credit::{
    self as credit, AssetDynamics, MertonBarrierType, MertonModel,
};
use wasm_bindgen::prelude::*;

/// One Merton report: the model, its term structure and CDS terms.
///
/// Equity calibration uses an explicit positive debt barrier in equity units.
/// @param request - `MertonReportRequest` object or JSON text: `source` (`{ kind: "model", model }` with canonical `MertonModel` JSON, or `{ kind: "equity", equity_value, equity_vol, debt_barrier, risk_free_rate, payout_rate, maturity, controls }` in the firm's monetary unit, decimals and years), `horizons` (years, finite and positive, in display order), `maturity` (CDS and implied-equity years) , `cds_intervals` (positive uniform count), `survival_basis` and `recovery` (decimal fraction of par).
/// @returns `MertonReport` plain object; per-horizon arrays align with `horizons`, and a measure Rust rejects for this model is `null` with the failed horizon and message under its field name in `errors`.
///
/// # Errors
///
/// Throws with kind `validation` if the request is malformed or has an unknown
/// field, a horizon is non-finite or not positive, or the equity calibration
/// rejects its inputs.
#[wasm_bindgen(js_name = mertonReport, unchecked_return_type = "generated.models.MertonReport")]
pub fn merton_report(
    #[wasm_bindgen(unchecked_param_type = "generated.models.MertonReportRequest | string")] request: JsValue,
) -> Result<JsValue, JsValue> {
    let request: credit::MertonReportRequest = from_js_json(&request, "request")?;
    to_js_value(&credit::merton_report(&request).map_err(to_js_err)?)
}

/// Default-barrier monitoring rule of a structural model: terminal (Merton) or
/// first-passage (Black-Cox).
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const barrier = models.credit.MertonBarrierType.firstPassage(0.02);
/// console.log(barrier.toJson());
/// barrier.free();
/// ```
#[wasm_bindgen(js_name = MertonBarrierType)]
#[derive(Clone, Copy)]
pub struct JsMertonBarrierType {
    pub(crate) inner: MertonBarrierType,
}

json_round_trip!(JsMertonBarrierType, MertonBarrierType);

#[wasm_bindgen(js_class = MertonBarrierType)]
impl JsMertonBarrierType {
    /// Default is tested only at the horizon (Merton 1974).
    /// @returns The terminal-barrier rule.
    pub fn terminal() -> JsMertonBarrierType {
        Self {
            inner: MertonBarrierType::Terminal,
        }
    }

    /// Default occurs the first time assets touch a growing barrier (Black-Cox 1976).
    /// @param barrierGrowthRate - Continuously compounded growth rate of the barrier per year, as a decimal (`0.0` keeps the barrier flat).
    /// @returns The first-passage barrier rule.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `barrierGrowthRate` is not a number.
    #[wasm_bindgen(js_name = firstPassage)]
    pub fn first_passage(
        #[wasm_bindgen(js_name = "barrierGrowthRate", unchecked_param_type = "number")]
        barrier_growth_rate: JsValue,
    ) -> Result<JsMertonBarrierType, JsValue> {
        let barrier_growth_rate = js_f64(&barrier_growth_rate, "barrierGrowthRate")?;
        Ok(Self {
            inner: MertonBarrierType::FirstPassage {
                barrier_growth_rate,
            },
        })
    }
}

/// Asset-value dynamics of a structural model: geometric Brownian motion,
/// Merton jump-diffusion, or CreditGrades.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const dynamics = models.credit.AssetDynamics.jumpDiffusion(0.5, -0.05, 0.1, 1e-16, 1_000_000);
/// const barrier = models.credit.MertonBarrierType.terminal();
/// const model = new models.credit.MertonModel(
///     100, 0.2, 60, 0.03, 0, JSON.parse(barrier.toJson()), JSON.parse(dynamics.toJson()),
/// );
/// console.log(model.defaultProbability(1));
/// ```
#[wasm_bindgen(js_name = AssetDynamics)]
#[derive(Clone, Copy)]
pub struct JsAssetDynamics {
    pub(crate) inner: AssetDynamics,
}

json_round_trip!(JsAssetDynamics, AssetDynamics);

#[wasm_bindgen(js_class = AssetDynamics)]
impl JsAssetDynamics {
    /// Lognormal diffusion without jumps (the Merton 1974 default).
    /// @returns The geometric-Brownian dynamics.
    #[wasm_bindgen(js_name = geometricBrownian)]
    pub fn geometric_brownian() -> JsAssetDynamics {
        Self {
            inner: AssetDynamics::GeometricBrownian,
        }
    }

    /// Merton (1976) jump-diffusion with lognormal jump sizes.
    /// @param jumpIntensity - Poisson jump arrival rate per year; non-negative.
    /// @param jumpMean - Mean of the log jump size (dimensionless).
    /// @param jumpVol - Standard deviation of the log jump size; non-negative.
    /// @param omittedMassBudget - Maximum omitted Poisson probability strictly between zero and one half.
    /// @param maxTerms - Maximum conditional normal terms from 1 through 1,000,000.
    /// @returns The jump-diffusion dynamics.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if an argument is not a number. Range checks run
    /// when the dynamics are attached to a model.
    #[wasm_bindgen(js_name = jumpDiffusion)]
    pub fn jump_diffusion(
        #[wasm_bindgen(js_name = "jumpIntensity", unchecked_param_type = "number")] jump_intensity: JsValue,
        #[wasm_bindgen(js_name = "jumpMean", unchecked_param_type = "number")] jump_mean: JsValue,
        #[wasm_bindgen(js_name = "jumpVol", unchecked_param_type = "number")] jump_vol: JsValue,
        #[wasm_bindgen(js_name = "omittedMassBudget", unchecked_param_type = "number")]
        omitted_mass_budget: JsValue,
        #[wasm_bindgen(js_name = "maxTerms", unchecked_param_type = "number")] max_terms: JsValue,
    ) -> Result<JsAssetDynamics, JsValue> {
        Ok(Self {
            inner: AssetDynamics::JumpDiffusion {
                jump_intensity: js_f64(&jump_intensity, "jumpIntensity")?,
                jump_mean: js_f64(&jump_mean, "jumpMean")?,
                jump_vol: js_f64(&jump_vol, "jumpVol")?,
                omitted_mass_budget: js_f64(&omitted_mass_budget, "omittedMassBudget")?,
                max_terms: js_uint(&max_terms, "maxTerms")?,
            },
        })
    }

    /// CreditGrades dynamics with an uncertain default barrier (Finger et al. 2002).
    /// @param barrierUncertainty - Lognormal dispersion of the default barrier (dimensionless, typically about 0.3).
    /// @param meanRecovery - Barrier mean recovery on the model's debt basis as a fraction from 0 through 1, independent of obligation recovery.
    /// @returns The CreditGrades dynamics.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if an argument is not a number. Range checks run
    /// when the dynamics are attached to a model.
    #[wasm_bindgen(js_name = creditGrades)]
    pub fn credit_grades(
        #[wasm_bindgen(js_name = "barrierUncertainty", unchecked_param_type = "number")]
        barrier_uncertainty: JsValue,
        #[wasm_bindgen(js_name = "meanRecovery", unchecked_param_type = "number")]
        mean_recovery: JsValue,
    ) -> Result<JsAssetDynamics, JsValue> {
        Ok(Self {
            inner: AssetDynamics::CreditGrades {
                barrier_uncertainty: js_f64(&barrier_uncertainty, "barrierUncertainty")?,
                mean_recovery: js_f64(&mean_recovery, "meanRecovery")?,
            },
        })
    }
}

/// Structural (Merton-family) credit model of one firm.
///
/// Rates and volatilities are annualized decimals, horizons are in years and
/// monetary inputs share one caller-defined unit.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const model = new models.credit.MertonModel(100, 0.25, 60, 0.03, 0, 'terminal', 'geometric_brownian');
/// console.log(model.defaultProbability(1), model.distanceToDefault(1));
/// const [curve] = model.toHazardCurve("ACME", "2025-01-15", [1, 3, 5], 0.4, "act_365f", { survival_basis: "terminal_proxy" });
/// console.log(curve.sp(5));
/// curve.free();
/// model.free();
/// ```
#[wasm_bindgen(js_name = MertonModel)]
pub struct JsMertonModel {
    pub(crate) inner: MertonModel,
}

json_round_trip!(JsMertonModel, MertonModel);

wasm_getters!(JsMertonModel, MertonModel |s| {
    /// Current fair value of the firm's assets, in monetary units.
    asset_value as assetValue -> f64 = s.inner.asset_value();
    /// Annualized asset-return volatility, as a decimal.
    asset_vol as assetVol -> f64 = s.inner.asset_vol();
    /// Debt face value that defines the default barrier, in monetary units.
    debt_barrier as debtBarrier -> f64 = s.inner.debt_barrier();
    /// Continuously compounded risk-free rate, as a decimal.
    risk_free_rate as riskFreeRate -> f64 = s.inner.risk_free_rate();
    /// Continuous payout rate on assets, as a decimal.
    payout_rate as payoutRate -> f64 = s.inner.payout_rate();
    /// Default-barrier monitoring rule of this model.
    barrier_type as barrierType -> JsMertonBarrierType = JsMertonBarrierType {
        inner: *s.inner.barrier_type(),
    };
    /// Asset-value dynamics of this model.
    dynamics -> JsAssetDynamics = JsAssetDynamics {
        inner: *s.inner.dynamics(),
    };
});

#[wasm_bindgen(js_class = MertonModel)]
impl JsMertonModel {
    /// Merton model with explicit payout, barrier monitoring, and asset dynamics.
    /// @param assetValue - Current fair value of the firm's assets in monetary units; positive.
    /// @param assetVol - Annualized volatility of firm-asset returns, as a decimal; positive.
    /// @param debtBarrier - Positive debt face value defining the default barrier.
    /// @param riskFreeRate - Continuously compounded risk-free rate as a decimal, such as 0.05 for 5%.
    /// @param payoutRate - Continuously compounded asset payout rate as a decimal. Defaults to zero.
    /// @param barrierType - Terminal or first-passage barrier in the wire form.
    /// @param dynamics - Geometric Brownian motion, jump-diffusion or CreditGrades specification in the wire form.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if an argument is not a number, and a `validation`
    /// error if `assetValue`, `assetVol` or `debtBarrier` is not positive and
    /// finite, the rates are non-finite, or the barrier and dynamics are invalid
    /// or incompatible. With positive CreditGrades barrier uncertainty, the
    /// shifted log asset-to-barrier distance must be finite and non-negative.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(js_name = "assetValue", unchecked_param_type = "number")]
        asset_value: JsValue,
        #[wasm_bindgen(js_name = "assetVol", unchecked_param_type = "number")] asset_vol: JsValue,
        #[wasm_bindgen(js_name = "debtBarrier", unchecked_param_type = "number")]
        debt_barrier: JsValue,
        #[wasm_bindgen(js_name = "riskFreeRate", unchecked_param_type = "number")]
        risk_free_rate: JsValue,
        #[wasm_bindgen(js_name = "payoutRate", unchecked_param_type = "number")]
        payout_rate: JsValue,
        #[wasm_bindgen(
            js_name = "barrierType",
            unchecked_param_type = "generated.models.MertonBarrierType"
        )]
        barrier_type: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.models.AssetDynamics")] dynamics: JsValue,
    ) -> Result<JsMertonModel, JsValue> {
        MertonModel::new(
            js_f64(&asset_value, "assetValue")?,
            js_f64(&asset_vol, "assetVol")?,
            js_f64(&debt_barrier, "debtBarrier")?,
            js_f64(&risk_free_rate, "riskFreeRate")?,
            js_f64(&payout_rate, "payoutRate")?,
            serde_json::from_value(js_json_value(&barrier_type, "barrierType")?)
                .map_err(to_js_err)?,
            serde_json::from_value(js_json_value(&dynamics, "dynamics")?).map_err(to_js_err)?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Calibrate asset value and volatility from observable equity (KMV iteration).
    /// @param equityValue - Current market value of equity in the firm's monetary units.
    /// @param equityVol - Annualized equity-return volatility as a decimal.
    /// @param totalDebt - Total debt face value used as the default barrier.
    /// @param riskFreeRate - Continuously compounded risk-free rate as a decimal.
    /// @param payoutRate - Continuous dividend or payout yield on assets, as a decimal.
    /// @param maturity - Calibration horizon in years; positive and finite.
    /// @param controls - Positive iteration count and finite nonnegative relative price and volatility error limits.
    /// @returns A pair containing the calibrated model and its repricing diagnostics.
    /// @throws A validation error for invalid inputs or a computation error for unrepresentable results or unmet budgets.
    #[wasm_bindgen(js_name = fromEquity,unchecked_return_type = "[MertonModel, generated.models.MertonEquityDiagnostics]")]
    pub fn from_equity(
        #[wasm_bindgen(js_name = "equityValue", unchecked_param_type = "number")]
        equity_value: JsValue,
        #[wasm_bindgen(js_name = "equityVol", unchecked_param_type = "number")] equity_vol: JsValue,
        #[wasm_bindgen(js_name = "totalDebt", unchecked_param_type = "number")] total_debt: JsValue,
        #[wasm_bindgen(js_name = "riskFreeRate", unchecked_param_type = "number")]
        risk_free_rate: JsValue,
        #[wasm_bindgen(js_name = "payoutRate", unchecked_param_type = "number")]
        payout_rate: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] maturity: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.models.MertonEquityControls")]
        controls: JsValue,
    ) -> Result<JsValue, JsValue> {
        let (inner, diagnostics) = MertonModel::from_equity(
            js_f64(&equity_value, "equityValue")?,
            js_f64(&equity_vol, "equityVol")?,
            js_f64(&total_debt, "totalDebt")?,
            js_f64(&risk_free_rate, "riskFreeRate")?,
            js_f64(&payout_rate, "payoutRate")?,
            js_f64(&maturity, "maturity")?,
            from_js_json(&controls, "controls")?,
        )
        .map_err(to_js_err)?;
        let pair = js_sys::Array::new();
        pair.push(&JsValue::from(Self { inner }));
        pair.push(&to_js_value(&diagnostics)?);
        Ok(pair.into())
    }

    /// Fit a terminal GBM volatility in a caller-selected bracket.
    /// @param fit - Positive quote and repricing tolerance in basis points, increasing positive volatility bracket, solver tolerance and iteration limit, positive asset and debt in matching units, decimal rates and recovery below one, ACT/365F maturity and positive interval count.
    /// @returns A pair containing the fitted model and signed residual in basis points.
    /// @throws If the bracket fails, a survival trial is invalid or repricing misses tolerance.
    #[wasm_bindgen(js_name = fromCdsProxySpread, unchecked_return_type="[MertonModel, number]")]
    pub fn from_cds_proxy_spread(
        #[wasm_bindgen(unchecked_param_type = "generated.models.CdsProxyFit")] fit: JsValue,
    ) -> Result<JsValue, JsValue> {
        let (inner, residual) =
            MertonModel::from_cds_proxy_spread(from_js_json(&fit, "fit")?).map_err(to_js_err)?;
        Ok(js_sys::Array::of2(&JsValue::from(Self { inner }), &JsValue::from(residual)).into())
    }

    /// Calibrate the default barrier to a target cumulative default probability.
    /// @param assetValue - Current fair value of the firm's assets in monetary units.
    /// @param assetVol - Annualized volatility of firm-asset returns as a decimal; positive.
    /// @param riskFreeRate - Continuously compounded risk-free rate as a decimal, retained for either fit measure.
    /// @param payoutRate - Continuous payout rate on assets as a decimal; it enters the calibration drift and is carried on the model.
    /// @param targetPd - Target cumulative default probability strictly between 0 and 1.
    /// @param maturity - Calibration horizon in years; positive and finite.
    /// @param controls - Risk-neutral measure or physical annual decimal return before payouts and finite nonnegative log-tail error limit.
    /// @returns A pair containing the calibrated model and its repricing diagnostics.
    /// @throws A validation error for invalid inputs or a computation error for unrepresentable results or unmet budgets.
    #[wasm_bindgen(js_name = fromTargetPd,unchecked_return_type = "[MertonModel, generated.models.MertonPdDiagnostics]")]
    pub fn from_target_pd(
        #[wasm_bindgen(js_name = "assetValue", unchecked_param_type = "number")]
        asset_value: JsValue,
        #[wasm_bindgen(js_name = "assetVol", unchecked_param_type = "number")] asset_vol: JsValue,
        #[wasm_bindgen(js_name = "riskFreeRate", unchecked_param_type = "number")]
        risk_free_rate: JsValue,
        #[wasm_bindgen(js_name = "payoutRate", unchecked_param_type = "number")]
        payout_rate: JsValue,
        #[wasm_bindgen(js_name = "targetPd", unchecked_param_type = "number")] target_pd: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] maturity: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.models.MertonPdControls")]
        controls: JsValue,
    ) -> Result<JsValue, JsValue> {
        let (inner, diagnostics) = MertonModel::from_target_pd(
            js_f64(&asset_value, "assetValue")?,
            js_f64(&asset_vol, "assetVol")?,
            js_f64(&risk_free_rate, "riskFreeRate")?,
            js_f64(&payout_rate, "payoutRate")?,
            js_f64(&target_pd, "targetPd")?,
            js_f64(&maturity, "maturity")?,
            from_js_json(&controls, "controls")?,
        )
        .map_err(to_js_err)?;
        let pair = js_sys::Array::new();
        pair.push(&JsValue::from(Self { inner }));
        pair.push(&to_js_value(&diagnostics)?);
        Ok(pair.into())
    }

    /// Moody's KMV default point: short-term debt plus half of long-term debt.
    /// @param shortTermDebt - Liabilities due within one year, in the firm's monetary units.
    /// @param longTermDebt - Liabilities maturing beyond one year, in the same units; half of it enters the default point.
    /// @returns The default point in the same monetary units.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if either input is negative or non-finite,
    /// or the resulting default point is zero.
    #[wasm_bindgen(js_name = kmvDefaultPoint)]
    pub fn kmv_default_point(
        #[wasm_bindgen(js_name = "shortTermDebt", unchecked_param_type = "number")] short_term_debt: JsValue,
        #[wasm_bindgen(js_name = "longTermDebt", unchecked_param_type = "number")]
        long_term_debt: JsValue,
    ) -> Result<f64, JsValue> {
        MertonModel::kmv_default_point(
            js_f64(&short_term_debt, "shortTermDebt")?,
            js_f64(&long_term_debt, "longTermDebt")?,
        )
        .map_err(to_js_err)
    }

    /// CreditGrades model calibrated from equity observables.
    /// @param equityValue - Current market value of equity in the firm's monetary units.
    /// @param equityVol - Finite positive annualized equity-return volatility as a decimal.
    /// @param totalDebt - Finite positive debt face value in the same monetary units as equity.
    /// @param riskFreeRate - Continuously compounded risk-free rate as a decimal; not used by the driftless PD law.
    /// @param barrierUncertainty - Finite non-negative log-barrier standard deviation. Positive dispersion gives origin default mass.
    /// @param meanRecovery - Barrier mean recovery in `(0, 1]`; not the recovery on a priced obligation.
    /// @returns The CreditGrades model.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if an input is out of range or a
    /// `computation` error if the resulting asset volatility is unrepresentable.
    #[wasm_bindgen(js_name = creditGrades)]
    pub fn credit_grades(
        #[wasm_bindgen(js_name = "equityValue", unchecked_param_type = "number")]
        equity_value: JsValue,
        #[wasm_bindgen(js_name = "equityVol", unchecked_param_type = "number")] equity_vol: JsValue,
        #[wasm_bindgen(js_name = "totalDebt", unchecked_param_type = "number")] total_debt: JsValue,
        #[wasm_bindgen(js_name = "riskFreeRate", unchecked_param_type = "number")]
        risk_free_rate: JsValue,
        #[wasm_bindgen(js_name = "barrierUncertainty", unchecked_param_type = "number")]
        barrier_uncertainty: JsValue,
        #[wasm_bindgen(js_name = "meanRecovery", unchecked_param_type = "number")]
        mean_recovery: JsValue,
    ) -> Result<JsMertonModel, JsValue> {
        MertonModel::credit_grades(
            js_f64(&equity_value, "equityValue")?,
            js_f64(&equity_vol, "equityVol")?,
            js_f64(&total_debt, "totalDebt")?,
            js_f64(&risk_free_rate, "riskFreeRate")?,
            js_f64(&barrier_uncertainty, "barrierUncertainty")?,
            js_f64(&mean_recovery, "meanRecovery")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Inspect the Poisson mixture cutoff before pricing.
    /// @param horizon - Nonnegative model horizon in years.
    /// @returns Retained term count and natural log of omitted probability, or null without active jumps or at time zero.
    /// @throws For invalid time, insufficient term budget or unresolved intensity or probability.
    #[wasm_bindgen(js_name = jumpTruncation, unchecked_return_type = "[number, number] | null")]
    pub fn jump_truncation(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<JsValue, JsValue> {
        let diagnostics = self
            .inner
            .jump_truncation(js_f64(&horizon, "horizon")?)
            .map_err(to_js_err)?;
        match diagnostics {
            Some(pair) => to_js_value(&pair),
            None => Ok(JsValue::NULL),
        }
    }

    /// Risk-neutral distance to default `d2` over a horizon.
    ///
    /// Lower values indicate higher default risk. This is not the Moody's KMV
    /// distance to default; use `distanceToDefaultWithDrift` for that.
    /// @param horizon - Positive finite horizon in years for terminal GBM.
    /// @returns Distance to default in standard deviations.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` for a nonnumeric horizon and a validation error for nonfinite horizons or unresolved drift or distance.
    #[wasm_bindgen(js_name = distanceToDefault)]
    pub fn distance_to_default(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .distance_to_default(js_f64(&horizon, "horizon")?)
            .map_err(to_js_err)
    }

    /// Physical-measure (Moody's KMV) distance to default.
    /// @param assetDrift - Expected physical total return on firm assets as a continuously compounded decimal, replacing the risk-free rate.
    /// @param horizon - Positive finite horizon in years for terminal GBM.
    /// @returns Distance to default in standard deviations under the physical drift.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if drift or horizon is non-finite, a Gaussian
    /// variate is undefined, or the model uses driftless CreditGrades dynamics.
    /// Numerically unresolved structural probabilities raise a computation error.
    #[wasm_bindgen(js_name = distanceToDefaultWithDrift)]
    pub fn distance_to_default_with_drift(
        &self,
        #[wasm_bindgen(js_name = "assetDrift", unchecked_param_type = "number")]
        asset_drift: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .distance_to_default_with_drift(
                js_f64(&asset_drift, "assetDrift")?,
                js_f64(&horizon, "horizon")?,
            )
            .map_err(to_js_err)
    }

    /// Cumulative default probability under the pricing law or the native driftless CreditGrades approximation.
    /// @param horizon - Finite nonnegative model years. Zero tests the initial barrier or native CreditGrades origin mass.
    /// @returns Default probability in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `horizon` is not a number. A non-finite horizon, a negative horizon, an undefined variate, or an active jump mixture exceeding the requested term budget raises a validation error.
    /// Numerically unresolved structural probabilities raise a computation error.
    #[wasm_bindgen(js_name = defaultProbability)]
    pub fn default_probability(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .default_probability(js_f64(&horizon, "horizon")?)
            .map_err(to_js_err)
    }

    /// Cumulative default probabilities over a grid of horizons.
    ///
    /// Python returns the same values as a pandas Series labelled by horizon.
    /// @param horizons - Horizons in years as a `number[]` or `Float64Array`, each following the `defaultProbability` horizon and origin rules.
    /// @returns One default probability per horizon, in input order.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `horizons` is not an array of numbers. A non-finite horizon or undefined variate raises
    /// a validation error, as does a negative horizon. Numerically unresolved structural probabilities raise a computation error.
    #[wasm_bindgen(js_name = defaultProbabilities)]
    pub fn default_probabilities(
        &self,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] horizons: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        let horizons = js_f64_seq(&horizons, "horizons")?;
        Ok(self
            .inner
            .default_probabilities(&horizons)
            .map_err(to_js_err)?
            .into_boxed_slice())
    }

    /// Physical-measure model probability. For jumps supply physical jump parameters at construction.
    /// @param assetDrift - Expected physical total return on firm assets as a continuously compounded decimal, replacing the risk-free rate.
    /// @param horizon - Nonnegative finite model years. Zero tests the initial barrier.
    /// @returns Default probability in `[0, 1]` under the physical drift.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `assetDrift` is not finite, the jump mixture
    /// exceeds the requested term budget or the model uses driftless CreditGrades dynamics.
    #[wasm_bindgen(js_name = defaultProbabilityWithDrift)]
    pub fn default_probability_with_drift(
        &self,
        #[wasm_bindgen(js_name = "assetDrift", unchecked_param_type = "number")]
        asset_drift: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .default_probability_with_drift(
                js_f64(&asset_drift, "assetDrift")?,
                js_f64(&horizon, "horizon")?,
            )
            .map_err(to_js_err)
    }

    /// Zero-coupon credit spread given exogenous recovery paid at maturity.
    /// CreditGrades uses its native cumulative default probability, including any origin mass.
    /// @param horizon - Maturity in years; positive and finite.
    /// @param recovery - Obligation recovery as a fraction of par from 0 through 1, independent of CreditGrades barrier mean recovery.
    /// @returns Credit spread per year, as a decimal.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `horizon` is not positive and finite,
    /// `recovery` is outside `[0, 1]`, the price factor is non-positive, or
    /// the spread is unrepresentable. CreditGrades can raise a computation
    /// error for unresolved probability tails.
    #[wasm_bindgen(js_name = impliedSpread)]
    pub fn implied_spread(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] recovery: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .implied_spread(js_f64(&horizon, "horizon")?, js_f64(&recovery, "recovery")?)
            .map_err(to_js_err)
    }

    /// Merton (1974) endogenous spread from the capped terminal asset payoff
    /// relative to risk-free face value, retaining complementary put loss near par.
    /// @param horizon - Maturity of the firm's debt in years; positive and finite.
    /// @returns Debt spread per year, as a decimal.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `horizon` is not finite and positive, the
    /// barrier is not terminal, or terminal coordinates, a positive price factor,
    /// or a finite spread cannot be represented. Throws a computation error if
    /// the terminal loss or mixture cannot be resolved.
    #[wasm_bindgen(js_name = debtSpread)]
    pub fn debt_spread(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .debt_spread(js_f64(&horizon, "horizon")?)
            .map_err(to_js_err)
    }

    /// Calculate a time-only CDS proxy using midpoint default payments.
    /// @param maturity - Positive elapsed ACT/365F years.
    /// @param recovery - Independent obligation recovery as a decimal in [0,1].
    /// @param intervals - Positive uniform interval count for ACT/360 accrual.
    /// @param survivalBasis - Terminal proxy, unconditional continuous survival or CreditGrades conditional on survival at origin.
    /// @returns Annual proxy spread as a decimal.
    /// @throws If terms or survival are invalid or a price cannot be represented.
    #[wasm_bindgen(js_name = cdsProxySpread)]
    pub fn cds_proxy_spread(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] maturity: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] recovery: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] intervals: JsValue,
        #[wasm_bindgen(
            js_name = "survivalBasis",
            unchecked_param_type = "generated.models.SurvivalBasis"
        )]
        survival_basis: JsValue,
    ) -> Result<f64, JsValue> {
        let basis = serde_json::from_value(serde_json::Value::String(js_string(
            &survival_basis,
            "survivalBasis",
        )?))
        .map_err(to_js_err)?;
        self.inner
            .cds_proxy_spread(
                js_f64(&maturity, "maturity")?,
                js_f64(&recovery, "recovery")?,
                js_uint(&intervals, "intervals")?,
                basis,
            )
            .map_err(to_js_err)
    }

    /// Equity value and equity volatility for a terminal-barrier GBM model.
    /// @param horizon - Debt maturity in years; positive and finite.
    /// @returns A `Float64Array` of length 2: `[equityValue, equityVolatility]`.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `horizon` is not positive and finite, the
    /// model is not terminal GBM, or a computation error for an unresolved equity price, delta or volatility.
    #[wasm_bindgen(js_name = impliedEquity)]
    pub fn implied_equity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        let (equity, equity_vol) = self
            .inner
            .implied_equity(js_f64(&horizon, "horizon")?)
            .map_err(to_js_err)?;
        Ok(Box::new([equity, equity_vol]))
    }

    /// Bootstrap a piecewise-constant hazard curve from the structural default
    /// probabilities.
    /// @param id - Identifier assigned to the hazard curve.
    /// @param baseDate - Valuation date in ISO-8601 form, such as `"2025-01-15"`.
    /// @param tenors - Non-empty grid of positive finite distinct tenors in years as a `number[]` or `Float64Array`. Must be strictly increasing.
    /// @param recovery - Obligation recovery as a fraction from 0 through 1, independent of CreditGrades barrier mean recovery.
    /// @param dayCount - Day-count convention the curve uses for year fractions, such as `"act_365f"` or `"act_360"`.
    /// @param terms - Explicit survival basis and registered calendar identifier for business-day clocks.
    /// @returns The bootstrapped hazard curve handle and raw origin default probability.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the date or day count does not parse,
    /// a tenor or recovery is invalid, the origin convention is invalid,
    /// or the implied survival curve is inadmissible. Unresolved CreditGrades
    /// survival tails can raise a computation error.
    #[wasm_bindgen(js_name = toHazardCurve,unchecked_return_type="[HazardCurve, number]")]
    pub fn to_hazard_curve(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "baseDate", unchecked_param_type = "string")] base_date: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] tenors: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] recovery: JsValue,
        #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "string")] day_count: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.models.MertonHazardTerms")] terms: JsValue,
    ) -> Result<JsValue, JsValue> {
        let id = js_string(&id, "id")?;
        let base_date = parse_iso_date(&js_string(&base_date, "baseDate")?)?;
        let tenors = js_f64_seq(&tenors, "tenors")?;
        let recovery = js_f64(&recovery, "recovery")?;
        // `FromStr` applies the canonical parser's outer whitespace and
        // ASCII case normalization, unlike strict serde labels.
        let day_count: DayCount = js_parse(&day_count, "dayCount")?;
        let (curve, origin) = self
            .inner
            .to_hazard_curve(
                &id,
                base_date,
                &tenors,
                recovery,
                day_count,
                from_js_json(&terms, "terms")?,
            )
            .map_err(to_js_err)?;
        Ok(js_sys::Array::of2(
            &JsValue::from(JsHazardCurve {
                inner: Arc::new(curve),
            }),
            &JsValue::from(origin),
        )
        .into())
    }

    /// Simulate firm-asset paths by Monte Carlo.
    /// @param numPaths - Number of paths to simulate; a safe non-negative integer.
    /// @param numSteps - Number of time steps per path; at least 1.
    /// @param horizon - Simulation horizon in years; positive and finite.
    /// @param seed - Unsigned 64-bit PCG64 seed as a safe integer or decimal string. Replay requires the same model, arguments, generator and numerical build.
    /// @param stream - PCG stream selector as a safe integer or exact unsigned 64-bit decimal string.
    /// @param antithetic - Pair successive paths, requiring an even path count.
    /// @returns The simulated paths. Zero intensity or identically zero log marks reproduce seeded GBM paths.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if a count is not a safe integer, and a
    /// `validation` error if `numSteps` is zero, `horizon` is not positive and
    /// finite, time knots coincide, storage exceeds 512,000,000 bytes, or log drift or positive path values are unrepresentable.
    /// An unresolved Poisson jump count throws a `computation` error.
    #[wasm_bindgen(js_name = simulatePaths)]
    pub fn simulate_paths(
        &self,
        #[wasm_bindgen(js_name = "numPaths", unchecked_param_type = "number")] num_paths: JsValue,
        #[wasm_bindgen(js_name = "numSteps", unchecked_param_type = "number")] num_steps: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] seed: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] stream: JsValue,
        #[wasm_bindgen(unchecked_param_type = "boolean")] antithetic: JsValue,
    ) -> Result<JsSimulatedPaths, JsValue> {
        let num_paths: usize = js_uint(&num_paths, "numPaths")?;
        let num_steps: usize = js_uint(&num_steps, "numSteps")?;
        let horizon = js_f64(&horizon, "horizon")?;
        let seed = js_u64(&seed, "seed")?;
        let antithetic = js_bool(&antithetic, "antithetic")?;
        self.inner
            .simulate_paths(
                num_paths,
                num_steps,
                horizon,
                seed,
                js_u64(&stream, "stream")?,
                antithetic,
            )
            .map(|inner| JsSimulatedPaths { inner })
            .map_err(to_js_err)
    }
}
