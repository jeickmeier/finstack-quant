//! Independent public rolling-risk controls.
//!
//! Offline worksheet: Python Fraction on the exact binary64 observations for
//! the arithmetic mean and centered sample variance (n−1). Decimal at 100 and
//! 200 digits gave identical binary64 targets after square root and annualization.
//! Daily observations use 252 periods. Annual 0.02 cash converts geometrically
//! to 7.858494198471287e-5 per day. Annual observations use the cash unchanged.
//! The declared absolute and relative budgets mirror the rolling qualification
//! controls, with exact classification of zero and insufficient samples.

use super::support::{prices_panel, returns_panel};
use finstack_quant_analytics::{Performance, RollingMetric, sharpe, volatility};
use finstack_quant_core::Error;
use finstack_quant_core::dates::{Date, PeriodKind};
use finstack_quant_test_utils::assert::matches_risk_abs;
use time::{Duration, macros::date};

fn dates(n: usize) -> Vec<Date> {
    (0..=n)
        .map(|i| date!(2020 - 01 - 01) + Duration::days(i as i64))
        .collect()
}

fn single(grid: &[Date], returns: &[f64], frequency: PeriodKind) -> Performance {
    Performance::new(&returns_panel(
        grid[0],
        grid[1..].to_vec(),
        vec![returns.to_vec()],
        vec!["X".into()],
        None,
        frequency,
    ))
    .unwrap()
}

fn check_sharpe(actual: f64, target: f64) {
    assert!(
        matches_risk_abs(actual, target, 1, 1_000_000_000_000, false),
        "Sharpe {actual:e} vs {target:e}"
    );
}

fn check_windows(
    perf: &Performance,
    ticker: usize,
    width: usize,
    cash: f64,
    labels: &[Date],
    targets: &[(f64, f64)],
) {
    let sd = perf.rolling_volatility(ticker, width).unwrap();
    let ratios = perf.rolling_sharpe(ticker, width, cash).unwrap();
    assert_eq!(sd.value_column, RollingMetric::Volatility);
    assert_eq!(ratios.value_column, RollingMetric::Sharpe);
    for series in [&sd, &ratios] {
        assert_eq!(series.dates, labels);
        assert_eq!(series.values.len(), targets.len());
    }
    for (i, &(risk, ratio)) in targets.iter().enumerate() {
        assert!(
            matches_risk_abs(sd.values[i], risk, 3, 100_000_000_000_000, false),
            "volatility on {} at W{width}: {} vs {risk}",
            labels[i],
            sd.values[i]
        );
        check_sharpe(ratios.values[i], ratio);
    }
}

#[test]
fn wide_windows_recover_and_cross_the_scheduled_refit() {
    // The first window contains 1.1. After eviction every complete window
    // is a rotation of one fixed input block, including for odd widths.
    // Repeated targets cover all outputs before, at and after slide 1,024
    // both with and without an early reconstruction.
    for (width, initial, ordinary) in [
        (
            252,
            (1.0999697106858688, 1.0069635406965936),
            (0.0004854156176167187, 15.84297951775486),
        ),
        (
            2047,
            (0.3859422527092033, 0.37079214875310923),
            (0.0004845698516396781, 15.862878663276502),
        ),
        (
            2048,
            (0.38584802239963967, 0.37070160710610367),
            (0.0004845698516396781, 15.870631780902738),
        ),
        (
            2049,
            (0.38575385062599393, 0.3706306011462078),
            (0.0004845697361655927, 15.862890011147629),
        ),
        (
            4096,
            (0.2728359663467338, 0.27621891957273964),
            (0.0004845106819890955, 15.87256994196277),
        ),
    ] {
        let block: Vec<_> = [0.0, 0.00006103515625]
            .into_iter()
            .cycle()
            .take(width)
            .collect();
        let history: Vec<_> = std::iter::once(1.1)
            .chain(block.iter().copied().cycle().take(width + 1025))
            .collect();
        let grid = dates(history.len());
        let references: Vec<_> = std::iter::once(initial)
            .chain(std::iter::repeat_n(ordinary, 1026))
            .collect();
        for offset in [0, 1, 1026] {
            let perf = single(&grid[offset..], &history[offset..], PeriodKind::Daily);
            check_windows(
                &perf,
                0,
                width,
                0.,
                &grid[offset + width..],
                &references[offset..],
            );
        }
    }
}

