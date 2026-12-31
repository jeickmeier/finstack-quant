//! CS01 calculator for convertible bonds.
//!
//! With an issuer hazard curve, parallel and bucketed CS01 delegate to the
//! canonical quote-recalibration service. Replayable calibration inputs are
//! required; a direct credit-triangle hazard shock is not substituted.
//!
//! Without `credit_curve_id`, reprice with a synthetic zero-hazard,
//! zero-recovery curve. A 1 bp hazard shift affects survival and conditional
//! equity drift on `tree`, not just a discount spread. On
//! `tsiveriotis_fernandes` it changes only the cash discount. Hazard cannot
//! go below zero, so use the forward difference `PV(+1 bp) − PV(0)`.
//!
//! Report signed holder P&L for widening. On `tree` the change in
//! survival-conditioned equity drift can offset the loss on debt.
//!
//! [canonical]: finstack_quant_valuations_core::metrics::sensitivities::cs01

use crate::convertible::ConvertibleBond;
use crate::convertible::pricing::{ConvertibleModel, price_convertible_bond_with_model};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::metrics::{STANDARD_BUCKETS_YEARS, format_bucket_label};
use std::borrow::Cow;

/// Pricing setup for a CS01 shock: the bond to reprice, the market holding
/// the synthetic hazard curve to shock and that curve's ID.
struct Cs01Setup {
    bond: ConvertibleBond,
    market: MarketContext,
    curve_id: CurveId,
    /// Credit lattice every base and shocked value is priced on.
    model: ConvertibleModel,
}

/// Prepare a synthetic hazard shock for a convertible with no credit curve.
///
/// The fallback inserts a zero-hazard, zero-recovery curve under a derived ID
/// (knots on the standard CS01 buckets so key-rate shocks resolve per bucket,
/// base date and day count of the risk-free curve) and repoints a bond clone
/// at it with explicit zero recovery. Its base PV equals the bond's PV with no
/// credit curve. The selected lattice determines how the shock enters.
///
/// # Arguments
///
/// * `bond` - Convertible bond to shock; cloned (and, for the fallback,
///   repointed at the synthetic curve).
/// * `market` - Base market supplying the risk-free discount curve; cloned
///   with the synthetic hazard curve inserted.
/// * `model` - Lattice used for both base and shocked prices.
fn cs01_setup(
    bond: &ConvertibleBond,
    market: &MarketContext,
    model: ConvertibleModel,
) -> Result<Cs01Setup> {
    tracing::debug!(
        instrument = %bond.id.as_str(),
        ?model,
        "convertible CS01: no credit curve configured; using a zero-recovery hazard bump"
    );
    let rf_curve = market.get_discount(bond.discount_curve_id.as_str())?;
    let curve_id = CurveId::new(format!("{}::zspread-hazard", bond.id.as_str()));
    let synthetic = HazardCurve::builder(curve_id.clone())
        .base_date(rf_curve.base_date())
        .day_count(rf_curve.day_count())
        .recovery_rate(0.0)
        .knots(STANDARD_BUCKETS_YEARS.iter().map(|&t| (t, 0.0)))
        .build()?;
    let mut shocked = bond.clone();
    shocked.credit_curve_id = Some(curve_id.clone());
    shocked.recovery_rate = Some(0.0);
    Ok(Cs01Setup {
        bond: shocked,
        market: market.clone().insert(synthetic)?,
        curve_id,
        model,
    })
}

impl Cs01Setup {
    /// Reprice after shocking the hazard curve with `spec`.
    fn pv_with(&self, spec: BumpSpec, as_of: Date) -> Result<f64> {
        let bumped = self
            .market
            .bump([MarketDataTarget::HazardCurve(self.curve_id.clone()).into_bump(spec)])?;
        self.pv(&bumped, as_of)
    }

    /// Value of the prepared bond on `market`, on the selected lattice.
    fn pv(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        Ok(price_convertible_bond_with_model(&self.bond, market, as_of, self.model)?.amount())
    }

