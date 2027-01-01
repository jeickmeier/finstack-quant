//! Bond quoted-yield convexity calculation (unscaled `(1/P) · d²P/dy²`).
//!
use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::YieldCompounding;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Calculates unscaled convexity for bonds on the quoted-yield basis.
///
/// ```text
/// Convexity = (1 / P) * d²P/dy²
/// ```
/// where `P` is the yield-implied dirty price and `y` uses the bond's yield
/// compounding convention (Street/periodic by default, Simple, or Moosmüller).
/// Effective (curve-bumped / OAS) convexity belongs to the effective risk
/// metrics rather than `bond_risk_basis` (VALUATIONS-BONDS-14 & -15).
///
/// # Dependencies
///
/// Requires `Ytm` metric to be computed first.
pub(crate) struct ConvexityCalculator;

impl MetricCalculator for ConvexityCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::Ytm]
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let super::YieldRiskBasis {
            yield_rate,
            timed,
            compounding,
            price,
            moosmuller_w: basis_w,
        } = super::yield_risk_basis(context)?;
        let bond: &Bond = context.instrument_as()?;
        let frequency = bond.cashflow_spec.frequency();
        let m = frequency.payments_per_year()?.max(1.0);

        let moosmuller_first_w = if matches!(compounding, YieldCompounding::Moosmuller) {
            basis_w.or_else(|| {
                timed
                    .iter()
                    .map(|&(_, yf, _)| yf)
                    .filter(|&yf| yf > 0.0)
                    .reduce(f64::min)
                    .map(|t_min| {
                        crate::bond::pricing::quote_conversions::moosmuller_anchor_and_k(
                            t_min, t_min, m,
                        )
                        .0
                    })
            })
        } else {
            None
        };

        let mut d2_price = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for &(_date, t, amount) in timed.iter() {
            if t <= 0.0 {
                continue;
            }
            let (df, normalized_curvature) = match (compounding, moosmuller_first_w) {
                (YieldCompounding::Moosmuller, Some(w)) => {
                    let p = if t <= w + 1e-12 {
                        0.0
                    } else {
                        ((t - w) * m).round().max(0.0)
                    };
                    let simple_denom = 1.0 + yield_rate * w;
                    let periodic_base = 1.0 + yield_rate / m;
                    if simple_denom <= 0.0 || (p > 0.0 && periodic_base <= 0.0) {
                        return Err(finstack_quant_core::Error::Validation(
                            "Moosmüller compounding denominator must be positive for convexity"
                                .into(),
                        ));
                    }
                    let u = 1.0 / simple_denom;
                    let v = 1.0 / periodic_base;
                    let df = if p <= 0.0 {
                        u
                    } else {
                        u * periodic_base.powf(-p)
                    };
                    let g1 = w * u + (p / m) * v;
                    let curv = g1 * g1 + w * w * u * u + (p / (m * m)) * v * v;
                    (df, curv)
                }
                (YieldCompounding::Rate(finstack_quant_core::math::Compounding::Continuous), _) => {
                    let df = crate::bond::pricing::quote_conversions::df_from_yield(
                        yield_rate,
                        t,
                        compounding,
                        frequency,
                    )?;
                    (df, t * t)
                }
                (
                    YieldCompounding::Rate(finstack_quant_core::math::Compounding::Periodic(
                        m_rate,
                    )),
                    _,
                ) => {
                    let m_eff = f64::from(m_rate.get());
                    let df = crate::bond::pricing::quote_conversions::df_from_yield(
                        yield_rate,
                        t,
                        compounding,
                        frequency,
                    )?;
                    let c = m_eff * t;
                    (df, c * (c + 1.0) / (m_eff + yield_rate).powi(2))
                }
                (YieldCompounding::Rate(finstack_quant_core::math::Compounding::Simple), _) => {
                    let df = crate::bond::pricing::quote_conversions::df_from_yield(
                        yield_rate,
                        t,
                        compounding,
                        frequency,
                    )?;
                    (df, 2.0 * (t * df).powi(2))
                }
                _ => {
                    let df = crate::bond::pricing::quote_conversions::df_from_yield(
                        yield_rate,
                        t,
                        compounding,
                        frequency,
                    )?;
                    let c = m * t;
                    (df, c * (c + 1.0) / (m + yield_rate).powi(2))
                }
            };
            d2_price.add(amount.amount() * df * normalized_curvature)?;
        }

        Ok(d2_price.get_total()? / price)
    }
}

