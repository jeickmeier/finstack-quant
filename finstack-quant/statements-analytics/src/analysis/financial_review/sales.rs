//! Reconcile changes in reported revenue to product-level sales drivers.

use finstack_quant_core::{
    Error, Result, currency::Currency, decimal::f64_to_decimal, money::Money,
};
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Sales for a single product in a single reporting period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaleLine {
    /// Nonblank identifier, unique within the period and matched exactly across periods.
    pub product: String,
    /// Finite nonnegative quantity in units comparable across products and periods.
    pub volume: f64,
    /// Finite nonnegative reporting-currency amount per unit, before currency rounding.
    pub price: f64,
}

/// Signed revenue contributions in major reporting-currency units.
/// Positive amounts increase revenue relative to the baseline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SalesBridge {
    /// Change in unit prices applied to baseline quantities.
    pub price: f64,
    /// Change in total units at the baseline volume-weighted average unit price.
    pub volume: f64,
    /// Quantity change at product-specific baseline prices less the volume contribution.
    pub mix: f64,
    /// Sum of each product's change in price times its change in quantity.
    pub interaction: f64,
    /// Reported change remaining after all four rounded product contributions.
    pub unexplained: f64,
    /// Actual reported revenue less baseline reported revenue, both at currency precision.
    pub change: f64,
}

fn indexed_sales(lines: &[SaleLine]) -> Result<BTreeMap<&str, (Decimal, Decimal)>> {
    let mut products = BTreeMap::new();
    for line in lines {
        if line.product.trim().is_empty() {
            return Err(Error::Validation(
                "Sales require a nonblank product identifier".into(),
            ));
        }
        let volume = f64_to_decimal(line.volume)?;
        let price = f64_to_decimal(line.price)?;
        if volume < Decimal::ZERO || price < Decimal::ZERO {
            return Err(Error::Validation(format!(
                "Sales volume and unit price must be nonnegative for product {:?}",
                line.product
            )));
        }
        if products
            .insert(line.product.as_str(), (volume, price))
            .is_some()
        {
            return Err(Error::Validation(format!(
                "Duplicate sales product {:?}",
                line.product
            )));
        }
    }
    Ok(products)
}

/// Validate one period independently. An empty slice denotes absent sales data.
///
/// # Arguments
///
/// * `lines` - Product quantities and prices for one period, in any order.
pub(super) fn validate_sales(lines: &[SaleLine]) -> Result<()> {
    indexed_sales(lines).map(drop)
}

fn overflow() -> Error {
    Error::Validation("Sales bridge exceeds the supported decimal range".into())
}

fn add_product(total: Decimal, quantity: Decimal, price: Decimal) -> Result<Decimal> {
    quantity
        .checked_mul(price)
        .and_then(|value| total.checked_add(value))
        .ok_or_else(overflow)
}

