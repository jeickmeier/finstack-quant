//! Bond price, yield, spread, duration, and risk metric calculations.
//!
use crate::bond::Bond;
use crate::oas_solve::{check_held_today, largest_oas_bp, solve_oas_bp};
use crate::rates_credit::CreditFactor;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

#[cfg(test)]
thread_local! {
    static OAS_SOLVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The bond without call friction and the bond without calls, when friction
/// applies. Their OAS values bound the search under friction.
fn friction_limits(bond: &Bond) -> Option<(Bond, Bond)> {
    let friction = |bond: &mut Bond| {
        bond.instrument_pricing_overrides
            .model_config
            .call_friction_cents
            .take()
    };
    let mut frictionless = bond.clone();
    if friction(&mut frictionless).unwrap_or(0.0) <= 0.0 {
        return None;
    }
    let mut uncalled = frictionless.clone();
    let mut callable = uncalled.return_floor.take().is_some();
    if let Some(rights) = &mut uncalled.call_put {
        callable |= !rights.calls.is_empty();
        rights.calls.clear();
    }
    callable.then_some((frictionless, uncalled))
}

/// Resolve the bond's OAS from any supported price-driving quote.
///
/// Returns `None` when the bond has no price-driving quote. A quoted OAS is
/// returned directly; all other quote forms first normalize to settlement
/// dirty price through the shared quote-conversion path and then solve on the
/// bond's effective option model.
pub(crate) fn oas_decimal_from_quote_overrides(
    bond: &Bond,
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<f64>> {
    let quotes = &bond.instrument_pricing_overrides.market_quotes;
    quotes.validate()?;
    match quotes.quoted_oas {
        Some(oas) => Ok(Some(oas)),
        None => spread_from_quote(bond, context, CreditFactor::Spread),
    }
}

/// Continuously compounded spread, as a decimal, at which the default model
/// (`hazard_rate` or `rates_credit`) reproduces the bond's quote.
///
/// It is what the quote pays beyond the hazard curve's default losses, so it is
/// near zero when the bond trades in line with its curve. Curve risk needs the
/// default model at the market price and holds this spread. It is not an OAS and
/// is never reported.
pub(crate) fn curve_fit_spread(
    bond: &Bond,
    context: &MetricContext,
) -> finstack_quant_core::Result<f64> {
    spread_from_quote(bond, context, CreditFactor::Default)?.ok_or_else(|| {
        finstack_quant_core::Error::Internal("bond risk found no quote to fit its spread to".into())
    })
}

/// Value today at a quoted OAS, with a right that could be exercised today
/// withheld, so that it depends on the spread even when that right is used.
fn value_held_at_oas(
    bond: &Bond,
    context: &MetricContext,
    model: finstack_quant_valuations_core::pricer::ModelKey,
    standard_dispatch: bool,
    oas: f64,
) -> finstack_quant_core::Result<f64> {
    use crate::bond::pricing::tree::{TreePricer, bond_tree_settings};
    let market = context.curves.as_ref();
    finstack_quant_models::capture::without_capture(|| {
        if standard_dispatch
            && model == finstack_quant_valuations_core::pricer::ModelKey::RatesCredit
        {
            bond.validate_model_contract(model, market)?;
            let mut prepared = TreePricer::rates_credit(
                bond_tree_settings(bond),
                CreditFactor::Spread,
            )
            .prepare(bond, market, context.as_of)?;
            prepared.set_exercise_today(false);
            return Ok(prepared.price(oas * 10_000.0)?.amount);
        }
        crate::bond::metrics::reprice_selected(context, bond, model, market, context.as_of)
    })
}

/// Solve the spread that reproduces the bond's quote.
///
/// `factor` says what the spread is under a model that reads a hazard curve: the
/// whole OAS, or a spread on top of default losses. A quoted OAS values the bond
/// on the valuation date, so its default-model spread is solved there. Every
/// other quote is for settlement. `None` without a quote.
fn spread_from_quote(
    bond: &Bond,
    context: &MetricContext,
    factor: CreditFactor,
) -> finstack_quant_core::Result<Option<f64>> {
    let quotes = &bond.instrument_pricing_overrides.market_quotes;
    quotes.validate()?;
    let model = crate::bond::metrics::active_model(context, bond);
    let pricing_dispatch = context.clone_pricer_dispatch();
    // The fixed-income family's tree models calibrate once and reprice the
    // prepared lattice per root trial. A custom registry stays authoritative
    // and is repriced through its own dispatch.
    let standard_dispatch = match &pricing_dispatch {
        finstack_quant_valuations_core::pricer::PricingDispatch::FamilyDefault => true,
        finstack_quant_valuations_core::pricer::PricingDispatch::RegistryDefault { registry }
        | finstack_quant_valuations_core::pricer::PricingDispatch::Registered {
            registry, ..
        } => registry.has_canonical_kernel(
            finstack_quant_valuations_core::pricer::InstrumentType::Bond,
            model,
        ),
    };
    let quoted_oas = quotes
        .quoted_oas
        .filter(|_| factor == CreditFactor::Default);
    // Solve OAS / curve-fit spread at the original valuation date `as_of` on
    // the valuation-origin buyer-claim identity `J(s) - F*Q = 0` whenever the
    // curve covers `as_of` (VALUATIONS-BONDS-02 §5 & -12 §7), retaining
    // settlement-origin OAS ONLY when a vendor curve starts at
    // `base_date > as_of` (Owner Decision #29 Part 3).
    let (target_at_origin, origin_date, buyer_quote_date, market_owned) =
        if let Some(oas) = quoted_oas {
            (
                value_held_at_oas(bond, context, model, standard_dispatch, oas)?,
                context.as_of,
                context.as_of,
                None,
            )
        } else {
            let Some(dirty) =
                crate::bond::pricing::quote_conversions::settlement_dirty_from_quote_overrides(
                    bond,
                    context.curves.as_ref(),
                    context.as_of,
                    model,
                    Some(&pricing_dispatch),
                )?
            else {
                return Ok(None);
            };
            let quote_context = crate::bond::pricing::settlement::QuoteDateContext::new(
                bond,
                context.curves.as_ref(),
                context.as_of,
            )?;
            let vendor_settle_origin = quote_context.quote_date > context.as_of
                && crate::bond::pricing::settlement::QuoteDateContext::curve_starts_after_as_of(
                    bond,
                    model,
                    context.curves.as_ref(),
                    context.as_of,
                );
            if vendor_settle_origin {
                let mkt = quote_context.vendor_settlement_origin_market(
                    bond,
                    context.curves.as_ref(),
                    context.as_of,
                )?;
                (
                    dirty,
                    quote_context.quote_date,
                    quote_context.quote_date,
                    Some(mkt),
                )
            } else {
                let f_df = crate::bond::pricing::settlement::financing_df(
                    bond,
                    context.curves.as_ref(),
                    context.as_of,
                    quote_context.quote_date,
                )?;
                (f_df * dirty, context.as_of, quote_context.quote_date, None)
            }
        };
    let as_of = origin_date;
    let target_at_as_of = target_at_origin;
    let market_at_as_of = market_owned.as_ref().unwrap_or(context.curves.as_ref());
    let config = crate::bond::pricing::tree::bond_tree_settings(bond);
    let mut trial_template = bond.clone();
    crate::bond::pricing::quote_conversions::clear_price_driving_overrides(&mut trial_template);
    // A precision target belongs to the final estimate. Enforcing it on every
    // noisy root trial can reject a valid OAS before the solver reaches it.
    let final_ci_target = trial_template
        .instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width
        .take();
    let (prepared_tree, prepared_hazard) = if standard_dispatch
        && trial_template
            .scenario_pricing_overrides
            .scenario_spread_shock_bp
            .is_none()
    {
        use crate::bond::pricing::hazard::PreparedHazardBond;
        use crate::bond::pricing::tree::{TreePricer, bond_tree_config};
        use finstack_quant_valuations_core::pricer::ModelKey;
        match model {
            ModelKey::Tree | ModelKey::RatesCredit => {
                trial_template.validate_model_contract(model, market_at_as_of)?;
                let pricer = if model == ModelKey::Tree {
                    TreePricer::with_config(bond_tree_config(bond, market_at_as_of)?)
                } else {
                    TreePricer::rates_credit(config, factor)
                };
                let prepare = |bond: &Bond| {
                    pricer.prepare_buyer_claim(bond, market_at_as_of, as_of, buyer_quote_date)
                };
                let limits = friction_limits(&trial_template)
                    .map(|(frictionless, uncalled)| {
                        Ok::<_, finstack_quant_core::Error>((
                            prepare(&frictionless)?,
                            prepare(&uncalled)?,
                        ))
                    })
                    .transpose()?;
                (Some((prepare(&trial_template)?, limits)), None)
            }
            ModelKey::HazardRate if factor == CreditFactor::Default => {
                trial_template.validate_model_contract(model, market_at_as_of)?;
                trial_template
                    .instrument_pricing_overrides
                    .market_quotes
                    .validate()?;
                let prepared = PreparedHazardBond::prepare_buyer_claim(
                    &trial_template,
                    market_at_as_of,
                    as_of,
                    buyer_quote_date,
                )?;
                (None, Some(prepared))
            }
            _ => (None, None),
        }
    } else {
        (None, None)
    };

    let set_spread = |trial: &mut Bond, spread: f64| match factor {
        CreditFactor::Spread => {
            trial.instrument_pricing_overrides.market_quotes.quoted_oas = Some(spread);
        }
        CreditFactor::Default => trial.curve_fit_spread = Some(spread),
    };

    #[cfg(test)]
    OAS_SOLVES.with(|calls| calls.set(calls.get() + 1));
    let oas_bp = finstack_quant_models::capture::without_capture(|| {
        if let Some((mut prepared, limits)) = prepared_tree {
            let instrument = format!("Bond '{}'", bond.id);
            // Whether a right is used today at a quoted OAS is already known.
            let exercise_today = prepared.has_exercise_today() && quoted_oas.is_none();
            prepared.set_exercise_today(false);
            let held_today = |oas| Ok(prepared.price(oas)?.amount);
            let oas_bp = if let Some((mut frictionless, uncalled)) = limits {
                frictionless.set_exercise_today(false);
                let limits_bp = (
                    solve_oas_bp(|oas| Ok(frictionless.price(oas)?.amount), target_at_as_of)?,
                    solve_oas_bp(|oas| Ok(uncalled.price(oas)?.amount), target_at_as_of)?,
                );
                let days = (bond.maturity - as_of).whole_days();
                largest_oas_bp(
                    &instrument,
                    held_today,
                    target_at_as_of,
                    limits_bp,
                    days as f64 / 365.0,
                )?
            } else {
                solve_oas_bp(held_today, target_at_as_of)?
            };
            if exercise_today {
                let held_today = held_today(oas_bp)?;
                prepared.set_exercise_today(true);
                let repriced = prepared.price(oas_bp)?.amount;
                let callable = bond
                    .call_put
                    .as_ref()
                    .is_some_and(|rights| !rights.calls.is_empty());
                check_held_today(
                    &instrument,
                    oas_bp,
                    target_at_as_of,
                    held_today,
                    repriced,
                    if callable {
                        "An issuer who does not call at this price needs call_friction_cents"
                    } else {
                        ""
                    },
                )?;
            }
            return Ok(oas_bp);
        }
        solve_oas_bp(
            |oas_bp| {
                if let Some(prepared) = prepared_hazard.as_ref() {
                    return prepared.price_with_spread(market_at_as_of, oas_bp / 10_000.0);
                }
                if standard_dispatch
                    && matches!(
                        model,
                        finstack_quant_valuations_core::pricer::ModelKey::Discounting
                            | finstack_quant_valuations_core::pricer::ModelKey::HazardRate
                    )
                    && factor == CreditFactor::Spread
                    && trial_template
                        .scenario_pricing_overrides
                        .scenario_spread_shock_bp
                        .is_none()
                {
                    return crate::bond::pricing::discount::price_buyer_claim_with_oas(
                        &trial_template,
                        market_at_as_of,
                        as_of,
                        buyer_quote_date,
                        oas_bp / 10_000.0,
                    );
                }
                if buyer_quote_date > as_of
                    && !crate::bond::pricing::settlement::tree_claims_identical_across_settlement(
                        &trial_template,
                        market_at_as_of,
                        as_of,
                        buyer_quote_date,
                    )?
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond '{}' OAS solve requires a model-owned valuation-origin buyer-claim bridge \
                         for custom/model '{}' when settlement_date ({buyer_quote_date}) > as_of ({as_of})",
                        bond.id.as_str(),
                        model.as_str()
                    )));
                }
                let mut trial = trial_template.clone();
                set_spread(&mut trial, oas_bp / 10_000.0);
                crate::bond::metrics::reprice_selected(
                    context,
                    &trial,
                    model,
                    market_at_as_of,
                    as_of,
                )
            },
            target_at_as_of,
        )
    })?;
    let oas_decimal = oas_bp / 10_000.0;

    if let Some(target) = final_ci_target {
        let mut final_trial = trial_template;
        final_trial
            .instrument_pricing_overrides
            .model_config
            .mc_target_ci_half_width = Some(target);
        set_spread(&mut final_trial, oas_decimal);
        crate::bond::metrics::reprice_selected(
            context,
            &final_trial,
            model,
            market_at_as_of,
            as_of,
        )?;
    }

    Ok(Some(oas_decimal))
}

