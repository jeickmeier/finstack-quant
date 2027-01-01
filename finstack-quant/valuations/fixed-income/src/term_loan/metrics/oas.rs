//! Oas implementation used by the metrics subsystem.
//!
use crate::term_loan::TermLoan;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::ModelKey;
use std::borrow::Cow;

#[cfg(test)]
thread_local! {
    pub(super) static OAS_SOLVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn require_tree_model(
    loan: &TermLoan,
    context: &MetricContext,
) -> finstack_quant_core::Result<()> {
    let model = context
        .pricing_model()
        .unwrap_or_else(|| loan.default_model());
    if model == ModelKey::Tree {
        Ok(())
    } else {
        Err(finstack_quant_core::Error::Validation(format!(
            "TermLoan '{}' OAS, option value and call, default and maturity chances require the Tree model",
            loan.id
        )))
    }
}

/// Whether the borrower can still call the loan before it matures.
pub(super) fn has_live_call(loan: &TermLoan) -> bool {
    loan.call_schedule
        .as_ref()
        .is_some_and(|schedule| schedule.calls.iter().any(|call| call.date < loan.maturity))
}

/// The `oas` metric when a quoted loan with a live call must be valued at its
/// OAS, so one solve serves every metric in the request that needs it.
pub(super) fn quoted_oas_dependency(context: &MetricContext) -> Cow<'static, [MetricId]> {
    let needs_oas = context.instrument_as::<TermLoan>().is_ok_and(|loan| {
        has_live_call(loan)
            && require_tree_model(loan, context).is_ok()
            && loan
                .instrument_pricing_overrides
                .market_quotes
                .has_price_driver()
    });
    Cow::Borrowed(if needs_oas { &[MetricId::Oas] } else { &[] })
}

/// Reject an option statistic on a callable loan whose volatility was never
/// chosen, because the default would decide the answer without saying so.
///
/// # Errors
///
/// Returns a validation error naming the fields to set when the loan has a live
/// call and neither volatility is given. An explicit `0.0` is accepted.
pub(super) fn require_option_volatility(loan: &TermLoan) -> finstack_quant_core::Result<()> {
    let model = &loan.instrument_pricing_overrides.model_config;
    if !has_live_call(loan) || model.hazard_sigma.is_some() || model.hw1f_sigma.is_some() {
        return Ok(());
    }
    let fields = if loan.credit_curve_id.is_some() {
        "hazard_sigma or hw1f_sigma"
    } else {
        "hw1f_sigma"
    };
    Err(finstack_quant_core::Error::Validation(format!(
        "TermLoan '{}' has a call whose value depends on volatility. Set {fields} in \
         model_config; 0.0 is a valid choice",
        loan.id
    )))
}

/// Quoted OAS if present, otherwise the OAS inverted from `quoted_clean_price_pct`.
pub(crate) fn oas_decimal_from_quote_overrides(
    loan: &TermLoan,
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<f64>> {
    if let Some(oas) = loan.instrument_pricing_overrides.market_quotes.quoted_oas {
        return Ok(Some(oas));
    }
    let Some(clean_price) = loan
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct
    else {
        return Ok(None);
    };

    #[cfg(test)]
    OAS_SOLVES.with(|solves| solves.set(solves.get() + 1));
    let pricer = crate::term_loan::pricing::TermLoanTreePricer;
    let oas_bp = pricer.calculate_oas(loan, context.curves.as_ref(), context.as_of, clean_price)?;
    Ok(Some(oas_bp / 10_000.0))
}

/// Calculates Option-Adjusted Spread (OAS) for callable term loans.
///
/// Uses tree-based callable pricing and solves for the constant spread (returned in **decimal**
/// units, e.g. `0.01 = 100bp`) at which the promised cash and the call are worth the market price.
///
/// # OAS Convention
///
/// The OAS is the whole spread over the risk-free curve after the call, with or
/// without a credit curve. See [`TermLoanTreePricer::calculate_oas`].
///
/// [`TermLoanTreePricer::calculate_oas`]: crate::term_loan::TermLoanTreePricer::calculate_oas
///
/// # Dependencies
///
/// Uses `quoted_oas` directly when supplied. Otherwise requires `quoted_clean_price_pct`
/// (percent of funded outstanding) so the tree can invert the market dirty price.
pub(crate) struct OasCalculator;

impl MetricCalculator for OasCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let loan: &TermLoan = context.instrument_as()?;
        require_tree_model(loan, context)?;
        oas_decimal_from_quote_overrides(loan, context)?.ok_or_else(|| {
            finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                id: "term_loan.instrument_pricing_overrides.market_quotes.quoted_oas or quoted_clean_price_pct"
                    .to_string(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::OAS_SOLVES;
    use crate::term_loan::{LoanCall, LoanCallSchedule, LoanCallType, TermLoan};
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

    #[test]
    fn oas_and_option_metrics_share_one_solve_in_any_order() {
        let mut loan = TermLoan::example().expect("example loan");
        let as_of = loan.issue_date;
        loan.credit_curve_id = Some("HAZ".into());
        loan.call_schedule = Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: as_of,
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        });
        let model = &mut loan.instrument_pricing_overrides.model_config;
        model.hw1f_sigma = Some(0.0);
        model.hw1f_mean_reversion = Some(0.0);
        model.hazard_sigma = Some(0.02);
        model.hazard_mean_reversion = Some(0.0);
        model.substeps_per_day = Some(1);
        loan.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(99.0);
        let market = MarketContext::new()
            .insert(flat_discount(
                loan.discount_curve_id.as_str(),
                as_of,
                0.04,
                DayCount::Act360,
            ))
            .and_then(|market| {
                market.insert(HazardCurve::flat(
                    "HAZ",
                    as_of,
                    0.03,
                    0.4,
                    DayCount::Act365F,
                )?)
            })
            .expect("market");
        for metrics in [
            [MetricId::Oas, MetricId::EmbeddedOptionValue],
            [MetricId::EmbeddedOptionValue, MetricId::Oas],
        ] {
            OAS_SOLVES.with(|solves| solves.set(0));
            loan.price_with_metrics(&market, as_of, &metrics, PricingOptions::default())
                .expect("metrics");
            assert_eq!(OAS_SOLVES.with(std::cell::Cell::get), 1, "{metrics:?}");
        }
    }
}
