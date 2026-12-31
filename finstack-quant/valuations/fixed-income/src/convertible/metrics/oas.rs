//! Option-Adjusted Spread (OAS) for convertible bonds.
//!
//! The OAS is the bond's **whole spread** over the risk-free curve after its
//! conversion, call and put rights: the one constant spread at which the lattice
//! reproduces the quote. It pays for default risk as well as everything else, so
//! no hazard curve is read, and a quote has the same OAS under either pricing
//! model.
//!
//! The spread discounts the bond's cash claims only. Shares received on
//! conversion carry no issuer credit risk, so their value is discounted at the
//! risk-free rate and the stock drifts at the risk-free rate less dividends, as
//! in Tsiveriotis and Fernandes (`docs/REFERENCES.md#tsiveriotis-fernandes-1998`).
//! For flat ACT/365F hazard `h` and recovery `R`, `h * (1 - R)` is the
//! continuous cash spread under `tsiveriotis_fernandes`. A periodic OAS
//! quote need not have that numerical value.
//!
//! # Dependencies
//!
//! Requires `quoted_clean_price_pct` in `bond.instrument_pricing_overrides.market_quotes`.
//!
//! # Units
//!
//! Returned in **decimal** (e.g., 0.01 = 100bp), on the bond's
//! `quote_compounding` unless `oas_quote_compounding` is set, and ACT/365F from
//! the settlement date. The spread is added to the risk-free rate on that
//! compounding.

use crate::convertible::ConvertibleBond;
use crate::convertible::pricing::{
    ConvertibleModel, price_convertible_bond_held, settlement_date, settlement_dirty_price,
};
use crate::oas_solve::{check_held_today, solve_oas_bp};
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

pub(crate) struct OasCalculator;

