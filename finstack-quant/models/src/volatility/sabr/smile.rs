//! Generate a SABR smile and check or repair its sampled call premiums.

use super::expansion::{scaled_exp, scaled_ln_1p};
use super::parameters::SabrParameters;
use crate::closed_form::IvControls;
use crate::volatility::VolatilityConvention;
use crate::volatility::arbitrage::{ArbitrageReport, ArbitrageStatus};
use crate::volatility::premium_grid::Grid;
use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
use finstack_quant_core::{Error, Result};

/// A sampled repair with its actual unit-premium replay. No statement about unsampled strikes.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct SabrRepair {
    convention: VolatilityConvention,
    shift: Option<f64>,
    report: ArbitrageReport,
    strikes: Vec<f64>,
    vols: Vec<f64>,
    changed: Vec<bool>,
    targets: Vec<f64>,
    prices: Vec<f64>,
    reductions: Vec<f64>,
}

impl SabrRepair {
    /// Annual output convention used for every quote and reprice.
    pub fn convention(&self) -> VolatilityConvention {
        self.convention
    }
    /// Actual optional model displacement in strike units.
    pub fn shift(&self) -> Option<f64> {
        self.shift
    }
    /// Sampled post-repricing checks with coverage.
    pub fn report(&self) -> &ArbitrageReport {
        &self.report
    }
    /// Original strikes in ascending order.
    pub fn strikes(&self) -> &[f64] {
        &self.strikes
    }
    /// Repaired annual quotes in the requested convention.
    pub fn vols(&self) -> &[f64] {
        &self.vols
    }
    /// Whether each exact target differs from the original call.
    pub fn changed(&self) -> &[bool] {
        &self.changed
    }
    /// Exact hull targets rounded to the nearest binary64 unit premium.
    pub fn targets(&self) -> &[f64] {
        &self.targets
    }
    /// Unit premiums repriced from the returned volatilities.
    pub fn prices(&self) -> &[f64] {
        &self.prices
    }
    /// Realized reductions from the original unit premiums.
    pub fn reductions(&self) -> &[f64] {
        &self.reductions
    }
}

/// SABR smile generator for creating volatility surfaces
pub struct SabrSmile {
    params: SabrParameters,
    forward: f64,
    time_to_expiry: f64,
    convention: VolatilityConvention,
}

impl SabrSmile {
    /// Create new smile generator.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated SABR parameters (`alpha`, `beta`, `nu`, `rho`, optional `shift`).
    /// * `forward` - Forward price or rate in the same units as strikes.
    /// * `time_to_expiry` - Time to expiry in years; must be strictly positive.
    /// * `convention` - Annualized Normal, Black, or shifted Black output for the smile and price checks.
    pub fn new(
        params: SabrParameters,
        forward: f64,
        time_to_expiry: f64,
        convention: VolatilityConvention,
    ) -> Result<Self> {
        params.check_convention(convention)?;
        params.checked_levels(
            forward,
            forward,
            time_to_expiry,
            convention == VolatilityConvention::Normal,
        )?;
        Ok(Self {
            params,
            forward,
            time_to_expiry,
            convention,
        })
    }

    /// Forward price or rate this smile is anchored on.
    pub fn forward(&self) -> f64 {
        self.forward
    }

    /// Time to expiry in years this smile is anchored on.
    pub fn time_to_expiry(&self) -> f64 {
        self.time_to_expiry
    }

    /// Convention determining the units of each implied volatility on this smile.
    pub fn convention(&self) -> VolatilityConvention {
        self.convention
    }

    /// Underlying SABR parameters.
    pub fn parameters(&self) -> &SabrParameters {
        &self.params
    }

