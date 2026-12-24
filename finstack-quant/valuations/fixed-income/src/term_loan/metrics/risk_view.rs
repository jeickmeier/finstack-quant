//! Shared pricing view for term-loan risk metrics.
//!
//! DV01, bucketed DV01, CS01, bucketed CS01, carry and breakeven all reprice
//! through the caller-selected model. A quoted loan converts its price to a
//! spread that every bump and horizon reprice holds fixed: a Z-spread on
//! discounting, the OAS on the tree without a credit curve, and with one the
//! spread that makes the default model reproduce the quote. The OAS already
//! contains the default risk that CS01 moves, so it cannot be held there.

use super::oas::oas_decimal_from_quote_overrides;
use crate::cs01_z_spread::{ZSpreadBucketedCs01, ZSpreadParallelCs01, quoted_z_spread};
use crate::term_loan::TermLoan;
use crate::term_loan::pricing::TermLoanTreePricer;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::{
    GenericBucketedCs01, GenericParallelCs01,
};
use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::ModelKey;
use std::borrow::Cow;
use std::sync::Arc;

/// The spread of [`TermLoanTreePricer::curve_fit_spread`], kept so that one solve
/// serves every metric in the request.
struct CurveFitSpread(f64);

/// The loan with its quote replaced by its OAS.
fn oas_pinned_loan(
    loan: &TermLoan,
    context: &MetricContext,
) -> finstack_quant_core::Result<TermLoan> {
    // An OAS already solved in this request belongs to the same loan and market.
    let oas = match context.computed.get(&MetricId::Oas) {
        Some(oas) => *oas,
        None => oas_decimal_from_quote_overrides(loan, context)?.ok_or_else(|| {
            finstack_quant_core::Error::Internal(
                "term-loan option risk found a price quote but could not resolve its OAS".into(),
            )
        })?,
    };
    let mut pinned = loan.clone();
    let quotes = &mut pinned.instrument_pricing_overrides.market_quotes;
    quotes.clear_price_drivers();
    quotes.quoted_oas = Some(oas);
    Ok(pinned)
}

/// The loan with its quote replaced by the spread that risk holds on the tree.
fn tree_pinned_loan(
    loan: &TermLoan,
    context: &MetricContext,
) -> finstack_quant_core::Result<TermLoan> {
    if loan.credit_curve_id.is_none() {
        return oas_pinned_loan(loan, context);
    }
    let spread = match context.ext::<CurveFitSpread>() {
        Some(CurveFitSpread(spread)) => *spread,
        None => TermLoanTreePricer.curve_fit_spread(loan, &context.curves, context.as_of)?,
    };
    let mut pinned = loan.clone();
    pinned
        .instrument_pricing_overrides
        .market_quotes
        .clear_price_drivers();
    pinned.curve_fit_spread = Some(spread);
    Ok(pinned)
}

fn discounting_pinned_loan(
    loan: &TermLoan,
    context: &MetricContext,
) -> finstack_quant_core::Result<TermLoan> {
    let spread = if let Some(spread) = loan
        .instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread
    {
        spread
    } else {
        quoted_z_spread(loan, context)?.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' discounting quote risk requires quoted_clean_price_pct or quoted_z_spread",
                loan.id
            ))
        })?
    };
    let mut pinned = loan.clone();
    let quotes = &mut pinned.instrument_pricing_overrides.market_quotes;
    quotes.clear_price_drivers();
    quotes.quoted_z_spread = Some(spread);
    Ok(pinned)
}

fn pinned_loan(
    loan: &TermLoan,
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<TermLoan>> {
    let quotes = &loan.instrument_pricing_overrides.market_quotes;
    if !quotes.has_price_driver() {
        return Ok(None);
    }
    match context
        .pricing_model()
        .unwrap_or_else(|| loan.default_model())
    {
        ModelKey::Tree => tree_pinned_loan(loan, context).map(Some),
        ModelKey::Discounting => {
            if quotes.quoted_oas.is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "TermLoan '{}' quoted_oas requires the Tree model",
                    loan.id
                )));
            }
            discounting_pinned_loan(loan, context).map(Some)
        }
        model => Err(finstack_quant_core::Error::Validation(format!(
            "TermLoan '{}' has no quote-risk view for model {model:?}",
            loan.id
        ))),
    }
}

pub(super) fn with_term_loan_risk_view<R>(
    context: &mut MetricContext,
    f: impl FnOnce(&mut MetricContext) -> finstack_quant_core::Result<R>,
) -> finstack_quant_core::Result<R> {
    let pinned = {
        let loan: &TermLoan = context.instrument_as()?;
        pinned_loan(loan, context)?
    };
    let Some(risk_loan) = pinned else {
        return f(context);
    };
    let spread = risk_loan.curve_fit_spread;
    let result = context.with_instrument(Arc::new(risk_loan), f);
    // `with_instrument` drops the caches, and this one belongs to the original
    // loan, which has now been restored.
    if let Some(spread) = spread {
        context.set_ext(CurveFitSpread(spread));
    }
    result
}

/// Run `f` on the loan held at its OAS, or on the loan itself without a quote.
pub(super) fn with_loan_at_oas<R>(
    context: &mut MetricContext,
    f: impl FnOnce(&mut MetricContext) -> finstack_quant_core::Result<R>,
) -> finstack_quant_core::Result<R> {
    let loan: &TermLoan = context.instrument_as()?;
    let quotes = &loan.instrument_pricing_overrides.market_quotes;
    if !quotes.has_price_driver() {
        return f(context);
    }
    let pinned = oas_pinned_loan(loan, context)?;
    context.with_instrument(Arc::new(pinned), f)
}

