//! Overnight projection ownership across rate-family restoration and swap attribution.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, MarketRestoreFlags as Flags, MarketSnapshot,
    attribute_pnl, default_waterfall_order,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, OvernightProjection,
};
use finstack_quant_valuations::instruments::{Instrument, rates::irs::InterestRateSwap};
use std::sync::Arc;
use time::{Date, macros::date};

const AS_OF: Date = date!(2023 - 12 - 20);

fn market(rate: f64, linked: bool) -> MarketContext {
    let discount = DiscountCurve::flat("OIS", AS_OF, rate, DayCount::Act365F).unwrap();
    let mut ctx = MarketContext::new();
    ctx.insert_discount_with_projection(
        Arc::new(discount),
        linked.then(|| OvernightProjection {
            projection_curve_id: "PROJ".into(),
            index_id: "USD-SOFR-OIS".into(),
        }),
    )
    .unwrap();
    if !linked {
        ctx.insert_mut(ForwardCurve::flat("PROJ", AS_OF, 0.05, DayCount::Act365F).unwrap())
            .unwrap();
    }
    ctx
}

fn swap() -> Arc<dyn Instrument> {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    let mut swap = InterestRateSwap::example().unwrap();
    swap.fixed_leg.discount_curve_id = "OIS".into();
    swap.float_leg.discount_curve_id = "OIS".into();
    swap.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    swap.float_leg.index_id = "USD-SOFR-OIS".into();
    swap.float_leg.forward_curve_id = "PROJ".into();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.fixing_calendar_id = Some("sofr".into());
    Arc::new(swap)
}

#[test]
fn overnight_rate_restore_preserves_only_selected_owners() {
    let mut opening = market(0.03, true)
        .insert(ForwardCurve::flat("TERM", AS_OF, 0.05, DayCount::Act365F).unwrap())
        .unwrap()
        .with_published_fixings(AS_OF, vec!["USD-SOFR-OIS".into()])
        .unwrap();
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    opening
        .insert_fixing(
            "USD-SOFR-OIS",
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-OIS",
                vec![(AS_OF, 0.031)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
        .unwrap();
    let closing = market(0.04, true)
        .insert(ForwardCurve::flat("TERM", AS_OF, 0.06, DayCount::Act365F).unwrap())
        .unwrap();
    // The OIS and derived PROJ share discount ownership. TERM and
    // the published fixing travel with the forward family. One-year
    // factors at continuous 3%, 4%, 5%, and 6%, respectively.
    let d3 = 0.9704455335485082;
    let d4 = 0.9607894391523232;
    let f5 = 0.951229424500714;
    let f6 = 0.9417645335842487;
    for (flags, target, discount, term, published) in [
        (Flags::DISCOUNT, &opening, d3, f5, true),
        (Flags::FORWARD, &opening, d3, f5, true),
        (Flags::RATES, &opening, d3, f5, true),
        (Flags::DISCOUNT, &closing, d3, f6, false),
        (Flags::FORWARD, &closing, d4, f5, true),
        (Flags::RATES, &closing, d3, f5, true),
    ] {
        let snapshot = MarketSnapshot::extract(&opening, flags);
        assert!(!snapshot.forward_curves.contains_key("PROJ"));
        let out = MarketSnapshot::restore_market(target, &snapshot, flags).unwrap();
        assert_eq!(out.get_overnight_projections().len(), 1);
        assert_eq!(
            out.get_overnight_projection_source(&"PROJ".into())
                .unwrap()
                .as_str(),
            "OIS"
        );
        assert!(
            out.validate_projection_index(&"PROJ".into(), &"USD-SOFR-OIS".into())
                .is_ok()
        );
        assert!(
            out.validate_projection_index(&"PROJ".into(), &"WRONG".into())
                .is_err()
        );
        assert_eq!(
            out.curve_ids()
                .into_iter()
                .map(|id| id.as_str())
                .collect::<Vec<_>>(),
            ["OIS", "PROJ", "TERM"]
        );
        assert_eq!(out.get_fixing_published("USD-SOFR-OIS", AS_OF), published);
        assert_eq!(out.get_rate_fixings().is_empty(), !published);
        let series = out.get_series("FIXING:USD-SOFR-OIS");
        if published {
            assert_eq!(series.unwrap().observations(), [(AS_OF, 0.031)]);
        } else {
            assert!(series.is_err());
        }
        assert!((out.get_discount("OIS").unwrap().df(1.).unwrap() - discount).abs() < 1e-14);
        assert!((out.get_forward("PROJ").unwrap().df(1.).unwrap() - discount).abs() < 1e-14);
        assert!((out.get_forward("TERM").unwrap().df(1.).unwrap() - term).abs() < 1e-14);
    }
}

#[test]
fn overnight_ownership_transitions_require_combined_rates() {
    let linked = market(0.03, true);
    let independent = market(0.04, false);
    // Independent USNY payment dates with contractual fixed 30/360 and compounded quarterly
    // overnight ledger. USD 10m, pay 4%, flat 3% linked versus separate
    // 4% discount and 5% projection, all ACT/365F.
    for (opening, closing, expected) in [
        (&linked, &independent, 924_203.43751075),
        (&independent, &linked, -924_203.43751075),
    ] {
        let before = serde_json::to_value(closing).unwrap();
        for flags in [Flags::DISCOUNT, Flags::FORWARD] {
            let snapshot = MarketSnapshot::extract(opening, flags);
            let err = MarketSnapshot::restore_market(closing, &snapshot, flags)
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("PROJ") && err.contains("combined RATES"),
                "{err}"
            );
            assert_eq!(serde_json::to_value(closing).unwrap(), before);
        }
        let out = MarketSnapshot::restore_market(
            closing,
            &MarketSnapshot::extract(opening, Flags::RATES),
            Flags::RATES,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&out).unwrap(),
            serde_json::to_value(opening).unwrap()
        );
        let instrument = swap();
        let config = FinstackConfig::default();
        let mut request =
            AttributionRequest::new(&instrument, opening, closing, AS_OF, AS_OF, &config);
        request.full_cross_attribution = true;
        let err = attribute_pnl(&AttributionMethod::Parallel, &request)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("PROJ") && err.contains("disable full_cross_attribution"),
            "{err}"
        );
        request.full_cross_attribution = false;
        for method in [
            AttributionMethod::Parallel,
            AttributionMethod::Taylor(Default::default()),
            AttributionMethod::Waterfall(default_waterfall_order()),
        ] {
            let out = attribute_pnl(&method, &request).unwrap();
            assert!(!out.result_invalid, "{method:?}: {:?}", out.meta.notes);
            assert_eq!(
                out.meta
                    .notes
                    .iter()
                    .any(|note| note.contains("full repricing")),
                matches!(method, AttributionMethod::Taylor(_)),
                "{method:?}: {:?}",
                out.meta.notes
            );
            assert!(
                (out.rates_curves_pnl.amount() - expected).abs() < 1e-6,
                "{method:?} expected {expected}, got {}",
                out.rates_curves_pnl.amount()
            );
        }
    }
}