    /// Evaluate the SABR smile on `strikes` and export strikes, vols and the quote-specific axis.
    ///
    /// # Arguments
    ///
    /// * `strikes` - Strike levels in the same price/rate units as the smile forward.
    ///
    /// # Errors
    ///
    /// Propagates implied-volatility evaluation errors from [`Self::generate_smile`].
    pub fn to_table(&self, strikes: &[f64]) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableEnvelope};
        let vols = self.generate_smile(strikes)?;
        let axis = if self.convention == VolatilityConvention::Normal {
            "strike_offset"
        } else {
            "log_moneyness"
        };
        let coordinates = strikes
            .iter()
            .map(|&strike| self.display_coordinate(strike))
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                TableColumn::float64("strike", strikes.iter().copied()),
                TableColumn::float64("vol", vols),
                TableColumn::float64(axis, coordinates),
            ],
            Default::default(),
        )
    }

    /// ATM implied volatility (strike = forward).
    ///
    /// # Returns
    ///
    /// Annualized Normal volatility in forward units or relative Black volatility, as selected.
    ///
    /// # Errors
    ///
    /// Returns an error if the volatility computation fails (e.g., invalid parameters).
    ///
    /// # Example
    ///
    /// ```
    /// use finstack_quant_models::volatility::VolatilityConvention;
    /// use finstack_quant_models::volatility::sabr::{
    ///     SabrParameters, SabrSmile,
    /// };
    ///
    /// let params = SabrParameters::new(0.2, 0.5, 0.3, -0.1, None).unwrap();
    /// let smile = SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal).expect("valid smile");
    ///
    /// let atm_vol = smile.atm_vol().unwrap();
    /// assert!(atm_vol > 0.0);
    /// ```
    #[must_use = "computed ATM volatility should be used"]
    pub fn atm_vol(&self) -> Result<f64> {
        self.params.implied_vol(
            self.forward,
            self.forward,
            self.time_to_expiry,
            self.convention,
        )
    }

    /// Implied volatility at one strike on this smile.
    ///
    /// The selected Normal quote uses absolute rate units. Black quotes use relative volatility.
    ///
    /// # Arguments
    ///
    /// * `strike` - Option strike in the same units as the smile's forward.
    ///
    /// # Errors
    ///
    /// Returns an error when the expiry, forward, or `strike` is outside the
    /// model domain or the Hagan expansion produces an invalid volatility.
    pub fn implied_vol(&self, strike: f64) -> Result<f64> {
        self.params
            .implied_vol(self.forward, strike, self.time_to_expiry, self.convention)
    }

    /// Generate volatility smile for given strikes.
    ///
    /// The quote type selected when constructing the smile determines all output units.
    ///
    /// # Arguments
    ///
    /// * `strikes` - Option strikes in the same price or rate units as the smile's forward.
    ///
    /// # Returns
    ///
    /// One implied volatility per strike, using absolute rate units for Normal quotes or
    /// relative volatility for Black quotes.
    ///
    /// # Errors
    ///
    /// Returns an error if implied volatility cannot be evaluated for any strike.
    pub fn generate_smile(&self, strikes: &[f64]) -> Result<Vec<f64>> {
        strikes
            .iter()
            .map(|&strike| self.implied_vol(strike))
            .collect()
    }

    // Use original differences when a shared shift can round nearby rates together.
    fn coordinate(&self, strike: f64) -> Result<Scale> {
        let normal = self.convention == VolatilityConvention::Normal;
        let levels =
            self.params
                .checked_levels(self.forward, strike, self.time_to_expiry, normal)?;
        let offset = Scale::new(strike).add_scaled(Scale::new(-self.forward));
        if normal {
            return Ok(offset);
        }
        let (x, y) = levels.ok_or_else(|| Error::Internal("missing Black coordinates".into()))?;
        let magnitude = scaled_ln_1p(offset.abs().div_scaled(Scale::new(x.min(y))))?;
        Ok(if strike < self.forward {
            magnitude.neg_scaled()
        } else {
            magnitude
        })
    }

    fn display_coordinate(&self, strike: f64) -> Result<f64> {
        self.coordinate(strike)?.checked_value()
    }

    /// Generate strike from absolute forward delta using the ATM volatility.
    ///
    /// Uses Bachelier delta for Normal quotes and Black delta on effective coordinates
    /// otherwise. This is an ATM-vol approximation, not a smile-consistent solve.
    ///
    /// # Arguments
    ///
    /// * `delta` - Absolute undiscounted forward delta strictly between zero and one.
    /// * `is_call` - True selects call delta, false selects absolute put delta.
    /// * `delta_rel_tol` - Relative error permitted on the smaller delta tail, strictly between zero and one.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid delta, tolerance, expiry or model coordinates,
    /// or if the represented strike misses the specified tail tolerance.
    pub fn strike_from_atm_delta(
        &self,
        delta: f64,
        is_call: bool,
        delta_rel_tol: f64,
    ) -> Result<f64> {
        if !delta.is_finite() || delta <= 0.0 || delta >= 1.0 {
            return Err(Error::Validation(
                "absolute delta must lie strictly between zero and one".into(),
            ));
        }
        if !(delta_rel_tol > 0.0 && delta_rel_tol < 1.0) {
            return Err(Error::Validation(
                "delta_rel_tol must be strictly between zero and one".into(),
            ));
        }
        let w = Scale::new(self.atm_vol()?).mul_scaled(Scale::new(self.time_to_expiry.sqrt()));
        let side = if is_call { 1. } else { -1. };
        let z = finstack_quant_core::math::special_functions::standard_normal_inv_cdf(delta)?;
        let normal = self.convention == VolatilityConvention::Normal;
        let half = if normal {
            Scale::new(0.)
        } else {
            w.mul_scaled(Scale::new(0.5))
        };
        let exponent = half.add_scaled(Scale::new(-side * z)).mul_scaled(w);
        let forward = Scale::new(self.forward);
        let strike = if normal {
            scaled_float_sum([forward, exponent])?
        } else {
            let shift = self.params.shift().unwrap_or(0.);
            let level = Scale::new(self.forward + shift);
            if exponent.exponent() < 0 {
                let movement = if exponent.exponent() < -54 {
                    exponent
                } else {
                    Scale::new(exponent.to_f64()?.exp_m1())
                };
                let [high, low] = level.mul_exact(movement);
                scaled_float_sum([forward, high, low])?
            } else {
                let [high, low] = level.mul_exact(scaled_exp(exponent.checked_value()?)?);
                scaled_float_sum([high, low, Scale::new(-shift)])?
            }
        }
        .checked_value()?;
        let coordinate = self.coordinate(strike)?;
        let d = side
            * half
                .add_scaled(coordinate.div_scaled(w).neg_scaled())
                .to_f64()?;
        let (tail, target) = if delta <= 0.5 {
            (d, delta)
        } else {
            (-d, 1.0 - delta)
        };
        let error = finstack_quant_core::math::special_functions::log_norm_cdf(tail)? - target.ln();
        if !((-delta_rel_tol).ln_1p()..=delta_rel_tol.ln_1p()).contains(&error) {
            return Err(Error::Validation(
                "represented strike misses the ATM delta tolerance".into(),
            ));
        }
        Ok(strike)
    }

    /// Check unit-forward call premiums for price, vertical spread and convexity violations.
    ///
    /// # Arguments
    ///
    /// * `strikes` - At least two finite, strictly ascending strikes in the quote convention.
    /// * `price_abs_tol` - Finite nonnegative maximum permitted excess in unit-forward premium.
    pub fn validate_no_arbitrage(
        &self,
        strikes: &[f64],
        price_abs_tol: f64,
    ) -> Result<ArbitrageReport> {
        validate_arbitrage_grid(strikes, price_abs_tol)?;
        self.post_repair_validation(strikes, &self.generate_smile(strikes)?, price_abs_tol)
    }

    /// Repair a sampled smile by taking the greatest convex call premiums below the raw quotes.
    ///
    /// # Arguments
    ///
    /// * `strikes` - At least two strictly ascending finite strikes on the smile's quote axis.
    /// * `price_abs_tol` - Finite nonnegative tolerance for checking repriced unit-forward premiums.
    /// * `max_abs_reduction` - Maximum permitted decrease at any strike in unit-forward premium.
    /// * `controls` - Explicit native annual-volatility inverse bracket, work limit and premium gates.
    pub fn repair_arbitrage(
        &self,
        strikes: &[f64],
        price_abs_tol: f64,
        max_abs_reduction: f64,
        controls: &IvControls,
    ) -> Result<SabrRepair> {
        strikes
            .len()
            .checked_mul(controls.get_max_iterations())
            .ok_or_else(|| Error::Validation("SABR repair inverse work budget overflows".into()))?;
        validate_arbitrage_grid(strikes, price_abs_tol)?;
        if !max_abs_reduction.is_finite() || max_abs_reduction < 0.0 {
            return Err(Error::Validation(
                "max_abs_reduction must be finite and nonnegative".into(),
            ));
        }
        let mut vols = self.generate_smile(strikes)?;
        let raw = self.prices(strikes, &vols)?;
        let targets = self.grid(strikes, &raw)?.targets(max_abs_reduction)?;
        let mut display = raw.clone();
        let mut changed = vec![false; strikes.len()];
        for (i, target) in targets.iter().enumerate() {
            if let Some(target) = target {
                display[i] = target.display_price()?;
                changed[i] = true;
                vols[i] = match target.inverse_premium()? {
                    None => 0.0,
                    Some(premium) => crate::closed_form::implied_vol(
                        &self.option_model(strikes[i])?,
                        premium,
                        controls,
                    )?,
                };
            }
        }
        let prices = self.prices(strikes, &vols)?;
        let mut reductions = Vec::with_capacity(prices.len());
        for (i, target) in targets.iter().enumerate() {
            let accepted = match target {
                Some(target) => {
                    target.accepts(prices[i], raw[i], max_abs_reduction, price_abs_tol)?
                }
                None => prices[i].to_bits() == raw[i].to_bits(),
            };
            if !accepted {
                return Err(Error::Internal(format!(
                    "Repriced SABR repair at strike {} exceeds the premium tolerance or reduction limit",
                    strikes[i]
                )));
            }
            reductions.push(raw[i] - prices[i]);
        }
        let post = self
            .grid(strikes, &prices)?
            .report(self.time_to_expiry, price_abs_tol)?;
        if post.status != ArbitrageStatus::Passed {
            return Err(Error::Internal(format!(
                "Repriced SABR grid has {} static arbitrage violations",
                post.violations.len()
            )));
        }
        Ok(SabrRepair {
            strikes: strikes.to_vec(),
            convention: self.convention,
            shift: self.params.shift(),
            vols,
            changed,
            targets: display,
            prices,
            reductions,
            report: post,
        })
    }

    fn prices(&self, strikes: &[f64], vols: &[f64]) -> Result<Vec<f64>> {
        strikes
            .iter()
            .zip(vols)
            .map(|(&k, &v)| self.call_price(k, v))
            .collect()
    }

    fn grid(&self, strikes: &[f64], prices: &[f64]) -> Result<Grid> {
        let shift = match self.convention {
            VolatilityConvention::Normal => None,
            VolatilityConvention::Lognormal => Some(0.0),
            VolatilityConvention::ShiftedLognormal { shift } => Some(shift),
        };
        Grid::new(self.forward, strikes, prices, shift)
    }

    fn post_repair_validation(
        &self,
        strikes: &[f64],
        vols: &[f64],
        price_abs_tol: f64,
    ) -> Result<ArbitrageReport> {
        validate_arbitrage_grid(strikes, price_abs_tol)?;
        if strikes.len() != vols.len() {
            return Err(Error::Validation(
                "SABR strikes and volatilities require equal lengths".into(),
            ));
        }
        self.grid(strikes, &self.prices(strikes, vols)?)?
            .report(self.time_to_expiry, price_abs_tol)
    }

    fn option_model(&self, strike: f64) -> Result<crate::closed_form::OptionModel> {
        use crate::closed_form::OptionModel;
        let forward = self.forward;
        let expiry = self.time_to_expiry;
        let model = match self.convention {
            VolatilityConvention::Normal => OptionModel::Bachelier {
                forward,
                strike,
                expiry,
                is_call: true,
            },
            VolatilityConvention::Lognormal => OptionModel::Black76 {
                forward,
                strike,
                expiry,
                is_call: true,
            },
            VolatilityConvention::ShiftedLognormal { shift } => OptionModel::ShiftedBlack {
                forward,
                strike,
                shift,
                expiry,
                is_call: true,
            },
        };
        Ok(model)
    }

    fn call_price(&self, strike: f64, vol: f64) -> Result<f64> {
        crate::closed_form::price_at(&self.option_model(strike)?, vol)
    }
}

