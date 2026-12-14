//! Bond-future conversion-factor, model-price, and mark-to-market helpers.
//!
//! Instrument valuation consumes the resolved basket conversion factor and
//! carries the embedded CTD bond with `repo_curve_id` or, when absent, the
//! future's `discount_curve_id`. The standalone model-price helper has no
//! future-level financing inputs and therefore uses the CTD bond's discount
//! curve.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::pricer::expect_inst;

use crate::bond::Bond;
use finstack_quant_valuations_core::instruments::Instrument;

/// Bond future pricer.
///
/// Implements pricing logic for bond futures, including conversion factor calculation,
/// model price calculation, and NPV calculation.
pub struct BondFuturePricer;

impl BondFuturePricer {
    /// Calculate the CME/CBOT standard conversion factor for a deliverable bond.
    ///
    /// The conversion factor normalizes bonds with different coupons and
    /// maturities so they can be compared for delivery against a futures
    /// contract. It is a **fixed contractual quantity** for a given
    /// (security, delivery month) pair — it is the decimal price at which
    /// $1 par of the security would trade if it yielded the contract's
    /// notional coupon rate. It does **not** depend on the caller's
    /// valuation date.
    ///
    /// # CME standard formula
    ///
    /// Source: CME Group, "Calculating U.S. Treasury Futures Conversion
    /// Factors" (Interest Rate Resource Center, IR232). For a security with
    /// stated annual coupon `coupon` (used as-is; U.S. Treasury coupons are
    /// already on a 1/8 of 1% grid, and no exchange spec rounds the coupon) and a
    /// notional yield `r` (6% for all U.S. Treasury futures, so the
    /// per-period rate is `r/2`):
    ///
    /// ```text
    /// factor = a × [ (coupon/2) + c + d ] − b      (rounded to 4 dp)
    ///
    ///   n = whole years from the first day of the delivery month to the
    ///       maturity (or first call) date.
    ///   z = whole months between n and maturity, rounded DOWN to the
    ///       nearest quarter (10Y/30Y contracts) or the nearest month
    ///       (2Y/3Y/5Y contracts).
    ///   v = z                       if z < 7
    ///     = 3                       if z ≥ 7   (10Y / 30Y contracts)
    ///     = z − 6                   if z ≥ 7   (2Y / 3Y / 5Y contracts)
    ///   a = 1 / (1 + r/2)^(v/6)
    ///   b = (coupon/2) × (6 − v) / 6
    ///   c = 1 / (1 + r/2)^(2n)      if z < 7
    ///     = 1 / (1 + r/2)^(2n + 1)  if z ≥ 7
    ///   d = (coupon / r) × (1 − c)
    /// ```
    ///
    /// # Pricing use
    ///
    /// Instrument valuation uses the factor stored on
    /// [`super::DeliverableBond::conversion_factor`] and does not call this
    /// helper automatically. Use this helper explicitly to reproduce the CME
    /// methodology when an exchange-published factor is unavailable, then
    /// store the result with the deliverable.
    ///
    /// # Arguments
    ///
    /// - `bond`: The deliverable bond. Must be fixed-rate (or step-up); the
    ///   stated annual coupon is read from the bond's cashflow spec.
    /// - `specs`: Contract specification. `standard_coupon` is the notional
    ///   coupon / yield `r` (e.g. `0.06` for the 6% U.S. Treasury contracts);
    ///   `standard_maturity_years` selects the rounding convention: `>= 6`
    ///   years uses the 10Y/30Y rules (quarterly `z`, `v = 3` when `z ≥ 7`),
    ///   otherwise the 2Y/3Y/5Y rules (monthly `z`, `v = z − 6` when `z ≥ 7`).
    /// - `delivery_month_first_day`: Any date within the delivery month; the
    ///   CME anchor (the first day of that month) is derived internally.
    ///
    /// # Returns
    ///
    /// Conversion factor rounded to 4 decimal places.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if the bond has no fixed
    /// coupon (e.g. a floating-rate note), if the notional coupon is not positive
    /// and finite, or if the bond's maturity or first call date is not after the
    /// delivery-month start.
    pub fn calculate_conversion_factor(
        bond: &Bond,
        specs: &crate::bond_future::BondFutureSpecs,
        delivery_month_first_day: Date,
    ) -> Result<f64> {
        use finstack_quant_core::dates::DateExt;

        let standard_coupon = specs.standard_coupon;
        let standard_maturity_years = specs.standard_maturity_years;

        if !standard_coupon.is_finite() || standard_coupon <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "standard (notional) coupon must be a positive, finite rate to compute a conversion factor, got {standard_coupon}"
            )));
        }

        // Stated annual coupon of the deliverable, used as-is. U.S. Treasury
        // coupons are issued on a 1/8 of 1% grid, but no exchange conversion
        // factor spec (CME/Eurex/ICE) rounds the coupon, and rounding would
        // corrupt factors for off-grid coupons (e.g. Bunds or Gilts).
        let coupon = bond.cashflow_spec.fixed_coupon_rate().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "bond '{}' has no fixed coupon; the CME conversion factor is only defined for fixed-rate deliverables",
                bond.id.as_str()
            ))
        })?;

        // CME anchor: the first calendar day of the delivery month.
        let month_start = Date::from_calendar_date(
            delivery_month_first_day.year(),
            delivery_month_first_day.month(),
            1,
        )
        .map_err(|e| {
            finstack_quant_core::Error::Validation(format!("invalid delivery month date: {e}"))
        })?;

        // For callable issues the CME measures time to the first call date;
        // straight notes/bonds use the maturity date.
        let redemption_date = bond
            .call_put
            .as_ref()
            .and_then(|cp| cp.calls.iter().map(|c| c.start).min())
            .unwrap_or(bond.maturity);
        if redemption_date <= month_start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bond '{}' redemption date {redemption_date} is not after the delivery month start {month_start}",
                bond.id.as_str()
            )));
        }

        // Whole months from the first day of the delivery month to redemption.
        let total_months = month_start.months_until(redemption_date)?;
        // Round the *months* component down to the contract's granularity:
        // 3 months for the 10Y/30Y contracts, 1 month for 2Y/3Y/5Y.
        let is_long_contract = standard_maturity_years >= 6.0;
        let n: i64 = (total_months / 12) as i64;
        let z_raw = total_months % 12;
        let z: i64 = if is_long_contract {
            (z_raw - z_raw % 3) as i64
        } else {
            z_raw as i64
        };

        // v: months from the delivery-month start to the first coupon.
        let v: f64 = if z < 7 {
            z as f64
        } else if is_long_contract {
            3.0
        } else {
            (z - 6) as f64
        };

        // Per-period discount rate at the notional yield (r/2 per half-year).
        let period_base = 1.0 + standard_coupon / 2.0;

        let a = 1.0 / period_base.powf(v / 6.0);
        let b = (coupon / 2.0) * (6.0 - v) / 6.0;
        let c = if z < 7 {
            1.0 / period_base.powi((2 * n) as i32)
        } else {
            1.0 / period_base.powi((2 * n + 1) as i32)
        };
        let d = (coupon / standard_coupon) * (1.0 - c);

        let factor = a * (coupon / 2.0 + c + d) - b;

        // CME publishes conversion factors to 4 decimal places.
        finstack_quant_core::math::round_half_away(factor, 4)
    }

    /// Calculate model futures price from the CTD bond, **carry-adjusted to
    /// the delivery date**.
    ///
    /// The model futures price is the theoretical fair value of the futures
    /// contract: the *forward* clean price of the cheapest-to-deliver bond at
    /// the contract's delivery date, divided by the CTD's conversion factor.
    ///
    /// # Formula
    ///
    /// ```text
    /// Forward_Dirty_CTD = ( Spot_Dirty_CTD − PV_coupons(as_of → delivery] ) / DF(as_of → delivery)
    /// Forward_Clean_CTD = Forward_Dirty_CTD − Accrued_CTD(delivery)
    /// Model_Price       = Forward_Clean_CTD_percent / CF
    /// ```
    ///
    /// Interim cashflows are valued and the remaining dirty value is carried to
    /// delivery on `financing_curve_id`.
    ///
    /// # Arguments
    ///
    /// - `ctd_bond`: Cheapest-to-deliver bond whose dirty value, cashflows,
    ///   accrued interest and notional determine the forward clean price.
    /// - `conversion_factor`: Positive, finite, unitless conversion factor for
    ///   `ctd_bond`.
    /// - `market`: Market context containing the CTD bond's required pricing
    ///   inputs and the financing curve.
    /// - `as_of`: Valuation date used for the spot bond value and cashflow cutoff.
    /// - `delivery_date`: Date to which the CTD position is carried.
    /// - `financing_curve_id`: Discount curve used to value interim cashflows
    ///   and carry the CTD to delivery.
    ///
    /// # Returns
    ///
    /// Model futures price in points per 100 face (e.g., `125.50` for 125-16).
    ///
    /// # Errors
    ///
    /// Returns an error if `conversion_factor` is not positive and finite, the
    /// discount factor to delivery is not positive and finite, or CTD pricing,
    /// schedule, accrual, or curve lookup fails.
    fn fair_price(
        ctd_bond: &Bond,
        conversion_factor: f64,
        market: &MarketContext,
        as_of: Date,
        delivery_date: Date,
        financing_curve_id: &finstack_quant_core::types::CurveId,
    ) -> Result<f64> {
        use finstack_quant_cashflows::accrual::accrued_interest_amount;
        use finstack_quant_core::math::summation::NeumaierAccumulator;

        if !conversion_factor.is_finite() || conversion_factor <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "conversion factor must be a positive, finite number to compute a model \
                 futures price, got {conversion_factor}"
            )));
        }

        // Spot dirty price of the CTD (PV in currency at the valuation date).
        let spot_dirty = ctd_bond.value(market, as_of)?.amount();

        let disc = market.get_discount(financing_curve_id)?;

        // One CTD schedule feeds both the interim flows and the accrued at
        // delivery.
        let schedule = ctd_bond.full_cashflow_schedule(market, as_of)?;

        // Present value of coupons/principal received strictly between today
        // and delivery — these are credited to the carry (the long forward
        // does not receive them).
        let flows = ctd_bond.pricing_dated_cashflows_from_schedule(&schedule, as_of, as_of)?;
        let mut pv_interim = NeumaierAccumulator::new();
        for (date, amount) in &flows {
            if *date > as_of && *date <= delivery_date {
                let df = disc.df_between_dates(as_of, *date)?;
                pv_interim.add(amount.amount() * df)?;
            }
        }

        // Discount factor from today to delivery: the cost of carrying the
        // financed position to the delivery date.
        let df_to_delivery = disc.df_between_dates(as_of, delivery_date)?;
        if !df_to_delivery.is_finite() || df_to_delivery <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "discount factor from as_of to delivery ({delivery_date}) must be positive \
                 and finite to compute carry-adjusted forward CTD price, got {df_to_delivery}"
            )));
        }

        // Carry-adjusted forward dirty price of the CTD at delivery.
        let forward_dirty = (spot_dirty - pv_interim.get_total()?) / df_to_delivery;

        // Forward clean price = forward dirty minus accrued at the delivery date.
        let accrued_at_delivery =
            accrued_interest_amount(&schedule, delivery_date, &ctd_bond.accrual_config())?.amount();
        let forward_clean = forward_dirty - accrued_at_delivery;

        // Express as a percentage of par, then divide by the conversion factor.
        let notional = ctd_bond.notional.amount();
        let forward_clean_percent = (forward_clean / notional) * 100.0;

        Ok(forward_clean_percent / conversion_factor)
    }

    /// Model futures price of `future` (points per 100 face) using the
    /// financing convention it declares.
    ///
    /// The CTD is carried to `max(future.delivery_start, as_of)`. The financing
    /// curve is `future.repo_curve_id` when set, otherwise the future's own
    /// `discount_curve_id`.
    pub(crate) fn fair_price_for_future(
        future: &super::BondFuture,
        ctd_bond: &Bond,
        conversion_factor: f64,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let delivery_date = future.delivery_start.max(as_of);
        let financing_curve_id = future
            .repo_curve_id
            .as_ref()
            .unwrap_or(&future.discount_curve_id);
        Self::fair_price(
            ctd_bond,
            conversion_factor,
            market,
            as_of,
            delivery_date,
            financing_curve_id,
        )
    }
}

impl finstack_quant_valuations_core::pricer::Pricer for BondFuturePricer {
    fn key(&self) -> finstack_quant_valuations_core::pricer::PricerKey {
        finstack_quant_valuations_core::pricer::PricerKey::new(
            finstack_quant_valuations_core::pricer::InstrumentType::BondFuture,
            finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy,
        )
    }

    fn price_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<finstack_quant_valuations_core::results::ValuationResult, PricingError>
    {
        // Type-safe downcast to BondFuture
        let future = expect_inst::<super::BondFuture>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::BondFuture,
        )?;

        let ctx = finstack_quant_valuations_core::pricer::PricingErrorContext::new()
            .instrument_id(future.id.as_str())
            .instrument_type(finstack_quant_valuations_core::pricer::InstrumentType::BondFuture)
            .model(finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy);

        // Delegate to the unshocked kernel; the registry owns scenario application.
        let npv = future
            .base_value(market, as_of)
            .map_err(|e| finstack_quant_valuations_core::pricer::PricingError::from_core(e, ctx))?;

        Ok(
            finstack_quant_valuations_core::results::ValuationResult::stamped(
                future.id.as_str(),
                as_of,
                npv,
            ),
        )
    }
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