#[test]
fn overnight_swap_rates_reconcile_once_to_direct_repricing() {
    let instrument = swap();
    let config = FinstackConfig::default();
    let opening = market(0.035, true);
    // Same contract, USD -211,323.77196581 and -206,641.53989190.
    for (rate, expected) in [(0.035, 0.0), (0.0351, 4_682.23207391)] {
        let closing = market(rate, true);
        for (method, split) in [
            (
                AttributionMethod::Waterfall(default_waterfall_order()),
                false,
            ),
            (AttributionMethod::Parallel, false),
            (AttributionMethod::Parallel, true),
            (AttributionMethod::Taylor(Default::default()), false),
        ] {
            let mut request =
                AttributionRequest::new(&instrument, &opening, &closing, AS_OF, AS_OF, &config);
            request.full_cross_attribution = split;
            let out = attribute_pnl(&method, &request).unwrap();
            assert!(!out.result_invalid, "{method:?}: {:?}", out.meta.notes);
            let tolerance = if matches!(method, AttributionMethod::Taylor(_)) {
                assert_eq!(
                    out.sensitivity_steps
                        .iter()
                        .filter(|step| step.factor.starts_with("Rates:")
                            || step.factor.starts_with("Forward:"))
                        .map(|step| step.factor.as_str())
                        .collect::<Vec<_>>(),
                    ["Rates:OIS"]
                );
                4.69
            } else {
                1e-6
            };
            assert!(
                (out.rates_curves_pnl.amount() - expected).abs() < tolerance,
                "{method:?} split={split} expected {expected}, rates {}, notes {:?}",
                out.rates_curves_pnl.amount(),
                out.meta.notes
            );
            assert!(
                out.residual.amount().abs() < tolerance,
                "{method:?}: {:?}",
                out.residual
            );
        }
    }
}

#[test]
fn overnight_discount_restore_exchanges_aliases_and_removes_obsolete_pairs() {
    let rotating = |aliases: [&str; 2]| {
        let mut ctx = MarketContext::new();
        for (source, alias) in ["A", "B"].into_iter().zip(aliases) {
            ctx.insert_discount_with_projection(
                Arc::new(DiscountCurve::flat(source, AS_OF, 0.03, DayCount::Act365F).unwrap()),
                Some(OvernightProjection {
                    index_id: source.into(),
                    projection_curve_id: alias.into(),
                }),
            )
            .unwrap();
        }
        ctx
    };
    let opening = rotating(["X", "Y"]);
    let closing = rotating(["Y", "X"]);
    for flags in [Flags::DISCOUNT, Flags::RATES] {
        let restored = MarketSnapshot::restore_market(
            &closing,
            &MarketSnapshot::extract(&opening, flags),
            flags,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(restored).unwrap(),
            serde_json::to_value(&opening).unwrap()
        );
        let empty = MarketSnapshot::extract(&MarketContext::new(), flags);
        let removed = MarketSnapshot::restore_market(&closing, &empty, flags).unwrap();
        assert!(removed.curve_ids().is_empty());
        assert!(removed.get_overnight_projections().is_empty());
    }
}
