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
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
use serde::Serialize;

/// Computed adjustment of a loss-negative VaR for one concurrent spread scenario.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("required"=["var","spread_cost","lvar","lvar_ratio"]))]
pub struct LvarBangiaScalar {
    /// Base VaR in currency, with losses negative.
    var: f64,
    /// One-way spread cost in currency.
    spread_cost: f64,
    /// Adjusted VaR in currency.
    lvar: f64,
    /// Unrounded adjusted-to-base ratio, null at zero VaR.
    lvar_ratio: Option<f64>,
}

impl LvarBangiaScalar {
    /// Base VaR in currency, with losses negative.
    pub fn var(&self) -> f64 {
        self.var
    }
    /// One-way spread cost in currency.
    pub fn spread_cost(&self) -> f64 {
        self.spread_cost
    }
    /// Adjusted VaR in currency.
    pub fn lvar(&self) -> f64 {
        self.lvar
    }
    /// Adjusted-to-base ratio before amount rounding, absent at exact zero VaR.
    pub fn lvar_ratio(&self) -> Option<f64> {
        self.lvar_ratio
    }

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
                TableColumn::float64("var", [self.var]),
                TableColumn::float64("spread_cost", [self.spread_cost]),
                TableColumn::float64("lvar", [self.lvar]),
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

/// Charge a one-way spread cost to an existing VaR. The caller aligns
/// position, coverage, horizon, currency and the concurrent spread stress.
///
/// # Arguments
///
/// * `var` - Finite nonpositive base VaR in currency, with losses negative.
/// * `position_value` - Finite signed position value in the same currency.
/// * `stressed_spread` - Nonnegative stressed full relative spread as a decimal fraction.
pub fn lvar_bangia(
    var: f64,
    position_value: f64,
    stressed_spread: f64,
) -> Result<LvarBangiaScalar> {
    if !var.is_finite() || var > 0.0 {
        return Err(invalid_input("var must be finite and non-positive"));
    }
    stress(rational(var)?, position_value, stressed_spread)
}

// Preserve the exact base through both the subtraction and ratio. A return-based
// loss can be subnormal in currency even when its ratio is ordinary.
fn stress(
    base: num_rational::BigRational,
    position_value: f64,
    stressed_spread: f64,
) -> Result<LvarBangiaScalar> {
    if !position_value.is_finite() {
        return Err(invalid_input("position_value must be finite"));
    }
    if !stressed_spread.is_finite() || stressed_spread < 0.0 {
        return Err(invalid_input(
            "stressed_spread must be finite and nonnegative",
        ));
    }
    let cost = rational(stressed_spread)? * rational(position_value.abs())? / rational(2.0)?;
    let var = rational_to_f64(&base)?;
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

/// [`lvar_bangia`] from a VaR stated as a return of the position's value.
///
/// The currency VaR is `var_return × |position_value|`: the VaR of the
/// holding's own returns (losses negative) applied to its market value, then
/// charged the one-way stressed spread on the same value.
///
/// # Arguments
///
/// * `var_return` - Finite nonpositive VaR of the position's own returns as a
///   decimal fraction of its value (`-0.0069` is a 0.69% loss), for example a
///   `Performance::parametric_var` entry.
/// * `position_value` - Finite signed position value in currency.
/// * `stressed_spread` - Nonnegative stressed full relative spread as a decimal fraction.
///
/// # Errors
///
/// Rejects a positive or non-finite `var_return` and the inputs
/// [`lvar_bangia`] rejects.
pub fn lvar_bangia_from_return_var(
    var_return: f64,
    position_value: f64,
    stressed_spread: f64,
) -> Result<LvarBangiaScalar> {
    if !var_return.is_finite() || var_return > 0.0 {
        return Err(invalid_input("var_return must be finite and non-positive"));
    }
    if !position_value.is_finite() {
        return Err(invalid_input("position_value must be finite"));
    }
    let var = rational(var_return)? * rational(position_value.abs())?;
    stress(var, position_value, stressed_spread)
}

/// Tabulate [`lvar_bangia_from_return_var`] for several positions.
///
/// # Arguments
///
/// * `position_ids` - Row labels, one per position.
/// * `var_returns` - Finite nonpositive VaR of each position's own returns as
///   a decimal fraction of its value, aligned with `position_ids`.
/// * `position_values` - Finite signed position values in currency, aligned
///   with `position_ids`.
/// * `stressed_spreads` - Nonnegative stressed full relative spreads as
///   decimal fractions, aligned with `position_ids`.
///
/// # Returns
///
/// Columns `position_id`, `value` (the position value), `var`,
/// `spread_cost`, `lvar` (currency, losses negative) and `lvar_ratio` (null
/// at zero VaR), one row per position in input order.
///
/// # Errors
///
/// Rejects inputs of different lengths and the inputs
/// [`lvar_bangia_from_return_var`] rejects.
pub fn lvar_bangia_table(
    position_ids: &[String],
    var_returns: &[f64],
    position_values: &[f64],
    stressed_spreads: &[f64],
) -> Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    let n = position_ids.len();
    if var_returns.len() != n || position_values.len() != n || stressed_spreads.len() != n {
        return Err(invalid_input(
            "position_ids, var_returns, position_values and stressed_spreads must have the same length",
        ));
    }
    let rows = var_returns
        .iter()
        .zip(position_values)
        .zip(stressed_spreads)
        .map(|((&var, &value), &spread)| lvar_bangia_from_return_var(var, value, spread))
        .collect::<Result<Vec<_>>>()?;
    TableEnvelope::new(
        vec![
            TableColumn::new(
                "position_id",
                TableColumnData::String(position_ids.to_vec()),
            ),
            TableColumn::float64("value", position_values.iter().copied()),
            TableColumn::float64("var", rows.iter().map(LvarBangiaScalar::var)),
            TableColumn::float64(
                "spread_cost",
                rows.iter().map(LvarBangiaScalar::spread_cost),
            ),
            TableColumn::float64("lvar", rows.iter().map(LvarBangiaScalar::lvar)),
            TableColumn::new(
                "lvar_ratio",
                TableColumnData::NullableFloat64(
                    rows.iter().map(LvarBangiaScalar::lvar_ratio).collect(),
                ),
            ),
        ],
        Default::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_lists_each_position_in_input_order() {
        // Same fixed amounts as `return_var_is_charged_on_the_position_value`:
        // a 1% VaR on USD 2m with a 0.6% spread; a zero VaR has a null ratio.
        let ids = vec!["A".to_string(), "B".to_string()];
        let table = lvar_bangia_table(&ids, &[-0.01, 0.0], &[2_000_000.0, 100.0], &[0.006, 0.0])
            .expect("table");
        let column = |name: &str| table.column(name).map(|column| column.data.clone());
        use finstack_quant_core::table::TableColumnData;
        assert_eq!(
            column("var"),
            Some(TableColumnData::Float64(vec![-20_000.0, 0.0]))
        );
        assert_eq!(
            column("lvar"),
            Some(TableColumnData::Float64(vec![-26_000.0, 0.0]))
        );
        assert_eq!(
            column("lvar_ratio"),
            Some(TableColumnData::NullableFloat64(vec![Some(1.3), None]))
        );
        assert!(lvar_bangia_table(&ids, &[-0.01], &[1.0, 1.0], &[0.0, 0.0]).is_err());
    }

    #[test]
    fn return_var_is_charged_on_the_position_value() {
        // A 1% return VaR on USD 2m is USD -20,000 whatever the holding's
        // sign; a 0.6% full spread costs half of it on USD 2m, USD 6,000.
        for value in [2_000_000.0, -2_000_000.0] {
            let result = lvar_bangia_from_return_var(-0.01, value, 0.006).expect("lvar");
            assert_eq!(result.var, -20_000.0);
            assert_eq!(result.spread_cost, 6_000.0);
            assert_eq!(result.lvar, -26_000.0);
        }
        assert!(lvar_bangia_from_return_var(0.01, 1.0, 0.0).is_err());
        assert!(lvar_bangia_from_return_var(f64::NAN, 1.0, 0.0).is_err());
    }

    #[test]
    fn zero_var_has_an_explicit_null_ratio_on_the_wire() {
        for zero in [0.0, -0.0] {
            let result = lvar_bangia(zero, -100.0, 0.02).expect("zero VaR");
            assert_eq!(result.lvar, -1.0);
            assert_eq!(result.lvar_ratio, None);
            let json = serde_json::to_value(&result).expect("serialize");
            assert_eq!(json.get("lvar_ratio"), Some(&serde_json::Value::Null));
        }
    }

    #[test]
    fn return_var_preserves_the_ratio_before_rounding_either_amount() {
        // The base and cost each equal 1.5 least subnormal units. Both
        // round to two while the sum is exactly three and the ratio is two.
        let result = lvar_bangia_from_return_var(-0.5, f64::from_bits(3), 1.0).unwrap();
        assert_eq!(result.var(), -f64::from_bits(2));
        assert_eq!(result.spread_cost(), f64::from_bits(2));
        assert_eq!(result.lvar(), -f64::from_bits(3));
        assert_eq!(result.lvar_ratio(), Some(2.0));
        assert!(lvar_bangia_from_return_var(-0.5, f64::from_bits(1), 1.0).is_err());
    }

    #[test]
    fn nonzero_var_uses_unrounded_amounts_even_at_subnormal_scale() {
        let u = f64::from_bits(1);
        for var in [-1e-15, -1e-16, -u] {
            let result = lvar_bangia(var, 10.0, 0.0).expect("zero cost");
            assert_eq!(result.lvar_ratio, Some(1.0));
        }
        let result = lvar_bangia(-u, 1.0, f64::from_bits(3)).expect("subnormal");
        assert_eq!(result.lvar_ratio, Some(2.5));
        let result = lvar_bangia(-u, 2.0, u).expect("scaled spread");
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
            assert!(lvar_bangia(var, position, mean).is_err());
        }
    }

    #[test]
    fn stress_is_explicit_and_position_sign_independent() -> Result<()> {
        for position in [100_000.0, -100_000.0] {
            let result = lvar_bangia(-1000.0, position, 0.02)?;
            assert_eq!(result.spread_cost(), 1000.0);
            assert_eq!(result.lvar(), -2000.0);
            assert_eq!(result.lvar_ratio(), Some(2.0));
        }
        assert!(lvar_bangia(0.0, 0.0, -0.1).is_err());
        assert!(lvar_bangia(0.0, f64::NAN, 0.0).is_err());
        assert!(lvar_bangia(1.0, 1.0, 0.0).is_err());
        Ok(())
    }
}
