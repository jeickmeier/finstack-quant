//! Liquidity-adjusted Value at Risk (LVaR) calculator.
//!
//! Composes with existing VaR numbers (from `factor_model/` or external sources)
//! to produce liquidity-adjusted figures following Bangia et al. (1999).
//!
//! # Sign convention
//!
//! VaR and LVaR are expressed on the P&L axis: **losses are negative**. A valid
//! input `var` is therefore non-positive and all LVaR variants are likewise
//! non-positive. A "more conservative" LVaR is the more negative number.
//!
//! # References
//!
//! - Bangia, A., Diebold, F., Schuermann, T., Stroughair, J. (1999).
//!   "Modeling Liquidity Risk with Implications for Traditional Market
//!   Risk Measurement and Management." *Risk*, 12(1). `docs/REFERENCES.md#bangia-1999-lvar`
//!

use finstack_quant_core::Result;

use super::invalid_input;
use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
use serde::{Deserialize, Serialize};

fn validate_lvar_confidence(confidence: f64) -> Result<()> {
    if !confidence.is_finite() || confidence <= 0.5 || confidence >= 1.0 {
        return Err(invalid_input(
            "confidence must be finite and in the open interval (0.5, 1)",
        ));
    }
    Ok(())
}

/// Scalar Bangia LVaR outputs for an isolated position where relative spread
/// statistics are already known. Used by bindings that don't carry a full
/// `LiquidityProfile`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("required"=["var","spread_cost","lvar","lvar_ratio"]))]
pub struct LvarBangiaScalar {
    /// Input VaR (non-positive loss number), echoed back for convenience.
    pub var: f64,
    /// Non-negative magnitude of the Bangia spread-cost add-on.
    pub spread_cost: f64,
    /// Bangia-adjusted LVaR (non-positive loss number, `lvar <= var <= 0`).
    pub lvar: f64,
    /// Adjusted VaR divided by base VaR before amount rounding, null only at zero base VaR.
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    pub lvar_ratio: Option<f64>,
}

impl LvarBangiaScalar {
    /// Export Bangia LVaR components as a single-row [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Columns are `var`, `spread_cost`, `lvar`, and `lvar_ratio`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new("var", TableColumnData::Float64(vec![self.var])),
                TableColumn::new(
                    "spread_cost",
                    TableColumnData::Float64(vec![self.spread_cost]),
                ),
                TableColumn::new("lvar", TableColumnData::Float64(vec![self.lvar])),
                TableColumn::new(
                    "lvar_ratio",
                    TableColumnData::NullableFloat64(vec![self.lvar_ratio]),
                ),
            ],
            Default::default(),
        )
    }

    /// Export Bangia LVaR components as a two-column `(metric, lvar)` series table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_series_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "metric",
                    TableColumnData::String(vec![
                        "var".into(),
                        "spread_cost".into(),
                        "lvar".into(),
                        "lvar_ratio".into(),
                    ]),
                ),
                TableColumn::new(
                    "lvar",
                    TableColumnData::NullableFloat64(vec![
                        Some(self.var),
                        Some(self.spread_cost),
                        Some(self.lvar),
                        self.lvar_ratio,
                    ]),
                ),
            ],
            Default::default(),
        )
    }
}