#[cfg(test)]
mod tests {

    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    #[test]
    fn convexity_preserves_risk_for_tiny_positive_price() {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("CVX-NEAR-ZERO".into())
            .notional(Money::new(1e-12, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond");
        bond.instrument_pricing_overrides =
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_quoted_clean_price_pct(100.0);

        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.8)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");

        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Convexity],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("convexity result");
        assert!(*result.get_measures().get("convexity").expect("convexity") > 0.0);
    }

    #[test]
    fn moosmuller_single_and_multi_period_duration_and_convexity() {
        use super::ConvexityCalculator;
        use crate::bond::metrics::YieldRiskBasis;
        use crate::bond::pricing::quote_conversions::YieldCompounding;
        use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
        use std::sync::Arc;

        let as_of = date!(2025 - 01 - 01);
        let d1 = date!(2025 - 04 - 01);
        let d2 = date!(2025 - 10 - 01);
        let bond = {
    let __issue = as_of;
    let __maturity = date!(2026 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("MOOS-TEST".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond");
        let curves = Arc::new(MarketContext::new());

        // Single-period: y = 0.06, m = 2, w = 0.25, CF = 102.
        // P = 100.49261083743843, D_mod = 0.246305418719212, C = 0.121332718580893.
        let mut ctx1 = MetricContext::new(
            Arc::new(bond.clone()),
            Arc::clone(&curves),
            as_of,
            Money::new(100.492_610_837_438_43, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        ctx1.insert_computed(MetricId::Ytm, 0.06).expect("insert");
        ctx1.insert_computed(MetricId::DurationMac, 0.25)
            .expect("insert");
        ctx1.set_ext(YieldRiskBasis {
            price: 100.492_610_837_438_43,
            yield_rate: 0.06,
            compounding: YieldCompounding::Moosmuller,
            timed: Arc::new(vec![(d1, 0.25, Money::from((102_i64, Currency::USD)))]),
            moosmuller_w: None,
        });
        let dmod1 = super::super::duration_modified::ModifiedDurationCalculator
            .calculate(&mut ctx1)
            .expect("single-period Moosmuller D_mod");
        let conv1 = ConvexityCalculator
            .calculate(&mut ctx1)
            .expect("single-period Moosmuller convexity");
        assert!(
            (dmod1 - 0.246_305_418_719_212).abs() < 1e-12,
            "dmod1={dmod1}"
        );
        assert!(
            (conv1 - 0.121_332_718_580_893).abs() < 1e-12,
            "conv1={conv1}"
        );

        // Multi-period: y = 0.06, m = 2, w = 0.25, CFs = [(d1, 3), (d2, 103)].
        // P = 101.47783251231529, D_mod = 0.717603373286089, C = 0.811070028339678.
        let mut ctx2 = MetricContext::new(
            Arc::new(bond),
            curves,
            as_of,
            Money::new(101.477_832_512_315_29, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        ctx2.insert_computed(MetricId::Ytm, 0.06).expect("insert");
        ctx2.insert_computed(MetricId::DurationMac, 0.74)
            .expect("insert");
        ctx2.set_ext(YieldRiskBasis {
            price: 101.477_832_512_315_29,
            yield_rate: 0.06,
            compounding: YieldCompounding::Moosmuller,
            timed: Arc::new(vec![
                (d1, 0.25, Money::from((3_i64, Currency::USD))),
                (d2, 0.75, Money::from((103_i64, Currency::USD))),
            ]),
            moosmuller_w: None,
        });
        let dmod2 = super::super::duration_modified::ModifiedDurationCalculator
            .calculate(&mut ctx2)
            .expect("multi-period Moosmuller D_mod");
        let conv2 = ConvexityCalculator
            .calculate(&mut ctx2)
            .expect("multi-period Moosmuller convexity");
        assert!(
            (dmod2 - 0.717_603_373_286_089).abs() < 1e-12,
            "dmod2={dmod2}"
        );
        assert!(
            (conv2 - 0.811_070_028_339_678).abs() < 1e-12,
            "conv2={conv2}"
        );
    }

    #[test]
    fn non_street_and_detached_moosmuller_duration_and_convexity() {
        use super::ConvexityCalculator;
        use crate::bond::metrics::YieldRiskBasis;
        use crate::bond::pricing::quote_conversions::YieldCompounding;
        use finstack_quant_core::math::Compounding;
        use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
        use std::num::NonZeroU32;
        use std::sync::Arc;

        let as_of = date!(2025 - 01 - 01);
        let d1 = date!(2025 - 07 - 01);
        let d2 = date!(2026 - 01 - 01);
        let bond = {
    let __issue = as_of;
    let __maturity = d2;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::None,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("NON-STREET-RISK".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond");
        let curves = Arc::new(MarketContext::new());
        let flows = Arc::new(vec![
            (d1, 0.5, Money::from((3_i64, Currency::USD))),
            (d2, 1.0, Money::from((103_i64, Currency::USD))),
        ]);

        // Offline 50-digit Python Decimal references for y=0.06, CFs=[(0.5, 3), (1.0, 103)]:
        let cases = [
            (
                YieldCompounding::Rate(Compounding::Simple),
                100.082_432_679_978_02,
                0.985_448_888_075_409_5,
                0.930_068_591_386_16,
                1.741_906_947_357_409_2,
            ),
            (
                YieldCompounding::Rate(Compounding::Continuous),
                99.913_083_559_823_14,
                0.985_430_653_839_732_8,
                0.985_430_653_839_732_8,
                0.978_145_980_759_599_2,
            ),
            (
                YieldCompounding::Rate(Compounding::Periodic(NonZeroU32::new(4).expect("4"))),
                99.956_960_965_474,
                0.985_433_804_620_434_4,
                0.970_870_743_468_408_2,
                1.188_584_200_621_961_3,
            ),
        ];
        for (comp, price, exp_dmac, exp_dmod, exp_conv) in cases {
            let mut ctx = MetricContext::new(
                Arc::new(bond.clone()),
                Arc::clone(&curves),
                as_of,
                Money::new(price, Currency::USD).expect("money"),
                MetricContext::default_config(),
            );
            ctx.insert_computed(MetricId::Ytm, 0.06).expect("insert");
            ctx.set_ext(YieldRiskBasis {
                price,
                yield_rate: 0.06,
                compounding: comp,
                timed: Arc::clone(&flows),
                moosmuller_w: None,
            });
            let dmac = super::super::duration_macaulay::MacaulayDurationCalculator
                .calculate(&mut ctx)
                .expect("dmac");
            ctx.insert_computed(MetricId::DurationMac, dmac)
                .expect("insert");
            let dmod = super::super::duration_modified::ModifiedDurationCalculator
                .calculate(&mut ctx)
                .expect("dmod");
            let conv = ConvexityCalculator.calculate(&mut ctx).expect("conv");
            assert!(
                (dmac - exp_dmac).abs() < 1e-12,
                "{comp:?}: {dmac} vs {exp_dmac}"
            );
            assert!(
                (dmod - exp_dmod).abs() < 1e-12,
                "{comp:?}: {dmod} vs {exp_dmod}"
            );
            assert!(
                (conv - exp_conv).abs() < 1e-12,
                "{comp:?}: {conv} vs {exp_conv}"
            );
        }

        // Detached first coupon Moosmüller (Rec 10 §5): w=0.25, m=2, y=0.10, CF=105 at t=0.75 (k=1).
        let moos_price = 97.560_975_609_756_1;
        let mut ctx = MetricContext::new(
            Arc::new(bond),
            curves,
            as_of,
            Money::new(moos_price, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        ctx.insert_computed(MetricId::Ytm, 0.10).expect("insert");
        ctx.set_ext(YieldRiskBasis {
            price: moos_price,
            yield_rate: 0.10,
            compounding: YieldCompounding::Moosmuller,
            timed: Arc::new(vec![(
                date!(2025 - 10 - 01),
                0.75,
                Money::from((105_i64, Currency::USD)),
            )]),
            moosmuller_w: None,
        });
        let p_check = crate::bond::pricing::quote_conversions::price_from_ytm_timed(
            &[(
                date!(2025 - 10 - 01),
                0.75,
                Money::from((105_i64, Currency::USD)),
            )],
            finstack_quant_core::dates::Tenor::semi_annual(),
            0.10,
            YieldCompounding::Moosmuller,
        )
        .expect("moos price");
        assert!((p_check - moos_price).abs() < 1e-12, "p={p_check}");
        let dmac = super::super::duration_macaulay::MacaulayDurationCalculator
            .calculate(&mut ctx)
            .expect("moos dmac");
        ctx.insert_computed(MetricId::DurationMac, dmac)
            .expect("insert");
        let dmod = super::super::duration_modified::ModifiedDurationCalculator
            .calculate(&mut ctx)
            .expect("moos dmod");
        let conv = ConvexityCalculator.calculate(&mut ctx).expect("moos conv");
        assert!((dmac - 0.75).abs() < 1e-12, "dmac={dmac}");
        assert!(
            (dmod - 0.720_092_915_214_866_4).abs() < 1e-12,
            "dmod={dmod}"
        );
        assert!(
            (conv - 0.804_779_575_919_203_7).abs() < 1e-12,
            "conv={conv}"
        );
    }
}
