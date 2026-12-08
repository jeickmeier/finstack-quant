//! `Marginable` implementation for [`InterestRateSwap`].

use super::InterestRateSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::CALENDAR_DAYS_PER_YEAR;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::NettingSetId;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_margin::types::SimmSensitivities;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::margin::netting_set_id_from_spec;
use finstack_quant_valuations_core::margin::split_ir_tenor;

/// Repriced key-rate DV01 `(tenor_years, dv01)` of `instrument` across every
/// curve in `curve_ids`, from the bucketed-DV01 metric.
///
/// # Errors
///
/// Propagates the pricing error (for example a missing curve) and fails when
/// pricing produced no bucket for any of the curves.
fn repriced_bucketed_dv01(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    curve_ids: &[finstack_quant_core::types::CurveId],
) -> Result<Vec<(f64, f64)>> {
    let result = instrument.price_with_metrics(
        market,
        as_of,
        &[finstack_quant_valuations_core::metrics::MetricId::BucketedDv01],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    )?;
    let mut out = Vec::new();
    for curve_id in curve_ids {
        for (&tenor, label) in finstack_quant_valuations_core::metrics::STANDARD_BUCKETS_YEARS
            .iter()
            .zip(finstack_quant_valuations_core::metrics::STANDARD_BUCKET_LABELS.iter())
        {
            let key = finstack_quant_valuations_core::metrics::MetricId::composite(
                &finstack_quant_valuations_core::metrics::MetricId::BucketedDv01,
                &[curve_id.as_str(), label],
            );
            if let Some(&dv01) = result.measures.get(key.as_str()) {
                out.push((tenor, dv01));
            }
        }
    }
    if out.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "SIMM IR delta for '{}': pricing produced no bucketed DV01 on its rate curves",
            instrument.id()
        )));
    }
    Ok(out)
}

impl Marginable for InterestRateSwap {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        self.margin_spec.as_ref().map(netting_set_id_from_spec)
    }

    fn simm_sensitivities(&self, market: &MarketContext, as_of: Date) -> Result<SimmSensitivities> {
        let currency = self.notional.currency();
        let mut sens = SimmSensitivities::new(currency);

        let days_to_maturity = (self.float_leg.end - as_of).whole_days().max(0) as f64;
        if days_to_maturity / CALENDAR_DAYS_PER_YEAR <= 0.0 {
            return Ok(sens);
        }

        // Repriced per-tenor (key-rate) DV01 across every rate curve the swap
        // depends on. The sign already reflects the swap's `side`. A pricing
        // failure (missing curve) is an error: there is no proxy fallback, so
        // portfolio margin degrades the position instead of reporting a
        // duration-based estimate as SIMM delta.
        let deps = self.market_dependencies()?;
        let mut rate_curves: Vec<finstack_quant_core::types::CurveId> = deps
            .curves
            .discount_curves
            .iter()
            .chain(deps.curves.forward_curves.iter())
            .cloned()
            .collect();
        rate_curves.sort();
        rate_curves.dedup();

        let mut bucket_totals: std::collections::BTreeMap<&'static str, f64> =
            std::collections::BTreeMap::new();
        for (tenor, dv01) in repriced_bucketed_dv01(self, market, as_of, &rate_curves)? {
            for (vertex, weight) in split_ir_tenor(tenor) {
                if weight > 0.0 {
                    *bucket_totals.entry(vertex).or_insert(0.0) += weight * dv01;
                }
            }
        }
        for (bucket, dv01) in bucket_totals {
            sens.add_ir_delta(currency, bucket, dv01);
        }
        Ok(sens)
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        Instrument::value(self, market, as_of)
    }
}

