//! Output contracts for successful portfolio benchmark cases.

use criterion::Bencher;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::valuation::PortfolioValuation;
use finstack_quant_valuations::metrics::MetricId;
use std::hint::black_box;

/// Check a selected case once outside timing, then consume each measured result.
///
/// # Arguments
///
/// * `bencher` - Criterion bencher for the selected case.
/// * `operation` - Operation that requires success on every invocation.
/// * `validate` - Output contract checked only during untimed preflight.
pub fn bench<T>(
    bencher: &mut Bencher<'_>,
    mut operation: impl FnMut() -> T,
    validate: impl FnOnce(&T),
) {
    let output = operation();
    validate(&output);
    drop(output);
    bencher.iter(|| black_box(operation()));
}

/// Require complete finite values and every applicable metric from the menu.
///
/// # Arguments
///
/// * `portfolio` - Source book whose position IDs and base currency must survive valuation.
/// * `valuation` - Successful output to inspect outside the timing loop.
/// * `menu` - Exact risk menu requested by the benchmark; empty for PV-only cases.
pub fn valuation(portfolio: &Portfolio, valuation: &PortfolioValuation, menu: &[MetricId]) {
    assert_eq!(valuation.position_values.len(), portfolio.positions().len());
    assert_eq!(valuation.as_of, portfolio.as_of);
    assert_eq!(
        valuation.total_base_currency.currency(),
        portfolio.base_currency
    );
    assert!(valuation.total_base_currency.amount().is_finite());
    assert!(valuation.degraded_positions.is_empty());
    for position in portfolio.positions() {
        let value = valuation
            .get_position_value(position.position_id.as_str())
            .expect("every benchmark position must be valued");
        assert!(value.value_native.amount().is_finite());
        assert!(value.value_base.amount().is_finite());
        assert_eq!(value.value_base.currency(), portfolio.base_currency);
        assert!(
            value.risk_metrics_complete,
            "{}: incomplete risk",
            position.position_id
        );
        assert!(
            value.risk_error.is_none(),
            "{}: {:?}",
            position.position_id,
            value.risk_error
        );
        let result = value
            .valuation_result
            .as_ref()
            .expect("canonical pricing result");
        assert_eq!(result.instrument_id, position.instrument_id.as_str());
        assert!(result.value.amount().is_finite());
        assert_eq!(result.value.currency(), value.value_native.currency());
        // The institutional fixture's only instrument without rate risk is
        // FX spot. The menu is a contract, independent of registry dispatch.
        for metric in menu {
            if *metric == MetricId::Dv01 && position.instrument_id.starts_with("FXSPOT_") {
                assert!(!result.get_measures().contains_key(metric));
                assert!(value.inapplicable_metrics.contains(metric));
            } else {
                assert!(
                    result
                        .get_measures()
                        .get(metric)
                        .is_some_and(|x| x.is_finite()),
                    "{}: missing or non-finite {metric}",
                    position.position_id
                );
            }
        }
        // ACT/360 single redemption at 730 days, discounted at ACT/365F
        // two-year factors 0.915/0.9325/0.905. Central continuous ±1 bp.
        // Allow sub-cent money conversion and micro-unit bump roundoff.
        let deposit = match result.instrument_id.as_str() {
            "DEPOSIT_0" => Some((989_216.666_666_667, -197.843334652289)),
            "DEPOSIT_1" => Some((2_016_272.222_222_222, -403.254447132808)),
            "DEPOSIT_2" => Some((2_935_216.666_666_667, -587.043337246956)),
            _ => None,
        };
        if let Some((pv, dv01)) = deposit {
            assert!(
                (result.value.amount() - pv).abs() < 0.005,
                "{:?}",
                result.value
            );
            if menu.contains(&MetricId::Dv01) {
                let actual = result.get_measures()[&MetricId::Dv01];
                assert!((actual - dv01).abs() < 1e-6, "{actual} vs {dv01}");
            }
        }
        assert!(
            result
                .get_measures()
                .values()
                .all(|value| value.is_finite())
        );
    }
    assert!(valuation.by_entity.values().all(|value| {
        value.currency() == portfolio.base_currency && value.amount().is_finite()
    }));
}