impl MetricCalculator for OasCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        let as_of = context.as_of;
        let market = context.curves.as_ref();
        let Some(target_dirty) = super::quoted_dirty_target(bond, market, as_of)? else {
            return Err(Error::Validation(format!(
                "Convertible '{}': OAS is undefined on or after maturity ({})",
                bond.id, bond.maturity
            )));
        };
        let from = settlement_date(bond, as_of)?;
        let compounding = bond.oas_compounding()?;

        // Settlement value on the pricer's own lattice, so that the solved OAS
        // reprices the quote with no discretization basis in the spread.
        let dirty_at = |oas_bp: f64, exercise_today: bool| -> Result<f64> {
            let model = ConvertibleModel::FlatSpread {
                spread: oas_bp / 10_000.0,
                compounding,
                from,
            };
            let pv = price_convertible_bond_held(bond, market, as_of, model, exercise_today)?;
            settlement_dirty_price(bond, market, as_of, pv.amount(), model)
        };

        finstack_quant_models::capture::without_capture(|| {
            // A right that would be exercised today fixes the price at every
            // spread on one side of the boundary. Solve for a bond held through
            // today, then confirm that it is held.
            let oas_bp = solve_oas_bp(|oas_bp| dirty_at(oas_bp, false), target_dirty).map_err(
                |mut error| {
                    if let Error::Input(InputError::SolverConvergenceFailed { reason, .. }) =
                        &mut error
                    {
                        *reason = format!(
                            "Convertible '{}': no OAS reproduces a settlement value of \
                             {target_dirty:.2}. A quote at or below the value of the shares has \
                             none, because the OAS applies only to the bond's cash: {reason}",
                            bond.id
                        );
                    }
                    error
                },
            )?;
            check_held_today(
                &format!("Convertible '{}'", bond.id),
                oas_bp,
                target_dirty,
                dirty_at(oas_bp, false)?,
                dirty_at(oas_bp, true)?,
                "",
            )?;
            Ok(oas_bp / 10_000.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::convertible::ConvertibleBond;
    use crate::{AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use time::Month;

    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
    use finstack_quant_valuations_core::instruments::Instrument;

    fn make_bond_with_quote(notional_usd: f64, quoted_clean_pct: f64) -> ConvertibleBond {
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

        let mut overrides = InstrumentPricingOverrides::default();
        overrides.market_quotes.quoted_clean_price_pct = Some(quoted_clean_pct);

        ConvertibleBond {
            id: "TEST_CB_OAS".to_string().into(),
            notional: Money::new(notional_usd, Currency::USD).expect("valid money fixture"),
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
            instrument_pricing_overrides: overrides,
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        }
    }

    fn make_market(base_date: Date) -> finstack_quant_core::market_data::context::MarketContext {
        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (10.0, 0.90)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should succeed");

        finstack_quant_core::market_data::context::MarketContext::new()
            .insert(discount_curve)
            .expect("insert market curve")
            .insert_price("AAPL", MarketScalar::unitless(150.0).expect("valid scalar"))
            .insert_price(
                "AAPL-VOL",
                MarketScalar::unitless(0.25).expect("valid scalar"),
            )
            .insert_price(
                "AAPL-DIVYIELD",
                MarketScalar::unitless(0.02).expect("valid scalar"),
            )
    }

    /// Regression: quoted_clean_price_pct is percentage-of-par, so it must be scaled
    /// by notional/100 before adding notional-scaled accrued interest to form the
    /// dirty price target.  Before the fix the solver compared ~$1e6 model price
    /// against ~102 target (pct + accrued), couldn't bracket, and returned an
    /// error or a pinned boundary value.
    ///
    /// With a $1,000,000 notional and a 102.0% clean quote the expected target
    /// dirty is ~$1,020,000 + small accrued — well within the solver's bracket.
    /// The resulting OAS should be a finite decimal spread in (-10%, +50%).
    #[test]
    fn oas_quoted_clean_price_pct_scaled_to_notional() {
        let notional = 1_000_000.0;
        let quoted_clean_pct = 102.0; // 102% of par
        let mut bond = make_bond_with_quote(notional, quoted_clean_pct);
        bond.quote_compounding = finstack_quant_core::math::Compounding::Continuous;
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let market = make_market(as_of);
        let instrument: Arc<dyn Instrument> = Arc::new(bond);
        let base_value = instrument.value(&market, as_of).expect("base value");
        let mut ctx = MetricContext::new(
            instrument,
            Arc::new(market),
            as_of,
            base_value,
            Arc::new(FinstackConfig::default()),
        );
        let oas = super::OasCalculator.calculate(&mut ctx).expect("OAS");
        // Independent NumPy 200-step CRR rollback on the calendar-rounded grid,
        // discounted at (1 - 0.01 t) exp(-s t). Bisection against USD 1,020,000.
        // The tolerance is the production spread solver's absolute precision.
        assert!((oas - 0.034_724_142_591_53).abs() < 1e-8, "{oas}");
    }

    /// Shares worth a cent leave a two-year 8% annual bond that the issuer can
    /// call or the holder can put at par today only. Quoted at 100 and held, it
    /// yields its coupon, so its semiannual OAS is `2 * (1.08^0.5 - exp(0.025))`
    /// over the 5% continuous rate.
    #[test]
    fn a_quote_at_todays_strike_has_the_oas_of_the_bond_held() {
        use crate::bond::{CallPut, CallPutSchedule};

        let as_of = Date::from_calendar_date(2025, Month::June, 2).unwrap();
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, (-0.5_f64).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = make_market(as_of)
            .insert(curve)
            .expect("insert market curve")
            .insert_price("AAPL", MarketScalar::unitless(0.01).expect("valid scalar"));
        let solve = |calls, puts, quote| {
            let mut bond = make_bond_with_quote(1_000_000.0, quote);
            bond.issue_date = as_of;
            bond.maturity = Date::from_calendar_date(2027, Month::June, 2).unwrap();
            let crate::bond::CashflowSpec::Fixed(coupon) = &mut bond.cashflow_spec else {
                panic!("fixed coupon fixture");
            };
            coupon.rate = rust_decimal::Decimal::new(8, 2);
            coupon
                .schedule
                .update(|input| input.frequency = Tenor::annual())
                .expect("valid schedule update");
            coupon
                .schedule
                .update(|input| input.day_count = DayCount::Thirty360)
                .expect("valid schedule update");
            bond.call_put = Some(CallPutSchedule { calls, puts });
            let base_value = bond.value(&market, as_of).unwrap();
            let mut ctx = MetricContext::new(
                Arc::new(bond),
                Arc::new(market.clone()),
                as_of,
                base_value,
                Arc::new(FinstackConfig::default()),
            );
            super::OasCalculator.calculate(&mut ctx)
        };
        let par = || {
            vec![CallPut {
                start: as_of,
                end: as_of,
                price_pct_of_par: 100.0,
                make_whole: None,
            }]
        };
        for solved in [
            solve(par(), vec![], 100.0).unwrap(),
            solve(vec![], par(), 100.0).unwrap(),
        ] {
            assert!((solved - 0.027_830_728_034).abs() < 1e-8, "{solved}");
        }
        for error in [
            solve(par(), vec![], 100.25).unwrap_err(),
            solve(vec![], par(), 99.75).unwrap_err(),
        ] {
            assert!(
                error.to_string().contains("exercised today for 1000000.00"),
                "{error}"
            );
        }
    }

    #[test]
    fn oas_search_solves_negative_and_large_spreads() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, 0.95)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = make_market(as_of)
            .insert(curve)
            .expect("insert market curve");
        // Independent NumPy CRR quotes per 100. Price the contractual
        // ACT/365F coupon dates on the 200-step grid using the linear
        // discount curve with continuous shifts of -100 and +500 bp.
        for (clean, expected_spread) in [
            (127.858_217_919_265_71, -0.01),
            (97.485_631_606_407_44, 0.05),
        ] {
            let mut bond = make_bond_with_quote(1_000_000.0, clean);
            bond.quote_compounding = finstack_quant_core::math::Compounding::Continuous;
            let base_value = bond.value(&market, as_of).unwrap();
            let mut ctx = MetricContext::new(
                Arc::new(bond),
                Arc::new(market.clone()),
                as_of,
                base_value,
                Arc::new(FinstackConfig::default()),
            );
            let solved = super::OasCalculator.calculate(&mut ctx).unwrap();
            assert!((solved - expected_spread).abs() < 1e-8, "{solved}");
        }
    }
}
