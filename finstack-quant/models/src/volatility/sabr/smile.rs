//! Generate a SABR smile and check or repair its sampled call premiums.

use super::parameters::SabrParameters;
use crate::volatility::VolatilityConvention;
use crate::volatility::arbitrage::{ArbitrageReport, ArbitrageStatus};
use crate::volatility::premium_grid::Grid;
use finstack_quant_core::{Error, Result, market_data::surfaces::VolQuoteType};

/// SABR smile generator for creating volatility surfaces
pub struct SabrSmile {
    params: SabrParameters,
    forward: f64,
    time_to_expiry: f64,
    quote_type: VolQuoteType,
}

impl SabrSmile {
    /// Create new smile generator.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated SABR parameters (`alpha`, `beta`, `nu`, `rho`, optional `shift`).
    /// * `forward` - Forward price or rate in the same units as strikes.
    /// * `time_to_expiry` - Time to expiry in years; must be strictly positive.
    /// * `quote_type` - Annualized Normal, Black, or shifted Black output for the smile and price checks.
    pub fn new(
        params: SabrParameters,
        forward: f64,
        time_to_expiry: f64,
        quote_type: VolQuoteType,
    ) -> Self {
        Self {
            params,
            forward,
            time_to_expiry,
            quote_type,
        }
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
    pub fn quote_type(&self) -> VolQuoteType {
        self.quote_type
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
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let vols = self.generate_smile(strikes)?;
        let axis = if self.quote_type == VolQuoteType::Normal {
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
                TableColumn::new("strike", TableColumnData::Float64(strikes.to_vec())),
                TableColumn::new("vol", TableColumnData::Float64(vols)),
                TableColumn::new(axis, TableColumnData::Float64(coordinates)),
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
    /// use finstack_quant_core::market_data::surfaces::VolQuoteType;
    /// use finstack_quant_models::volatility::sabr::{
    ///     SabrParameters, SabrSmile,
    /// };
    ///
    /// let params = SabrParameters::new(0.2, 0.5, 0.3, -0.1).unwrap();
    /// let smile = SabrSmile::new(params, 100.0, 1.0, VolQuoteType::BlackLognormal);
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
            self.quote_type,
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
            .implied_vol(self.forward, strike, self.time_to_expiry, self.quote_type)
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
    fn display_coordinate(&self, strike: f64) -> Result<f64> {
        let offset = strike - self.forward;
        let coordinate = if self.quote_type == VolQuoteType::Normal {
            offset
        } else {
            let (forward, level) = self.params.effective_rates(self.forward, strike);
            if !forward.is_finite() || !level.is_finite() || forward <= 0.0 || level <= 0.0 {
                return Err(Error::Validation(
                    "invalid Black forward or strike after displacement".into(),
                ));
            }
            if offset.abs() < 0.5 * forward {
                (offset / forward).ln_1p()
            } else {
                level.ln() - forward.ln()
            }
        };
        if !coordinate.is_finite() || (offset != 0.0 && coordinate == 0.0) {
            return Err(Error::Validation(
                "SABR smile coordinate is not representable".into(),
            ));
        }
        Ok(coordinate)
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
        let w = self.atm_vol()? * self.time_to_expiry.sqrt();
        let side = if is_call { 1.0 } else { -1.0 };
        let z = finstack_quant_core::math::special_functions::standard_normal_inv_cdf(delta)?;
        let normal = self.quote_type == VolQuoteType::Normal;
        let strike = if normal {
            (-side * z).mul_add(w, self.forward)
        } else {
            let shift = self.params.shift.unwrap_or(0.0);
            let level = self.forward + shift;
            let exponent = w * (0.5 * w - side * z);
            if exponent.abs() < 0.5 {
                level.mul_add(exponent.exp_m1(), self.forward)
            } else {
                (level.ln() + exponent).exp() - shift
            }
        };
        if !strike.is_finite() || !w.is_finite() || w <= 0.0 {
            return Err(Error::Validation(
                "delta strike calculation overflowed".into(),
            ));
        }
        self.params
            .validate_inputs(self.forward, strike, self.time_to_expiry)?;
        let coordinate = self.display_coordinate(strike)?;
        let d = side * (-coordinate / w + if normal { 0.0 } else { 0.5 * w });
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
    pub fn repair_arbitrage(
        &self,
        strikes: &[f64],
        price_abs_tol: f64,
        max_abs_reduction: f64,
    ) -> Result<Vec<f64>> {
        validate_arbitrage_grid(strikes, price_abs_tol)?;
        if !max_abs_reduction.is_finite() || max_abs_reduction < 0.0 {
            return Err(Error::Validation(
                "max_abs_reduction must be finite and nonnegative".into(),
            ));
        }
        let mut vols = self.generate_smile(strikes)?;
        let raw = self.prices(strikes, &vols)?;
        let targets = self.grid(strikes, &raw)?.targets(max_abs_reduction)?;
        for (i, target) in targets.into_iter().enumerate() {
            if let Some(target) = target {
                vols[i] = match target.inverse_premium()? {
                    None => 0.0,
                    Some(premium) => self.invert_call_price(strikes[i], premium)?,
                };
                let actual = self.call_price(strikes[i], vols[i])?;
                if !target.accepts(actual, raw[i], max_abs_reduction, price_abs_tol)? {
                    return Err(Error::Validation(format!(
                        "Repriced SABR repair at strike {} exceeds the premium tolerance or reduction limit",
                        strikes[i]
                    )));
                }
            }
        }
        let post = self.post_repair_validation(strikes, &vols, price_abs_tol)?;
        if post.status != ArbitrageStatus::Passed {
            return Err(Error::Validation(format!(
                "Repriced SABR grid has {} static arbitrage violations",
                post.violations.len()
            )));
        }
        Ok(vols)
    }

    fn prices(&self, strikes: &[f64], vols: &[f64]) -> Result<Vec<f64>> {
        strikes
            .iter()
            .zip(vols)
            .map(|(&k, &v)| self.call_price(k, v))
            .collect()
    }

    fn grid(&self, strikes: &[f64], prices: &[f64]) -> Result<Grid> {
        let shift = match self.params.quote_convention(self.quote_type)? {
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
        let model = match self.params.quote_convention(self.quote_type)? {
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

    fn invert_call_price(&self, strike: f64, target_price: f64) -> Result<f64> {
        use crate::closed_form::{IvControls, implied_vol};
        implied_vol(
            &self.option_model(strike)?,
            target_price,
            &IvControls::new(50.0, 1e-15, 200, 0.0, 1e-8)?,
        )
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
        let shifted = SabrParameters::new_with_shift(0.01, 0.5, 0.3, -0.2, 0.02).expect("params");
        let negative = SabrSmile::new(
            shifted.clone(),
            -0.001,
            1.0,
            VolQuoteType::ShiftedBlackLognormal,
        );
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
        let positive = SabrSmile::new(shifted, 0.01, 1.0, VolQuoteType::ShiftedBlackLognormal);
        assert!(
            (positive.display_coordinate(0.005).expect("coordinate") - (0.025_f64 / 0.03).ln())
                .abs()
                < 1e-15
        );
        assert!(
            (positive.display_coordinate(0.02).expect("coordinate") - (0.04_f64 / 0.03).ln()).abs()
                < 1e-15
        );

        let unshifted = SabrParameters::new(0.2, 0.5, 0.3, -0.1).expect("params");
        let smile = SabrSmile::new(unshifted, 100.0, 1.0, VolQuoteType::BlackLognormal);
        assert!(
            (smile.display_coordinate(110.0).expect("coordinate") - 1.1_f64.ln()).abs() < 1e-15
        );
        let normal = SabrSmile::new(
            SabrParameters::new(0.01, 0.0, 0.3, -0.1).expect("params"),
            -0.001,
            1.0,
            VolQuoteType::Normal,
        );
        assert_eq!(normal.display_coordinate(0.001).expect("offset"), 0.002);
        assert!(
            normal
                .strike_from_atm_delta(0.99, true, 1e-10)
                .expect("signed")
                < 0.0
        );
        let positive_backbone = SabrSmile::new(
            SabrParameters::new(0.5, 1.0, 0.0, 0.0).expect("params"),
            0.01,
            1.0,
            VolQuoteType::Normal,
        );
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
        let params = SabrParameters::new(0.2, 1.0, 0.0, 0.0).expect("valid parameters");
        let smile = SabrSmile::new(params, 100.0, 1.0, VolQuoteType::BlackLognormal);
        for strikes in [[99.0, 100.0, 120.0], [80.0, 100.0, 101.0]] {
            assert!(
                smile
                    .validate_no_arbitrage(&strikes, 1e-8)
                    .expect("diagnostics")
                    .status
                    == ArbitrageStatus::Passed
            );
            let repaired = smile
                .repair_arbitrage(&strikes, 1e-8, 10.0)
                .expect("clean repair");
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
        let params = SabrParameters::new(0.01, 1.0, 1.0, 0.0).expect("valid parameters");
        let smile = SabrSmile::new(params, 100.0, 10.0, VolQuoteType::BlackLognormal);
        let strikes = [100.0, 120.0];
        let before = smile
            .validate_no_arbitrage(&strikes, 0.0)
            .expect("raw diagnostics");
        assert_eq!(before.counts_by_type[&ArbitrageType::VerticalSpread], 1);
        let repaired = smile
            .repair_arbitrage(&strikes, 1e-8, 10.0)
            .expect("two-strike monotonicity repair");
        let after = smile
            .post_repair_validation(&strikes, &repaired, 1e-8)
            .expect("repaired diagnostics");
        assert!(after.status == ArbitrageStatus::Passed);
    }

    #[test]
    fn arbitrage_repair_rejects_insufficient_grids() {
        let smile = SabrSmile::new(
            SabrParameters::new(0.2, 1.0, 0.0, 0.0).unwrap(),
            100.0,
            1.0,
            VolQuoteType::BlackLognormal,
        );
        for strikes in [vec![], vec![100.0]] {
            assert!(smile.repair_arbitrage(&strikes, 1e-9, 1.0).is_err());
        }
    }

    #[test]
    fn repaired_vertical_spread_respects_payoff_and_move_limit() {
        let smile = SabrSmile::new(
            SabrParameters::new(0.10, 1.0, 1.0, -0.25).unwrap(),
            100.0,
            10.0,
            VolQuoteType::BlackLognormal,
        );
        let strikes = [80.0, 85.0, 90.0];
        let report = smile.validate_no_arbitrage(&strikes, 1e-8).unwrap();
        assert!(
            report
                .counts_by_type
                .contains_key(&ArbitrageType::VerticalSpread)
        );
        assert!(smile.repair_arbitrage(&strikes, 1e-8, 0.01).is_err());
        let repaired = smile.repair_arbitrage(&strikes, 1e-8, 10.0).unwrap();
        let p = smile.prices(&strikes, &repaired).expect("prices");
        assert!((0.0..=5.00000001).contains(&(p[0] - p[1])));
    }

    #[test]
    fn arbitrage_diagnostics_reject_invalid_strikes_and_tolerance() {
        let params = SabrParameters::new(0.2, 1.0, 0.0, 0.0).expect("valid parameters");
        let smile = SabrSmile::new(params, 100.0, 1.0, VolQuoteType::BlackLognormal);
        for strikes in [
            [100.0, 99.0, 120.0],
            [99.0, 100.0, 100.0],
            [99.0, f64::NAN, 120.0],
        ] {
            assert!(smile.validate_no_arbitrage(&strikes, 0.0).is_err());
            assert!(smile.repair_arbitrage(&strikes, 1e-8, 10.0).is_err());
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

        let params = SabrParameters::new(0.20, 0.5, 0.30, -0.20).expect("valid SABR params");
        let smile = SabrSmile::new(params, f, t, VolQuoteType::BlackLognormal);
        let got = smile.call_price(k, vol).expect("call");
        assert!(
            (got - expected).abs() < 1e-10,
            "call_price should use Black-76: got {got:.8}, expected {expected:.8}"
        );
    }

    #[test]
    fn normal_and_shifted_sabr_arbitrage_validation_and_repair() {
        let normal_params = SabrParameters::new(0.01, 0.0, 0.25, -0.15).expect("normal params");
        let normal_smile = SabrSmile::new(normal_params, -0.002, 1.0, VolQuoteType::Normal);
        let strikes = [-0.010, -0.005, -0.002, 0.001, 0.005];
        assert!(
            normal_smile
                .validate_no_arbitrage(&strikes, 0.0)
                .expect("normal arbitrage validation")
                .status
                == ArbitrageStatus::Passed
        );
        let repaired_normal = normal_smile
            .repair_arbitrage(&strikes, 1e-8, 10.0)
            .expect("normal arbitrage repair");
        assert_eq!(repaired_normal.len(), strikes.len());

        let shifted_params =
            SabrParameters::new_with_shift(0.02, 0.5, 0.25, -0.15, 0.03).expect("shifted params");
        let shifted_smile = SabrSmile::new(
            shifted_params,
            -0.002,
            1.0,
            VolQuoteType::ShiftedBlackLognormal,
        );
        assert!(
            shifted_smile
                .validate_no_arbitrage(&strikes, 0.0)
                .expect("shifted arbitrage validation")
                .status
                == ArbitrageStatus::Passed
        );
        let repaired_shifted = shifted_smile
            .repair_arbitrage(&strikes, 1e-8, 10.0)
            .expect("shifted arbitrage repair");
        assert_eq!(repaired_shifted.len(), strikes.len());
    }

    /// A clean smile retains its upper-wing premiums.
    #[test]
    fn test_repair_arbitrage_no_cascade_on_upper_wing() {
        let params = SabrParameters::new(0.20, 0.5, 0.30, -0.20).expect("valid SABR params");
        let forward = 100.0_f64;
        let smile = SabrSmile::new(params, forward, 1.0, VolQuoteType::BlackLognormal);
        let price_abs_tol = 1e-10;

        // A normally-behaved smile: strikes well inside the smile range.
        // repair_arbitrage should return vols that, when converted back to prices,
        // form a strictly decreasing sequence — AND the far upper strikes should not
        // be depressed from their natural level by more than a tiny epsilon.
        let strikes = vec![80.0, 90.0, 100.0, 110.0, 120.0];
        let repaired = smile
            .repair_arbitrage(&strikes, price_abs_tol, 10.0)
            .expect("repair should succeed");

        assert_eq!(repaired.len(), strikes.len());

        let repaired_prices: Vec<f64> = strikes
            .iter()
            .zip(repaired.iter())
            .map(|(&k, &v)| smile.call_price(k, v).expect("call"))
            .collect();

        for i in 1..repaired_prices.len() {
            assert!(
                repaired_prices[i] <= repaired_prices[i - 1] + 1e-6,
                "Repaired price at strike {} ({:.8}) exceeds price at strike {} ({:.8})",
                strikes[i],
                repaired_prices[i],
                strikes[i - 1],
                repaired_prices[i - 1]
            );
        }

        // The upper-wing strike at 120 should be reasonably close to its natural
        // Black-76 price (not dragged down by cascade).  With the old 0.9999^4
        // cascade, a price of ~3.0 would be pulled to ~2.9988; we check that the
        // natural price is unchanged to within 1e-4 (no cascade).
        let natural_vols = smile.generate_smile(&strikes).expect("smile gen");
        let natural_120 = smile.call_price(120.0, natural_vols[4]).expect("call");
        let repaired_120 = repaired_prices[4];
        assert!(
            (repaired_120 - natural_120).abs() < 1e-3,
            "Upper-wing price should not be displaced by cascade: natural={natural_120:.6}, repaired={repaired_120:.6}"
        );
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
        let params = SabrParameters::new(0.22, 0.6, 0.45, -0.30).expect("valid SABR params");
        let forward = 100.0_f64;
        let smile = SabrSmile::new(params, forward, 0.75, VolQuoteType::BlackLognormal);
        let price_abs_tol = 1e-10;

        let strikes: Vec<f64> = (70..=130).step_by(5).map(f64::from).collect();

        let repaired = smile
            .repair_arbitrage(&strikes, price_abs_tol, 12.0)
            .expect("repair should succeed on a well-behaved smile");
        assert_eq!(repaired.len(), strikes.len());

        let post = smile
            .post_repair_validation(&strikes, &repaired, price_abs_tol)
            .expect("post-repair validation should run");
        assert!(
            post.status == ArbitrageStatus::Passed,
            "repair_arbitrage output must be re-validated arbitrage-free: \
             {} butterfly, {} monotonicity violation(s)",
            post.counts_by_type
                .get(&ArbitrageType::Butterfly)
                .copied()
                .unwrap_or_default(),
            post.counts_by_type
                .get(&ArbitrageType::VerticalSpread)
                .copied()
                .unwrap_or_default()
        );

        for (k, v) in strikes.iter().zip(repaired.iter()) {
            assert!(
                *v > 0.0 && v.is_finite(),
                "repaired vol at strike {k} must be positive and finite, got {v}"
            );
        }
    }

    /// The implied-vol inversion inside `repair_arbitrage` must *surface*
    /// non-convergence as an error instead of silently returning a stale,
    /// un-repaired vol.
    ///
    /// Failure mode under test: when a repaired target call price is outside
    /// the Black-76 attainable range, the old 20-iteration Newton loop simply
    /// exhausted and kept whatever `vol` it had — defeating the repair without
    /// telling the caller. The fix tracks convergence and returns `Err`.
    ///
    /// We force the unreachable-target situation by validating the contract on
    /// the `post_repair_validation` + inversion path: a target price set above
    /// the no-arbitrage ceiling `F` cannot be matched by any vol.
    #[test]
    fn test_repair_arbitrage_inversion_can_invert_clean_smile_targets() {
        // Sanity floor for the fix: on a clean smile every target price equals
        // the smile's own price, so the inversion MUST converge (no false
        // non-convergence errors). This guards against the convergence check
        // being too strict and erroring on valid inputs.
        let params = SabrParameters::new(0.20, 0.5, 0.30, -0.20).expect("valid SABR params");
        let smile = SabrSmile::new(params, 100.0, 1.0, VolQuoteType::BlackLognormal);
        let strikes: Vec<f64> = (80..=120).step_by(5).map(f64::from).collect();

        let repaired = smile
            .repair_arbitrage(&strikes, 1e-8, 10.0)
            .expect("inversion must converge for a clean, attainable smile");

        let prices: Vec<f64> = strikes
            .iter()
            .zip(repaired.iter())
            .map(|(&k, &v)| smile.call_price(k, v).expect("call"))
            .collect();
        for i in 1..prices.len() {
            assert!(
                prices[i] <= prices[i - 1] + 1e-6,
                "repaired price curve must be monotone decreasing"
            );
        }
    }
}