/// Split the reported change into price, overall volume, mix and interaction.
///
/// Aggregate at full precision and round half to even at the currency's minor
/// unit. The mix residual preserves the rounded total quantity contribution.
///
/// # Arguments
///
/// * `base` - Baseline sales with positive total units.
/// * `actual` - Current sales for the same set of products, in any order.
/// * `baseline_revenue` - Reported baseline revenue in major currency units.
/// * `actual_revenue` - Reported current revenue in major currency units.
/// * `currency` - Reporting currency determining the number of decimal places.
pub(super) fn sales_bridge(
    base: &[SaleLine],
    actual: &[SaleLine],
    baseline_revenue: f64,
    actual_revenue: f64,
    currency: Currency,
) -> Result<SalesBridge> {
    let base = indexed_sales(base)?;
    let actual = indexed_sales(actual)?;
    if base.keys().ne(actual.keys()) {
        return Err(Error::Validation(
            "Sales bridge requires the same products in both periods. Supply zero units for inactive products".into()
        ));
    }

    let mut units = Decimal::ZERO;
    let mut prior_sales = Decimal::ZERO;
    let mut unit_change = Decimal::ZERO;
    let mut quantity_effect = Decimal::ZERO;
    let mut price = Decimal::ZERO;
    let mut interaction = Decimal::ZERO;
    // Both maps iterate in product order, independent of input row order.
    for ((q0, p0), (q1, p1)) in base.into_values().zip(actual.into_values()) {
        let dq = q1.checked_sub(q0).ok_or_else(overflow)?;
        let dp = p1.checked_sub(p0).ok_or_else(overflow)?;
        units = units.checked_add(q0).ok_or_else(overflow)?;
        prior_sales = add_product(prior_sales, q0, p0)?;
        unit_change = unit_change.checked_add(dq).ok_or_else(overflow)?;
        quantity_effect = add_product(quantity_effect, dq, p0)?;
        price = add_product(price, q0, dp)?;
        interaction = add_product(interaction, dq, dp)?;
    }
    if units.is_zero() {
        return Err(Error::Validation(
            "Sales bridge requires positive baseline volume".into(),
        ));
    }

    let scale = u32::from(currency.decimals());
    let volume = prior_sales
        .checked_div(units)
        .and_then(|average| average.checked_mul(unit_change))
        .ok_or_else(overflow)?
        .round_dp(scale);
    let quantity = quantity_effect.round_dp(scale);
    let mix = quantity.checked_sub(volume).ok_or_else(overflow)?;
    let price = price.round_dp(scale);
    let interaction = interaction.round_dp(scale);
    let change = f64_to_decimal(actual_revenue)?
        .round_dp(scale)
        .checked_sub(f64_to_decimal(baseline_revenue)?.round_dp(scale))
        .ok_or_else(overflow)?;
    let unexplained = change
        .checked_sub(price)
        .and_then(|rest| rest.checked_sub(quantity))
        .and_then(|rest| rest.checked_sub(interaction))
        .ok_or_else(overflow)?;

    let amount = |value| Money::from_decimal(value, currency).amount();
    Ok(SalesBridge {
        price: amount(price),
        volume: amount(volume),
        mix: amount(mix),
        interaction: amount(interaction),
        unexplained: amount(unexplained),
        change: amount(change),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(product: &str, volume: f64, price: f64) -> SaleLine {
        SaleLine {
            product: product.into(),
            volume,
            price,
        }
    }

    #[test]
    fn price_and_volume_cross_term_is_separate() {
        let fit = sales_bridge(
            &[line("A", 100., 10.)],
            &[line("A", 110., 12.)],
            1000.,
            1320.,
            Currency::USD,
        )
        .unwrap();
        assert_eq!(
            fit,
            SalesBridge {
                price: 200.,
                volume: 100.,
                mix: 0.,
                interaction: 20.,
                unexplained: 0.,
                change: 320.,
            }
        );
    }

    #[test]
    fn product_matching_preserves_mix_and_unreported_sales_difference() {
        let fit = sales_bridge(
            &[line("A", 10., 10.), line("B", 10., 20.)],
            &[line("B", 7., 19.), line("A", 15., 12.)],
            300.,
            315.,
            Currency::USD,
        )
        .unwrap();
        assert_eq!(
            fit,
            SalesBridge {
                price: 10.,
                volume: 30.,
                mix: -40.,
                interaction: 13.,
                unexplained: 2.,
                change: 15.,
            }
        );
    }

    #[test]
    fn rounding_uses_currency_precision_and_preserves_the_quantity_total() {
        let base = [line("A", 2., 0.1), line("B", 1., 0.2)];
        let actual = [line("A", 1., 0.1), line("B", 3., 0.2)];
        let fit = sales_bridge(&base, &actual, 0.4, 0.7, Currency::USD).unwrap();
        assert_eq!((fit.volume, fit.mix, fit.unexplained), (0.13, 0.17, 0.));
        let yen = sales_bridge(
            &[line("A", 1., 100.)],
            &[line("A", 1., 102.5)],
            100.,
            102.5,
            Currency::JPY,
        )
        .unwrap();
        assert_eq!((yen.price, yen.change, yen.unexplained), (2., 2., 0.));
    }

    #[test]
    fn absent_rows_are_allowed_but_a_bridge_needs_comparable_quantities() {
        validate_sales(&[]).unwrap();
        assert!(sales_bridge(&[], &[], 0., 0., Currency::USD).is_err());
        let base = [line("A", 1., 2.)];
        let empty = [line("A", 0., 2.)];
        assert!(sales_bridge(&empty, &base, 0., 2., Currency::USD).is_err());
        assert!(sales_bridge(&base, &[line("B", 1., 2.)], 2., 2., Currency::USD).is_err());
        let fit = sales_bridge(&base, &empty, 2., 0., Currency::USD).unwrap();
        assert_eq!((fit.volume, fit.change), (-2., -2.));
    }

    #[test]
    fn invalid_rows_and_decimal_overflow_fail() {
        for row in [
            line(" ", 1., 2.),
            line("A", -1., 2.),
            line("A", 1., -2.),
            line("A", f64::NAN, 2.),
            line("A", 1., f64::INFINITY),
        ] {
            assert!(validate_sales(&[row]).is_err());
        }
        assert!(validate_sales(&[line("A", 1., 2.), line("A", 2., 3.)]).is_err());
        let huge = [line("A", 1e20, 1e20)];
        assert!(sales_bridge(&huge, &huge, 0., 0., Currency::USD).is_err());
        let ok = [line("A", 1., 1.)];
        assert!(sales_bridge(&ok, &ok, f64::NAN, 1., Currency::USD).is_err());
    }
}