/// Bangia, Diebold, Schuermann & Stroughair (1999) LVaR from scalar spread
/// statistics, for an isolated position where the caller already has
/// `spread_mean` and `spread_vol` in relative (fraction-of-mid) terms.
///
/// Formula:
/// ```text
/// spread_cost = (0.5 * spread_mean + 0.5 * z_alpha * spread_vol) * |position_value|
/// lvar = var - spread_cost
/// ```
///
/// The ratio uses the unrounded adjusted and base VaR amounts. It is
/// unavailable only when base VaR is exactly zero, including negative zero.
///
/// # Arguments
///
/// * `var` - Market VaR in the library's loss-negative sign convention.
/// * `spread_mean` - Mean relative bid-ask spread as a non-negative fraction
///   of mid price.
/// * `spread_vol` - Standard deviation of relative bid-ask spread as a
///   non-negative fraction of mid price.
/// * `confidence` - VaR confidence level, strictly inside `(0.5, 1)`. Values
///   at or below the median are rejected: `z_alpha` would be non-positive
///   there, turning the spread add-on into a spurious *reduction* of risk.
/// * `position_value` - Signed market value whose absolute magnitude scales
///   the expected liquidation cost.
///
/// # Errors
///
/// Returns `finstack_quant_core::Error::Validation` if `var` is positive or non-finite, if
/// `spread_mean` or `spread_vol` are negative or non-finite, if `confidence`
/// is outside the open interval `(0.5, 1)`, or if `position_value` is
/// non-finite. Returns a computation error if a requested amount or ratio
/// overflows or a nonzero amount underflows to zero.
///
/// # References
///
/// - Bangia et al. (1999). `docs/REFERENCES.md#bangia-1999-lvar`
pub fn lvar_bangia(
    var: f64,
    spread_mean: f64,
    spread_vol: f64,
    confidence: f64,
    position_value: f64,
) -> Result<LvarBangiaScalar> {
    if !var.is_finite() || var > 0.0 {
        return Err(invalid_input(format!(
            "var must be non-positive and finite (loss sign convention), got {var}"
        )));
    }
    if !spread_mean.is_finite() || spread_mean < 0.0 {
        return Err(invalid_input("spread_mean must be non-negative and finite"));
    }
    if !spread_vol.is_finite() || spread_vol < 0.0 {
        return Err(invalid_input("spread_vol must be non-negative and finite"));
    }
    validate_lvar_confidence(confidence)?;
    if !position_value.is_finite() {
        return Err(invalid_input("position_value must be finite"));
    }

    let z_alpha = standard_normal_inv_cdf(confidence)?;
    // A subnormal half-spread can still produce a representable currency
    // cost. Round each requested result once, after scaling by the position.
    let spread = rational(spread_mean)? + rational(z_alpha)? * rational(spread_vol)?;
    let cost = spread * rational(position_value.abs())? / rational(2.0)?;
    let base = rational(var)?;
    let adjusted = &base - &cost;

    Ok(LvarBangiaScalar {
        var,
        spread_cost: rational_to_f64(&cost)?,
        lvar: rational_to_f64(&adjusted)?,
        lvar_ratio: (var != 0.0)
            .then(|| rational_to_f64(&(adjusted / base)))
            .transpose()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_var_has_an_explicit_null_ratio_on_the_wire() {
        for zero in [0.0, -0.0] {
            let result = lvar_bangia(zero, 0.02, 0.0, 0.99, -100.0).expect("zero VaR");
            assert_eq!(result.lvar, -1.0);
            assert_eq!(result.lvar_ratio, None);
            let mut json = serde_json::to_value(&result).expect("serialize");
            assert_eq!(json.get("lvar_ratio"), Some(&serde_json::Value::Null));
            assert_eq!(
                serde_json::from_value::<LvarBangiaScalar>(json.clone()).expect("restore"),
                result
            );
            json.as_object_mut().expect("object").remove("lvar_ratio");
            assert!(serde_json::from_value::<LvarBangiaScalar>(json).is_err());
        }
    }

    #[test]
    fn nonzero_var_uses_unrounded_amounts_even_at_subnormal_scale() {
        let u = f64::from_bits(1);
        for var in [-1e-15, -1e-16, -u] {
            let result = lvar_bangia(var, 0.0, 0.0, 0.99, 10.0).expect("zero cost");
            assert_eq!(result.lvar_ratio, Some(1.0));
        }
        let result = lvar_bangia(-u, 3.0 * u, 0.0, 0.99, 1.0).expect("subnormal");
        assert_eq!(result.lvar_ratio, Some(2.5));
        let result = lvar_bangia(-u, u, 0.0, 0.99, 2.0).expect("scaled spread");
        assert_eq!(result.spread_cost, u);
        assert_eq!(result.lvar_ratio, Some(2.0));
    }

    #[test]
    fn unrepresentable_adjustments_and_ratios_fail() {
        let u = f64::from_bits(1);
        for (var, mean, position) in [
            (-u, 0.02, 100.0),
            (-f64::MAX, 2.0, f64::MAX),
            (-1.0, f64::MAX, 4.0),
            (-1.0, u, 1.0),
        ] {
            assert!(lvar_bangia(var, mean, 0.0, 0.99, position).is_err());
        }
    }

    #[test]
    fn mo12_scalar_rejects_sub_median_confidence() {
        let err = lvar_bangia(-1_000.0, 0.01, 0.001, 0.49, 100_000.0)
            .expect_err("MO-12: confidence below 0.5 must be rejected");

        assert!(
            err.to_string().contains("confidence"),
            "unexpected error: {err}"
        );
    }
}