#[test]
fn departed_rewards_cannot_mask_a_cash_neighbor() {
    // Each 12-row period removes ±0.5 excesses and inserts cash or one of
    // its binary64 neighbors. The tiny targets straddle exactly zero.
    let cycle = [
        0.5625,
        -0.4375,
        0.06250000000000001,
        0.0625,
        0.5625,
        -0.4375,
        0.06249999999999999,
        0.0625,
        0.5625,
        -0.4375,
        0.0625,
        0.0625,
    ];
    let one_period = [
        (0.5, 9.25185853854297e-18),
        (0.28867513459481287, -0.5773502691896257),
        (0.28867513459481287, 0.5773502691896258),
        (0.5, 0.),
        (0.5, -4.625929269271485e-18),
        (0.28867513459481287, -0.5773502691896257),
        (0.28867513459481287, 0.5773502691896257),
        (0.5, 0.),
        (0.5, 0.),
        (0.28867513459481287, -0.5773502691896257),
        (0.28867513459481287, 0.5773502691896257),
        (0.5, 0.),
    ];
    let mut history = vec![35184372088832.0];
    history.extend(cycle.repeat(172));
    history.extend([0.5625, -0.4375, 0.06250000000000001]);
    let grid = dates(history.len());
    let mut expected = vec![(20313706696755.074, 0.5773502691896257)];
    expected.extend(one_period.repeat(172));
    expected.push(one_period[0]);
    for offset in [0, 1, 2, 2065] {
        let perf = single(&grid[offset..], &history[offset..], PeriodKind::Annual);
        check_windows(
            &perf,
            0,
            3,
            0.0625,
            &grid[offset + 3..],
            &expected[offset..],
        );
    }
}

#[test]
fn annual_projection_budget_boundaries_preserve_both_signs() {
    // A zero-mean permutation of the same three returns has sample SD 0.5.
    // This gives exact binary64 ratios on both sides of the regime changes.
    let history = [-0.5, 0.0, 0.5, -0.5];
    let grid = dates(4);
    let perf = single(&grid, &history, PeriodKind::Annual);
    let scalar = single(&grid[1..], &history[1..], PeriodKind::Annual);
    for (cash, target) in [
        (0.004999999999999999, -0.009999999999999998),
        (0.005, -0.01),
        (0.005000000000000001, -0.010000000000000002),
        (-0.005000000000000001, 0.010000000000000002),
        (-0.005, 0.01),
        (-0.004999999999999999, 0.009999999999999998),
        (4.999999999999999e-13, -9.999999999999998e-13),
        (5e-13, -1e-12),
        (5.000000000000001e-13, -1.0000000000000002e-12),
        (-5.000000000000001e-13, 1.0000000000000002e-12),
        (-5e-13, 1e-12),
        (-4.999999999999999e-13, 9.999999999999998e-13),
    ] {
        check_windows(&perf, 0, 3, cash, &grid[3..], &[(0.5, target); 2]);
        check_sharpe(scalar.sharpe(cash).unwrap()[0], target);
    }
}

#[test]
fn ragged_prices_and_returns_share_dated_rolling_and_scalar_controls() {
    // Three independent spans: full, delayed with terminal loss, singleton.
    // The dyadic prices yield exactly representable simple returns.
    let grid = dates(6);
    let labels = vec!["Full".into(), "Late".into(), "Short".into()];
    let gap = f64::NAN;
    let prices = prices_panel(
        grid.clone(),
        vec![
            vec![8., 12., 6., 9., 9., 4.5, 6.75],
            vec![gap, gap, 8., 8., 12., 6., 0.],
            vec![gap, gap, gap, 8., 8., gap, gap],
        ],
        labels.clone(),
        None,
        PeriodKind::Daily,
    );
    let returns = returns_panel(
        grid[0],
        grid[1..].to_vec(),
        vec![
            vec![0.5, -0.5, 0.5, 0., -0.5, 0.5],
            vec![gap, gap, 0., 0.5, -0.5, -1.],
            vec![gap, gap, gap, 0., gap, gap],
        ],
        labels.clone(),
        None,
        PeriodKind::Daily,
    );
    let balanced = (7.937253933193772, -0.0024949945594318662);
    for panel in [prices, returns] {
        let mut perf = Performance::new(&panel).unwrap();
        assert_eq!(perf.get_ticker_names(), labels);
        assert_eq!(perf.get_ticker_index("Late").unwrap(), 1);
        for _ in 0..2 {
            let sharpe = perf.sharpe(0.02).unwrap();
            let sd = perf.volatility(true).unwrap();
            assert_eq!(sharpe.len(), 3);
            assert_eq!(sd.len(), 3);
            check_sharpe(sharpe[0], 2.688443458405988);
            check_sharpe(sharpe[1], -6.1501030740512705);
            assert!(matches_risk_abs(
                sd[0],
                7.803845206050669,
                3,
                100_000_000_000_000,
                false
            ));
            assert!(matches_risk_abs(
                sd[1],
                10.246950765959598,
                3,
                100_000_000_000_000,
                false
            ));
            assert!(sharpe[2].is_nan() && sd[2].is_nan());
            check_windows(
                &perf,
                0,
                3,
                0.02,
                &grid[3..],
                &[
                    (9.16515138991168, 4.580414966285068),
                    balanced,
                    balanced,
                    balanced,
                ],
            );
            check_windows(
                &perf,
                1,
                3,
                0.02,
                &grid[5..],
                &[balanced, (12.12435565298214, -6.929836587622238)],
            );
            check_windows(&perf, 2, 3, 0.02, &[], &[]);
            perf.reset_date_range(grid[3], grid[5]).unwrap();
            for ticker in [0, 1] {
                check_windows(&perf, ticker, 3, 0.02, &grid[5..=5], &[balanced]);
            }
            let selected = perf.sharpe(0.02).unwrap();
            assert_eq!(selected.len(), 3);
            check_sharpe(selected[0], balanced.1);
            check_sharpe(selected[1], balanced.1);
            assert!(selected[2].is_nan());
            perf.reset_date_range(grid[1], grid[6]).unwrap();
        }
    }
}

