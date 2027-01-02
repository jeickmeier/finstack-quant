//! Bucket-share analytics, tolerance checks, and human-readable explanations for [`PnlAttribution`].

use super::pnl::PnlAttribution;
use super::types::{PnlBucket, PnlBucketShare};
use finstack_quant_core::money::Money;

impl PnlAttribution {
    /// Return the pricing metrics required by this result's attribution method.
    #[must_use]
    pub fn required_metrics(&self) -> Vec<finstack_quant_valuations::metrics::MetricId> {
        self.meta.method.required_metrics()
    }

    /// Share of total P&L, in percent, that an amount represents.
    ///
    /// Computes `amount / total_pnl × 100`, the per-factor percentage shown by
    /// [`Self::explain`] and attribution reports. Exact cash zero makes the ratio undefined.
    ///
    /// # Arguments
    ///
    /// * `amount` - P&L amount in `total_pnl` currency units, normally one
    ///   factor field (`carry`, `rates_curves_pnl`, `residual`, …) or
    ///   `total_pnl` itself.
    ///
    /// # Returns
    ///
    /// Signed percentage points (`25.0` = 25% of total P&L), or `None` when
    /// `total_pnl` is exactly zero and the share is undefined.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_attribution::{AttributionMethod, PnlAttribution};
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use time::macros::date;
    ///
    /// let mut pnl = PnlAttribution::new(
    ///     Money::from((200_i64, Currency::USD)),
    ///     "BOND-1",
    ///     date!(2025 - 01 - 15),
    ///     date!(2025 - 01 - 16),
    ///     AttributionMethod::Parallel,
    /// );
    /// assert_eq!(pnl.pct_of_total(50.0), Some(25.0));
    /// pnl.total_pnl = Money::from((0_i64, Currency::USD));
    /// assert_eq!(pnl.pct_of_total(50.0), None);
    /// ```
    #[must_use]
    pub fn pct_of_total(&self, amount: f64) -> Option<f64> {
        let total = &self.total_pnl;
        if total.amount_decimal().is_zero() {
            None
        } else {
            let pct = amount / total.amount() * 100.0;
            pct.is_finite().then_some(pct)
        }
    }

    /// Every money bucket with its share of total P&L, in the struct's field order.
    ///
    /// Each share is [`Self::pct_of_total`] of the bucket's own amount. Lists the
    /// eleven factor buckets and `residual`; the headline totals and endpoint
    /// values (`total_pnl`, `mark_to_market_pnl`, `pv_t0`, `pv_t1`) are not
    /// buckets. A host reads this list instead of naming the fields, so a bucket
    /// added to this struct cannot silently go missing from a report.
    ///
    /// # Returns
    ///
    /// Twelve records in field order; `pct_of_total` is `None` on every record
    /// when `total_pnl` is exactly zero.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_attribution::{AttributionMethod, PnlAttribution, PnlBucket};
    /// use finstack_quant_core::{currency::Currency, money::Money};
    /// use time::macros::date;
    ///
    /// let mut pnl = PnlAttribution::new(
    ///     Money::from((200_i64, Currency::USD)),
    ///     "BOND-1",
    ///     date!(2025 - 01 - 15),
    ///     date!(2025 - 01 - 16),
    ///     AttributionMethod::Parallel,
    /// );
    /// pnl.carry = Money::from((50_i64, Currency::USD));
    /// let buckets = pnl.pct_of_total_by_bucket();
    /// assert_eq!(buckets[0].field, PnlBucket::Carry);
    /// assert_eq!(buckets[0].pct_of_total, Some(25.0));
    /// ```
    #[must_use]
    pub fn pct_of_total_by_bucket(&self) -> Vec<PnlBucketShare> {
        [
            (PnlBucket::Carry, &self.carry),
            (PnlBucket::RatesCurvesPnl, &self.rates_curves_pnl),
            (PnlBucket::CreditCurvesPnl, &self.credit_curves_pnl),
            (PnlBucket::InflationCurvesPnl, &self.inflation_curves_pnl),
            (PnlBucket::CorrelationsPnl, &self.correlations_pnl),
            (PnlBucket::FxPnl, &self.fx_pnl),
            (PnlBucket::FxTranslationPnl, &self.fx_translation_pnl),
            (PnlBucket::VolPnl, &self.vol_pnl),
            (PnlBucket::CrossFactorPnl, &self.cross_factor_pnl),
            (PnlBucket::ModelParamsPnl, &self.model_params_pnl),
            (PnlBucket::MarketScalarsPnl, &self.market_scalars_pnl),
            (PnlBucket::Residual, &self.residual),
        ]
        .into_iter()
        .map(|(field, amount)| PnlBucketShare {
            field,
            amount: *amount,
            pct_of_total: self.pct_of_total(amount.amount()),
        })
        .collect()
    }