/// Calculates Option-Adjusted Spread for bonds with embedded options.
///
/// The OAS is the bond's **whole spread** over the risk-free curve after removing
/// its embedded rights, the market-standard figure: one constant spread (in
/// **decimal units**, e.g. `0.01 = 100bp`) at which the promised cash is worth
/// the market price. It pays for default risk as well as everything else, so the
/// level of a hazard curve does not enter it under any model.
///
/// Uses the model selected by the metric context. `discounting` and
/// `hazard_rate` discount the promised cash of a non-callable bond. `tree` moves
/// the short rate and values call, put, and return-floor rights. `rates_credit`
/// also moves the bond's spread, by `(1 - recovery) * hazard_sigma` a year.
///
/// OAS accounts for embedded exercise rights through model-consistent rollback.
/// Rights exercisable at settlement are withheld while solving, because they
/// make the price flat at the strike. A quote at which one would be exercised
/// at once is an error. With call friction the price also jumps, and the result
/// is the largest OAS found that reproduces the quote to 5 cents per 100.
///
/// # Dependencies
///
/// Uses `quoted_oas` directly when supplied. Otherwise, any supported
/// price-driving bond quote is normalized to settlement clean price through
/// the shared quote-conversion path before solving OAS.
pub(crate) struct OasCalculator;