#[test]
fn annual_subnormal_halfway_risk_uses_the_even_word() {
    // For [0,0,0,b] the exact annual sample SD is b/2 and Sharpe is
    // 0.5. The first two half-ULPs round in opposite directions. The
    // last midpoint carries into the smallest normal number.
    for (word, expected_word) in [
        (3, 2),
        (5, 2),
        (0x001f_ffff_ffff_fffd, 0x000f_ffff_ffff_fffe),
        (0x001f_ffff_ffff_ffff, 0x0010_0000_0000_0000),
    ] {
        let b = f64::from_bits(word);
        let history = [b, 0., 0., 0., b];
        let grid = dates(5);
        let perf = single(&grid, &history, PeriodKind::Annual);
        let risks = perf.rolling_volatility(0, 4).unwrap();
        let ratios = perf.rolling_sharpe(0, 4, 0.).unwrap();
        assert_eq!(risks.dates, grid[4..]);
        assert_eq!(ratios.dates, grid[4..]);
        assert_eq!(risks.values.len(), 2);
        assert_eq!(ratios.values.len(), 2);
        for risk in risks.values {
            assert_eq!(risk.to_bits(), expected_word);
        }
        for ratio in ratios.values {
            check_sharpe(ratio, 0.5);
        }
        assert_eq!(
            volatility(&history[1..], 1.).unwrap().to_bits(),
            expected_word
        );
        check_sharpe(sharpe(&history[1..], 0., 1.).unwrap(), 0.5);
        let isolated = single(&grid[1..], &history[1..], PeriodKind::Annual);
        assert_eq!(
            isolated.volatility(true).unwrap()[0].to_bits(),
            expected_word
        );
        check_sharpe(isolated.sharpe(0.).unwrap()[0], 0.5);
    }
    // Half of the minimum positive subnormal rounds to zero. The
    // positive SD is unrepresentable, but the quotient remains finite.
    let half = [0., 0., 0., f64::from_bits(1)];
    let perf = single(&dates(4), &half, PeriodKind::Annual);
    for error in [
        volatility(&half, 1.).unwrap_err(),
        perf.volatility(true).unwrap_err(),
        perf.volatility(false).unwrap_err(),
        perf.rolling_volatility(0, 4).unwrap_err(),
    ] {
        assert!(matches!(error, Error::Internal(message)
            if message.contains("sample projection outside the finite nonzero binary64 range")));
    }
    check_sharpe(sharpe(&half, 0., 1.).unwrap(), 0.5);
    check_sharpe(perf.sharpe(0.).unwrap()[0], 0.5);
    check_sharpe(perf.rolling_sharpe(0, 4, 0.).unwrap().values[0], 0.5);
}