/// A shared calculator run on the quote-reproducing view of a loan.
///
/// Carry and breakeven reprice the loan at a later date or on a shifted curve,
/// which a quoted price would pin.
pub(crate) struct InLoanRiskView<C>(pub(crate) C);

impl<C: MetricCalculator> MetricCalculator for InLoanRiskView<C> {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        with_term_loan_risk_view(context, |ctx| self.0.calculate(ctx))
    }

    fn dependencies(&self) -> &[MetricId] {
        self.0.dependencies()
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        self.0.dynamic_dependencies(context)
    }
}

pub(super) fn uses_credit_tree(context: &MetricContext, loan: &TermLoan) -> bool {
    loan.credit_curve_id.is_some()
        && matches!(
            context
                .pricing_model()
                .unwrap_or_else(|| loan.default_model()),
            ModelKey::Tree
        )
}

pub(crate) struct TermLoanParallelDv01Calculator;

impl MetricCalculator for TermLoanParallelDv01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        with_term_loan_risk_view(context, |ctx| {
            UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined()).calculate(ctx)
        })
    }
}

pub(crate) struct TermLoanBucketedDv01Calculator;

impl MetricCalculator for TermLoanBucketedDv01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        with_term_loan_risk_view(context, |ctx| {
            UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_key_rate()).calculate(ctx)
        })
    }
}

/// Parallel CS01: par-spread rebootstrap on the credit tree and z-spread on
/// discounting. Rates-only callable trees return `Error::MetricNotApplicable`
/// rather than substituting OAS (VALUATIONS-OTHER-FIXED-INCOME-09).
pub(crate) struct TermLoanCs01Calculator;

impl MetricCalculator for TermLoanCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let (uses_credit, is_tree, inst_key) = {
            let loan: &TermLoan = context.instrument_as()?;
            let model = context
                .pricing_model()
                .unwrap_or_else(|| loan.default_model());
            (
                uses_credit_tree(context, loan),
                model == ModelKey::Tree,
                loan.key().to_string(),
            )
        };
        if uses_credit {
            return with_term_loan_risk_view(context, |ctx| GenericParallelCs01.calculate(ctx));
        }
        if is_tree {
            return Err(finstack_quant_core::Error::MetricNotApplicable {
                metric_id: MetricId::Cs01.as_str().to_owned(),
                instrument_type: inst_key,
            });
        }
        with_term_loan_risk_view(context, |ctx| {
            ZSpreadParallelCs01::<TermLoan>::z_spread_only().calculate(ctx)
        })
    }
}

/// Bucketed CS01: par-spread rebootstrap on the credit tree and z-spread on
/// discounting. Rates-only callable trees return `Error::MetricNotApplicable`
/// rather than running through the OAS-pinned tree view.
pub(crate) struct TermLoanBucketedCs01Calculator;

impl MetricCalculator for TermLoanBucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let (uses_credit, is_tree, inst_key) = {
            let loan: &TermLoan = context.instrument_as()?;
            let model = context
                .pricing_model()
                .unwrap_or_else(|| loan.default_model());
            (
                uses_credit_tree(context, loan),
                model == ModelKey::Tree,
                loan.key().to_string(),
            )
        };
        if uses_credit {
            return with_term_loan_risk_view(context, |ctx| GenericBucketedCs01.calculate(ctx));
        }
        if is_tree {
            return Err(finstack_quant_core::Error::MetricNotApplicable {
                metric_id: MetricId::BucketedCs01.as_str().to_owned(),
                instrument_type: inst_key,
            });
        }
        with_term_loan_risk_view(context, |ctx| {
            ZSpreadBucketedCs01::<TermLoan>::z_spread_only().calculate(ctx)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use time::macros::date;

    #[test]
    fn rates_only_callable_tree_rejects_cs01_without_oas_substitution() {
        let as_of = date!(2024 - 01 - 15);
        let mut loan = TermLoan::example_callable().expect("callable loan example");
        loan.credit_curve_id = None;
        if let Some(schedule) = loan.call_schedule.as_mut() {
            schedule.calls.retain(|call| {
                !matches!(
                    call.call_type,
                    crate::term_loan::spec::LoanCallType::MakeWhole(_)
                )
            });
        }
        loan.instrument_pricing_overrides = loan
            .instrument_pricing_overrides
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03)
            .with_quoted_oas(0.002);

        let registry = loan.family().metrics();
        assert_eq!(registry.metric_basis(&MetricId::Cs01, &loan), None);
        assert_eq!(registry.metric_basis(&MetricId::BucketedCs01, &loan), None);
        let applicable = loan.applicable_metrics(
            &[MetricId::Dv01, MetricId::Cs01, MetricId::BucketedCs01],
            registry,
        );
        assert_eq!(applicable, vec![MetricId::Dv01]);

        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F)
                    .expect("discount curve"),
            )
            .expect("insert discount curve");

        for (metric, expected_id) in [
            (MetricId::Cs01, "cs01"),
            (MetricId::BucketedCs01, "bucketed_cs01"),
        ] {
            let err = loan
                .price_with_metrics(&market, as_of, &[metric], PricingOptions::default())
                .expect_err("rates-only callable tree must reject CS01");
            let expected =
                format!("Metric '{expected_id}' is not applicable to instrument type 'term_loan'");
            assert!(
                err.to_string().contains(&expected),
                "expected '{expected}'; got {err}"
            );
        }
    }
}
