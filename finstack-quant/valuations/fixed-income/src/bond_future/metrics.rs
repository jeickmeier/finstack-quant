//! Bond-future pricing and interest-rate metrics.
//!
//! The registered metrics are:
//! - `FuturesPrice`: the lifecycle mark — `terms.quoted_price` when supplied,
//!   otherwise the lowest carry-adjusted forward clean price per 100 face over
//!   conversion factor in the basket (`BondFuture::fair_price`); the official
//!   `terms.settlement_price` after the last trading date.
//! - `ConversionFactor`, `GrossBasis`, `NetBasis`, `ImpliedRepo`: the
//!   cheapest-to-deliver bond's row of `bond_future_basis`.
//! - `Dv01`: NPV sensitivity to the configured parallel combined rate-curve
//!   bump. The cheapest bond is found again on each bumped curve.
//! - `BucketedDv01`: NPV sensitivity under configured triangular key-rate
//!   bumps.
//! - `Theta`: held-market change in futures NPV over the requested date roll,
//!   with zero interim contractual cash while the entire horizon precedes
//!   `delivery_start`. The deliverables' coupons are not cash receipts of the future.
//!   A positive horizon reaching the delivery window is rejected because the
//!   cash-and-bond exchange requires the typed delivery result. Settled
//!   contracts have zero theta and a zero realized horizon.
//! - `CarryTotal`: the same pre-delivery mark roll, including bond financing
//!   in the model price. There is no separate financing leg on the future.
//!
//! Conversion-factor scaling follows the valuation formulas:
//! `Model_Price = Forward_Clean_CTD_Percent / Conversion_Factor` and
//! `NPV = Position_Sign × Contracts × Multiplier × (Mark - Entry_Price)`, where
//! the mark is the model price while the contract is live.

use crate::bond_future::{BondFuture, BondFutureBasisRow, bond_future_basis};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::MetricRegistry;
use finstack_quant_valuations_core::metrics::sensitivities::theta::{
    calculate_theta_date, theta_period,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::InstrumentType;

/// Register bond-future prices, rate risk, and pre-delivery theta and carry.
///
/// # Arguments
///
/// - `registry`: Metric registry to update for the `BondFuture` instrument type.
pub(crate) fn register_bond_future_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::BondFuture,
        metrics: [
            (FuturesPrice, FuturesPriceCalculator),
            (ConversionFactor, CtdCalculator::ConversionFactor),
            (GrossBasis, CtdCalculator::GrossBasis),
            (NetBasis, CtdCalculator::NetBasis),
            (ImpliedRepo, CtdCalculator::ImpliedRepo),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (Theta, ThetaCalculator),
            (CarryTotal, crate::pre_delivery::PreDeliveryCarry),
        ]
    };
    Ok(())
}

// Pricing diagnostics for bond futures.

/// Lifecycle-aware current or final futures price for bond futures.
pub(crate) struct FuturesPriceCalculator;

impl MetricCalculator for FuturesPriceCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let future: &BondFuture = context.instrument_as()?;
        future.mark_price(&context.curves, context.as_of)
    }
}

/// Delivery measures of the cheapest-to-deliver bond.
pub(crate) enum CtdCalculator {
    /// Conversion factor, a pure number.
    ConversionFactor,
    /// Clean price less futures price times factor, in points per 100 face.
    GrossBasis,
    /// Gross basis less carry to delivery, in points per 100 face.
    NetBasis,
    /// Implied repo rate as a decimal.
    ImpliedRepo,
}

impl MetricCalculator for CtdCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let future: &BondFuture = context.instrument_as()?;
        // When every deliverable in the basket shares the same conversion factor
        // (including single-bond baskets), `ConversionFactor` needs no carry/market lookup.
        if let Self::ConversionFactor = self
            && let Some(first) = future.deliverable_basket.first()
            && future
                .deliverable_basket
                .iter()
                .all(|d| d.conversion_factor.to_bits() == first.conversion_factor.to_bits())
        {
            return Ok(first.conversion_factor);
        }
        // For multi-bond baskets with an observed futures mark and no repo_curve_id,
        // `ConversionFactor`, `GrossBasis`, and `ImpliedRepo` can rank deliverables by
        // implied repo directly without a financing-curve carry calculation.
        if !matches!(self, Self::NetBasis)
            && future.repo_curve_id.is_none()
            && let Some(futures_price) = future
                .terms
                .get_observed_mark(future.id.as_str(), context.as_of)?
        {
            let delivery_date = future.model_delivery_date(context.as_of)?;
            let mut best: Option<(f64, f64, f64)> = None; // (implied_repo, cf, gross_basis)
            let mut all_have_repo = true;
            for deliverable in &future.deliverable_basket {
                let held = super::basis::HeldBond::new(
                    &deliverable.bond,
                    &context.curves,
                    context.as_of,
                    delivery_date,
                )?;
                let converted = futures_price * deliverable.conversion_factor;
                let invoice_price = converted + held.accrued_at_delivery;
                let Some(repo) =
                    held.implied_repo(invoice_price, delivery_date, future.repo_day_count)?
                else {
                    all_have_repo = false;
                    break;
                };
                let gross_basis = held.clean - converted;
                if best.is_none_or(|(best_repo, _, _)| repo > best_repo) {
                    best = Some((repo, deliverable.conversion_factor, gross_basis));
                }
            }
            if all_have_repo && let Some((repo, cf, gross_basis)) = best {
                match self {
                    Self::ConversionFactor => return Ok(cf),
                    Self::GrossBasis => return Ok(gross_basis),
                    Self::ImpliedRepo => return Ok(repo),
                    Self::NetBasis => {}
                }
            }
        }
        let basis = bond_future_basis(future, &context.curves, context.as_of)?;
        let ctd: &BondFutureBasisRow =
            basis.rows.iter().find(|row| row.is_ctd).ok_or_else(|| {
                Error::Validation(format!(
                    "BondFuture '{}' has no cheapest deliverable",
                    future.id
                ))
            })?;
        match self {
            Self::ConversionFactor => Ok(ctd.conversion_factor),
            Self::GrossBasis => Ok(ctd.gross_basis),
            Self::NetBasis => Ok(ctd.net_basis),
            Self::ImpliedRepo => ctd.implied_repo.ok_or_else(|| {
                Error::Validation(format!(
                    "BondFuture '{}' has no implied repo rate: delivery on {} is not after the settlement of bond {}",
                    future.id, basis.delivery_date, ctd.bond_id
                ))
            }),
        }
    }
}