    /// CS01 in currency per 1 bp of spread for the shock built by `spec_for`
    /// from a signed basis-point size.
    fn cs01(&self, as_of: Date, pv_base: f64, spec_for: impl Fn(f64) -> BumpSpec) -> Result<f64> {
        let bump_bp = 1.0;
        let pv_up = self.pv_with(spec_for(bump_bp), as_of)?;
        Ok((pv_up - pv_base) / bump_bp)
    }
}

/// CS01 calculator for convertible bonds.
pub(crate) struct Cs01Calculator;

impl MetricCalculator for Cs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        let as_of = context.as_of;
        if bond.credit_curve_id.is_some() {
            return finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericParallelCs01.calculate(context);
        }

        let setup = cs01_setup(
            bond,
            context.curves.as_ref(),
            super::model::selected_model(context)?,
        )?;
        let pv_base = setup.pv(&setup.market, as_of)?;
        setup.cs01(as_of, pv_base, BumpSpec::parallel_bp)
    }
}

/// Triangular key-rate bump spec for bucket `i` of `buckets`.
///
/// The triangular weight runs `buckets[i-1] → buckets[i] → buckets[i+1]`, so
/// the sum of all bucket bumps is a parallel bump (partition of unity) — hence
/// the per-bucket CS01s sum to the parallel CS01. The wing buckets use the
/// dedicated half-triangle constructors: a `prev = 0.0` sentinel would break
/// the partition below the first bucket, and an infinite `next` sentinel is
/// rejected by the curve bump paths (NaN weight beyond the last bucket).
fn key_rate_spec(i: usize, bump_bp: f64, buckets: &[f64]) -> BumpSpec {
    BumpSpec::triangular_key_rate_bucket_bp(
        buckets[..i].last().copied(),
        buckets[i],
        buckets.get(i + 1).copied(),
        bump_bp,
    )
}

/// Key-rate (bucketed) CS01 calculator for convertible bonds.
///
/// With an issuer curve, delegate to the shared quote-replay calculator.
/// Otherwise apply triangular 1 bp shocks to the synthetic hazard curve
/// used by [`Cs01Calculator`] and store the signed changes under
/// `bucketed_cs01::{instrument_id}`.
pub(crate) struct BucketedCs01Calculator;