impl MetricCalculator for OasCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        if let Some(oas) = crate::bond::metrics::risk_view::cached_oas(context) {
            return Ok(oas);
        }
        let bond: &Bond = context.instrument_as()?;
        oas_decimal_from_quote_overrides(bond, context)?.ok_or_else(|| {
            finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                id: "bond.instrument_pricing_overrides.market_quotes price driver".to_string(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::pricing::quote_conversions::price_from_oas;
    use crate::bond::{ProtectionWindow, ReturnFloorSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Rate;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::pricer::{ModelKey, PricerRegistry, PricingDispatch};
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn deterministic_floor_only_clean_quote_oas_reproduces_price() {
        let as_of = date!(2025 - 03 - 20);
        let mut bond = {
    let __issue = date!(2024 - 01 - 15);
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.06).expect("valid rate fixture");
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
            .id("FLOOR-OAS-ROUNDTRIP".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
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
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond should build");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        });
        bond.call_put = Some(crate::bond::CallPutSchedule {
            calls: vec![crate::bond::CallPut {
                start: date!(2027 - 01 - 15),
                end: date!(2027 - 01 - 16),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        bond.return_floor = Some(
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .window(ProtectionWindow::Between {
                start: date!(2027 - 01 - 15),
                end: date!(2027 - 01 - 16),
            }),
        );
        bond = bond.with_settled_history(crate::bond::SettledCashHistory {
            through_date: as_of,
            flows: vec![
                crate::bond::SettledCashflow {
                    date: date!(2024 - 07 - 15),
                    amount: Money::new(30.0, Currency::USD).expect("m"),
                },
                crate::bond::SettledCashflow {
                    date: date!(2025 - 01 - 15),
                    amount: Money::new(30.0, Currency::USD).expect("m"),
                },
            ],
        });
        bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03)
            .with_tree_steps(16);
        bond.instrument_pricing_overrides.model_config.tree_model =
            Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 0.82), (10.0, 0.65)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve should build"),
            )
            .expect("insert market curve");
        let expected_oas = 0.0025;
        let quotes = crate::bond::pricing::quote_conversions::compute_quotes(
            &bond,
            &market,
            as_of,
            crate::BondQuoteInput::Oas(expected_oas),
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(ModelKey::Tree),
        )
        .unwrap();
        let target_dirty = quotes.dirty_price_currency;
        let target_clean_pct = quotes.clean_price_pct;
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(target_clean_pct);

        let context = MetricContext::new(
            Arc::new(bond.clone()),
            Arc::new(market.clone()),
            as_of,
            Money::new(target_dirty, Currency::USD).expect("valid money fixture"),
            MetricContext::default_config(),
        );
        let solved = oas_decimal_from_quote_overrides(&bond, &context)
            .expect("OAS solve")
            .expect("price-driving quote");
        let reproduced =
            price_from_oas(&bond, &market, as_of, ModelKey::Tree, solved).expect("repriced floor");
        assert!(
            (solved - expected_oas).abs() < 1.0e-7,
            "floor-only OAS must recover the generating spread: solved={solved}, expected={expected_oas}"
        );
        assert!(
            (reproduced - target_dirty).abs() < 1.0e-7,
            "floor-only OAS must reproduce quoted dirty value: reproduced={reproduced}, target={target_dirty}"
        );
    }

    #[test]
    fn floating_oas_uses_trade_date_fixings_and_settlement_discounting()
    -> finstack_quant_core::Result<()> {
        use crate::bond::pricing::quote_conversions::settlement_dirty_from_quote_overrides;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        use finstack_quant_core::market_data::term_structures::ForwardCurve;

        let trade = date!(2024 - 07 - 15);
        let settlement = date!(2024 - 07 - 17);
        let index = "USD-SOFR-3M";
        let mut bond = Bond::example_floating()?;
        bond.issue_date = settlement;
        let oas = 0.012;
        let forward = ForwardCurve::flat(index, trade, 0.03, DayCount::Act360)?;
        // 92 ACT/360 days at 3% continuous, expressed as a simple deposit rate.
        let projected = 0.030115294453040734;
        let market = MarketContext::new()
            .insert(DiscountCurve::flat(
                "USD-OIS",
                trade,
                0.04,
                DayCount::Act365F,
            )?)?
            .insert(forward)?
            .insert_series(ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )?);
        let with_quote = |rate| -> finstack_quant_core::Result<MarketContext> {
            Ok(market.clone().insert_series(ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(trade, rate)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )?))
        };
        let model = ModelKey::Discounting;
        // Under VALUATIONS-BONDS-02 §4 & -12 §7, valuation-origin OAS solves
        // `J(s) - F * Q = 0` at `as_of` (trade), so settlement dirty is
        // `J(s) / F = price_from_oas(..., trade, ...) / DF(trade, settlement)`.
        use finstack_quant_core::market_data::traits::Discounting as _;
        let settle_df = market
            .get_discount("USD-OIS")?
            .df_between_dates(trade, settlement)?;
        let projected_price = price_from_oas(&bond, &market, trade, model, oas)? / settle_df;
        let preloaded = with_quote(0.075)?;
        // Theta crosses the July 15 release on its one-day frozen roll.
        let theta = |snapshot: &MarketContext| -> finstack_quant_core::Result<f64> {
            let values = bond.price_with_metrics(
                snapshot,
                trade,
                &[finstack_quant_valuations_core::metrics::MetricId::Theta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )?;
            Ok(values.get_measures()["theta"])
        };
        let projected_theta = theta(&market)?;
        assert!(projected_theta.abs() > 1e-8);
        assert!((theta(&preloaded)? - projected_theta).abs() < 1e-8);
        let published = preloaded
            .clone()
            .with_published_fixings(trade, vec![index.into()])?;
        let observed_price = price_from_oas(&bond, &published, trade, model, oas)? / settle_df;
        assert!(observed_price > projected_price);
        let _ = projected;

        for (snapshot, expected_dirty) in [
            (&market, projected_price),
            (&preloaded, projected_price),
            (&published, observed_price),
        ] {
            bond.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_quoted_oas(oas);
            let dirty = settlement_dirty_from_quote_overrides(&bond, snapshot, trade, model, None)?
                .expect("quoted OAS produces a settlement price");
            assert!((dirty - expected_dirty).abs() < 1e-6);
            bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
                .with_quoted_dirty_price_currency(expected_dirty);
            let context = MetricContext::new(
                Arc::new(bond.clone()),
                Arc::new(snapshot.clone()),
                trade,
                Money::new(expected_dirty, Currency::USD)?,
                MetricContext::default_config(),
            );
            let solved = oas_decimal_from_quote_overrides(&bond, &context)?
                .expect("quoted dirty price produces OAS");
            assert!((solved - oas).abs() < 1e-9);
        }
        bond.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_quoted_oas(oas);
        let missing = market
            .clone()
            .with_published_fixings(trade, vec![index.into()])?;
        for (snapshot, as_of) in [(&missing, trade), (&market, date!(2024 - 07 - 16))] {
            let error = settlement_dirty_from_quote_overrides(&bond, snapshot, as_of, model, None)
                .expect_err("published July 15 fixing is required");
            assert!(error.to_string().contains("2024-07-15"), "{error}");
        }
        Ok(())
    }

    #[test]
    fn quoted_risk_metrics_share_one_spread_solve_in_any_order() {
        use finstack_quant_core::dates::{DayCount, StubKind};
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date!(2025 - 01 - 15);
        let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id("PIN".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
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
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .unwrap();
        bond.credit_curve_id = Some("ACME".into());
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        });
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
            .unwrap()
            .insert(HazardCurve::flat("ACME", as_of, 0.02, 0.4, DayCount::Act365F).unwrap())
            .unwrap();
        for quote in [
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0),
            InstrumentPricingOverrides::default().with_quoted_dirty_price_currency(980.0),
            InstrumentPricingOverrides::default().with_quoted_oas(0.001),
        ] {
            bond.instrument_pricing_overrides = quote;
            let quoted_oas = bond.instrument_pricing_overrides.market_quotes.quoted_oas;
            let mut prior = None;
            for menu in [
                vec![MetricId::Dv01, MetricId::BucketedDv01],
                vec![MetricId::BucketedDv01, MetricId::Dv01, MetricId::Oas],
                vec![MetricId::Oas, MetricId::BucketedDv01, MetricId::Dv01],
            ] {
                OAS_SOLVES.with(|calls| calls.set(0));
                let result = bond
                    .price_with_metrics(&market, as_of, &menu, Default::default())
                    .expect("quoted hazard-rate risk");
                // Curve risk shares one solve on the default model. An OAS is
                // another spread, solved only when it is not the quote itself.
                let expected =
                    1 + usize::from(quoted_oas.is_none() && menu.contains(&MetricId::Oas));
                assert_eq!(OAS_SOLVES.with(std::cell::Cell::get), expected, "{menu:?}");
                let risks =
                    [MetricId::Dv01, MetricId::BucketedDv01].map(|id| result.get_measures()[&id]);
                assert!(
                    risks
                        .iter()
                        .all(|value| value.is_finite() && value.abs() > 1e-6)
                );
                assert_eq!(
                    result.get_measures().contains_key(&MetricId::Oas),
                    menu.contains(&MetricId::Oas)
                );
                if let Some(previous) = prior {
                    assert_eq!(risks, previous);
                }
                prior = Some(risks);
            }
        }
    }

    #[test]
    fn oas_trials_preserve_selected_custom_registry_model() {
        let as_of = date!(2025 - 01 - 15);
        let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).expect("valid rate fixture");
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
            .id("OAS-DISPATCH".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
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
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("valid bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        });
        bond.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0);
        assert_eq!(bond.default_pricing_model(), ModelKey::Discounting);

        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat(
                    "USD-OIS",
                    as_of,
                    0.04,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("valid discount curve"),
            )
            .expect("insert market curve");
        bond.credit_curve_id = Some("ACME-HZD".into());
        let market = market
            .insert(
                finstack_quant_core::market_data::term_structures::HazardCurve::flat(
                    "ACME-HZD",
                    as_of,
                    0.02,
                    0.0,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .unwrap(),
            )
            .unwrap();
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut registry = PricerRegistry::new();
        registry
            .register(
                crate::bond::pricing::BondPricer::new(ModelKey::HazardRate)
                    .record_dates(Arc::clone(&calls)),
            )
            .unwrap();
        let mut context = MetricContext::new(
            Arc::new(bond.clone()),
            Arc::new(market),
            as_of,
            Money::from((980_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        context.set_pricer_dispatch(PricingDispatch::registered(
            ModelKey::HazardRate,
            Arc::new(registry),
        ));

        let solved = oas_decimal_from_quote_overrides(&bond, &context)
            .expect("custom-model OAS solve")
            .expect("price-driving quote");
        // Independent ACT/365F PV solve for the ten USNY semiannual
        // coupons and USD 1,000 principal at a 4% flat rate plus the
        // semiannual spread, to USD 980. The 2% hazard is part of that spread.
        assert!(
            (solved - 0.004079561022555241).abs() < 1e-10,
            "solved={solved}"
        );
        assert!(
            calls.lock().unwrap().len() >= 2,
            "every objective evaluation must use the selected registry pricer"
        );
    }
}