#[cfg(test)]
mod tests {
    #[allow(dead_code, unused_imports)]
    mod rates_support {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/rates.rs"
        ));
    }
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_margin::types::ClearingStatus;
    use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;
    use time::Month;

    fn test_date() -> Date {
        Date::from_calendar_date(2024, Month::June, 15).expect("valid date")
    }

    /// USD-OIS discount and USD-SOFR-3M forward curves, both flat at 3%.
    fn flat_usd_market(start: Date) -> MarketContext {
        MarketContext::new()
            .insert(discount_forward_curve_support::flat_discount_with_tenor(
                "USD-OIS", start, 0.03, 30.0,
            ))
            .expect("insert market curve")
            .insert(discount_forward_curve_support::flat_forward_with_tenor(
                "USD-SOFR-3M",
                start,
                0.03,
                30.0,
            ))
            .expect("insert market curve")
    }

    fn usd_swap(id: &str, end: Date) -> InterestRateSwap {
        rates_support::usd_irs_swap(
            id,
            Money::from((100_000_000_i64, Currency::USD)),
            0.035,
            test_date(),
            end,
            finstack_quant_valuations_core::instruments::PayReceive::Pay,
        )
        .expect("swap creation")
    }

    #[test]
    fn test_irs_marginable() {
        let start = test_date();
        let swap = usd_swap(
            "TEST_IRS",
            Date::from_calendar_date(2029, Month::June, 15).expect("valid date"),
        );
        assert!(swap.margin_spec().is_none());
        assert!(!swap.has_margin());

        let sens = swap
            .simm_sensitivities(&flat_usd_market(start), start)
            .expect("sensitivities");
        assert!(!sens.ir_delta.is_empty());
        assert!(sens.total_ir_delta().abs() > 0.0);
    }

    /// S7 (audit F3-4): without its curves a swap has no SIMM IR delta. It
    /// used to return a `duration ≈ maturity` proxy behind a log warning, so
    /// portfolio margin reported an estimate as SIMM; it must fail so the
    /// position is degraded instead.
    #[test]
    fn missing_curves_are_an_error_not_a_proxy() {
        let start = test_date();
        let swap = usd_swap(
            "TEST_IRS_NO_CURVES",
            Date::from_calendar_date(2034, Month::June, 15).expect("valid date"),
        );
        let error = swap
            .simm_sensitivities(&MarketContext::new(), start)
            .expect_err("no curves, no SIMM delta");
        assert!(error.to_string().contains("USD-OIS"), "{error}");
    }

    #[test]
    fn test_irs_multi_tenor_decomposition() {
        let start = test_date();
        let swap = usd_swap(
            "TEST_IRS_10Y",
            Date::from_calendar_date(2034, Month::June, 15).expect("valid date"),
        );
        let sens = swap
            .simm_sensitivities(&flat_usd_market(start), start)
            .expect("sensitivities");
        assert!(
            sens.ir_delta.len() > 1,
            "Expected multi-tenor decomposition"
        );
        assert!(
            sens.total_ir_delta() > 0.0,
            "Pay fixed gains when floating rates rise"
        );
    }

    #[test]
    fn test_netting_set_from_cleared_spec() {
        use finstack_quant_margin::types::CsaSpec;

        let start = test_date();
        let end = Date::from_calendar_date(2029, Month::June, 15).expect("valid date");

        let mut swap = rates_support::usd_irs_swap(
            "TEST_IRS",
            Money::from((100_000_000_i64, Currency::USD)),
            0.035,
            start,
            end,
            finstack_quant_valuations_core::instruments::PayReceive::Pay,
        )
        .expect("swap creation");

        // Add cleared margin spec
        swap.margin_spec = Some(OtcMarginSpec {
            csa: CsaSpec::usd_regulatory().expect("registry should load"),
            clearing_status: ClearingStatus::Cleared {
                ccp: "LCH".to_string(),
            },
            simm_credit_classification: None,
        });

        let netting_set = swap.netting_set_id().expect("netting set");
        assert!(netting_set.is_cleared());
        assert_eq!(netting_set.ccp_id(), Some("LCH"));
    }

    #[test]
    fn same_curve_simm_matches_one_bucketed_risk_result() {
        let start = test_date();
        let end = Date::from_calendar_date(2034, Month::June, 15).expect("end");
        let mut swap = rates_support::usd_irs_swap(
            "SHARED",
            Money::from((100_000_000_i64, Currency::USD)),
            0.035,
            start,
            end,
            finstack_quant_valuations_core::instruments::PayReceive::Pay,
        )
        .expect("swap");
        swap.float_leg.forward_curve_id = swap.fixed_leg.discount_curve_id.clone();
        swap.float_leg.compounding =
            finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
                lookback_days: 0,
            };
        let market = MarketContext::new()
            .insert(discount_forward_curve_support::flat_discount_with_tenor(
                "USD-OIS", start, 0.03, 30.0,
            ))
            .expect("insert market curve");
        let result = swap
            .price_with_metrics(
                &market,
                start,
                &[finstack_quant_valuations_core::metrics::MetricId::BucketedDv01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("risk");
        let expected: f64 = finstack_quant_valuations_core::metrics::STANDARD_BUCKET_LABELS
            .iter()
            .map(|label| {
                let key = finstack_quant_valuations_core::metrics::MetricId::composite(
                    &finstack_quant_valuations_core::metrics::MetricId::BucketedDv01,
                    &["USD-OIS", label],
                );
                result.measures[key.as_str()]
            })
            .sum();
        assert!(expected.abs() > 0.0);
        let actual = swap
            .simm_sensitivities(&market, start)
            .expect("SIMM")
            .total_ir_delta();
        assert!((actual - expected).abs() < expected.abs() * 1e-12);
    }
}
