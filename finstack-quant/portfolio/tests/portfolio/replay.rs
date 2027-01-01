//! Replay tests for portfolio.

mod replay_tests {
    use finstack_quant_attribution::AttributionMethod;
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;

    use finstack_quant_portfolio::Portfolio;
    use finstack_quant_portfolio::position::{Position, PositionUnit};
    use finstack_quant_portfolio::replay::{
        ReplayConfig, ReplayErrorPolicy, ReplayMode, ReplayTimeline,
    };
    use finstack_quant_portfolio::types::Entity;
    use finstack_quant_portfolio::{
        valuation::PortfolioValuationOptions, valuation::RequestedMetrics,
    };
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    use finstack_quant_valuations::metrics::MetricId;

    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use time::macros::date;

    fn empty_market() -> MarketContext {
        MarketContext::new()
    }

    #[test]
    fn timeline_rejects_empty() {
        let result = ReplayTimeline::new(vec![]);
        assert!(result.is_err());
    }

    #[test]
    fn timeline_accepts_single_snapshot() {
        let result = ReplayTimeline::new(vec![(date!(2024 - 01 - 01), empty_market())]);
        assert!(result.is_ok());
        let tl = result.unwrap();
        assert_eq!(tl.len(), 1);
        assert!(!tl.is_empty());
    }

    #[test]
    fn timeline_accepts_sorted_dates() {
        let result = ReplayTimeline::new(vec![
            (date!(2024 - 01 - 01), empty_market()),
            (date!(2024 - 01 - 02), empty_market()),
            (date!(2024 - 01 - 03), empty_market()),
        ]);
        assert!(result.is_ok());
        let tl = result.unwrap();
        assert_eq!(tl.len(), 3);
    }

    #[test]
    fn timeline_rejects_unsorted_dates() {
        let result = ReplayTimeline::new(vec![
            (date!(2024 - 01 - 02), empty_market()),
            (date!(2024 - 01 - 01), empty_market()),
        ]);
        assert!(result.is_err());
    }

    #[test]
    fn timeline_rejects_duplicate_dates() {
        let result = ReplayTimeline::new(vec![
            (date!(2024 - 01 - 01), empty_market()),
            (date!(2024 - 01 - 01), empty_market()),
        ]);
        assert!(result.is_err());
    }

    fn build_test_portfolio() -> Portfolio {
        let as_of = date!(2024 - 01 - 01);
        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .start_date(as_of)
            .maturity(date!(2024 - 02 - 01))
            .day_count(DayCount::Act360)
            .fixed_rate_opt(Some(rust_decimal::Decimal::try_from(0.045).unwrap()))
            .discount_curve_id("USD".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();

        let position = Position::new(
            "POS_001",
            "ENTITY_A",
            "DEP_1M",
            Arc::new(deposit),
            1.0,
            PositionUnit::Units,
        )
        .unwrap();

        Portfolio::builder("TEST")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENTITY_A"))
            .position(position)
            .build()
            .unwrap()
    }

    fn market_at_rate(as_of: Date, rate: f64) -> MarketContext {
        let curve = DiscountCurve::flat("USD", as_of, rate, DayCount::Act365F).unwrap();
        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
    }

    #[test]
    fn replay_pv_only_produces_steps_for_each_date() {
        let portfolio = build_test_portfolio();
        let timeline = ReplayTimeline::new(vec![
            (
                date!(2024 - 01 - 01),
                market_at_rate(date!(2024 - 01 - 01), 0.0),
            ),
            (
                date!(2024 - 01 - 02),
                market_at_rate(date!(2024 - 01 - 02), 0.005),
            ),
            (
                date!(2024 - 01 - 03),
                market_at_rate(date!(2024 - 01 - 03), 0.01),
            ),
        ])
        .unwrap();

        let config = ReplayConfig {
            mode: ReplayMode::PvOnly,
            attribution_method: Default::default(),
            valuation_options: Default::default(),
            on_error: Default::default(),
        };

        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &timeline,
            &config,
            &FinstackConfig::default(),
        )
        .unwrap();

        assert_eq!(result.steps.len(), 3);

        // Step 0 has no P&L
        assert!(result.steps[0].daily_mtm_pnl.is_none());
        assert!(result.steps[0].cumulative_mtm_pnl.is_none());
        assert!(result.steps[0].attribution.is_none());

        // All steps in PvOnly have no P&L fields
        for step in &result.steps {
            assert!(step.daily_mtm_pnl.is_none());
            assert!(step.cumulative_mtm_pnl.is_none());
            assert!(step.attribution.is_none());
        }

        // Dates match timeline
        assert_eq!(result.steps[0].date, date!(2024 - 01 - 01));
        assert_eq!(result.steps[1].date, date!(2024 - 01 - 02));
        assert_eq!(result.steps[2].date, date!(2024 - 01 - 03));
        assert_eq!(
            result.steps[1].valuation.as_of,
            date!(2024 - 01 - 02),
            "M-14: replay must value each snapshot at its snapshot date"
        );
        assert_eq!(
            result.steps[2].valuation.as_of,
            date!(2024 - 01 - 03),
            "M-14: replay must value each snapshot at its snapshot date"
        );

        // Summary
        assert_eq!(result.summary.num_steps, 3);
        assert_eq!(result.summary.start_date, date!(2024 - 01 - 01));
        assert_eq!(result.summary.end_date, date!(2024 - 01 - 03));
    }