    /// Check if residual is within tolerance.
    ///
    /// Tolerance is either percentage-based (relative to total P&L) or
    /// absolute, whichever is larger.
    ///
    /// # Arguments
    ///
    /// * `pct_tolerance` - Percentage tolerance (e.g., `Some(0.1)` for 0.1%);
    ///   `None` uses the run's configured `meta.tolerance_pct`.
    /// * `abs_tolerance` - Absolute tolerance in `total_pnl` currency units
    ///   (e.g., `Some(100.0)` for $100); `None` uses `meta.tolerance_abs`.
    ///
    /// # Returns
    ///
    /// `true` if residual is within tolerance.
    pub fn residual_within_tolerance(
        &self,
        pct_tolerance: Option<f64>,
        abs_tolerance: Option<f64>,
    ) -> bool {
        let pct_tolerance = pct_tolerance.unwrap_or(self.meta.tolerance_pct);
        let abs_tolerance = abs_tolerance.unwrap_or(self.meta.tolerance_abs);
        // If residual computation failed, `residual` was reset to 0
        // and a clean tolerance check would falsely succeed. Refuse to claim
        // "within tolerance" when the attribution is flagged invalid.
        if self.result_invalid {
            return false;
        }

        use crate::return_contribution::decimal_to_rational;
        use finstack_quant_core::decimal::f64_to_decimal;
        use num_rational::BigRational;
        // Compare in widened decimal units. In particular, a residual one cent
        // above a large native threshold must not pass after conversion to f64.
        if self.residual.currency() != self.total_pnl.currency()
            || pct_tolerance < 0.0
            || abs_tolerance < 0.0
        {
            return false;
        }
        let (Ok(native), Ok(percent)) =
            (f64_to_decimal(abs_tolerance), f64_to_decimal(pct_tolerance))
        else {
            return false;
        };
        let residual = self.residual.amount_decimal().abs();
        let total = self.total_pnl.amount_decimal().abs();
        residual <= native
            || (!total.is_zero()
                && decimal_to_rational(residual) * BigRational::from_integer(100.into())
                    <= decimal_to_rational(total) * decimal_to_rational(percent))
    }

    /// Generate a structured tree explanation of P&L attribution.
    ///
    /// Creates a human-readable tree showing the total P&L broken down by factor.
    ///
    /// # Arguments
    ///
    /// * `show_zeros` - `false` omits zero-valued factors for a clean
    ///   presentation; `true` lists every factor, which helps verify that
    ///   all factors were computed.
    ///
    /// # Returns
    ///
    /// Multi-line string with tree structure.
    ///
    /// # Examples
    ///
    /// ```text
    /// Total P&L: $125,430
    ///   ├─ Carry: $45,000 (35.8%)
    ///   ├─ Rates Curves: $65,000 (51.7%)
    ///   │   ├─ USD-OIS: $50,000
    ///   │   └─ EUR-OIS: $15,000
    ///   ├─ Credit Curves: $5,000 (4.0%)
    ///   ├─ FX: $12,000 (9.5%)
    ///   ├─ Vol: $2,000 (1.6%)
    ///   └─ Residual: -$1,570 (-1.2%)
    /// ```
    pub fn explain(&self, show_zeros: bool) -> String {
        let fmt = |amount: &Money| -> String {
            let pct = self.pct_of_total(amount.amount()).unwrap_or(0.0);
            format!("{} ({:.1}%)", amount, pct)
        };

        let show = |m: &Money| show_zeros || !m.amount_decimal().is_zero();

        let child = |label: &dyn std::fmt::Display, pnl: &Money| format!("  │   ├─ {label}: {pnl}");
        let mut carry_lines = Vec::new();
        if let Some(detail) = &self.carry_detail {
            if let Some(coupon_income) = &detail.coupon_income {
                carry_lines.push(child(&"Coupon Income", &coupon_income.total));
            }
            if let Some(pull_to_par) = &detail.pull_to_par {
                carry_lines.push(child(&"Pull-to-Par", pull_to_par));
            }
            if let Some(roll_down) = &detail.roll_down {
                carry_lines.push(child(&"Roll-Down", &roll_down.total));
            }
            if let Some(funding_cost) = &detail.funding_cost {
                carry_lines.push(format!("  │   └─ Funding Cost: {funding_cost}"));
            }
        }
        let cross_lines = self
            .cross_factor_detail
            .iter()
            .flat_map(|detail| &detail.by_pair)
            .map(|(pair, pnl)| child(pair, pnl))
            .collect();

        let mut lines = vec![format!("Total P&L: {}", self.total_pnl)];
        for (label, amount, children) in [
            ("Carry", &self.carry, carry_lines),
            ("Rates Curves", &self.rates_curves_pnl, Vec::new()),
            ("Credit Curves", &self.credit_curves_pnl, Vec::new()),
            ("Inflation Curves", &self.inflation_curves_pnl, Vec::new()),
            ("Correlations", &self.correlations_pnl, Vec::new()),
            ("FX", &self.fx_pnl, Vec::new()),
            ("FX Translation", &self.fx_translation_pnl, Vec::new()),
            ("Vol", &self.vol_pnl, Vec::new()),
            ("Cross-Factor", &self.cross_factor_pnl, cross_lines),
            ("Model Params", &self.model_params_pnl, Vec::new()),
            ("Market Scalars", &self.market_scalars_pnl, Vec::new()),
        ] {
            if show(amount) {
                lines.push(format!("  ├─ {label}: {}", fmt(amount)));
                lines.extend(children);
            }
        }

        lines.push(format!("  └─ Residual: {}", fmt(&self.residual)));

        lines.join("\n")
    }
}