/// Held-market theta before physical delivery, without inventing a cash schedule.
pub(crate) struct ThetaCalculator;

impl MetricCalculator for ThetaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let future: &BondFuture = context.instrument_as()?;
        let rolled_date = calculate_theta_date(
            context.as_of,
            theta_period(context),
            Some(future.terms.settlement_date),
        )?;
        let (theta, horizon_days) = if rolled_date <= context.as_of {
            (0.0, 0)
        } else if context.as_of > future.terms.settlement_date {
            (0.0, (rolled_date - context.as_of).whole_days())
        } else {
            if rolled_date > future.terms.settlement_date {
                return Err(Error::Validation(format!(
                    "BondFuture theta horizon passes delivery window end on {}; use bond_future::delivery_invoice",
                    future.terms.settlement_date
                )));
            }

            let horizon_days = (rolled_date - context.as_of).whole_days();
            let held_market = if future
                .terms
                .get_observed_mark(future.id.as_str(), rolled_date)?
                .is_some()
            {
                // Observed marks do not consume the deliverables' projection inputs.
                context.curves.as_ref().clone()
            } else {
                // The underlying schedules supply crossed index observations only.
                // Their coupons belong to the bond holder, not the future holder.
                let mut held = context.curves.as_ref().clone();
                for deliverable in &future.deliverable_basket {
                    let schedule = deliverable
                        .bond
                        .cashflow_schedule(&context.curves, context.as_of)?;
                    held = finstack_quant_cashflows::fixings::roll_valuation_fixings(
                        &held,
                        &schedule.get_meta().projected_fixings,
                        context.as_of,
                        rolled_date,
                    )?;
                }
                held
            };
            let rolled_market = held_market.condition_from(context.as_of, rolled_date)?;
            let rolled_pv = context.reprice_money(&rolled_market, rolled_date)?;
            (
                rolled_pv.checked_sub(context.base_value)?.amount(),
                horizon_days,
            )
        };

        context.insert_computed(MetricId::ThetaCarry, 0.0)?;
        context.insert_computed(MetricId::ThetaRollDown, theta)?;
        context.insert_computed(MetricId::ThetaPeriodDays, horizon_days as f64)?;
        Ok(theta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations_core::metrics::{MetricId, MetricRegistry};

    #[test]
    fn test_metrics_registration() {
        let mut registry = MetricRegistry::new();
        register_bond_future_metrics(&mut registry).expect("bond future metric registration");

        // Verify metrics are registered for BondFuture
        let metrics = registry.metrics_for_instrument(InstrumentType::BondFuture);

        // Verify DV01 is registered
        assert!(
            metrics.contains(&MetricId::Dv01),
            "DV01 metric should be registered for BondFuture"
        );

        // Verify Bucketed DV01 is registered
        assert!(
            metrics.contains(&MetricId::BucketedDv01),
            "BucketedDv01 metric should be registered for BondFuture"
        );
        assert!(
            metrics.contains(&MetricId::FuturesPrice),
            "FuturesPrice metric should be registered for BondFuture"
        );
        assert!(
            metrics.contains(&MetricId::ConversionFactor),
            "ConversionFactor metric should be registered for BondFuture"
        );
        for metric in [
            MetricId::GrossBasis,
            MetricId::NetBasis,
            MetricId::ImpliedRepo,
        ] {
            assert!(metrics.contains(&metric), "{metric}");
        }
        assert!(
            metrics.contains(&MetricId::Theta),
            "pre-delivery Theta metric should be registered for BondFuture"
        );
        assert!(metrics.contains(&MetricId::CarryTotal));
    }
}