impl MetricCalculator for BucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let as_of = context.as_of;
        // Clone the bond so no borrow of `context` outlives the reprice loop —
        // `store_bucketed_series` below needs `&mut context`.
        let bond: ConvertibleBond = context.instrument_as::<ConvertibleBond>()?.clone();

        if bond.credit_curve_id.is_some() {
            return finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericBucketedCs01.calculate(context);
        }

        let series_key = bond.id.as_str();
        let setup = cs01_setup(
            &bond,
            context.curves.as_ref(),
            super::model::selected_model(context)?,
        )?;
        // Price the prepared synthetic-curve bond once using the same model
        // as every bumped value; the context may carry a different base model.
        let pv_base = setup.pv(&setup.market, as_of)?;

        let mut series: Vec<(Cow<'static, str>, f64)> = Vec::new();
        let mut total = 0.0;
        for (i, &t) in STANDARD_BUCKETS_YEARS.iter().enumerate() {
            // $ per bp of spread at this bucket.
            let cs01 = setup.cs01(as_of, pv_base, |bump_bp| {
                key_rate_spec(i, bump_bp, &STANDARD_BUCKETS_YEARS)
            })?;
            series.push((format_bucket_label(t), cs01));
            total += cs01;
        }

        context.store_bucketed_series(
            MetricId::composite(&MetricId::BucketedCs01, &[series_key]),
            series,
        );
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::convertible::ConvertibleBond;
    use crate::{AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment};
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use time::Month;

    fn make_bond_without_credit_curve() -> ConvertibleBond {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

        let fixed_coupon = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::Act365F,
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::None,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        };

        ConvertibleBond {
            id: "TEST_CB_CS01".to_string().into(),
            notional: Money::from((1000_i64, Currency::USD)),
            issue_date: issue,
            maturity,
            quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
            discount_curve_id: "USD-OIS".into(),
            credit_curve_id: None,
            settlement_days: None,
            recovery_rate: None,
            conversion: ConversionSpec {
                ratio: Some(10.0),
                price: None,
                policy: ConversionPolicy::Voluntary,
                anti_dilution: AntiDilutionPolicy::None,
                dividend_adjustment: DividendAdjustment::None,
                dilution_events: Vec::new(),
            },
            spot_id: "AAPL".into(),
            vol_surface_id: "AAPL-VOL".into(),
            div_yield_id: Some("AAPL-DIVYIELD".into()),
            call_put: None,
            soft_call_trigger: None,
            resolved_settlement: None,
            cashflow_spec: crate::bond::CashflowSpec::Fixed(fixed_coupon),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        }
    }

    fn make_context(bond: ConvertibleBond, as_of: Date) -> MetricContext {
        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 0.90)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        // Busted-convert setup (spot=50, conversion value=500 vs face=1000):
        // the debt dominates the effect of the change in surviving stock drift.
        let market = finstack_quant_core::market_data::context::MarketContext::new()
            .insert(discount_curve)
            .expect("insert market curve")
            .insert_price("AAPL", MarketScalar::unitless(50.0).expect("valid scalar"))
            .insert_price(
                "AAPL-VOL",
                MarketScalar::unitless(0.25).expect("valid scalar"),
            )
            .insert_price(
                "AAPL-DIVYIELD",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            );

        let instrument: Arc<dyn Instrument> = Arc::new(bond);
        let base_value = instrument.value(&market, as_of).expect("base value");
        MetricContext::new(
            instrument,
            Arc::new(market),
            as_of,
            base_value,
            Arc::new(FinstackConfig::default()),
        )
    }

    #[test]
    fn bucketed_cs01_matches_each_triangular_shock() {
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = Date::from_calendar_date(2025, Month::June, 2).expect("valid date");
        let bond = make_bond_without_credit_curve();
        let mut ctx = make_context(bond.clone(), as_of);
        // Contaminate base_value to guard against reading ctx.base_value instead of the prepared baseline.
        ctx.set_base_value(Money::from((17_i64, Currency::USD)));
        // Independent NumPy jump-to-default CRR calculation, daily nodes,
        // ACT/365F coupons and zero recovery. Survival uses the exact
        // area under each triangular 1 bp bump, flat before the first knot.
        let expected = [
            ("3m", -0.041_698_881_751),
            ("6m", -0.041_067_489_844),
            ("1y", -0.079_886_142_424),
            ("2y", -0.102_423_305_824),
            ("3y", -0.140_129_433_113),
            ("5y", -0.058_238_438_745),
            ("7y", 0.0),
            ("10y", 0.0),
            ("15y", 0.0),
            ("20y", 0.0),
            ("30y", 0.0),
        ];
        let total = super::BucketedCs01Calculator
            .calculate(&mut ctx)
            .expect("bucketed CS01");
        let key = MetricId::composite(&MetricId::BucketedCs01, &[bond.id.as_str()]);
        for (label, val) in expected {
            let bucket_key = MetricId::composite(&key, &[label]);
            let actual = ctx.computed.get(&bucket_key).expect("CS01 bucket");
            assert!((actual - val).abs() < 1e-9, "{label} {actual}");
        }
        assert!((total + 0.463_443_691_701).abs() < 1e-9, "{total}");
    }

    #[test]
    fn cs01_without_credit_matches_parallel_hazard_shock() {
        let as_of = Date::from_calendar_date(2025, Month::June, 2).expect("valid date");
        let mut ctx = make_context(make_bond_without_credit_curve(), as_of);
        let parallel = super::Cs01Calculator
            .calculate(&mut ctx)
            .expect("parallel CS01");
        // Same independent lattice with 1 bp on every interval.
        assert!((parallel + 0.463_342_782_446).abs() < 1e-9, "{parallel}");
    }
}
