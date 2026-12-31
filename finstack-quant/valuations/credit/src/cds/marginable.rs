//! `Marginable` implementation for [`CreditDefaultSwap`].

use super::CreditDefaultSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::NettingSetId;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_margin::types::SimmSensitivities;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::margin::netting_set_id_from_spec;

/// CREDIT-13 requires a qualified issuer, seniority, payment currency
/// and one-sided quote replay by margin vertex. The current margin input
/// carries classification alone, with no factor binding or replay service.
/// A coupon coefficient cannot stand in for that credit shock.
pub(crate) fn credit_simm_sensitivities(
    spec: Option<&OtcMarginSpec>,
    notional: Money,
    exhausted: bool,
) -> Result<SimmSensitivities> {
    if exhausted {
        return Ok(SimmSensitivities::new(notional.currency()));
    }
    if spec
        .and_then(|spec| spec.simm_credit_classification)
        .is_none()
    {
        return Err(finstack_quant_core::Error::Validation(
            "CDS margin requires OtcMarginSpec.simm_credit_classification".into(),
        ));
    }
    Err(finstack_quant_core::InputError::UnsupportedBump {
        reason: "CDS SIMM requires bound issuer, seniority, payment currency and margin vertices with one-basis-point quote replay".into(),
    }.into())
}