fn validate_arbitrage_grid(strikes: &[f64], price_abs_tol: f64) -> Result<()> {
    if !price_abs_tol.is_finite() || price_abs_tol < 0.0 {
        return Err(Error::Validation(
            "SABR price tolerance must be finite and nonnegative".into(),
        ));
    }
    if strikes.len() < 2
        || strikes.iter().any(|strike| !strike.is_finite())
        || strikes.windows(2).any(|pair| pair[1] <= pair[0])
    {
        return Err(Error::Validation(
            "SABR arbitrage strikes must be finite and strictly ascending".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod smile_tests {
    #![allow(clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::volatility::arbitrage::ArbitrageType;
    use crate::volatility::sabr::SabrParameters;

    /// MODB-006: log-moneyness is on the shifted axis, for negative and
    /// positive forwards alike.
    #[test]
    fn log_moneyness_uses_the_displacement_shift() {
        let shifted = SabrParameters::new(0.01, 0.5, 0.3, -0.2, Some(0.02)).expect("params");
        let negative = SabrSmile::new(
            shifted.clone(),
            -0.001,
            1.0,
            VolatilityConvention::ShiftedLognormal { shift: 0.02 },
        )
        .expect("valid smile");
        let got: Vec<f64> = [-0.005, 0.0, 0.005]
            .iter()
            .map(|&k| negative.display_coordinate(k).expect("coordinate"))
            .collect();
        for (g, e) in got.iter().zip([
            -0.236_388_778_064_230_4,
            0.051_293_294_387_550_48,
            0.274_436_845_701_760_36,
        ]) {
            assert!((g - e).abs() < 1e-14, "{g} vs {e}");
        }
        let positive = SabrSmile::new(
            shifted,
            0.01,
            1.0,
            VolatilityConvention::ShiftedLognormal { shift: 0.02 },
        )
        .expect("valid smile");
        assert!(
            (positive.display_coordinate(0.005).expect("coordinate") - (-0.18232155679395462))
                .abs()
                < 1e-15
        );
        assert!(
            (positive.display_coordinate(0.02).expect("coordinate") - 0.2876820724517809).abs()
                < 1e-15
        );

        let unshifted = SabrParameters::new(0.2, 0.5, 0.3, -0.1, None).expect("params");
        let smile = SabrSmile::new(unshifted, 100.0, 1.0, VolatilityConvention::Lognormal)
            .expect("valid smile");
        assert!(
            (smile.display_coordinate(110.0).expect("coordinate") - 0.09531017980432487).abs()
                < 1e-15
        );
        let normal = SabrSmile::new(
            SabrParameters::new(0.01, 0.0, 0.3, -0.1, None).expect("params"),
            -0.001,
            1.0,
            VolatilityConvention::Normal,
        )
        .expect("valid smile");
        assert_eq!(normal.display_coordinate(0.001).expect("offset"), 0.002);
        assert!(
            normal
                .strike_from_atm_delta(0.99, true, 1e-10)
                .expect("signed")
                < 0.0
        );
        let positive_backbone = SabrSmile::new(
            SabrParameters::new(0.5, 1.0, 0.0, 0.0, None).expect("params"),
            0.01,
            1.0,
            VolatilityConvention::Normal,
        )
        .expect("valid smile");
        assert!(
            positive_backbone
                .strike_from_atm_delta(0.99, true, 1e-10)
                .is_err()
        );
        for tol in [0.0, 1.0, f64::NAN] {
            assert!(normal.strike_from_atm_delta(0.25, true, tol).is_err());
        }
    }

    #[test]
    fn uneven_strike_grid_preserves_flat_arbitrage_free_smile() {
        let params = SabrParameters::new(0.2, 1.0, 0.0, 0.0, None).expect("valid parameters");
        let smile = SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal)
            .expect("valid smile");
        for strikes in [[99.0, 100.0, 120.0], [80.0, 100.0, 101.0]] {
            assert!(
                smile
                    .validate_no_arbitrage(&strikes, 1e-8)
                    .expect("diagnostics")
                    .status
                    == ArbitrageStatus::Passed
            );
            let repaired = smile
                .repair_arbitrage(
                    &strikes,
                    1e-8,
                    10.0,
                    &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap(),
                )
                .expect("clean repair")
                .vols;
            assert!(repaired.iter().all(|vol| (vol - 0.2).abs() < 1e-12));
            assert!(
                smile
                    .post_repair_validation(&strikes, &[0.2, 0.8, 0.2], 0.05)
                    .expect("invalid-smile diagnostics")
                    .status
                    == ArbitrageStatus::Failed
            );
        }
    }

    #[test]
    fn two_strike_repair_removes_monotonicity_arbitrage() {
        let params = SabrParameters::new(0.01, 1.0, 1.0, 0.0, None).expect("valid parameters");
        let smile = SabrSmile::new(params, 100.0, 10.0, VolatilityConvention::Lognormal)
            .expect("valid smile");
        let strikes = [100.0, 120.0];
        let before = smile
            .validate_no_arbitrage(&strikes, 0.0)
            .expect("raw diagnostics");
        assert_eq!(before.counts_by_type[&ArbitrageType::VerticalSpread], 1);
        let repaired = smile
            .repair_arbitrage(
                &strikes,
                1e-8,
                10.0,
                &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap(),
            )
            .expect("two-strike monotonicity repair");
        assert_eq!(repaired.strikes(), &strikes);
        assert_eq!(repaired.changed(), &[false, true]);
        assert_eq!(repaired.reductions()[0], 0.);
        assert!(repaired.reductions()[1] > 0.);
        assert_eq!(repaired.convention(), VolatilityConvention::Lognormal);
        assert_eq!(repaired.shift(), None);
        // The independent ATM premium caps both calls after repair.
        for &price in repaired.prices().iter().chain(repaired.targets()) {
            assert!((price - 2.312547610256058).abs() < 1e-8);
        }
        assert!(repaired.report().status == ArbitrageStatus::Passed);
    }

    #[test]
    fn arbitrage_repair_rejects_insufficient_grids() {
        let smile = SabrSmile::new(
            SabrParameters::new(0.2, 1.0, 0.0, 0.0, None).unwrap(),
            100.0,
            1.0,
            VolatilityConvention::Lognormal,
        )
        .expect("valid smile");
        for strikes in [vec![], vec![100.0]] {
            assert!(
                smile
                    .repair_arbitrage(
                        &strikes,
                        1e-9,
                        1.0,
                        &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap()
                    )
                    .is_err()
            );
        }
    }

    #[test]
    fn repaired_vertical_spread_respects_payoff_and_move_limit() {
        let smile = SabrSmile::new(
            SabrParameters::new(0.10, 1.0, 1.0, -0.25, None).unwrap(),
            100.0,
            10.0,
            VolatilityConvention::Lognormal,
        )
        .expect("valid smile");
        let strikes = [80.0, 85.0, 90.0];
        let report = smile.validate_no_arbitrage(&strikes, 1e-8).unwrap();
        assert!(
            report
                .counts_by_type
                .contains_key(&ArbitrageType::VerticalSpread)
        );
        assert!(
            smile
                .repair_arbitrage(
                    &strikes,
                    1e-8,
                    0.01,
                    &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap()
                )
                .is_err()
        );
        let repaired = smile
            .repair_arbitrage(
                &strikes,
                1e-8,
                10.0,
                &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap(),
            )
            .unwrap()
            .vols;
        let p = smile.prices(&strikes, &repaired).expect("prices");
        // QuantLib Black calls on the independent Hagan quotes. The lower
        // convex envelope joins the (0,100) anchor to strike 90. Allow
        // the same 1e-8 premium budget used by the production inversion.
        for (actual, expected) in
            p.iter()
                .zip([37.74612668967422, 33.85525960777886, 29.964392525883497])
        {
            assert!((actual - expected).abs() < 1e-8, "premium {actual}");
        }
    }

    #[test]
    fn arbitrage_diagnostics_reject_invalid_strikes_and_tolerance() {
        let params = SabrParameters::new(0.2, 1.0, 0.0, 0.0, None).expect("valid parameters");
        let smile = SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal)
            .expect("valid smile");
        for strikes in [
            [100.0, 99.0, 120.0],
            [99.0, 100.0, 100.0],
            [99.0, f64::NAN, 120.0],
        ] {
            assert!(smile.validate_no_arbitrage(&strikes, 0.0).is_err());
            assert!(
                smile
                    .repair_arbitrage(
                        &strikes,
                        1e-8,
                        10.0,
                        &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap()
                    )
                    .is_err()
            );
        }
        assert!(
            smile
                .validate_no_arbitrage(&[99.0, 100.0, 120.0], f64::NAN)
                .is_err()
        );
    }

    /// At the money, the undiscounted Black-76 premium is F times N(d1) − N(d2).
    #[test]
    fn call_price_matches_unit_forward_black_atm() {
        let f = 100.0_f64;
        let k = f;
        let vol = 0.20_f64;
        let t = 1.0_f64;
        let expected = 7.965567455405804;

        let params = SabrParameters::new(0.20, 0.5, 0.30, -0.20, None).expect("valid SABR params");
        let smile =
            SabrSmile::new(params, f, t, VolatilityConvention::Lognormal).expect("valid smile");
        let got = smile.call_price(k, vol).expect("call");
        assert!(
            (got - expected).abs() < 1e-10,
            "call_price should use Black-76: got {got:.8}, expected {expected:.8}"
        );
    }

    #[test]
    fn normal_and_shifted_sabr_arbitrage_validation_and_repair() {
        let normal_params =
            SabrParameters::new(0.01, 0.0, 0.25, -0.15, None).expect("normal params");
        let normal_smile = SabrSmile::new(normal_params, -0.002, 1.0, VolatilityConvention::Normal)
            .expect("valid smile");
        let strikes = [-0.010, -0.005, -0.002, 0.001, 0.005];
        assert!(
            normal_smile
                .validate_no_arbitrage(&strikes, 0.0)
                .expect("normal arbitrage validation")
                .status
                == ArbitrageStatus::Passed
        );
        let repaired_normal = normal_smile
            .repair_arbitrage(
                &strikes,
                1e-8,
                10.0,
                &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap(),
            )
            .expect("normal arbitrage repair")
            .vols;
        assert_eq!(repaired_normal.len(), strikes.len());
        // Independent Decimal exact-CEV quotes on a clean grid.
        for (actual, expected) in repaired_normal.iter().zip([
            0.010262811419813904,
            0.010115821711743345,
            0.010050325520833334,
            0.010003012385362279,
            0.009969214341655104,
        ]) {
            assert!((actual - expected).abs() < 1e-12);
        }

        let shifted_params =
            SabrParameters::new(0.02, 0.5, 0.25, -0.15, Some(0.03)).expect("shifted params");
        let shifted_smile = SabrSmile::new(
            shifted_params,
            -0.002,
            1.0,
            VolatilityConvention::ShiftedLognormal { shift: 0.03 },
        )
        .expect("valid smile");
        assert!(
            shifted_smile
                .validate_no_arbitrage(&strikes, 0.0)
                .expect("shifted arbitrage validation")
                .status
                == ArbitrageStatus::Passed
        );
        let repaired_shifted = shifted_smile
            .repair_arbitrage(
                &strikes,
                1e-8,
                10.0,
                &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap(),
            )
            .expect("shifted arbitrage repair")
            .vols;
        assert_eq!(repaired_shifted.len(), strikes.len());
        // Independent Decimal Hagan quotes on a clean grid.
        for (actual, expected) in repaired_shifted.iter().zip([
            0.14398444853729161,
            0.1266415067721842,
            0.12007518781054148,
            0.11605381206726564,
            0.11386632106155255,
        ]) {
            assert!((actual - expected).abs() < 1e-12);
        }
    }

    /// A clean smile retains its upper-wing premiums.
    #[test]
    fn test_repair_arbitrage_no_cascade_on_upper_wing() {
        let params = SabrParameters::new(0.20, 0.5, 0.30, -0.20, None).expect("valid SABR params");
        let forward = 100.0_f64;
        let smile = SabrSmile::new(params, forward, 1.0, VolatilityConvention::Lognormal)
            .expect("valid smile");
        let price_abs_tol = 1e-10;

        let strikes = [80., 90., 100., 110., 120.];
        let repaired = smile
            .repair_arbitrage(
                &strikes,
                price_abs_tol,
                10.,
                &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap(),
            )
            .unwrap()
            .vols;
        assert_eq!(repaired.len(), strikes.len());
        // Independent Gaussian Black premiums from Decimal exact-CEV quotes.
        let expected = [
            20.00000000213727,
            10.000053677393424,
            0.8033797135794103,
            6.18908752377835e-06,
            4.0706661558591874e-11,
        ];
        for (price, target) in smile
            .prices(&strikes, &repaired)
            .unwrap()
            .iter()
            .zip(expected)
        {
            assert!((price - target).abs() < price_abs_tol, "premium {price}");
        }
    }

    /// `repair_arbitrage` must re-run no-arbitrage validation on the *repaired*
    /// vols before returning them. The fix wires `post_repair_validation` after
    /// the price→vol inversion; this test pins the contract that any `Ok`
    /// result from `repair_arbitrage` is itself arbitrage-free.
    ///
    /// Failure mode under test: the old code returned the post-inversion vols
    /// directly, with no check that the inversion preserved the repair — a
    /// silent Newton miss could hand back a still-arbitraged smile.
    #[test]
    fn test_repair_arbitrage_output_is_revalidated_arbitrage_free() {
        let params = SabrParameters::new(0.22, 0.6, 0.45, -0.30, None).expect("valid SABR params");
        let forward = 100.0_f64;
        let smile = SabrSmile::new(params, forward, 0.75, VolatilityConvention::Lognormal)
            .expect("valid smile");
        let price_abs_tol = 1e-10;

        let strikes: Vec<f64> = (70..=130).step_by(5).map(f64::from).collect();

        let repaired = smile
            .repair_arbitrage(
                &strikes,
                price_abs_tol,
                12.0,
                &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap(),
            )
            .expect("repair should succeed on a well-behaved smile")
            .vols;
        assert_eq!(repaired.len(), strikes.len());

        let post = smile
            .post_repair_validation(&strikes, &repaired, price_abs_tol)
            .expect("post-repair validation should run");
        assert!(
            post.status == ArbitrageStatus::Passed,
            "repair_arbitrage output must be re-validated arbitrage-free: \
             {:?} butterfly, {:?} monotonicity violation(s)",
            post.counts_by_type.get(&ArbitrageType::Butterfly),
            post.counts_by_type.get(&ArbitrageType::VerticalSpread)
        );

        let expected = [
            0.08251804467784885,
            0.07336077242639825,
            0.06457741211709105,
            0.056132291578132605,
            0.04807365731458449,
            0.04071514495309527,
            0.035231116986224324,
            0.03388462028351146,
            0.03639318870413444,
            0.04036387173485661,
            0.044633698879831,
            0.04884620203397942,
            0.052897243718324,
        ];
        for (price, target) in repaired.iter().zip(expected) {
            assert!((price - target).abs() < 1e-12);
        }
    }

    #[test]
    fn test_repair_arbitrage_inversion_can_invert_clean_smile_targets() {
        let params = SabrParameters::new(0.20, 0.5, 0.30, -0.20, None).expect("valid SABR params");
        let smile = SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal)
            .expect("valid smile");
        let strikes: Vec<f64> = (80..=120).step_by(5).map(f64::from).collect();

        let repaired = smile
            .repair_arbitrage(
                &strikes,
                1e-8,
                10.0,
                &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap(),
            )
            .expect("inversion must converge for a clean, attainable smile")
            .vols;

        // Observe clean prices, and exercise the inversion itself on a
        // separately priced ATM call and a target above the Black cap.
        let expected = [
            20.00000000213727,
            15.000000285091616,
            10.000053677393424,
            5.011172236227154,
            0.8033797135794103,
            0.0053537206260384496,
            6.18908752377835e-06,
            1.0743246929089394e-08,
            4.0706661558591874e-11,
        ];
        for (price, target) in smile
            .prices(&strikes, &repaired)
            .unwrap()
            .iter()
            .zip(expected)
        {
            assert!((price - target).abs() < 1e-8);
        }
        let model = smile.option_model(100.0).unwrap();
        let controls = IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8).unwrap();
        assert!(
            (crate::closed_form::implied_vol(&model, 7.965567455405804, &controls).unwrap() - 0.2)
                .abs()
                < 1e-8
        );
        assert!(crate::closed_form::implied_vol(&model, 101.0, &controls).is_err());
    }
}