#[test]
fn late_column_and_competing_request_failures_keep_their_order() {
    let grid = dates(4);
    let mut panel = returns_panel(
        grid[0],
        grid[1..].to_vec(),
        vec![vec![0.0; 4]; 3000],
        (0..3000).map(|i| format!("T{i}")).collect(),
        None,
        PeriodKind::Daily,
    );
    panel.series[2999] = vec![0., 0., -1., 0.];
    assert!(matches!(Performance::new(&panel),
        Err(Error::Validation(msg)) if msg.contains("T2999") && msg.contains("row 2")));
    panel.series[2999] = vec![0., 0., 0., -1.];
    let valid = Performance::new(&panel).unwrap();
    // Daily terminal loss in four observations. Exact sample SD is
    // one half and the arithmetic reward is minus one quarter.
    let ratios = valid.sharpe(0.).unwrap();
    let risks = valid.volatility(true).unwrap();
    assert_eq!(ratios.len(), 3000);
    assert_eq!(risks.len(), 3000);
    assert!(ratios[..2999].iter().all(|v| v.is_nan()));
    assert!(risks[..2999].iter().all(|v| v.to_bits() == 0));
    check_sharpe(ratios[2999], -7.937253933193772);
    assert!(matches_risk_abs(
        risks[2999],
        7.937253933193772,
        3,
        100_000_000_000_000,
        false
    ));
    check_windows(
        &valid,
        2999,
        4,
        0.,
        &grid[4..],
        &[(7.937253933193772, -7.937253933193772)],
    );
    panel.frequency = None;
    let perf = Performance::new(&panel).unwrap();
    assert!(matches!(perf.rolling_sharpe(3000, 0, f64::NAN),
        Err(Error::Validation(msg)) if msg.contains("ticker_idx 3000")));
    assert!(matches!(perf.rolling_sharpe(2999, 0, f64::NAN),
        Err(Error::Validation(msg)) if msg.contains("rolling window")));
    assert!(matches!(perf.rolling_sharpe(2999, 5, f64::NAN),
        Err(Error::Validation(msg)) if msg.contains("observation frequency")));
    assert!(matches!(perf.sharpe(f64::NAN),
        Err(Error::Validation(msg)) if msg.contains("annual-effective cash")));
}

#[test]
fn changing_wide_windows_preserve_cash_remainders() {
    // None of the widths is divisible by its input period. Each slide
    // changes a member, including when an exact cash observation replaces
    // its neighbor one ULP above. The tiny excesses must retain their sign.
    let odd = [0.5625, -0.4375, 0.06250000000000001, 0.0625];
    let even = [0.5625, -0.4375, 0.06250000000000001];
    for (width, cycle, targets) in [
        (
            2047,
            odd.as_slice(),
            &[
                (0.3537261506283055, 9.813076695820254e-18),
                (0.35355330617594877, -0.0006908714704652935),
                (0.35355330617594877, 0.0006908714704653131),
                (0.3537261506283055, 9.793910530398729e-18),
            ][..],
        ),
        (
            2048,
            even.as_slice(),
            &[
                (0.40844767914020164, 1.1314574659715818e-17),
                (0.40829807373411825, -0.0005979470409134934),
                (0.40829807373411825, 0.0005979470409135161),
            ][..],
        ),
        (
            2049,
            odd.as_slice(),
            &[
                (0.35372589774703356, 0.000689860356405731),
                (0.35372589774703356, -0.0006898603564057114),
                (0.3535533905932738, 9.827445477120261e-18),
                (0.3535533905932738, 9.808288663324706e-18),
            ][..],
        ),
        (
            4096,
            even.as_slice(),
            &[
                (0.40832303611591236, 0.00029895524303789715),
                (0.40832303611591236, -0.0002989552430378745),
                (0.408248290463863, 1.1336699091963917e-17),
            ][..],
        ),
    ] {
        let history: Vec<_> = cycle.iter().copied().cycle().take(width + 11).collect();
        let grid = dates(history.len());
        let expected: Vec<_> = targets.iter().copied().cycle().take(12).collect();
        let perf = single(&grid, &history, PeriodKind::Annual);
        check_windows(&perf, 0, width, 0.0625, &grid[width..], &expected);
    }
}

#[test]
fn rolling_sortino_falls_back_on_subnormal_downside_variance() {
    let returns = [1.0, -1e-160, 1.0];
    let grid = dates(returns.len());
    let perf = single(&grid, &returns, PeriodKind::Annual);
    let rolling = perf.rolling_sortino(0, 3, 0.0).expect("rolling sortino");
    assert_eq!(rolling.values.len(), 1);
    // Exact decimal value: (2/3) / (1e-160 / sqrt(3)) = (2 / sqrt(3)) * 1e160.
    let expected = 1.154_700_538_379_251_6e+160;
    let rel_err = (rolling.values[0] - expected).abs() / expected;
    assert!(
        rel_err <= 1e-14,
        "got {} vs {expected} (rel_err={rel_err:e})",
        rolling.values[0]
    );
}