impl Marginable for CreditDefaultSwap {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        self.margin_spec.as_ref().and_then(netting_set_id_from_spec)
    }

    fn simm_sensitivities(&self, market: &MarketContext, as_of: Date) -> Result<SimmSensitivities> {
        self.validate_for_pricing()?;
        // Preserve exposure for unpaid delayed cash or upfront payments past
        // protection end (Record 18 §2).
        let last_cash_date = self
            .last_payment_date(market, as_of)
            .ok()
            .flatten()
            .unwrap_or(self.premium_leg.end);
        let upfront_pending = self.upfront.as_ref().is_some_and(|(date, _)| *date > as_of);
        let exhausted =
            self.premium_leg.end <= as_of && last_cash_date <= as_of && !upfront_pending;
        credit_simm_sensitivities(self.margin_spec.as_ref(), self.notional, exhausted)
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        Instrument::value(self, market, as_of)
    }
    /// Regulatory notional for schedule IM: the trade notional in its own
    /// currency.
    fn regulatory_notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

    /// Flat 3% discount curve and a 1.5%-2% hazard curve for `cds`.
    fn cds_market(cds: &CreditDefaultSwap, as_of: Date) -> MarketContext {
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        MarketContext::new()
            .insert(discount_forward_curve_support::flat_discount_with_tenor(
                cds.premium_leg.discount_curve_id.as_str(),
                as_of,
                0.03,
                10.0,
            ))
            .expect("discount")
            .insert(
                HazardCurve::builder(cds.protection_leg.credit_curve_id.as_str())
                    .base_date(as_of)
                    .recovery_rate(cds.protection_leg.recovery_rate)
                    .knots([(1.0, 0.015), (10.0, 0.02)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("hazard"),
            )
            .expect("hazard insert")
    }

    #[test]
    fn cds_marginable_requires_more_than_sector_classification() {
        use finstack_quant_margin::types::{SimmCreditClassification, SimmCreditSector};

        let mut cds = CreditDefaultSwap::example().expect("example");
        cds.margin_spec = Some(
            OtcMarginSpec::usd_bilateral("USD-OIS")
                .expect("margin spec")
                .with_simm_credit_classification(SimmCreditClassification::Qualifying {
                    sector: SimmCreditSector::HighYieldFinancial,
                }),
        );
        let as_of = cds.premium_leg.start;

        let error = cds
            .simm_sensitivities(&cds_market(&cds, as_of), as_of)
            .expect_err("no issuer and seniority binding");
        assert!(matches!(
            error,
            finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::UnsupportedBump { .. }
            )
        ));
    }

    #[test]
    fn variation_margin_inherits_clean_upfront_side_and_scenario_policy() {
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        use finstack_quant_valuations_core::instruments::PayReceive;
        use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;
        let as_of = time::macros::date!(2027 - 02 - 15);
        let mut cds = CreditDefaultSwap::example().expect("CDS");
        let market = MarketContext::new()
            .insert(discount_forward_curve_support::flat_discount_with_tenor(
                cds.premium_leg.discount_curve_id.as_str(),
                as_of,
                0.03,
                30.0,
            ))
            .expect("insert market curve")
            .insert(
                HazardCurve::builder(cds.protection_leg.credit_curve_id.as_str())
                    .base_date(as_of)
                    .recovery_rate(cds.protection_leg.recovery_rate)
                    .knots([(1.0, 0.02), (10.0, 0.03)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("hazard"),
            )
            .expect("insert market curve");
        cds.upfront = Some((
            as_of + time::Duration::days(2),
            Money::new(12_345.678_9, Currency::USD).expect("upfront"),
        ));
        for side in [PayReceive::Pay, PayReceive::Receive] {
            for convention in [
                CdsValuationConvention::IsdaDirty,
                CdsValuationConvention::BloombergCdswClean,
            ] {
                for shock in [None, Some(-0.05)] {
                    cds.side = side;
                    cds.valuation_convention = convention;
                    cds.scenario_pricing_overrides.scenario_price_shock_decimal = shock;
                    assert_eq!(
                        cds.mtm_for_vm(&market, as_of).expect("VM"),
                        cds.value(&market, as_of).expect("value")
                    );
                }
            }
        }
        cds.upfront = Some((as_of, Money::from((1_i64, Currency::EUR))));
        assert!(cds.value(&market, as_of).is_err());
        assert!(cds.mtm_for_vm(&market, as_of).is_err());
    }

    #[test]
    fn live_index_requires_classification_and_qualified_margin_factor() -> Result<()> {
        use finstack_quant_margin::types::SimmCreditClassification;
        let mut index = crate::cds_index::CdsIndex::example()?;
        let market = MarketContext::new();
        let as_of = index.premium_leg.start;
        index.settlement = Some(crate::cds_index::CdsIndexSettlement {
            as_of,
            events: vec![],
            earned: vec![],
        });
        let error = index
            .simm_sensitivities(&market, as_of)
            .expect_err("no classification");
        assert!(error.to_string().contains("simm_credit_classification"));
        index.margin_spec = Some(
            OtcMarginSpec::usd_bilateral("USD-OIS")?
                .with_simm_credit_classification(SimmCreditClassification::NonQualifying),
        );
        let error = index
            .simm_sensitivities(&market, as_of)
            .expect_err("no bound vertices");
        assert!(matches!(
            error,
            finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::UnsupportedBump { .. }
            )
        ));
        index.index_factor = 0.0;
        assert!(index.simm_sensitivities(&market, as_of)?.is_empty());
        Ok(())
    }

    #[test]
    fn expired_cds_returns_empty_simm_sensitivities() {
        use finstack_quant_margin::types::{SimmCreditClassification, SimmCreditSector};

        let mut cds = CreditDefaultSwap::example().expect("example");
        cds.margin_spec = Some(
            OtcMarginSpec::usd_bilateral("USD-OIS")
                .expect("margin spec")
                .with_simm_credit_classification(SimmCreditClassification::Qualifying {
                    sector: SimmCreditSector::Residual,
                }),
        );
        let at_expiry = cds
            .simm_sensitivities(&MarketContext::new(), cds.premium_leg.end)
            .expect("at expiry");
        assert!(
            at_expiry.is_empty(),
            "expired CDS must have zero SIMM sensitivity"
        );

        let post_expiry = cds
            .simm_sensitivities(
                &MarketContext::new(),
                cds.premium_leg.end + time::Duration::days(30),
            )
            .expect("post expiry");
        assert!(
            post_expiry.is_empty(),
            "post-expiry CDS must have zero SIMM sensitivity"
        );
    }

    #[test]
    fn coupon_risky_pv01_is_available_but_is_not_a_margin_factor() {
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        use finstack_quant_margin::types::{SimmCreditClassification, SimmCreditSector};

        let as_of = time::macros::date!(2024 - 03 - 20);
        let mut cds = CreditDefaultSwap::example().expect("example");
        cds.margin_spec = Some(
            OtcMarginSpec::usd_bilateral("USD-OIS")
                .expect("margin spec")
                .with_simm_credit_classification(SimmCreditClassification::Qualifying {
                    sector: SimmCreditSector::Residual,
                }),
        );
        let market = MarketContext::new()
            .insert(discount_forward_curve_support::flat_discount_with_tenor(
                cds.premium_leg.discount_curve_id.as_str(),
                as_of,
                0.03,
                10.0,
            ))
            .expect("discount")
            .insert(
                HazardCurve::builder(cds.protection_leg.credit_curve_id.as_str())
                    .base_date(as_of)
                    .recovery_rate(cds.protection_leg.recovery_rate)
                    .knots([(1.0, 0.015), (10.0, 0.02)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("hazard"),
            )
            .expect("hazard insert");

        // 44-digit Decimal integration, QuantLib UnitedStates::FederalReserve dates and
        // ACT/360 adjusted coupons, including the opening-day rebate.
        use finstack_quant_valuations_core::metrics::MetricId;
        let rpv01 = cds
            .price_with_metrics(&market, as_of, &[MetricId::RiskyPv01], Default::default())
            .expect("repriced RiskyPv01 must succeed without recalibration provider")
            .metric(MetricId::RiskyPv01)
            .expect("coupon coefficient");
        assert!((rpv01 - 4_490.447_768_978_201).abs() < 1e-10, "{rpv01}");
        assert!(cds.simm_sensitivities(&market, as_of).is_err());

        // S7 (audit F3-4): without curves there is no SIMM credit delta. It
        // used to be a risky-duration proxy behind a log warning; it must fail
        // so portfolio margin degrades the position.
        assert!(
            cds.simm_sensitivities(&MarketContext::new(), as_of)
                .is_err()
        );
    }
}