    #[test]
    fn replay_pv_and_pnl_computes_daily_and_cumulative() {
        let portfolio = build_test_portfolio();
        let timeline = ReplayTimeline::new(vec![
            (
                date!(2024 - 01 - 01),
                market_at_rate(date!(2024 - 01 - 01), 0.0),
            ),
            (
                date!(2024 - 01 - 02),
                market_at_rate(date!(2024 - 01 - 02), 0.005),
            ),
            (
                date!(2024 - 01 - 03),
                market_at_rate(date!(2024 - 01 - 03), 0.01),
            ),
        ])
        .unwrap();

        let config = ReplayConfig {
            mode: ReplayMode::PvAndPnl,
            attribution_method: Default::default(),
            valuation_options: Default::default(),
            on_error: Default::default(),
        };

        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &timeline,
            &config,
            &FinstackConfig::default(),
        )
        .unwrap();

        // Step 0: no P&L
        assert!(result.steps[0].daily_mtm_pnl.is_none());
        assert!(result.steps[0].cumulative_mtm_pnl.is_none());

        // USD 1,003,875 at maturity. Continuous ACT/365F discounting for
        // 31, 30 and 29 remaining days. Microdollar precision for differences.
        assert!((result.steps[0].valuation.total_base_currency.amount() - 1003875.0).abs() < 1e-6);
        for (index, pv, daily, cumulative) in [
            (1, 1003462.5333893552, -412.466610644839, -412.466610644839),
            (2, 1003077.7174555548, -384.81593380037, -797.282544445213),
        ] {
            let step = &result.steps[index];
            assert!((step.valuation.total_base_currency.amount() - pv).abs() < 1e-6);
            assert!((step.daily_mtm_pnl.unwrap().amount() - daily).abs() < 1e-6);
            assert!((step.cumulative_mtm_pnl.unwrap().amount() - cumulative).abs() < 1e-6);
            assert!(step.attribution.is_none());
        }
        assert!((result.summary.total_mtm_pnl.amount() + 797.282544445213).abs() < 1e-6);
    }

    #[test]
    fn replay_full_attribution_produces_attribution_at_each_step() {
        let portfolio = build_test_portfolio();
        let timeline = ReplayTimeline::new(vec![
            (
                date!(2024 - 01 - 01),
                market_at_rate(date!(2024 - 01 - 01), 0.045),
            ),
            (
                date!(2024 - 01 - 02),
                market_at_rate(date!(2024 - 01 - 02), 0.046),
            ),
        ])
        .unwrap();

        let config = ReplayConfig {
            mode: ReplayMode::FullAttribution,
            attribution_method: AttributionMethod::Parallel,
            valuation_options: Default::default(),
            on_error: Default::default(),
        };

        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &timeline,
            &config,
            &FinstackConfig::default(),
        )
        .unwrap();

        // Step 0: no attribution
        assert!(result.steps[0].attribution.is_none());

        // Step 1: has attribution with factor breakdown
        let attr = result.steps[1]
            .attribution
            .as_ref()
            .expect("step 1 should have attribution");
        // Overnight carry at 4.5%, then 10 bp on the 30 remaining days.
        assert_eq!(attr.by_position.len(), 1);
        assert!(
            (result.steps[0].valuation.total_base_currency.amount() - 1000045.5947576794).abs()
                < 1e-6
        );
        assert!(
            (result.steps[1].valuation.total_base_currency.amount() - 1000086.6933663337).abs()
                < 1e-6
        );
        assert!(
            (attr.carry.amount() - 123.3008930882).abs() < 1e-6,
            "{attr:?}"
        );
        assert!((attr.rates_curves_pnl.amount() + 82.202284434).abs() < 1e-6);
        assert!((result.steps[1].daily_mtm_pnl.unwrap().amount() - 41.0986086543).abs() < 1e-6);
        assert!(
            (result.steps[1].cumulative_mtm_pnl.unwrap().amount() - 41.0986086543).abs() < 1e-6
        );
    }

    #[test]
    fn replay_labels_mtm_separately_from_cash_inclusive_attribution() {
        let before = date!(2024 - 06 - 20);
        let after = date!(2024 - 07 - 05);
        let bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2026 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).unwrap();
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("COUPON".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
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
        let portfolio = Portfolio::builder("COUPON_REPLAY")
            .base_currency(Currency::USD)
            .as_of(before)
            .entity(Entity::new("ENTITY_A"))
            .position(
                Position::new(
                    "COUPON",
                    "ENTITY_A",
                    "COUPON",
                    Arc::new(bond),
                    1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            )
            .build()
            .unwrap();
        let timeline = ReplayTimeline::new(vec![
            (before, market_at_rate(before, 0.045)),
            (after, market_at_rate(after, 0.045)),
        ])
        .unwrap();
        let config = ReplayConfig {
            mode: ReplayMode::FullAttribution,
            attribution_method: AttributionMethod::Parallel,
            valuation_options: PortfolioValuationOptions {
                metrics: RequestedMetrics::Only(vec![]),
                ..Default::default()
            },
            on_error: ReplayErrorPolicy::Strict,
        };
        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &timeline,
            &config,
            &FinstackConfig::default(),
        )
        .unwrap();
        let step = &result.steps[1];
        let mtm = step.daily_mtm_pnl.unwrap().amount();
        let economic = step.attribution.as_ref().unwrap().total_pnl.amount();
        // USNY adjusted 30/360 schedule. At 4.5% ACT/365F the marks are
        // USD 1,029,739.397433 and 1,006,633.140133. July 1 pays USD 25,000.
        assert!((mtm + 23106.257300371).abs() < 1e-6, "{mtm}");
        assert!((economic - 1893.742699629).abs() < 1e-6);
        let json = serde_json::to_value(&result).unwrap();
        assert!(json["steps"][1].get("daily_pnl").is_none());
        assert!(json["summary"].get("total_mtm_pnl").is_some());
    }

    #[test]
    fn replay_metrics_attribution_preserves_only_valuation_metrics() {
        let portfolio = build_test_portfolio();
        let timeline = ReplayTimeline::new(vec![
            (
                date!(2024 - 01 - 01),
                market_at_rate(date!(2024 - 01 - 01), 0.045),
            ),
            (
                date!(2024 - 01 - 02),
                market_at_rate(date!(2024 - 01 - 02), 0.046),
            ),
        ])
        .unwrap();
        let config = ReplayConfig {
            mode: ReplayMode::FullAttribution,
            attribution_method: AttributionMethod::MetricsBased,
            valuation_options: PortfolioValuationOptions {
                strict_risk: false,
                metrics: RequestedMetrics::Only(Vec::new()),
            },
            on_error: Default::default(),
        };

        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &timeline,
            &config,
            &FinstackConfig::default(),
        )
        .unwrap();

        assert!(result.steps[1].attribution.is_some());
        for step in &result.steps {
            let valuation = step.valuation.position_values["POS_001"]
                .valuation_result
                .as_ref()
                .expect("phase-A valuation should contain a valuation result");
            assert!(
                valuation.get_measures().is_empty(),
                "the replay valuation must retain the caller's exact Only metrics"
            );
        }
    }

    #[test]
    fn replay_summary_tracks_max_drawdown() {
        let portfolio = build_test_portfolio();
        // Rates: 0bp -> 200bp (value drops) -> 100bp (partial recovery)
        let timeline = ReplayTimeline::new(vec![
            (
                date!(2024 - 01 - 01),
                market_at_rate(date!(2024 - 01 - 01), 0.0),
            ),
            (
                date!(2024 - 01 - 02),
                market_at_rate(date!(2024 - 01 - 02), 0.02),
            ),
            (
                date!(2024 - 01 - 03),
                market_at_rate(date!(2024 - 01 - 03), 0.01),
            ),
        ])
        .unwrap();

        let config = ReplayConfig {
            mode: ReplayMode::PvAndPnl,
            attribution_method: Default::default(),
            valuation_options: Default::default(),
            on_error: Default::default(),
        };

        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &timeline,
            &config,
            &FinstackConfig::default(),
        )
        .unwrap();

        // Max drawdown should be positive (a loss amount)
        assert!((result.summary.max_mtm_drawdown.amount() - 1648.84988907226).abs() < 1e-6);
        // Peak should be at step 0 (rates started at 0)
        assert_eq!(
            result.summary.max_mtm_drawdown_peak_date,
            date!(2024 - 01 - 01)
        );
        // Trough should be at step 1 (highest rates)
        assert_eq!(
            result.summary.max_mtm_drawdown_trough_date,
            date!(2024 - 01 - 02)
        );
    }

    #[test]
    fn replay_config_roundtrips_via_json() {
        let config = ReplayConfig {
            mode: ReplayMode::FullAttribution,
            attribution_method: AttributionMethod::Parallel,
            valuation_options: Default::default(),
            on_error: Default::default(),
        };
        let json = serde_json::to_string(&config).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&json).unwrap()["mode"],
            "full_attribution"
        );
        let deserialized: ReplayConfig = serde_json::from_str(&json).unwrap();
        assert!(matches!(deserialized.mode, ReplayMode::FullAttribution));

        // schema-rejection-test: retired enum spellings must stay invalid.
        assert!(serde_json::from_str::<ReplayConfig>(r#"{"mode":"FullAttribution"}"#).is_err());
    }

    #[test]
    fn replay_result_serializes_to_json() {
        let portfolio = build_test_portfolio();
        let timeline = ReplayTimeline::new(vec![
            (
                date!(2024 - 01 - 01),
                market_at_rate(date!(2024 - 01 - 01), 0.0),
            ),
            (
                date!(2024 - 01 - 02),
                market_at_rate(date!(2024 - 01 - 02), 0.005),
            ),
        ])
        .unwrap();

        let config = ReplayConfig {
            mode: ReplayMode::PvAndPnl,
            attribution_method: Default::default(),
            valuation_options: Default::default(),
            on_error: Default::default(),
        };

        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &timeline,
            &config,
            &FinstackConfig::default(),
        )
        .unwrap();

        let json = serde_json::to_string(&result).unwrap();
        assert!(!json.is_empty());

        // Deserialize back
        let deserialized: finstack_quant_portfolio::replay::ReplayResult =
            serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.steps.len(), 2);
        assert_eq!(deserialized.summary.num_steps, 2);
    }

    fn build_replay_probe_portfolio(
        fail_metrics: bool,
    ) -> (
        Portfolio,
        Arc<AtomicUsize>,
        Arc<AtomicUsize>,
        Arc<AtomicUsize>,
    ) {
        use crate::evaluation_plan::{Probe, watch};
        let probe = Probe::default();
        let instrument = if fail_metrics {
            watch(crate::common::incompatible_book_leg(), &probe)
        } else {
            watch(
                finstack_quant_valuations::instruments::equity::spot::Equity::new(
                    "REPLAY_PROBE",
                    "SPOT",
                    Currency::USD,
                    1.0,
                    "USD",
                )
                .with_spot_id("SPOT"),
                &probe,
            )
        };
        let portfolio = Portfolio::builder("REPLAY_PROBE_PORTFOLIO")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .entity(Entity::new("ENTITY_A"))
            .position(
                Position::new(
                    "REPLAY_PROBE_POSITION",
                    "ENTITY_A",
                    instrument.id().to_string(),
                    instrument,
                    1.0,
                    PositionUnit::Units,
                )
                .expect("valid replay-probe position"),
            )
            .build()
            .expect("valid replay-probe portfolio");
        (
            portfolio,
            probe.base_calls,
            probe.pv_only_calls,
            probe.metric_calls,
        )
    }

    fn replay_tape(snapshot_count: usize) -> ReplayTimeline {
        // Fixed external closing prices. Dates may fail without changing later market snapshots.
        let closes = [
            100., 200., 300., 301., 299., 304., 307., 306., 305., 304., 303., 302., 301., 300.,
            299., 298., 297., 296., 295., 294.,
        ];
        replay_quotes(closes[..snapshot_count].iter().copied().map(Some))
    }

    fn replay_quotes(prices: impl IntoIterator<Item = Option<f64>>) -> ReplayTimeline {
        ReplayTimeline::new(
            prices
                .into_iter()
                .enumerate()
                .map(|(i, price)| {
                    let mut market = crate::common::mixed_market();
                    if let Some(price) = price {
                        market.insert_price_mut(
                            "SPOT",
                            finstack_quant_core::market_data::scalars::MarketScalar::unitless(
                                price,
                            )
                            .unwrap(),
                        );
                    }
                    (
                        date!(2024 - 01 - 01) + time::Duration::days(i as i64),
                        market,
                    )
                })
                .collect(),
        )
        .expect("ordered replay-probe timeline")
    }

    fn pv_only_replay_config(mode: ReplayMode, on_error: ReplayErrorPolicy) -> ReplayConfig {
        ReplayConfig {
            mode,
            attribution_method: AttributionMethod::MetricsBased,
            valuation_options: PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(Vec::new()),
            },
            on_error,
        }
    }

    #[test]
    fn replay_best_effort_uses_the_previous_surviving_snapshot() {
        let failed_date = date!(2024 - 01 - 02);
        let (portfolio, _, _, _) = build_replay_probe_portfolio(false);
        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_quotes([Some(100.), None, Some(300.)]),
            &pv_only_replay_config(ReplayMode::PvAndPnl, ReplayErrorPolicy::BestEffort),
            &FinstackConfig::default(),
        )
        .expect("best-effort replay");

        assert_eq!(result.steps.len(), 2);
        assert_eq!(result.steps[0].date, date!(2024 - 01 - 01));
        assert_eq!(result.steps[1].date, date!(2024 - 01 - 03));
        assert_eq!(result.skipped_dates.len(), 1);
        assert_eq!(result.skipped_dates[0].0, failed_date);
        assert_eq!(
            result.steps[1]
                .daily_mtm_pnl
                .expect("surviving step daily P&L")
                .amount(),
            200.0,
            "P&L must bridge from Jan 1 directly to the next surviving snapshot"
        );
    }

    #[test]
    fn replay_state_parallel_threshold_matches_the_serial_prefix() {
        let (portfolio, _, _, _) = build_replay_probe_portfolio(false);
        let config = pv_only_replay_config(ReplayMode::PvAndPnl, ReplayErrorPolicy::Strict);
        let seven = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_tape(7),
            &config,
            &FinstackConfig::default(),
        )
        .expect("seven-state serial replay");
        let eight = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_tape(8),
            &config,
            &FinstackConfig::default(),
        )
        .expect("eight-state parallel replay");

        for (serial_step, parallel_step) in seven.steps.iter().zip(&eight.steps) {
            assert_eq!(parallel_step.date, serial_step.date);
            assert_eq!(
                parallel_step.valuation.total_base_currency,
                serial_step.valuation.total_base_currency
            );
            assert_eq!(parallel_step.daily_mtm_pnl, serial_step.daily_mtm_pnl);
            assert_eq!(
                parallel_step.cumulative_mtm_pnl,
                serial_step.cumulative_mtm_pnl
            );
        }
    }

    #[test]
    fn replay_metrics_attribution_reuses_complete_phase_a_endpoints() {
        let (portfolio, base_calls, pv_only_calls, metric_calls) =
            build_replay_probe_portfolio(false);
        let config = ReplayConfig {
            mode: ReplayMode::FullAttribution,
            attribution_method: AttributionMethod::MetricsBased,
            valuation_options: PortfolioValuationOptions::default(),
            on_error: ReplayErrorPolicy::Strict,
        };
        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_tape(3),
            &config,
            &FinstackConfig::default(),
        )
        .expect("metrics-attribution replay");

        assert_eq!(result.steps.len(), 3);
        assert_eq!(
            metric_calls.load(Ordering::SeqCst),
            3,
            "complete StandardPlus Phase-A metrics must satisfy attribution without repricing"
        );
        assert_eq!(pv_only_calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            base_calls.load(Ordering::SeqCst),
            0,
            "exact metric endpoints must not fall back to a scalar PV pass"
        );
    }

    #[test]
    fn replay_explicit_only_uses_bounded_strict_batches_without_duplicate_endpoints() {
        let (portfolio, base_calls, pv_only_calls, metric_calls) =
            build_replay_probe_portfolio(false);
        let snapshot_count = 20;
        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_tape(snapshot_count),
            &pv_only_replay_config(ReplayMode::FullAttribution, ReplayErrorPolicy::Strict),
            &FinstackConfig::default(),
        )
        .expect("explicit-Only metrics attribution replay");

        assert_eq!(
            pv_only_calls.load(Ordering::SeqCst),
            snapshot_count,
            "Phase A must retain the caller's exact PV-only profile"
        );
        assert_eq!(base_calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            metric_calls.load(Ordering::SeqCst),
            snapshot_count,
            "bounded strict batches must not reprice overlapping endpoints"
        );
        for step in result.steps {
            assert!(
                step.valuation.position_values["REPLAY_PROBE_POSITION"]
                    .valuation_result
                    .as_ref()
                    .expect("phase-A result")
                    .get_measures()
                    .is_empty()
            );
        }
    }

    #[test]
    fn replay_degraded_metrics_endpoint_is_strictly_retried_and_propagated() {
        let (portfolio, base_calls, pv_only_calls, metric_calls) =
            build_replay_probe_portfolio(true);
        let config = ReplayConfig {
            mode: ReplayMode::FullAttribution,
            attribution_method: AttributionMethod::MetricsBased,
            valuation_options: PortfolioValuationOptions {
                strict_risk: false,
                metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
            },
            on_error: ReplayErrorPolicy::Strict,
        };
        let error = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_tape(2),
            &config,
            &FinstackConfig::default(),
        )
        .expect_err("strict attribution retry must surface its metric failure");

        assert!(error.to_string().contains("incompatible aggregation bases"));
        assert_eq!(base_calls.load(Ordering::SeqCst), 0);
        assert_eq!(pv_only_calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            metric_calls.load(Ordering::SeqCst),
            4,
            "two degraded Phase-A calls and two strict endpoint retries are expected"
        );
    }

    /// S18 (F5-5). Under BestEffort a date that values but whose attribution
    /// fails keeps its step (valuation and P&L, no attribution) and is listed
    /// on `skipped_attributions`; the rest of the timeline survives.
    #[test]
    fn best_effort_replay_records_a_failed_attribution_and_continues() {
        let (portfolio, _, _, _) = build_replay_probe_portfolio(true);
        let config = ReplayConfig {
            mode: ReplayMode::FullAttribution,
            attribution_method: AttributionMethod::MetricsBased,
            valuation_options: PortfolioValuationOptions {
                strict_risk: false,
                metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
            },
            on_error: ReplayErrorPolicy::BestEffort,
        };
        let result = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_tape(2),
            &config,
            &FinstackConfig::default(),
        )
        .expect("best effort keeps the timeline");

        assert_eq!(result.steps.len(), 2);
        assert!(result.steps[1].attribution.is_none());
        assert!(result.steps[1].daily_mtm_pnl.is_some());
        assert_eq!(result.skipped_attributions.len(), 1);
        let (date, message) = &result.skipped_attributions[0];
        assert_eq!(*date, result.steps[1].date);
        assert!(
            message.contains("incompatible aggregation bases"),
            "{message}"
        );
    }

    #[test]
    fn replay_state_parallel_failures_are_reported_in_timeline_order() {
        let (portfolio, _, _, _) = build_replay_probe_portfolio(false);
        let config = pv_only_replay_config(ReplayMode::PvOnly, ReplayErrorPolicy::Strict);

        for _ in 0..8 {
            let error = finstack_quant_portfolio::replay::replay_portfolio(
                &portfolio,
                &replay_quotes([
                    Some(100.),
                    None,
                    Some(300.),
                    Some(301.),
                    Some(299.),
                    Some(-1.),
                    Some(307.),
                    Some(306.),
                ]),
                &config,
                &FinstackConfig::default(),
            )
            .expect_err("configured replay must fail");
            let message = error.to_string();
            // Jan 2 has no quote. Jan 6 has a negative quote and fails differently.
            assert!(message.contains("Missing market data: SPOT"), "{message}");
            assert!(!message.contains("non-negative"), "{message}");
        }
    }

    fn check_spot_move(actual: &finstack_quant_portfolio::attribution::PortfolioAttribution) {
        assert_eq!(actual.total_pnl.amount(), 100.);
        assert_eq!(actual.carry.amount(), 0.);
        assert_eq!(actual.rates_curves_pnl.amount(), 0.);
        assert_eq!(actual.credit_curves_pnl.amount(), 0.);
        assert_eq!(actual.inflation_curves_pnl.amount(), 0.);
        assert_eq!(actual.correlations_pnl.amount(), 0.);
        assert_eq!(actual.fx_pnl.amount(), 0.);
        assert_eq!(actual.fx_translation_pnl.amount(), 0.);
        assert_eq!(actual.cross_factor_pnl.amount(), 0.);
        assert_eq!(actual.vol_pnl.amount(), 0.);
        assert_eq!(actual.model_params_pnl.amount(), 0.);
        assert!(
            (actual.market_scalars_pnl.amount() - 100.).abs() < 1e-6,
            "{actual:?}"
        );
        assert!(actual.residual.amount().abs() < 1e-6);
        assert!(!actual.result_invalid);
    }

    #[test]
    fn replay_repricing_methods_reuse_each_compatible_endpoint_once() {
        let methods = [
            AttributionMethod::Parallel,
            AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
            AttributionMethod::Taylor(
                finstack_quant_attribution::TaylorAttributionConfig::default(),
            ),
        ];

        for method in methods {
            let (portfolio, _, pv_only_calls, _) = build_replay_probe_portfolio(false);
            let timeline = replay_tape(3);
            let config = ReplayConfig {
                mode: ReplayMode::FullAttribution,
                attribution_method: method.clone(),
                valuation_options: PortfolioValuationOptions {
                    strict_risk: false,
                    metrics: RequestedMetrics::Only(Vec::new()),
                },
                on_error: ReplayErrorPolicy::Strict,
            };
            let finstack_config = FinstackConfig::default();
            let result = finstack_quant_portfolio::replay::replay_portfolio(
                &portfolio,
                &timeline,
                &config,
                &finstack_config,
            )
            .expect("repricing-attribution replay");

            assert_eq!(
                pv_only_calls.load(Ordering::SeqCst),
                timeline.len(),
                "{method} must reuse Phase-A endpoints across adjacent intervals"
            );

            for step in result.steps.iter().take(timeline.len()).skip(1) {
                let actual = step.attribution.as_ref().expect("replay attribution");
                check_spot_move(actual);
            }
        }
    }

    #[test]
    fn replay_repricing_method_prepares_incompatible_endpoints_once_per_state() {
        let snapshot_count = 20;
        let (portfolio, _, pv_only_calls, metric_calls) = build_replay_probe_portfolio(false);
        let config = ReplayConfig {
            mode: ReplayMode::FullAttribution,
            attribution_method: AttributionMethod::Parallel,
            valuation_options: PortfolioValuationOptions::default(),
            on_error: ReplayErrorPolicy::Strict,
        };

        finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_tape(snapshot_count),
            &config,
            &FinstackConfig::default(),
        )
        .expect("repricing-attribution replay");

        assert_eq!(
            pv_only_calls.load(Ordering::SeqCst),
            snapshot_count,
            "bounded endpoint batches must prepare each state once, not once per interval"
        );
        assert!(
            metric_calls.load(Ordering::SeqCst) >= snapshot_count,
            "Phase A must retain the caller's Standard metric profile"
        );
    }

    #[test]
    fn replay_best_effort_all_failed_reports_originating_errors_without_skipped_dates_hint() {
        let (portfolio, _, _, _) = build_replay_probe_portfolio(false);
        let config = pv_only_replay_config(ReplayMode::PvOnly, ReplayErrorPolicy::BestEffort);

        let err = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_quotes([None, None]),
            &config,
            &FinstackConfig::default(),
        )
        .expect_err("all-failed best-effort replay must fail");
        let msg = err.to_string();
        assert!(
            matches!(err, finstack_quant_portfolio::Error::InvalidInput(_)),
            "expected InvalidInput, got {err:?}"
        );
        assert!(
            !msg.contains("Inspect skipped_dates"),
            "error must not refer to skipped_dates on a nonexistent ReplayResult: {msg}"
        );
        assert!(msg.contains("2 of 2"), "{msg}");
        assert!(msg.contains("2024-01-01"), "{msg}");
        assert!(msg.contains("2024-01-02"), "{msg}");
        assert!(msg.contains("Missing market data: SPOT"), "{msg}");

        // Verify diagnostic sample is bounded to 5 failures plus remainder count.
        let capped_err = finstack_quant_portfolio::replay::replay_portfolio(
            &portfolio,
            &replay_quotes([None, None, None, None, None, None, None]),
            &config,
            &FinstackConfig::default(),
        )
        .expect_err("all-failed 7-date replay must fail");
        let capped_msg = capped_err.to_string();
        assert!(capped_msg.contains("7 of 7"), "{capped_msg}");
        assert!(capped_msg.contains("... (2 more)"), "{capped_msg}");
    }
}
