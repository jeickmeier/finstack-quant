//! FX routing, quote authority, persistence and shock tests.
//!
//! Outright, reciprocal, cross and shock controls were prepared offline
//! with 60-digit Decimal using each scenario's dated quotes. Decimal rate
//! tolerances allow binary64 rounding at the pivot and shock steps.
//! Exact controls use binary64 inputs rounded once per operation where
//! the API promises bit-for-bit preservation.
//!
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{
    FxConfig, FxConversionPolicy, FxMatrix, FxProvider, FxProviderSnapshot, FxQuery,
    SimpleFxProvider,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn quoted_provider(quotes: &[(Currency, Currency, f64)]) -> Arc<SimpleFxProvider> {
    let provider = SimpleFxProvider::new();
    provider.set_quotes(quotes).expect("valid provider quotes");
    Arc::new(provider)
}

fn eur_usd_observations(
    config: FxConfig,
    observations: &[(u8, FxConversionPolicy, f64)],
) -> FxMatrix {
    let provider_pinned_quotes = observations
        .iter()
        .map(|&(day, policy, value)| {
            let on = Date::from_calendar_date(2025, time::Month::January, day).unwrap();
            (Currency::EUR, Currency::USD, on, policy, value)
        })
        .collect();
    FxMatrix::from_state(&finstack_quant_core::money::fx::FxMatrixState {
        generated: Vec::new(),
        config,
        provider_pinned_quotes,
        provider_quotes: vec![],
        quotes: vec![],
        pinned_quotes: vec![],
    })
    .expect("dated provider quotes")
}

#[test]
fn provider_cache_hits_refresh_recency_and_evict_the_least_recent_quote() {
    struct CountingFx(AtomicUsize);
    impl FxProvider for CountingFx {
        fn get_revision(&self) -> Option<u64> {
            Some(0)
        }

        fn rate(
            &self,
            _: Currency,
            _: Currency,
            _: Date,
            _: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(1.2)
        }
    }

    let provider = Arc::new(CountingFx(AtomicUsize::new(0)));
    let matrix = FxMatrix::with_config(
        Arc::clone(&provider) as Arc<dyn FxProvider>,
        FxConfig {
            pivot_currency: Some(Currency::USD),
            cache_capacity: 2,
        },
    )
    .expect("valid capacity");
    let query = |day| {
        FxQuery::new(
            Currency::EUR,
            Currency::USD,
            Date::from_calendar_date(2025, time::Month::January, day).expect("date"),
            FxConversionPolicy::CashflowDate,
        )
    };
    for day in [1, 2, 1, 3, 1] {
        matrix.rate(query(day)).expect("provider rate");
    }
    assert_eq!(provider.0.load(Ordering::Relaxed), 3);
    matrix
        .rate(query(2))
        .expect("evicted quote is fetched again");
    assert_eq!(provider.0.load(Ordering::Relaxed), 4);
}

#[test]
fn mutable_provider_refreshes_warmed_base_while_bumped_scenario_stays_frozen() {
    use finstack_quant_core::market_data::context::MarketContext;

    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .expect("initial rate");
    let matrix = FxMatrix::new(Arc::clone(&provider) as Arc<dyn FxProvider>, None);
    let query = FxQuery::new(
        Currency::EUR,
        Currency::USD,
        on,
        FxConversionPolicy::CashflowDate,
    );
    assert_eq!(matrix.rate(query).expect("warm base").rate, 1.1);
    let bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::EUR,
                Currency::USD,
                on,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.01,
        )
        .expect("one percent bump");
    assert!((bumped.rate(query).expect("warm bumped").rate - 1.111).abs() < 1e-12);

    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])
        .expect("updated rate");
    // The shock froze its baseline (record 013 #11): it keeps 1.1 * 1.01.
    for (matrix, (expected, reverse)) in [
        (matrix, (1.2, 0.833_333_333_333_333_4)),
        (bumped, (1.111, 0.900_090_009_000_900_1)),
    ] {
        let context = MarketContext::new().insert_fx(matrix);
        // Snapshot before another lookup: persistence and a warmed live matrix
        // must describe the same updated market state.
        let json = serde_json::to_string(&context).expect("snapshot");
        let restored: MarketContext = serde_json::from_str(&json).expect("restore");
        for context in [&context, &restored] {
            let fx = context.fx().expect("FX matrix");
            assert!((fx.rate(query).expect("updated direct").rate - expected).abs() < 1e-12);
            let inverse = fx
                .rate(FxQuery::new(
                    Currency::USD,
                    Currency::EUR,
                    on,
                    FxConversionPolicy::CashflowDate,
                ))
                .expect("updated reciprocal");
            assert!((inverse.rate - reverse).abs() < 1e-12);
        }
    }
}

#[test]
fn mutable_provider_refresh_reaches_the_base_matrix_but_not_frozen_bumps() {
    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let later = Date::from_ordinal_date(2025, 2).expect("later date");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[
            (Currency::EUR, Currency::USD, 1.1),
            (Currency::GBP, Currency::USD, 1.3),
        ])
        .expect("initial rates");
    let matrix = FxMatrix::new(Arc::clone(&provider) as Arc<dyn FxProvider>, None);
    matrix
        .set_quotes(&[(Currency::GBP, Currency::USD, 1.4)])
        .expect("global override");
    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::USD,
            on,
            FxConversionPolicy::CashflowDate,
            1.5,
        )
        .expect("scoped override");
    let eur_bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::EUR,
                Currency::USD,
                on,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.01,
        )
        .expect("bump scoped pair");
    let gbp_bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::GBP,
                Currency::USD,
                on,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.01,
        )
        .expect("bump global pair");
    let live_query = FxQuery::new(
        Currency::EUR,
        Currency::USD,
        later,
        FxConversionPolicy::CashflowDate,
    );
    for matrix in [&matrix, &eur_bumped, &gbp_bumped] {
        matrix.rate(live_query).expect("warm provider observation");
    }
    provider
        .set_quotes(&[
            (Currency::EUR, Currency::USD, 1.2),
            (Currency::GBP, Currency::USD, 1.6),
        ])
        .expect("publish batch");

    // The base matrix sees the provider update; each bump froze the
    // provider's 1.1 at construction (record 013 #11).
    use FxConversionPolicy::{CashflowDate, PeriodEnd};
    for (matrix, pinned, observed, sterling) in [
        (
            &matrix,
            (1.5, 0.666_666_666_666_666_6),
            (1.2, 0.833_333_333_333_333_4),
            (1.4, 0.714_285_714_285_714_3),
        ),
        (
            &eur_bumped,
            (1.515, 0.660_066_006_600_660_1),
            (1.111, 0.900_090_009_000_900_1),
            (1.4, 0.714_285_714_285_714_3),
        ),
        (
            &gbp_bumped,
            (1.5, 0.666_666_666_666_666_6),
            (1.1, 0.909_090_909_090_909_1),
            (1.414, 0.707_213_578_500_707_2),
        ),
    ] {
        assert!((matrix.rate(live_query).expect("provider rate").rate - observed.0).abs() < 1e-12);
        for (date, policy, euro) in [
            (on, CashflowDate, pinned),
            (on, PeriodEnd, observed),
            (later, CashflowDate, observed),
            (later, PeriodEnd, observed),
        ] {
            for (from, (expected, reverse)) in [(Currency::EUR, euro), (Currency::GBP, sterling)] {
                let direct = matrix
                    .rate(FxQuery::new(from, Currency::USD, date, policy))
                    .expect("preserved authority");
                let reciprocal = matrix
                    .rate(FxQuery::new(Currency::USD, from, date, policy))
                    .expect("preserved reciprocal");
                assert!((direct.rate - expected).abs() < 1e-12);
                assert!((reciprocal.rate - reverse).abs() < 1e-12);
            }
        }
    }
}

#[test]
fn mutable_provider_refreshes_base_crosses_but_not_frozen_cross_bumps() {
    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[
            (Currency::EUR, Currency::USD, 1.1),
            (Currency::USD, Currency::GBP, 0.8),
        ])
        .expect("initial pivot legs");
    let matrix = FxMatrix::new(
        Arc::clone(&provider) as Arc<dyn FxProvider>,
        Some(Currency::USD),
    );
    let bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                on,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.01,
        )
        .expect("cross bump");
    for matrix in [&matrix, &bumped] {
        for (from, to) in [
            (Currency::EUR, Currency::GBP),
            (Currency::GBP, Currency::EUR),
            (Currency::USD, Currency::EUR),
        ] {
            matrix
                .rate(FxQuery::new(from, to, on, FxConversionPolicy::CashflowDate))
                .expect("warm cross and reciprocal");
        }
    }
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])
        .expect("update first pivot leg");
    // The bump froze the provider's first leg 1.1 (record 013 #11).
    for (matrix, (expected, reverse), inverse_leg) in [
        (
            &matrix,
            (0.96, 1.041_666_666_666_666_7),
            0.833_333_333_333_333_4,
        ),
        (
            &bumped,
            (0.888_8, 1.125_112_511_251_125),
            0.909_090_909_090_909_1,
        ),
    ] {
        let cross = matrix
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                on,
                FxConversionPolicy::CashflowDate,
            ))
            .expect("updated cross");
        let inverse = matrix
            .rate(FxQuery::new(
                Currency::GBP,
                Currency::EUR,
                on,
                FxConversionPolicy::CashflowDate,
            ))
            .expect("updated inverse cross");
        assert!((cross.rate - expected).abs() < 1e-12);
        assert!((inverse.rate - reverse).abs() < 1e-12);
        assert!(
            (matrix
                .rate(FxQuery::new(
                    Currency::USD,
                    Currency::EUR,
                    on,
                    FxConversionPolicy::CashflowDate
                ))
                .expect("inverse leg")
                .rate
                - inverse_leg)
                .abs()
                < 1e-12
        );
    }
}

#[test]
fn providers_without_revisions_do_not_cache_observations() {
    struct LiveFx(AtomicUsize);
    impl FxProvider for LiveFx {
        fn rate(
            &self,
            _: Currency,
            _: Currency,
            _: Date,
            _: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            Ok([1.1, 1.2][self.0.load(Ordering::Relaxed)])
        }
    }

    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let provider = Arc::new(LiveFx(AtomicUsize::new(0)));
    assert_eq!(provider.get_revision(), None);
    let matrix = FxMatrix::new(Arc::clone(&provider) as Arc<dyn FxProvider>, None);
    let query = FxQuery::new(
        Currency::EUR,
        Currency::USD,
        on,
        FxConversionPolicy::CashflowDate,
    );
    assert_eq!(matrix.rate(query).expect("initial live rate").rate, 1.1);
    // A live provider cannot be frozen, so a shock is refused rather than
    // sharing the live feed (record 013 #11).
    assert!(matrix.with_bumped_rate(query, 0.01).is_err());
    provider.0.store(1, Ordering::Relaxed);
    assert_eq!(matrix.rate(query).expect("updated live rate").rate, 1.2);
    let context = finstack_quant_core::market_data::context::MarketContext::new().insert_fx(matrix);
    assert!(context.copy().is_err());
}

#[test]
fn provider_update_between_cross_legs_retries_the_complete_rate() {
    struct PublishBetweenLegs(AtomicUsize);
    impl FxProvider for PublishBetweenLegs {
        fn get_revision(&self) -> Option<u64> {
            Some(self.0.load(Ordering::SeqCst) as u64)
        }

        fn rate(
            &self,
            from: Currency,
            to: Currency,
            _: Date,
            _: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            let revision = self.0.load(Ordering::SeqCst);
            match (from, to) {
                (Currency::EUR, Currency::USD) => {
                    self.0.store(1, Ordering::SeqCst);
                    Ok(if revision == 0 { 1.1 } else { 1.2 })
                }
                (Currency::USD, Currency::GBP) => Ok(if revision == 0 { 0.8 } else { 0.9 }),
                _ => Err(finstack_quant_core::InputError::NotFound {
                    id: format!("FX:{from}->{to}"),
                }
                .into()),
            }
        }
    }

    let matrix = FxMatrix::new(
        Arc::new(PublishBetweenLegs(AtomicUsize::new(0))),
        Some(Currency::USD),
    );
    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let query = FxQuery::new(
        Currency::EUR,
        Currency::GBP,
        on,
        FxConversionPolicy::CashflowDate,
    );
    // Old market: 1.1 * 0.8 = 0.88. New market: 1.2 * 0.9 = 1.08.
    // The interleaved 1.1 * 0.9 = 0.99 must never escape as a valid cross.
    for _ in 0..2 {
        assert!((matrix.rate(query).expect("coherent cross").rate - 1.08).abs() < 1e-12);
    }
}

#[test]
fn provider_update_during_snapshot_retries_the_complete_snapshot() {
    struct PublishDuringSnapshot(AtomicUsize);
    impl FxProvider for PublishDuringSnapshot {
        fn get_revision(&self) -> Option<u64> {
            Some(self.0.load(Ordering::SeqCst) as u64)
        }

        fn rate(
            &self,
            _: Currency,
            _: Currency,
            _: Date,
            _: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            Ok(1.2)
        }

        fn snapshot(&self) -> finstack_quant_core::Result<Option<FxProviderSnapshot>> {
            // The first capture publishes a new revision while returning the
            // old state; the retry must return the complete new state.
            let prior = self.0.swap(1, Ordering::SeqCst);
            let (global, pinned) = if prior == 0 { (1.1, 1.3) } else { (1.2, 1.4) };
            Ok(Some(FxProviderSnapshot {
                quotes: vec![(Currency::EUR, Currency::USD, global)],
                pinned_quotes: vec![(
                    Currency::EUR,
                    Currency::USD,
                    Date::from_ordinal_date(2025, 1).expect("date"),
                    FxConversionPolicy::CashflowDate,
                    pinned,
                )],
            }))
        }
    }

    let matrix = FxMatrix::new(Arc::new(PublishDuringSnapshot(AtomicUsize::new(0))), None);
    let state = matrix.get_serializable_state().expect("coherent snapshot");
    assert_eq!(
        state.provider_quotes,
        vec![(Currency::EUR, Currency::USD, 1.2)]
    );
    assert_eq!(state.provider_pinned_quotes[0].4, 1.4);
}

#[test]
fn repeated_provider_updates_fail_rate_and_snapshot_after_bounded_retries() {
    struct ChangingFx(AtomicUsize);
    impl FxProvider for ChangingFx {
        fn get_revision(&self) -> Option<u64> {
            Some(self.0.load(Ordering::SeqCst) as u64)
        }

        fn rate(
            &self,
            _: Currency,
            _: Currency,
            _: Date,
            _: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(1.2)
        }

        fn snapshot(&self) -> finstack_quant_core::Result<Option<FxProviderSnapshot>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Some(FxProviderSnapshot {
                quotes: vec![(Currency::EUR, Currency::USD, 1.2)],
                pinned_quotes: vec![],
            }))
        }
    }

    let provider = Arc::new(ChangingFx(AtomicUsize::new(0)));
    let matrix = FxMatrix::new(Arc::clone(&provider) as Arc<dyn FxProvider>, None);
    let on = Date::from_ordinal_date(2025, 1).expect("date");
    assert!(
        matrix
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::USD,
                on,
                FxConversionPolicy::CashflowDate
            ))
            .is_err()
    );
    assert_eq!(provider.0.load(Ordering::SeqCst), 3);
    assert!(matrix.get_serializable_state().is_err());
    assert_eq!(provider.0.load(Ordering::SeqCst), 6);
}

#[test]
fn unversioned_provider_snapshot_quotes_are_rejected() {
    struct UnversionedSnapshot;
    impl FxProvider for UnversionedSnapshot {
        fn rate(
            &self,
            _: Currency,
            _: Currency,
            _: Date,
            _: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            Ok(1.2)
        }

        fn snapshot(&self) -> finstack_quant_core::Result<Option<FxProviderSnapshot>> {
            Ok(Some(FxProviderSnapshot {
                quotes: vec![(Currency::EUR, Currency::USD, 1.2)],
                pinned_quotes: vec![],
            }))
        }
    }
    let matrix = FxMatrix::new(Arc::new(UnversionedSnapshot), None);
    assert!(matrix.get_serializable_state().is_err());
    let market = finstack_quant_core::market_data::context::MarketContext::new().insert_fx(matrix);
    assert!(market.copy().is_err());
}

#[test]
fn explicit_convert_and_add() {
    let usd = Money::new(100.0, Currency::USD).expect("valid money fixture");
    let eur = Money::new(90.0, Currency::EUR).expect("valid money fixture");
    let prov = quoted_provider(&[(Currency::EUR, Currency::USD, 1.2)]); // EUR→USD 1.2 for test
    let d = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    // Convert EUR to USD, then add
    let rate = prov
        .rate(
            Currency::EUR,
            Currency::USD,
            d,
            FxConversionPolicy::CashflowDate,
        )
        .unwrap();
    let eur_in_usd = eur.convert_at_rate_f64(Currency::USD, rate).unwrap();
    assert_eq!(eur_in_usd.amount(), 108.0);
    let sum = usd.checked_add(eur_in_usd).unwrap();
    // Expected: 100 + 90*1.2 = 208
    assert!((sum.amount() - 208.0).abs() < 1e-9);
}

#[test]
fn closure_check_matrix() {
    // Market standard identity: cross rates must satisfy triangular consistency.
    // We force triangulation via USD pivot:
    // USD->EUR = 0.9, USD->GBP = 0.75, GBP->USD = 1/0.75
    // => GBP->EUR = GBP->USD * USD->EUR = 1.2
    let provider = quoted_provider(&[
        (Currency::USD, Currency::EUR, 0.9),
        (Currency::USD, Currency::GBP, 0.75),
        (Currency::GBP, Currency::USD, 1.333_333_333_333_333_3),
    ]);
    let m = FxMatrix::new(provider, Some(Currency::USD));
    let d = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    // Direct quote (not triangulated)
    let usd_eur = m
        .rate(FxQuery::new(
            Currency::USD,
            Currency::EUR,
            d,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    assert!(!usd_eur.triangulated);
    assert!((usd_eur.rate - 0.9).abs() < 1e-15);

    // Triangulated cross
    let gbp_eur = m
        .rate(FxQuery::new(
            Currency::GBP,
            Currency::EUR,
            d,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    assert!(gbp_eur.triangulated);
    assert!((gbp_eur.rate - 1.2).abs() < 1e-15);

    // Triangular consistency: USD->GBP * GBP->EUR == USD->EUR
    let usd_gbp = m
        .rate(FxQuery::new(
            Currency::USD,
            Currency::GBP,
            d,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    assert!(!usd_gbp.triangulated);
    assert_eq!(usd_gbp.rate, 0.75);
}

#[test]
fn fx_quote_updates_invalidate_cached_crosses() {
    let date = Date::from_calendar_date(2025, time::Month::January, 2).unwrap();
    let other_date = Date::from_calendar_date(2025, time::Month::January, 3).unwrap();
    let policy = FxConversionPolicy::CashflowDate;
    for (update, other_expected) in [("batch", 0.96), ("pinned", 0.88)] {
        let matrix = FxMatrix::new(Arc::new(SimpleFxProvider::new()), Some(Currency::USD));
        matrix
            .set_quotes(&[(Currency::GBP, Currency::USD, 1.25)])
            .unwrap();
        if update == "pinned" {
            for on in [date, other_date] {
                matrix
                    .set_quote_on(Currency::EUR, Currency::USD, on, policy, 1.10)
                    .unwrap();
            }
        } else {
            matrix
                .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
                .unwrap();
        }
        for on in [date, other_date] {
            let before = matrix
                .rate(FxQuery::new(
                    Currency::EUR,
                    Currency::GBP,
                    on,
                    FxConversionPolicy::CashflowDate,
                ))
                .unwrap();
            assert!((before.rate - 0.88).abs() < 1e-12);
        }
        match update {
            "batch" => matrix
                .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
                .unwrap(),
            _ => matrix
                .set_quote_on(Currency::EUR, Currency::USD, date, policy, 1.20)
                .unwrap(),
        }
        for (from, to, expected) in [
            (Currency::EUR, Currency::GBP, 0.96),
            (Currency::GBP, Currency::EUR, 1.041_666_666_666_666_7),
        ] {
            let after = matrix
                .rate(FxQuery::new(
                    from,
                    to,
                    date,
                    FxConversionPolicy::CashflowDate,
                ))
                .unwrap();
            assert!((after.rate - expected).abs() < 1e-12, "{update}: {after:?}");
            assert!(after.triangulated);
        }
        let other = matrix
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                other_date,
                FxConversionPolicy::CashflowDate,
            ))
            .unwrap();
        assert!((other.rate - other_expected).abs() < 1e-12);
        assert_eq!(
            matrix
                .rate(FxQuery::new(
                    Currency::GBP,
                    Currency::USD,
                    date,
                    FxConversionPolicy::CashflowDate
                ))
                .unwrap()
                .rate,
            1.25
        );
    }
}

#[test]
fn fx_quote_update_prevents_inflight_cross_from_repopulating_cache() {
    use std::sync::Barrier;

    struct BlockingFx {
        entered: Arc<Barrier>,
        resume: Arc<Barrier>,
        calls: AtomicUsize,
    }

    impl FxProvider for BlockingFx {
        fn get_revision(&self) -> Option<u64> {
            Some(0)
        }

        fn rate(
            &self,
            from: Currency,
            to: Currency,
            _: Date,
            _: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            if (from, to) != (Currency::USD, Currency::GBP) {
                return Err(finstack_quant_core::InputError::NotFound {
                    id: format!("FX:{from}->{to}"),
                }
                .into());
            }
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                self.entered.wait();
                self.resume.wait();
            }
            Ok(0.8)
        }
    }

    let entered = Arc::new(Barrier::new(2));
    let resume = Arc::new(Barrier::new(2));
    let matrix = Arc::new(FxMatrix::new(
        Arc::new(BlockingFx {
            entered: Arc::clone(&entered),
            resume: Arc::clone(&resume),
            calls: AtomicUsize::new(0),
        }),
        Some(Currency::USD),
    ));
    let date = Date::from_calendar_date(2025, time::Month::January, 2).unwrap();
    let query = FxQuery::new(
        Currency::EUR,
        Currency::GBP,
        date,
        FxConversionPolicy::CashflowDate,
    );
    matrix
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .unwrap();
    let reader = Arc::clone(&matrix);
    let task = std::thread::spawn(move || reader.rate(query).unwrap());
    entered.wait();
    matrix
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
        .unwrap();
    resume.wait();
    task.join().unwrap();
    let after = matrix.rate(query).unwrap();
    assert!((after.rate - 0.96).abs() < 1e-12, "{after:?}");
}

#[test]
fn fx_matrix_cache_distinguishes_query_date_and_policy() {
    use FxConversionPolicy::{CashflowDate, PeriodEnd};
    let matrix = eur_usd_observations(
        FxConfig::new(None),
        &[
            (1, CashflowDate, 1.10),
            (2, CashflowDate, 1.20),
            (1, PeriodEnd, 1.15),
            (2, PeriodEnd, 1.25),
        ],
    );
    let jan_1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let jan_2 = Date::from_calendar_date(2025, time::Month::January, 2).unwrap();

    let cashflow_jan_1 = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    let cashflow_jan_2 = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            jan_2,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    let period_end_jan_1 = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::PeriodEnd,
        ))
        .unwrap();

    assert!((cashflow_jan_1.rate - 1.10).abs() < 1e-12);
    assert!((cashflow_jan_2.rate - 1.20).abs() < 1e-12);
    assert!((period_end_jan_1.rate - 1.15).abs() < 1e-12);
    assert_eq!(
        matrix
            .rate(FxQuery::new(Currency::EUR, Currency::USD, jan_2, PeriodEnd))
            .unwrap()
            .rate,
        1.25
    );
}

#[test]
fn fx_matrix_set_quote_on_overrides_only_the_seeded_date() {
    let matrix = eur_usd_observations(
        FxConfig::new(None),
        &[
            (1, FxConversionPolicy::CashflowDate, 1.10),
            (2, FxConversionPolicy::CashflowDate, 1.11),
        ],
    );
    let jan_1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let jan_2 = Date::from_calendar_date(2025, time::Month::January, 2).unwrap();

    // Seed only Jan 1; unlike set_quotes this must NOT shadow the provider for
    // other dates.
    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
            9.99,
        )
        .expect("date-scoped seed");

    let r1 = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    let r2 = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            jan_2,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();

    assert!(
        (r1.rate - 9.99).abs() < 1e-12,
        "seeded date uses the override"
    );
    assert!(
        (r2.rate - 1.11).abs() < 1e-12,
        "other dates still use the date-aware provider, not the override"
    );
}

const JANUARY_OBSERVATIONS: [(u8, FxConversionPolicy, f64); 28] = [
    (1, FxConversionPolicy::CashflowDate, 1.10),
    (2, FxConversionPolicy::CashflowDate, 1.11),
    (3, FxConversionPolicy::CashflowDate, 1.12),
    (4, FxConversionPolicy::CashflowDate, 1.13),
    (5, FxConversionPolicy::CashflowDate, 1.14),
    (6, FxConversionPolicy::CashflowDate, 1.15),
    (7, FxConversionPolicy::CashflowDate, 1.16),
    (8, FxConversionPolicy::CashflowDate, 1.17),
    (9, FxConversionPolicy::CashflowDate, 1.18),
    (10, FxConversionPolicy::CashflowDate, 1.19),
    (11, FxConversionPolicy::CashflowDate, 1.20),
    (12, FxConversionPolicy::CashflowDate, 1.21),
    (13, FxConversionPolicy::CashflowDate, 1.22),
    (14, FxConversionPolicy::CashflowDate, 1.23),
    (15, FxConversionPolicy::CashflowDate, 1.24),
    (16, FxConversionPolicy::CashflowDate, 1.25),
    (17, FxConversionPolicy::CashflowDate, 1.26),
    (18, FxConversionPolicy::CashflowDate, 1.27),
    (19, FxConversionPolicy::CashflowDate, 1.28),
    (20, FxConversionPolicy::CashflowDate, 1.29),
    (21, FxConversionPolicy::CashflowDate, 1.30),
    (22, FxConversionPolicy::CashflowDate, 1.31),
    (23, FxConversionPolicy::CashflowDate, 1.32),
    (24, FxConversionPolicy::CashflowDate, 1.33),
    (25, FxConversionPolicy::CashflowDate, 1.34),
    (26, FxConversionPolicy::CashflowDate, 1.35),
    (27, FxConversionPolicy::CashflowDate, 1.36),
    (28, FxConversionPolicy::CashflowDate, 1.37),
];

#[test]
fn fx_matrix_pinned_quote_survives_cache_pressure() {
    let matrix = eur_usd_observations(
        FxConfig {
            pivot_currency: None,
            cache_capacity: 2,
        },
        &JANUARY_OBSERVATIONS,
    );
    let jan_1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
            9.99,
        )
        .expect("pin a fixing");

    // Flood the observed cache far past its capacity with other dates.
    for day in 2..=28 {
        let d = Date::from_calendar_date(2025, time::Month::January, day).unwrap();
        let _ = matrix
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::USD,
                d,
                FxConversionPolicy::CashflowDate,
            ))
            .unwrap();
    }

    // The pinned fixing must still win for its own date — it is not evictable.
    let r = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    assert!(
        (r.rate - 9.99).abs() < 1e-12,
        "pinned fixing must survive cache pressure, got {}",
        r.rate
    );

    // The reciprocal of the pinned fixing is served too.
    let rev = matrix
        .rate(FxQuery::new(
            Currency::USD,
            Currency::EUR,
            jan_1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    assert!(
        (rev.rate - 0.100_100_100_100_100_09).abs() < 1e-12,
        "pinned reciprocal served, got {}",
        rev.rate
    );
}

#[test]
fn fx_matrix_explicit_quote_survives_cache_pressure() {
    // Regression: a pair-global `set_quotes` (e.g. a pegged currency) must never
    // be evicted under cache pressure. It used to share the bounded provider
    // cache and could be silently dropped past `cache_capacity` distinct pairs,
    // after which the matrix would fall through to the provider and return a
    // *different* rate — a silent mispricing.
    let matrix = eur_usd_observations(
        FxConfig {
            pivot_currency: None,
            cache_capacity: 2,
        },
        &JANUARY_OBSERVATIONS,
    );
    // Pin a constant, date-independent peg.
    matrix
        .set_quotes(&[(Currency::EUR, Currency::USD, 9.99)])
        .expect("pin a pair-global peg");

    // Flood the observed cache far past its capacity with other dates.
    for day in 2..=28 {
        let d = Date::from_calendar_date(2025, time::Month::January, day).unwrap();
        let _ = matrix
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::USD,
                d,
                FxConversionPolicy::CashflowDate,
            ))
            .unwrap();
    }

    // The peg must still win for every date — it is not evictable.
    let jan_1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let r = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    assert!(
        (r.rate - 9.99).abs() < 1e-12,
        "pair-global peg must survive cache pressure, got {}",
        r.rate
    );
}

#[test]
fn fx_matrix_try_with_config_rejects_zero_capacity() {
    let err = FxMatrix::with_config(
        quoted_provider(&[(Currency::EUR, Currency::USD, 1.0)]),
        FxConfig {
            pivot_currency: Some(Currency::USD),
            cache_capacity: 0,
        },
    )
    .err()
    .expect("zero-capacity cache should be rejected by the strict constructor");

    assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
}

#[test]
fn fx_matrix_set_quote_rejects_invalid_rates_without_mutating_state() {
    let matrix = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);

    let err = matrix
        .set_quotes(&[(Currency::GBP, Currency::USD, 0.0)])
        .expect_err("non-positive FX rate should be rejected");
    assert!(matches!(err, finstack_quant_core::Error::Input(_)));

    let jan_1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let lookup = matrix.rate(FxQuery::new(
        Currency::GBP,
        Currency::USD,
        jan_1,
        FxConversionPolicy::CashflowDate,
    ));
    assert!(
        lookup.is_err(),
        "rejecting an explicit quote should leave the matrix without that quote"
    );
}

#[test]
fn with_bumped_rate_invalidates_cached_crosses() {
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[
            (Currency::GBP, Currency::USD, 1.25),
            (Currency::USD, Currency::EUR, 0.90),
        ])
        .expect("pivot legs");
    let matrix = FxMatrix::with_config(Arc::new(provider), FxConfig::new(Some(Currency::USD)))
        .expect("valid FxConfig");
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    let original_cross = matrix
        .rate(FxQuery::new(
            Currency::GBP,
            Currency::EUR,
            as_of,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;
    let bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::USD,
                Currency::EUR,
                as_of,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.10,
        )
        .unwrap();
    let bumped_cross = bumped
        .rate(FxQuery::new(
            Currency::GBP,
            Currency::EUR,
            as_of,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;

    assert!((original_cross - 1.125).abs() < 1e-12);
    assert!((bumped_cross - 1.2375).abs() < 1e-12);
}

#[test]
fn bumped_quote_providers_survive_context_snapshots_in_both_directions_and_crosses() {
    use finstack_quant_core::market_data::context::MarketContext;

    let on = Date::from_ordinal_date(2025, 1).expect("date");
    for (from, to, baseline, (expected, reverse)) in [
        (
            Currency::EUR,
            Currency::USD,
            1.1,
            (1.21, 0.826_446_280_991_735_6),
        ),
        (
            Currency::USD,
            Currency::EUR,
            0.909_090_909_090_909_1,
            (1.0, 1.0),
        ),
        (
            Currency::EUR,
            Currency::GBP,
            0.846_153_846_153_846_1,
            (0.930_769_230_769_230_8, 1.074_380_165_289_256_2),
        ),
    ] {
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[
                (Currency::EUR, Currency::USD, 1.1),
                (Currency::GBP, Currency::USD, 1.3),
            ])
            .expect("snapshot quotes");
        let matrix = FxMatrix::new(Arc::new(provider), Some(Currency::USD));
        let query = FxQuery::new(from, to, on, FxConversionPolicy::CashflowDate);
        assert!((matrix.rate(query).expect("base").rate - baseline).abs() < 1e-12);
        let bumped = matrix
            .with_bumped_rate(
                finstack_quant_core::money::fx::FxQuery::new(
                    from,
                    to,
                    on,
                    finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                ),
                0.1,
            )
            .expect("FX shock");
        assert!((bumped.rate(query).expect("shock").rate - expected).abs() < 1e-12);
        let context = MarketContext::new().insert_fx(bumped);
        let json = serde_json::to_string(&context).expect("context snapshot");
        let restored: MarketContext = serde_json::from_str(&json).expect("restore context");
        let fx = restored.fx_required().expect("restored FX");
        for date in [on, Date::from_ordinal_date(2025, 182).expect("later date")] {
            assert!(
                (fx.rate(FxQuery::new(
                    from,
                    to,
                    date,
                    FxConversionPolicy::CashflowDate
                ))
                .expect("rate")
                .rate
                    - expected)
                    .abs()
                    < 1e-12
            );
            assert!(
                (fx.rate(FxQuery::new(
                    to,
                    from,
                    date,
                    FxConversionPolicy::CashflowDate
                ))
                .expect("inverse")
                .rate
                    - reverse)
                    .abs()
                    < 1e-12
            );
        }
        assert!(
            (fx.rate(FxQuery::new(
                Currency::GBP,
                Currency::USD,
                on,
                FxConversionPolicy::CashflowDate
            ))
            .expect("untouched pair")
            .rate
                - 1.3)
                .abs()
                < 1e-12
        );

        // Restored provider snapshots must remain lower authority than new
        // scoped fixings and pair-global caller overrides.
        fx.set_quote_on(from, to, on, FxConversionPolicy::CashflowDate, 2.0)
            .expect("pinned fixing");
        assert!(
            (fx.rate(FxQuery::new(from, to, on, FxConversionPolicy::CashflowDate))
                .expect("pinned rate")
                .rate
                - 2.0)
                .abs()
                < 1e-12
        );
        fx.set_quotes(&[(from, to, 3.0)]).expect("global override");
        // The pinned fixing keeps its scope; the global override answers every
        // other date ahead of the restored provider quotes.
        assert!(
            (fx.rate(FxQuery::new(from, to, on, FxConversionPolicy::CashflowDate))
                .expect("pinned rate")
                .rate
                - 2.0)
                .abs()
                < 1e-12
        );
        let next = on.next_day().expect("next date");
        assert!(
            (fx.rate(FxQuery::new(
                from,
                to,
                next,
                FxConversionPolicy::CashflowDate
            ))
            .expect("global rate")
            .rate
                - 3.0)
                .abs()
                < 1e-12
        );
    }
}

#[test]
fn derived_bump_snapshot_respects_explicit_source_legs() {
    use finstack_quant_core::market_data::context::MarketContext;

    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[
            (Currency::EUR, Currency::USD, 1.1),
            (Currency::GBP, Currency::USD, 1.3),
        ])
        .expect("provider quotes");
    let matrix = FxMatrix::new(Arc::new(provider), Some(Currency::USD));
    matrix
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])
        .expect("authoritative pivot leg");
    let bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                on,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.1,
        )
        .expect("cross shock");
    let context = MarketContext::new().insert_fx(bumped);
    let json = serde_json::to_string(&context).expect("snapshot");
    let restored: MarketContext = serde_json::from_str(&json).expect("restore");
    let actual = restored
        .fx_required()
        .expect("FX")
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::GBP,
            on,
            FxConversionPolicy::CashflowDate,
        ))
        .expect("restored cross")
        .rate;
    assert!((actual - 1.015_384_615_384_615_3).abs() < 1e-12);
}

#[test]
fn bumped_global_quotes_and_derived_crosses_survive_context_snapshots() {
    use finstack_quant_core::market_data::context::MarketContext;

    let on = Date::from_ordinal_date(2025, 1).expect("date");
    for (from, to, baseline, (expected, reverse)) in [
        (
            Currency::EUR,
            Currency::USD,
            1.1,
            (1.21, 0.826_446_280_991_735_6),
        ),
        (
            Currency::USD,
            Currency::EUR,
            0.909_090_909_090_909_1,
            (1.0, 1.0),
        ),
        (
            Currency::EUR,
            Currency::GBP,
            0.846_153_846_153_846_1,
            (0.930_769_230_769_230_8, 1.074_380_165_289_256_2),
        ),
    ] {
        let matrix = FxMatrix::new(Arc::new(SimpleFxProvider::new()), Some(Currency::USD));
        matrix
            .set_quotes(&[
                (Currency::EUR, Currency::USD, 1.1),
                (Currency::GBP, Currency::USD, 1.3),
            ])
            .expect("authoritative quotes");
        let query = FxQuery::new(from, to, on, FxConversionPolicy::CashflowDate);
        assert!((matrix.rate(query).expect("base").rate - baseline).abs() < 1e-12);
        let bumped = matrix
            .with_bumped_rate(
                finstack_quant_core::money::fx::FxQuery::new(
                    from,
                    to,
                    on,
                    finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                ),
                0.1,
            )
            .expect("shock");
        let context = MarketContext::new().insert_fx(bumped);
        let json = serde_json::to_string(&context).expect("snapshot");
        let restored: MarketContext = serde_json::from_str(&json).expect("restore");
        let fx = restored.fx_required().expect("FX");
        assert!(
            (fx.rate(FxQuery::new(from, to, on, FxConversionPolicy::CashflowDate))
                .expect("restored rate")
                .rate
                - expected)
                .abs()
                < 1e-12
        );
        assert!(
            (fx.rate(FxQuery::new(to, from, on, FxConversionPolicy::CashflowDate))
                .expect("inverse")
                .rate
                - reverse)
                .abs()
                < 1e-12
        );
    }
}

#[test]
fn global_cross_bump_persists_when_reference_date_has_a_direct_pinned_target() {
    use finstack_quant_core::market_data::context::MarketContext;

    let reference = Date::from_ordinal_date(2025, 1).expect("reference date");
    let later = Date::from_ordinal_date(2025, 182).expect("later date");
    let matrix = FxMatrix::new(Arc::new(SimpleFxProvider::new()), Some(Currency::USD));
    matrix
        .set_quotes(&[
            (Currency::EUR, Currency::USD, 1.1),
            (Currency::USD, Currency::GBP, 0.8),
        ])
        .expect("static global pivot legs");
    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::GBP,
            reference,
            FxConversionPolicy::CashflowDate,
            2.0,
        )
        .expect("direct reference fixing");
    let bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                reference,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.1,
        )
        .expect("shock validated against the direct fixing");
    assert!(
        (bumped
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                later,
                FxConversionPolicy::CashflowDate
            ))
            .expect("live global cross")
            .rate
            - 0.968)
            .abs()
            < 1e-12
    );
    let json = serde_json::to_string(&MarketContext::new().insert_fx(bumped)).expect("snapshot");
    let restored: MarketContext = serde_json::from_str(&json).expect("restore");
    let fx = restored.fx_required().expect("FX");
    use FxConversionPolicy::{CashflowDate, PeriodEnd};
    for (on, policy, (expected, reverse)) in [
        (reference, CashflowDate, (2.2, 0.454_545_454_545_454_53)),
        (reference, PeriodEnd, (0.968, 1.033_057_851_239_669_3)),
        (later, CashflowDate, (0.968, 1.033_057_851_239_669_3)),
        (later, PeriodEnd, (0.968, 1.033_057_851_239_669_3)),
    ] {
        assert!(
            (fx.rate(FxQuery::new(Currency::EUR, Currency::GBP, on, policy))
                .expect("restored cross")
                .rate
                - expected)
                .abs()
                < 1e-12
        );
        assert!(
            (fx.rate(FxQuery::new(Currency::GBP, Currency::EUR, on, policy))
                .expect("restored inverse")
                .rate
                - reverse)
                .abs()
                < 1e-12
        );
    }
}

#[test]
fn bumped_pinned_crosses_retain_each_date_policy_and_quote_authority() {
    use finstack_quant_core::market_data::context::MarketContext;

    let dates = [
        Date::from_ordinal_date(2025, 1).expect("first date"),
        Date::from_ordinal_date(2025, 182).expect("second date"),
    ];
    let policies = [
        FxConversionPolicy::CashflowDate,
        FxConversionPolicy::PeriodEnd,
    ];
    // Each table has EUR/GBP and GBP/EUR rows. Columns follow the
    // four dated scopes below. Each entry gives the base, shocked and
    // opposite-direction shocked quote from the independent worksheet.
    let global = [
        [
            (0.5, 0.55, 1.818_181_818_181_818_1),
            (0.781, 0.859_1, 1.164_008_846_467_233_1),
            (0.88, 0.968, 1.033_057_851_239_669_3),
            (0.891, 0.980_1, 1.020_304_050_607_080_8),
        ],
        [
            (2.0, 2.2, 0.454_545_454_545_454_53),
            (1.280_409_731_113_956_4, 1.408_450_704_225_352, 0.71),
            (1.136_363_636_363_636_5, 1.25, 0.8),
            (1.122_334_455_667_789, 1.234_567_901_234_567_8, 0.81),
        ],
    ];
    let pinned = [
        [
            (0.5, 0.55, 1.818_181_818_181_818_1),
            (0.859_1, 0.945_01, 1.058_189_860_424_757_5),
            (1.04, 1.144, 0.874_125_874_125_874_2),
            (1.061_1, 1.167_21, 0.856_743_859_288_388_6),
        ],
        [
            (2.0, 2.2, 0.454_545_454_545_454_53),
            (1.164_008_846_467_233_1, 1.280_409_731_113_956_4, 0.781),
            (
                0.961_538_461_538_461_6,
                1.057_692_307_692_307_7,
                0.945_454_545_454_545_4,
            ),
            (
                0.942_418_245_217_227_4,
                1.036_660_069_738_95,
                0.964_636_363_636_363_6,
            ),
        ],
    ];
    let direct = [
        [
            (0.5, 0.55, 1.818_181_818_181_818_1),
            (1.5, 1.65, 0.606_060_606_060_606_1),
            (1.5, 1.65, 0.606_060_606_060_606_1),
            (1.5, 1.65, 0.606_060_606_060_606_1),
        ],
        [
            (2.0, 2.2, 0.454_545_454_545_454_53),
            (
                0.666_666_666_666_666_6,
                0.733_333_333_333_333_3,
                1.363_636_363_636_363_5,
            ),
            (
                0.666_666_666_666_666_6,
                0.733_333_333_333_333_3,
                1.363_636_363_636_363_5,
            ),
            (
                0.666_666_666_666_666_6,
                0.733_333_333_333_333_3,
                1.363_636_363_636_363_5,
            ),
        ],
    ];
    let scopes = [
        (dates[0], policies[0], 1.2, 0.7),
        (dates[0], policies[1], 1.21, 0.71),
        (dates[1], policies[0], 1.3, 0.8),
        (dates[1], policies[1], 1.31, 0.81),
    ];
    for (first_leg_source, [eur_gbp, gbp_eur]) in [
        ("global", global),
        ("provider", pinned),
        ("pinned", pinned),
        ("direct_provider", direct),
    ] {
        for (from, to, controls) in [
            (Currency::EUR, Currency::GBP, eur_gbp),
            (Currency::GBP, Currency::EUR, gbp_eur),
        ] {
            let provider = SimpleFxProvider::new();
            if matches!(first_leg_source, "provider" | "direct_provider") {
                provider
                    .set_quotes(&[
                        (Currency::EUR, Currency::USD, 1.1),
                        (Currency::USD, Currency::GBP, 0.8),
                    ])
                    .expect("provider pivot legs");
            }
            if first_leg_source == "direct_provider" {
                provider
                    .set_quotes(&[(Currency::EUR, Currency::GBP, 1.5)])
                    .expect("direct provider cross outranks scoped pivot legs");
            }
            let matrix = FxMatrix::new(Arc::new(provider), Some(Currency::USD));
            if first_leg_source == "global" {
                matrix
                    .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
                    .expect("global pivot leg");
            }
            for (on, policy, first, second) in scopes {
                if first_leg_source != "global" {
                    matrix
                        .set_quote_on(Currency::EUR, Currency::USD, on, policy, first)
                        .expect("scoped first leg");
                }
                matrix
                    .set_quote_on(Currency::USD, Currency::GBP, on, policy, second)
                    .expect("scoped second leg");
            }
            // The reference date is a direct pinned target rather than a
            // triangulated cross. Other scopes must still retain their shock,
            // and the opposite stored orientation must retain its authority.
            matrix
                .set_quote_on(Currency::GBP, Currency::EUR, dates[0], policies[0], 2.0)
                .expect("direct scoped cross");
            for ((on, policy, _, _), (baseline, _, _)) in scopes.into_iter().zip(controls) {
                let raw = matrix
                    .rate(FxQuery::new(from, to, on, policy))
                    .expect("source scoped rate");
                assert!((raw.rate - baseline).abs() < 1e-12);
            }
            let bumped = matrix
                .with_bumped_rate(
                    finstack_quant_core::money::fx::FxQuery::new(
                        from,
                        to,
                        dates[0],
                        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                    ),
                    0.1,
                )
                .expect("scoped cross shock");
            let context = MarketContext::new().insert_fx(bumped);
            let json = serde_json::to_string(&context).expect("snapshot");
            let restored: MarketContext = serde_json::from_str(&json).expect("restore");
            let fx = restored.fx_required().expect("restored FX");
            for ((on, policy, _, _), (_, expected, reverse)) in scopes.into_iter().zip(controls) {
                let query = FxQuery::new(from, to, on, policy);
                let inverse = FxQuery::new(to, from, on, policy);
                assert!((fx.rate(query).expect("scoped rate").rate - expected).abs() < 1e-12);
                assert!(
                    (fx.rate(inverse).expect("scoped reciprocal").rate - reverse).abs() < 1e-12
                );
            }
            fx.set_quote_on(to, from, dates[1], policies[0], 4.0)
                .expect("new scoped inverse override");
            assert_eq!(
                fx.rate(FxQuery::new(to, from, dates[1], policies[0]))
                    .expect("new scoped override")
                    .rate,
                4.0
            );
            assert_eq!(
                fx.rate(FxQuery::new(from, to, dates[1], policies[0]))
                    .expect("new scoped override reciprocal")
                    .rate,
                0.25
            );
            fx.set_quotes(&[(to, from, 5.0)])
                .expect("new global inverse override");
            // The scoped override keeps its scope (record 013 #3); the global
            // override answers the other policy ahead of provider snapshots.
            assert_eq!(
                fx.rate(FxQuery::new(from, to, dates[1], policies[0]))
                    .expect("scoped")
                    .rate,
                0.25
            );
            assert_eq!(
                fx.rate(FxQuery::new(from, to, dates[1], policies[1]))
                    .expect("global")
                    .rate,
                0.2
            );
        }
    }
}

#[test]
fn shocked_scoped_crosses_are_frozen_against_later_provider_quotes() {
    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let provider = Arc::new(SimpleFxProvider::new());
    let matrix = FxMatrix::new(
        Arc::clone(&provider) as Arc<dyn FxProvider>,
        Some(Currency::USD),
    );
    matrix
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .expect("global first leg");
    matrix
        .set_quote_on(
            Currency::USD,
            Currency::GBP,
            on,
            FxConversionPolicy::CashflowDate,
            0.8,
        )
        .expect("scoped second leg");
    let bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                on,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.1,
        )
        .expect("cross shock");
    let state = bumped.get_serializable_state().expect("stable FX state");
    assert!(
        state
            .provider_pinned_quotes
            .iter()
            .any(|&(from, to, date, policy, rate)| {
                from == Currency::EUR
                    && to == Currency::GBP
                    && date == on
                    && policy == FxConversionPolicy::CashflowDate
                    && (rate - 0.968).abs() < 1e-12
            })
    );
    // The scenario is frozen: a direct quote published to the original
    // provider afterwards reaches the base matrix but not the shock.
    provider
        .set_quotes(&[(Currency::EUR, Currency::GBP, 2.0)])
        .expect("new direct provider quote");
    let query = FxQuery::new(
        Currency::EUR,
        Currency::GBP,
        on,
        FxConversionPolicy::CashflowDate,
    );
    assert_eq!(matrix.rate(query).expect("live base rate").rate, 2.0);
    assert!((bumped.rate(query).expect("frozen shocked rate").rate - 0.968).abs() < 1e-12);
}

#[test]
fn fx_bumps_reject_overflowing_static_scopes_outside_the_reference_date() {
    let reference = Date::from_ordinal_date(2025, 1).expect("reference date");
    let later = Date::from_ordinal_date(2025, 182).expect("later scope");
    for (first, second) in [(1e300, 1e300), (8.988465674311579e+307, 0.8)] {
        // Provider baseline legs remain below the exceptional pinned scope.
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[
                (Currency::EUR, Currency::USD, 1.1),
                (Currency::USD, Currency::GBP, 0.8),
            ])
            .expect("valid reference legs");
        let matrix = FxMatrix::new(Arc::new(provider), Some(Currency::USD));
        matrix
            .set_quote_on(
                Currency::EUR,
                Currency::USD,
                later,
                FxConversionPolicy::PeriodEnd,
                first,
            )
            .expect("finite first scoped leg");
        matrix
            .set_quote_on(
                Currency::USD,
                Currency::GBP,
                later,
                FxConversionPolicy::PeriodEnd,
                second,
            )
            .expect("finite second scoped leg");
        assert!(
            (matrix
                .rate(FxQuery::new(
                    Currency::EUR,
                    Currency::GBP,
                    reference,
                    FxConversionPolicy::CashflowDate
                ))
                .expect("valid reference")
                .rate
                - 0.88)
                .abs()
                < 1e-12
        );
        assert!(
            matrix
                .with_bumped_rate(
                    finstack_quant_core::money::fx::FxQuery::new(
                        Currency::EUR,
                        Currency::GBP,
                        reference,
                        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate
                    ),
                    9.0
                )
                .is_err()
        );
        assert!(
            serde_json::to_string(&matrix.get_serializable_state().expect("stable FX state"))
                .is_ok()
        );
    }
}

#[test]
fn scoped_provider_snapshot_field_is_required() {
    let matrix = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
    let mut state = serde_json::to_value(matrix.get_serializable_state().expect("stable FX state"))
        .expect("snapshot");
    state
        .as_object_mut()
        .expect("object")
        .remove("provider_pinned_quotes");
    assert!(
        serde_json::from_value::<finstack_quant_core::money::fx::FxMatrixState>(state).is_err()
    );
}

#[test]
fn overflowing_shock_fails_at_construction_and_frozen_shocks_ignore_later_updates() {
    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let query = FxQuery::new(
        Currency::EUR,
        Currency::USD,
        on,
        FxConversionPolicy::CashflowDate,
    );
    let huge = SimpleFxProvider::new();
    huge.set_quotes(&[(Currency::EUR, Currency::USD, f64::MAX)])
        .expect("finite positive quote");
    let error = FxMatrix::new(Arc::new(huge), None)
        .with_bumped_rate(query, 0.1)
        .err()
        .expect("shocked rate overflows");
    assert!(matches!(
        error,
        finstack_quant_core::Error::Input(finstack_quant_core::InputError::InvalidFxRate { .. })
    ));

    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .expect("initial quote");
    let matrix = FxMatrix::new(Arc::clone(&provider) as Arc<dyn FxProvider>, None);
    let bumped = matrix.with_bumped_rate(query, 0.1).expect("valid shock");
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, f64::MAX)])
        .expect("finite positive provider update");
    assert_eq!(
        bumped.rate(query).expect("frozen rate").rate,
        1.210_000_000_000_000_2
    );
    let state = bumped.get_serializable_state().expect("frozen state");
    assert!(serde_json::to_string(&state).is_ok());
}

#[test]
fn cross_shock_overflow_is_not_replaced_by_unshocked_triangulation() {
    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[
            (Currency::EUR, Currency::GBP, f64::MAX),
            (Currency::EUR, Currency::USD, 1.1),
            (Currency::USD, Currency::GBP, 0.8),
        ])
        .expect("finite positive quotes");
    let matrix = FxMatrix::new(Arc::new(provider), Some(Currency::USD));
    let error = matrix
        .with_bumped_rate(
            FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                on,
                FxConversionPolicy::CashflowDate,
            ),
            0.1,
        )
        .err()
        .expect("invalid direct shocked rate must not fall back to unshocked pivot legs");
    assert!(matches!(
        error,
        finstack_quant_core::Error::Input(finstack_quant_core::InputError::InvalidFxRate { .. })
    ));
}

#[test]
fn triangulation_missing_leg_only_queries_provider_once_per_leg() {
    struct CountingMissingFx {
        calls: AtomicUsize,
    }

    impl FxProvider for CountingMissingFx {
        fn rate(
            &self,
            from: Currency,
            to: Currency,
            _on: Date,
            _policy: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Err(finstack_quant_core::InputError::NotFound {
                id: format!("FX:{from}->{to}"),
            }
            .into())
        }

        fn get_revision(&self) -> Option<u64> {
            Some(0)
        }
    }

    let provider = Arc::new(CountingMissingFx {
        calls: AtomicUsize::new(0),
    });
    let matrix = FxMatrix::with_config(
        Arc::<CountingMissingFx>::clone(&provider),
        FxConfig::new(Some(Currency::USD)),
    )
    .expect("valid FxConfig");
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    let result = matrix.rate(FxQuery::new(
        Currency::GBP,
        Currency::EUR,
        as_of,
        FxConversionPolicy::CashflowDate,
    ));
    assert!(
        matches!(
            result,
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::FxTriangulationFailed { .. }
            ))
        ),
        "a missing pivot leg reports the failed route"
    );
    assert_eq!(
        provider.calls.load(Ordering::Relaxed),
        2,
        "lookup should perform one direct probe and one first-leg probe, without a duplicate retry"
    );
}

#[test]
fn fx_triangulation_honors_pinned_leg() {
    // Provider knows both pivot legs; a pinned EUR→USD fixing must override the
    // provider's leg inside triangulation, exactly as it does for direct
    // lookups — otherwise the cross contradicts the pinned fixing (internal
    // triangular arbitrage on the same date/policy).
    let matrix = FxMatrix::with_config(
        quoted_provider(&[
            (Currency::EUR, Currency::USD, 1.10),
            (Currency::USD, Currency::GBP, 0.80),
        ]),
        FxConfig::new(Some(Currency::USD)),
    )
    .expect("valid FxConfig");
    let jan_1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
            1.25,
        )
        .expect("pin EUR->USD fixing");

    let cross = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::GBP,
            jan_1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();

    let pinned_product = 1.0;
    let provider_product = 0.88;
    assert!(
        (cross.rate - pinned_product).abs() < 1e-12,
        "cross must use the pinned leg: expected {pinned_product}, got {}",
        cross.rate
    );
    assert!(
        (cross.rate - provider_product).abs() > 1e-6,
        "cross must not silently use the provider leg over the pinned fixing"
    );
    assert!(cross.triangulated, "cross is derived via the pivot");

    // Direct lookup of the pinned leg agrees with the leg used in the cross.
    let leg = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    assert!((leg.rate - 1.25).abs() < 1e-12);
}

#[test]
fn fx_triangulation_succeeds_when_leg_exists_only_as_pinned_quote() {
    // Provider has no EUR→USD leg at all; the pinned fixing must be enough for
    // triangulation to succeed.
    let matrix = FxMatrix::with_config(
        quoted_provider(&[(Currency::USD, Currency::GBP, 0.80)]),
        FxConfig::new(Some(Currency::USD)),
    )
    .expect("valid FxConfig");
    let jan_1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::USD,
            jan_1,
            FxConversionPolicy::CashflowDate,
            1.25,
        )
        .expect("pin EUR->USD fixing");

    let cross = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::GBP,
            jan_1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    assert!(
        (cross.rate - 1.0).abs() < 1e-12,
        "triangulation must succeed via the pinned leg, got {}",
        cross.rate
    );
    assert!(cross.triangulated);
}

#[test]
fn fx_triangulated_flag_is_stable_across_repeat_queries() {
    // Regression: the first lookup of a missing cross returned
    // `triangulated: true` and cached the derived rate; the second identical
    // query hit the observed cache and flipped to `triangulated: false`.
    // Stamped metadata must not depend on call history.
    let matrix = FxMatrix::with_config(
        quoted_provider(&[
            (Currency::EUR, Currency::USD, 1.10),
            (Currency::USD, Currency::GBP, 0.80),
        ]),
        FxConfig::new(Some(Currency::USD)),
    )
    .expect("valid FxConfig");
    let jan_1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let query = FxQuery::new(
        Currency::EUR,
        Currency::GBP,
        jan_1,
        FxConversionPolicy::CashflowDate,
    );

    let first = matrix.rate(query).unwrap();
    let second = matrix.rate(query).unwrap();

    assert!(first.triangulated, "first lookup is derived via the pivot");
    assert!(
        second.triangulated,
        "repeat lookup must stamp the same provenance as the first"
    );
    assert!((first.rate - second.rate).abs() < 1e-15);
    assert!((first.rate - 0.88).abs() < 1e-12);
}

#[test]
fn with_bumped_rate_preserves_fx_term_structure() {
    // The bump is relative and per-date: a date-specific quote and the
    // all-date quote each move by the same factor, so the term structure
    // survives the shock.
    let d1 = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let d2 = Date::from_calendar_date(2025, time::Month::June, 1).unwrap();
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
        .expect("all-date quote");
    let matrix = FxMatrix::new(Arc::new(provider), None);
    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::USD,
            d1,
            FxConversionPolicy::CashflowDate,
            1.10,
        )
        .expect("date-specific quote");

    let bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::EUR,
                Currency::USD,
                d1,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.01,
        )
        .expect("valid bump");

    let r1 = bumped
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            d1,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;
    let r2 = bumped
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            d2,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;

    assert!((r1 - 1.111).abs() < 1e-12, "d1 bumped 1%, got {r1}");
    assert!((r2 - 1.212).abs() < 1e-12, "d2 bumped 1%, got {r2}");
    assert!(
        (r1 - r2).abs() > 1e-6,
        "bump must not flatten the FX term structure"
    );
}

#[test]
fn with_bumped_rate_rejects_invalid_bumps() {
    let matrix = FxMatrix::new(
        quoted_provider(&[(Currency::EUR, Currency::USD, 1.1)]),
        None,
    );
    let d = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    for bad in [f64::NAN, f64::INFINITY, -1.0, -2.0] {
        assert!(
            matrix
                .with_bumped_rate(
                    finstack_quant_core::money::fx::FxQuery::new(
                        Currency::EUR,
                        Currency::USD,
                        d,
                        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate
                    ),
                    bad
                )
                .is_err(),
            "bump_fraction {bad} must be rejected"
        );
    }
}

#[test]
fn set_quotes_is_atomic_on_invalid_entry() {
    let matrix = FxMatrix::new(
        quoted_provider(&[(Currency::EUR, Currency::USD, 1.10)]),
        None,
    );
    let d = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    let err = matrix.set_quotes(&[
        (Currency::EUR, Currency::USD, 1.25),
        (Currency::GBP, Currency::USD, 0.0),
    ]);
    assert!(err.is_err(), "invalid batch quote should fail");

    let rate = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            d,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;
    assert!(
        (rate - 1.10).abs() < 1e-12,
        "failed set_quotes batch must not insert earlier valid entries"
    );
}

#[test]
fn pinned_quote_outranks_pair_global_in_either_orientation() {
    let matrix = FxMatrix::new(
        quoted_provider(&[(Currency::EUR, Currency::USD, 1.10)]),
        None,
    );
    let d = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    matrix
        .set_quotes(&[(Currency::USD, Currency::EUR, 0.80)])
        .expect("valid reciprocal global quote");
    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::USD,
            d,
            FxConversionPolicy::CashflowDate,
            1.30,
        )
        .expect("valid pinned quote");

    let rate = matrix
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            d,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;

    assert_eq!(
        rate, 1.30,
        "the pinned direct quote outranks the global reciprocal"
    );
    let reverse = matrix
        .rate(FxQuery::new(
            Currency::USD,
            Currency::EUR,
            d,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;
    assert_eq!(
        reverse, 0.769_230_769_230_769_2,
        "the pinned reciprocal outranks the global direct quote"
    );
}

#[test]
fn fx_matrix_state_round_trips_pinned_quotes() {
    // After snapshot + restore, a pinned fixing must still win over the
    // provider for its (on, policy).
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("provider quote");
    let matrix = FxMatrix::new(Arc::new(provider), None);
    let fixing_date = Date::from_calendar_date(2025, time::Month::March, 14).unwrap();
    matrix
        .set_quote_on(
            Currency::EUR,
            Currency::USD,
            fixing_date,
            FxConversionPolicy::CashflowDate,
            1.2345,
        )
        .expect("valid pinned fixing");
    matrix
        .set_quotes(&[(Currency::GBP, Currency::USD, 1.25)])
        .expect("valid explicit quote");

    let state = matrix.get_serializable_state().expect("stable FX state");
    assert_eq!(state.pinned_quotes.len(), 1);

    // Serde round-trip too (the state is the persistence format).
    let json = serde_json::to_string(&state).unwrap();
    let state: finstack_quant_core::money::fx::FxMatrixState = serde_json::from_str(&json).unwrap();

    let restored = FxMatrix::from_state(&state).expect("restore");

    let pinned = restored
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            fixing_date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;
    assert!(
        (pinned - 1.2345).abs() < 1e-12,
        "restored pinned fixing must win over the provider, got {pinned}"
    );

    // Other dates still come from the provider.
    let other = Date::from_calendar_date(2025, time::Month::March, 17).unwrap();
    let provider_rate = restored
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            other,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;
    assert!((provider_rate - 1.10).abs() < 1e-12);

    // A snapshot that omits `pinned_quotes` is rejected rather than silently
    // restoring a matrix with no pinned fixings.
    let without_pinned = r#"{"config":{"pivot_currency":"USD","cache_capacity":256},"quotes":[],"provider_quotes":[],"provider_pinned_quotes":[]}"#;
    assert!(
        serde_json::from_str::<finstack_quant_core::money::fx::FxMatrixState>(without_pinned)
            .is_err(),
        "a state payload missing `pinned_quotes` must fail closed"
    );
}

#[test]
fn reciprocal_of_subnormal_rate_is_rejected() {
    // a pinned 1e-320 passed input checks but
    // its reciprocal overflowed to +inf. The reciprocal OUTPUT must be
    // validated (finite, positive).
    let matrix = FxMatrix::with_config(Arc::new(SimpleFxProvider::new()), FxConfig::new(None))
        .expect("valid FxConfig");
    matrix
        .set_quotes(&[(Currency::EUR, Currency::USD, 1e-320)])
        .expect("subnormal but positive quote is accepted at insert");
    let d = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();

    // Reverse-direction lookup goes through the reciprocal: 1/1e-320 = +inf,
    // which must now be rejected rather than served.
    let result = matrix.rate(FxQuery::new(
        Currency::USD,
        Currency::EUR,
        d,
        FxConversionPolicy::CashflowDate,
    ));
    assert!(
        result.is_err(),
        "infinite reciprocal must be rejected, got {result:?}"
    );
}

/// Provider-observed rates must not depend on which pair direction warmed the
/// bounded LRU first. Assertions are bit-exact because a tolerance would hide
/// the one-ulp nondeterminism this test guards.
#[test]
fn fx_observed_cache_is_order_independent_across_directions() {
    let date = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let rate = 31.528_877_897_691_935;

    let first = FxMatrix::new(
        quoted_provider(&[
            (Currency::USD, Currency::EUR, rate),
            (Currency::EUR, Currency::USD, 0.031_716_954_953_008_48),
        ]),
        None,
    );
    let _ = first
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    let first_forward = first
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    let first_reverse = first
        .rate(FxQuery::new(
            Currency::USD,
            Currency::EUR,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();

    let second = FxMatrix::new(
        quoted_provider(&[
            (Currency::USD, Currency::EUR, rate),
            (Currency::EUR, Currency::USD, 0.031_716_954_953_008_48),
        ]),
        None,
    );
    let _ = second
        .rate(FxQuery::new(
            Currency::USD,
            Currency::EUR,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    let second_forward = second
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();
    let second_reverse = second
        .rate(FxQuery::new(
            Currency::USD,
            Currency::EUR,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap();

    assert_eq!(first_forward.rate, 0.031_716_954_953_008_48);
    assert_eq!(first_reverse.rate, rate);
    assert_eq!(first_forward.rate, second_forward.rate);
    assert_eq!(first_reverse.rate, second_reverse.rate);
    assert_eq!(first_forward.triangulated, second_forward.triangulated);
    assert_eq!(first_reverse.triangulated, second_reverse.triangulated);
}

/// A cold provider lookup must return exactly what its subsequent cache hit
/// returns in both pair directions.
#[test]
fn fx_cold_and_warm_lookups_agree_bit_exactly() {
    let date = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let rate = 31.528_877_897_691_935;

    for (from, to) in [
        (Currency::EUR, Currency::USD),
        (Currency::USD, Currency::EUR),
    ] {
        let matrix = FxMatrix::new(
            quoted_provider(&[
                (Currency::USD, Currency::EUR, rate),
                (Currency::EUR, Currency::USD, 0.031_716_954_953_008_48),
            ]),
            None,
        );
        let cold = matrix
            .rate(FxQuery::new(
                from,
                to,
                date,
                FxConversionPolicy::CashflowDate,
            ))
            .unwrap();
        let warm = matrix
            .rate(FxQuery::new(
                from,
                to,
                date,
                FxConversionPolicy::CashflowDate,
            ))
            .unwrap();
        assert_eq!(cold.rate, warm.rate, "{from}->{to}");
        assert_eq!(cold.triangulated, warm.triangulated, "{from}->{to}");
    }
}

// Moved from production_audit.rs: pinned FX quotes and snapshot restore.
mod fx_pinned_precedence {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
    use finstack_quant_core::money::fx::{
        FxConversionPolicy, FxMatrix, FxProvider, FxQuery, SimpleFxProvider,
    };
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn pinned_fixing_precedes_global_source_in_routes_and_reciprocals() {
        let on = date!(2025 - 01 - 02);
        let matrix = FxMatrix::new(Arc::new(SimpleFxProvider::new()), Some(Currency::USD));
        matrix
            .set_quotes(&[(Currency::USD, Currency::EUR, 0.8)])
            .expect("global");
        matrix
            .set_quote_on(
                Currency::EUR,
                Currency::USD,
                on,
                FxConversionPolicy::CashflowDate,
                1.3,
            )
            .expect("pinned");
        let forward = matrix
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::USD,
                on,
                FxConversionPolicy::CashflowDate,
            ))
            .expect("forward")
            .rate;
        let reverse = matrix
            .rate(FxQuery::new(
                Currency::USD,
                Currency::EUR,
                on,
                FxConversionPolicy::CashflowDate,
            ))
            .expect("reverse")
            .rate;
        assert_eq!(forward, 1.3);
        assert_eq!(reverse, 0.769_230_769_230_769_2);
        matrix
            .set_quotes(&[(Currency::USD, Currency::GBP, 0.8)])
            .expect("pivot leg");
        let cross = matrix
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                on,
                FxConversionPolicy::CashflowDate,
            ))
            .expect("cross");
        assert!(
            (cross.rate - 1.04).abs() < 1e-12,
            "pivot legs must use the pinned fixing first: {}",
            cross.rate
        );
        assert!(cross.triangulated);
    }

    #[test]
    fn market_copy_freezes_external_provider_and_isolates_matrix_updates() {
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
            .expect("provider quote");
        let original = MarketContext::new().insert_fx(FxMatrix::new(
            Arc::clone(&provider) as Arc<dyn FxProvider>,
            None,
        ));
        let copy = original.copy().expect("independent market");
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])
            .expect("live update");
        let query = FxQuery::new(
            Currency::EUR,
            Currency::USD,
            date!(2025 - 01 - 02),
            FxConversionPolicy::CashflowDate,
        );
        let copied_fx = copy.fx_required().expect("copied FX");
        assert_eq!(copied_fx.rate(query).expect("frozen quote").rate, 1.1);
        copied_fx
            .set_quote_on(query.from, query.to, query.on, query.policy, 1.3)
            .expect("copy fixing");
        let live_fx = original.fx_required().expect("original FX");
        assert_eq!(live_fx.rate(query).expect("live quote").rate, 1.2);
        assert_eq!(copied_fx.rate(query).expect("copy quote").rate, 1.3);
    }

    #[test]
    fn snapshot_preserves_provider_below_pinned_source() {
        let on = date!(2025 - 01 - 02);
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::USD, Currency::EUR, 0.8)])
            .expect("provider quote");
        let matrix = FxMatrix::new(Arc::new(provider), None);
        matrix
            .set_quote_on(
                Currency::EUR,
                Currency::USD,
                on,
                FxConversionPolicy::CashflowDate,
                1.3,
            )
            .expect("pinned");
        let market = MarketContext::new().insert_fx(matrix);
        let state = MarketContextState::try_from(&market).expect("coherent market snapshot");
        let restored = MarketContext::try_from(state).expect("restore");
        for (from, to, expected) in [
            (Currency::EUR, Currency::USD, 1.3),
            (Currency::USD, Currency::EUR, 0.769_230_769_230_769_2),
        ] {
            let rate = restored
                .fx_required()
                .expect("fx")
                .rate(FxQuery::new(from, to, on, FxConversionPolicy::CashflowDate))
                .expect("restored rate")
                .rate;
            assert!((rate - expected).abs() < 1e-12, "{from}/{to}: {rate}");
        }
        let other = restored
            .fx_required()
            .expect("fx")
            .rate(FxQuery::new(
                Currency::USD,
                Currency::EUR,
                date!(2025 - 01 - 03),
                FxConversionPolicy::CashflowDate,
            ))
            .expect("provider remains available")
            .rate;
        assert_eq!(other, 0.8);
    }
}

#[test]
fn bumped_matrix_snapshot_states_are_pinned() {
    let on = Date::from_ordinal_date(2025, 1).expect("date");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .expect("provider leg");
    let matrix = FxMatrix::new(
        Arc::clone(&provider) as Arc<dyn FxProvider>,
        Some(Currency::USD),
    );
    matrix
        .set_quote_on(
            Currency::USD,
            Currency::GBP,
            on,
            FxConversionPolicy::CashflowDate,
            0.8,
        )
        .expect("scoped leg");
    let bumped = matrix
        .with_bumped_rate(
            finstack_quant_core::money::fx::FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                on,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ),
            0.1,
        )
        .expect("cross shock");
    let state = serde_json::to_value(bumped.get_serializable_state().expect("stable FX state"))
        .expect("snapshot serializes");
    assert_eq!(
        state,
        serde_json::json!({
            "config": {
                "cache_capacity": 256,
                "pivot_currency": "USD"
            },
            "pinned_quotes": [["USD", "GBP", "2025-01-01", "cashflow_date", 0.8]],
            // Only EUR/GBP was authored. The cross exists only on the USD/GBP
            // pin's date and policy. CORE-CONVENTIONS-013 #12 freezes these
            // routes at provider authority, so only its GBP/EUR opposite is
            // a generated direction for SCENARIOS-004 diagnostics.
            "generated": [{
                "provider": true,
                "from": "GBP",
                "to": "EUR",
                "scope": ["2025-01-01", "cashflow_date"]
            }],
            // Both orientations are frozen from their own baseline route
            // (record 013 #12); GBP->EUR = (1 / 0.8) * (1 / 1.1) / 1.1.
            "provider_pinned_quotes": [
                ["EUR", "GBP", "2025-01-01", "cashflow_date", 0.9680000000000002],
                ["GBP", "EUR", "2025-01-01", "cashflow_date", 1.0330578512396693]
            ],
            "provider_quotes": [["EUR", "USD", 1.1]],
            "quotes": []
        }),
        "{state}"
    );
}

/// Record CORE-CONVENTIONS-013 resolution rules (F7).
mod fx_resolution_rules {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::money::fx::{
        FxConfig, FxConversionPolicy, FxMatrix, FxProvider, FxQuery, SimpleFxProvider,
    };
    use finstack_quant_core::{Error, InputError};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use time::macros::date;

    const ON: Date = date!(2025 - 01 - 02);
    const POLICY: FxConversionPolicy = FxConversionPolicy::CashflowDate;

    fn query(from: Currency, to: Currency) -> FxQuery {
        FxQuery::new(from, to, ON, POLICY)
    }

    fn is_route_failure(error: &Error) -> bool {
        matches!(
            error,
            Error::Input(InputError::FxTriangulationFailed { .. })
        )
    }

    /// EUR->USD = 2 and USD->GBP = 3 (or an outage when `outage` is set);
    /// GBP->EUR fails with a non-NotFound error; everything else is NotFound.
    struct Scripted {
        revision: Option<u64>,
        outage: bool,
        calls: AtomicUsize,
    }

    impl FxProvider for Scripted {
        fn rate(
            &self,
            from: Currency,
            to: Currency,
            _on: Date,
            _policy: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            match (from, to) {
                (Currency::EUR, Currency::USD) => Ok(2.0),
                (Currency::USD, Currency::GBP) if self.outage => {
                    Err(Error::Validation("provider outage".into()))
                }
                (Currency::USD, Currency::GBP) => Ok(3.0),
                (Currency::GBP, Currency::EUR) => {
                    Err(Error::Validation("unsupported source for this pair".into()))
                }
                _ => Err(InputError::NotFound {
                    id: format!("FX:{from}->{to}"),
                }
                .into()),
            }
        }

        fn get_revision(&self) -> Option<u64> {
            self.revision
        }
    }

    fn routed(revision: Option<u64>, outage: bool) -> (Arc<Scripted>, FxMatrix) {
        let provider = Arc::new(Scripted {
            revision,
            outage,
            calls: AtomicUsize::new(0),
        });
        let matrix = FxMatrix::with_config(
            Arc::clone(&provider) as Arc<dyn FxProvider>,
            FxConfig::new(Some(Currency::USD)),
        )
        .expect("config");
        (provider, matrix)
    }

    #[test]
    fn stored_identity_quotes_are_rejected_everywhere() {
        let matrix = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
        for rate in [1.0, 1.1] {
            assert!(
                matrix
                    .set_quotes(&[(Currency::USD, Currency::USD, rate)])
                    .is_err()
            );
            assert!(
                matrix
                    .set_quote_on(Currency::USD, Currency::USD, ON, POLICY, rate)
                    .is_err()
            );
            assert!(
                SimpleFxProvider::new()
                    .set_quotes(&[(Currency::EUR, Currency::EUR, rate)])
                    .is_err()
            );
        }
        // A rejected batch writes nothing, and identity still resolves to 1.
        assert!(
            matrix
                .set_quotes(&[
                    (Currency::EUR, Currency::USD, 1.1),
                    (Currency::USD, Currency::USD, 1.0),
                ])
                .is_err()
        );
        assert!(matrix.rate(query(Currency::EUR, Currency::USD)).is_err());
        let identity = matrix
            .rate(query(Currency::USD, Currency::USD))
            .expect("identity");
        assert_eq!((identity.rate, identity.triangulated), (1.0, false));
    }

    #[test]
    fn a_not_found_cross_routes_through_the_pivot() {
        let (_, matrix) = routed(Some(0), false);
        let cross = matrix
            .rate(query(Currency::EUR, Currency::GBP))
            .expect("routed cross");
        assert_eq!(cross.rate, 6.0);
        assert!(cross.triangulated);
    }

    #[test]
    fn only_not_found_routes_through_the_pivot() {
        // GBP->EUR fails with a non-NotFound error: it propagates unchanged
        // and no pivot leg is requested.
        let (provider, matrix) = routed(Some(0), false);
        let error = matrix
            .rate(query(Currency::GBP, Currency::EUR))
            .expect_err("no routing after a non-NotFound error");
        assert!(!is_route_failure(&error));
        assert!(
            error
                .to_string()
                .contains("unsupported source for this pair")
        );
        assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn missing_direct_pivot_quote_remains_a_single_lookup() {
        for revision in [None, Some(0)] {
            let (provider, matrix) = routed(revision, false);
            let error = matrix
                .rate(query(Currency::USD, Currency::JPY))
                .unwrap_err();
            assert!(matches!(
                error,
                finstack_quant_core::Error::Input(InputError::NotFound { .. })
            ));
            assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
        }
    }

    #[test]
    fn a_missing_pivot_leg_names_the_ordered_leg() {
        let (_, matrix) = routed(Some(0), false);
        let error = matrix
            .rate(query(Currency::EUR, Currency::JPY))
            .expect_err("missing second leg");
        assert!(is_route_failure(&error), "{error}");
        assert!(error.to_string().contains("USD->JPY"), "{error}");
    }

    #[test]
    fn a_failed_pivot_leg_keeps_its_own_error_category() {
        let (_, matrix) = routed(Some(0), true);
        let error = matrix
            .rate(query(Currency::EUR, Currency::GBP))
            .expect_err("second leg outage");
        assert!(!is_route_failure(&error), "{error}");
        assert!(error.to_string().contains("provider outage"), "{error}");
    }

    #[test]
    fn directed_provider_quotes_are_cached_literally_in_both_orientations() {
        for warm_first in [
            query(Currency::EUR, Currency::USD),
            query(Currency::USD, Currency::EUR),
        ] {
            let matrix = FxMatrix::new(
                super::quoted_provider(&[
                    (Currency::EUR, Currency::USD, 2.0),
                    (Currency::USD, Currency::EUR, 0.6),
                ]),
                None,
            );
            matrix.rate(warm_first).expect("warm");
            for _ in 0..2 {
                let forward = matrix.rate(query(Currency::EUR, Currency::USD));
                let reverse = matrix.rate(query(Currency::USD, Currency::EUR));
                assert_eq!(forward.expect("forward").rate, 2.0);
                assert_eq!(reverse.expect("reverse").rate, 0.6);
            }
        }
    }

    #[test]
    fn an_unversioned_provider_cannot_serve_a_pivot_route() {
        let (_, matrix) = routed(None, false);
        // A single direct call is fine.
        let direct = matrix.rate(query(Currency::EUR, Currency::USD));
        assert_eq!(direct.expect("direct").rate, 2.0);
        // The route needs provider calls after the NotFound probe.
        let error = matrix
            .rate(query(Currency::EUR, Currency::GBP))
            .expect_err("second call to an unversioned provider");
        assert!(error.to_string().contains("without a revision"), "{error}");

        // Wholly matrix-held legs after the single missing probe are allowed.
        matrix
            .set_quotes(&[
                (Currency::CHF, Currency::USD, 1.1),
                (Currency::USD, Currency::JPY, 150.0),
            ])
            .expect("matrix legs");
        let cross = matrix
            .rate(query(Currency::CHF, Currency::JPY))
            .expect("matrix-held route");
        assert!((cross.rate - 165.0).abs() < 1e-9);
        assert!(cross.triangulated);
    }

    #[test]
    fn capture_fails_for_providers_without_snapshot_support() {
        let (_, matrix) = routed(Some(0), false);
        let error = matrix
            .get_serializable_state()
            .expect_err("unsupported capture");
        assert!(
            error.to_string().contains("does not support state capture"),
            "{error}"
        );

        // A supported, empty provider captures as complete empty state.
        let empty = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
        let state = empty.get_serializable_state().expect("empty state");
        assert!(state.provider_quotes.is_empty() && state.provider_pinned_quotes.is_empty());
    }
}

/// Record CORE-CONVENTIONS-013 state and shock rules (F8).
mod fx_state_and_shock_rules {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::money::fx::{
        FxConfig, FxConversionPolicy, FxMatrix, FxMatrixState, FxProvider, FxQuery,
        SimpleFxProvider,
    };
    use std::sync::Arc;
    use time::macros::date;

    const D1: Date = date!(2025 - 01 - 02);
    const D2: Date = date!(2025 - 06 - 30);
    const OTHER: Date = date!(2026 - 03 - 15);
    const POLICIES: [FxConversionPolicy; 2] = [
        FxConversionPolicy::CashflowDate,
        FxConversionPolicy::PeriodEnd,
    ];

    /// Every quote layer: provider global and scoped, matrix global and
    /// pinned, with an independently supplied reverse EUR/USD and a GBP/EUR
    /// pair reachable only through the USD pivot.
    fn layered_matrix() -> FxMatrix {
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[
                (Currency::EUR, Currency::USD, 2.0),
                (Currency::USD, Currency::EUR, 0.6),
                (Currency::GBP, Currency::USD, 1.25),
            ])
            .expect("provider quotes");
        let matrix = FxMatrix::new(Arc::new(provider), Some(Currency::USD));
        matrix
            .set_quote_on(Currency::USD, Currency::EUR, D1, POLICIES[0], 0.55)
            .expect("pinned reverse only");
        matrix
            .set_quote_on(Currency::GBP, Currency::USD, D2, POLICIES[1], 1.3)
            .expect("pinned pivot leg");
        matrix
    }

    fn scopes() -> Vec<(Date, FxConversionPolicy)> {
        [D1, D2, OTHER]
            .into_iter()
            .flat_map(|on| POLICIES.into_iter().map(move |policy| (on, policy)))
            .collect()
    }

    fn rate(
        matrix: &FxMatrix,
        from: Currency,
        to: Currency,
        on: Date,
        p: FxConversionPolicy,
    ) -> f64 {
        matrix
            .rate(FxQuery::new(from, to, on, p))
            .expect("rate")
            .rate
    }

    // Fixed pairs are ordered by D1, D2, OTHER and by cashflow then
    // period-end policy within each date. Both directions are independent.
    fn assert_shocked(shocked: &FxMatrix, from: Currency, to: Currency, controls: [(f64, f64); 6]) {
        let dates = scopes();
        assert_eq!(dates.len(), controls.len());
        for ((on, policy), (forward, reverse)) in dates.into_iter().zip(controls) {
            assert_eq!(
                rate(shocked, from, to, on, policy),
                forward,
                "{from}->{to} {on} {policy}"
            );
            assert_eq!(
                rate(shocked, to, from, on, policy),
                reverse,
                "{to}->{from} {on} {policy}"
            );
        }
    }

    #[test]
    fn shocks_move_each_orientation_from_its_own_baseline_in_every_scope() {
        let base = layered_matrix();
        let reference = FxQuery::new(Currency::EUR, Currency::USD, D1, POLICIES[0]);
        let shocked = base.with_bumped_rate(reference, 0.1).expect("stored pair");
        assert_shocked(
            &shocked,
            Currency::EUR,
            Currency::USD,
            [
                (2.0, 0.5),
                (2.2, 0.545_454_545_454_545_4),
                (2.2, 0.545_454_545_454_545_4),
                (2.2, 0.545_454_545_454_545_4),
                (2.2, 0.545_454_545_454_545_4),
                (2.2, 0.545_454_545_454_545_4),
            ],
        );
        // The record's example: independently supplied 2 and 0.6 stay
        // independent (2.2 and 0.6 / 1.1), not 2.2 and 1 / 2.2.
        assert_eq!(
            rate(&shocked, Currency::EUR, Currency::USD, OTHER, POLICIES[0]),
            2.2
        );
        assert_eq!(
            rate(&shocked, Currency::USD, Currency::EUR, OTHER, POLICIES[0]),
            0.545_454_545_454_545_4
        );
        // Unrelated stored quotes do not move.
        for (on, policy) in scopes() {
            assert_eq!(
                rate(&shocked, Currency::GBP, Currency::USD, on, policy),
                rate(&base, Currency::GBP, Currency::USD, on, policy)
            );
        }

        let reference = FxQuery::new(Currency::GBP, Currency::EUR, D2, POLICIES[1]);
        let shocked = base
            .with_bumped_rate(reference, -0.05)
            .expect("pivot-derived pair");
        assert_shocked(
            &shocked,
            Currency::GBP,
            Currency::EUR,
            [
                (0.653_125, 1.531_100_478_468_899_7),
                (0.712_499_999_999_999_9, 1.684_210_526_315_789_6),
                (0.712_499_999_999_999_9, 1.684_210_526_315_789_6),
                (0.741, 1.619_433_198_380_566_8),
                (0.712_499_999_999_999_9, 1.684_210_526_315_789_6),
                (0.712_499_999_999_999_9, 1.684_210_526_315_789_6),
            ],
        );
    }

    #[test]
    fn shocked_matrices_capture_restore_and_shock_again() {
        let base = layered_matrix();
        let once = base
            .with_bumped_rate(
                FxQuery::new(Currency::GBP, Currency::EUR, D1, POLICIES[0]),
                0.1,
            )
            .expect("first shock");
        let restored = FxMatrix::from_state(&once.get_serializable_state().expect("capture"))
            .expect("restore");
        for (on, policy) in scopes() {
            for (from, to) in [
                (Currency::GBP, Currency::EUR),
                (Currency::EUR, Currency::GBP),
                (Currency::EUR, Currency::USD),
                (Currency::USD, Currency::GBP),
            ] {
                assert_eq!(
                    rate(&restored, from, to, on, policy),
                    rate(&once, from, to, on, policy)
                );
            }
        }
        assert_shocked(
            &once,
            Currency::GBP,
            Currency::EUR,
            [
                (0.756_250_000_000_000_1, 1.322_314_049_586_777),
                (0.825_000_000_000_000_1, 1.454_545_454_545_454_6),
                (0.825_000_000_000_000_1, 1.454_545_454_545_454_6),
                (0.858_000_000_000_000_1, 1.398_601_398_601_398_3),
                (0.825_000_000_000_000_1, 1.454_545_454_545_454_6),
                (0.825_000_000_000_000_1, 1.454_545_454_545_454_6),
            ],
        );
        let twice = once
            .with_bumped_rate(
                FxQuery::new(Currency::GBP, Currency::EUR, D1, POLICIES[0]),
                0.1,
            )
            .expect("second shock");
        assert_shocked(
            &twice,
            Currency::GBP,
            Currency::EUR,
            [
                (0.831_875_000_000_000_1, 1.202_103_681_442_524_3),
                (0.907_500_000_000_000_2, 1.322_314_049_586_777),
                (0.907_500_000_000_000_2, 1.322_314_049_586_777),
                (0.943_800_000_000_000_2, 1.271_455_816_910_362),
                (0.907_500_000_000_000_2, 1.322_314_049_586_777),
                (0.907_500_000_000_000_2, 1.322_314_049_586_777),
            ],
        );
    }

    #[test]
    fn zero_cross_shock_keeps_the_frozen_route_for_later_leg_shocks() {
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[
                (Currency::EUR, Currency::USD, 1.10),
                (Currency::USD, Currency::JPY, 150.0),
            ])
            .expect("valid pivot legs");
        let market = FxMatrix::new(
            Arc::clone(&provider) as Arc<dyn FxProvider>,
            Some(Currency::USD),
        );
        let cross = FxQuery::new(Currency::EUR, Currency::JPY, D1, POLICIES[0]);
        let leg = FxQuery::new(Currency::EUR, Currency::USD, D1, POLICIES[0]);
        let frozen = market.with_bumped_rate(cross, 0.0).expect("identity shock");
        provider
            .set_quotes(&[(Currency::USD, Currency::JPY, 160.0)])
            .expect("live provider update");

        let unchanged = frozen.rate(cross).expect("frozen cross");
        assert!(unchanged.triangulated);
        assert!((unchanged.rate - 165.0).abs() < 1e-12);
        let bumped = frozen.with_bumped_rate(leg, 0.10).expect("EUR leg shock");
        let repriced = bumped.rate(cross).expect("repriced cross");
        assert!(repriced.triangulated);
        assert!((repriced.rate - 181.5).abs() < 1e-12);
    }

    #[test]
    fn bump_and_reference_validation_happen_before_any_shock() {
        let base = layered_matrix();
        let reference = FxQuery::new(Currency::EUR, Currency::USD, D1, POLICIES[0]);
        for bad in [f64::NAN, f64::INFINITY, -1.0, -2.0, 1e-17] {
            assert!(base.with_bumped_rate(reference, bad).is_err(), "{bad}");
        }
        let identity = FxQuery::new(Currency::USD, Currency::USD, D1, POLICIES[0]);
        assert!(base.with_bumped_rate(identity, 0.1).is_err());
        let unpriced = FxQuery::new(Currency::EUR, Currency::JPY, D1, POLICIES[0]);
        assert!(base.with_bumped_rate(unpriced, 0.1).is_err());
        // A zero bump is a valid identity scenario.
        let same = base
            .with_bumped_rate(reference, 0.0)
            .expect("identity scenario");
        assert_shocked(
            &same,
            Currency::EUR,
            Currency::USD,
            [
                (1.818_181_818_181_818_1, 0.55),
                (2.0, 0.6),
                (2.0, 0.6),
                (2.0, 0.6),
                (2.0, 0.6),
                (2.0, 0.6),
            ],
        );
    }

    #[test]
    fn batches_and_restored_state_reject_repeated_keys() {
        let matrix = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
        assert!(
            matrix
                .set_quotes(&[
                    (Currency::EUR, Currency::USD, 1.1),
                    (Currency::EUR, Currency::USD, 1.2),
                ])
                .is_err()
        );
        assert!(
            matrix
                .rate(FxQuery::new(Currency::EUR, Currency::USD, D1, POLICIES[0]))
                .is_err()
        );
        // Opposite orientations are distinct keys; separate calls may replace.
        matrix
            .set_quotes(&[
                (Currency::EUR, Currency::USD, 1.1),
                (Currency::USD, Currency::EUR, 0.9),
            ])
            .expect("both orientations");
        matrix
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])
            .expect("deliberate replacement");
        assert!(
            SimpleFxProvider::new()
                .set_quotes(&[
                    (Currency::GBP, Currency::USD, 1.3),
                    (Currency::GBP, Currency::USD, 1.3),
                ])
                .is_err()
        );

        let state = |quotes, pinned_quotes, provider_quotes| FxMatrixState {
            generated: Vec::new(),
            config: FxConfig::new(None),
            quotes,
            provider_quotes,
            provider_pinned_quotes: vec![],
            pinned_quotes,
        };
        let pin = (Currency::EUR, Currency::USD, D1, POLICIES[0], 1.1);
        let global = (Currency::EUR, Currency::USD, 1.1);
        for bad in [
            state(vec![global, global], vec![], vec![]),
            state(vec![], vec![pin, pin], vec![]),
            state(vec![], vec![], vec![global, global]),
            state(vec![(Currency::USD, Currency::USD, 1.0)], vec![], vec![]),
        ] {
            assert!(FxMatrix::from_state(&bad).is_err());
        }
        // The same key in different stores is valid.
        FxMatrix::from_state(&state(vec![global], vec![pin], vec![global]))
            .expect("distinct stores");
    }
}

/// An independent 2 EUR/JPY quote becomes 2.5 under a +25% shock.
/// Its 0.5 reciprocal becomes 0.4. An explicit 0.6 JPY/EUR later
/// replaces that generated direction without changing the opposite quote.
#[test]
fn generated_reverse_provenance_survives_restore_until_reauthored() {
    use Currency::{EUR, JPY};
    let on = Date::from_calendar_date(2025, time::Month::January, 15).expect("date");
    let policy = FxConversionPolicy::PeriodEnd;
    let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
    fx.set_quote_on(EUR, JPY, on, policy, 2.0).expect("pin");
    let forward = FxQuery::new(EUR, JPY, on, policy);
    let reverse = FxQuery::new(JPY, EUR, on, policy);
    let shocked = fx.with_bumped_rate(forward, 0.25).expect("bump");
    let state = shocked.get_serializable_state().expect("capture");
    let [key] = state.generated.as_slice() else {
        panic!("one generated quote")
    };
    assert_eq!(
        (key.provider, key.from, key.to, key.scope),
        (false, JPY, EUR, Some((on, policy)))
    );
    let payload = serde_json::to_string(&state).expect("snapshot");
    let mut restored =
        serde_json::from_str::<finstack_quant_core::money::fx::FxMatrixState>(&payload)
            .expect("read");
    let copy = FxMatrix::from_state(&restored).expect("restore");
    assert_eq!(copy.rate(forward).expect("forward").rate, 2.5);
    assert_eq!(copy.rate(reverse).expect("reverse").rate, 0.4);
    assert_eq!(
        copy.get_serializable_state()
            .expect("retained attribution")
            .generated,
        state.generated
    );
    copy.set_quote_on(JPY, EUR, on, policy, 0.6)
        .expect("own reverse");
    assert!(
        copy.get_serializable_state()
            .expect("explicit")
            .generated
            .is_empty()
    );
    assert_eq!(copy.rate(forward).expect("forward").rate, 2.5);
    assert_eq!(copy.rate(reverse).expect("reverse").rate, 0.6);
    restored.generated.push(*key);
    assert!(FxMatrix::from_state(&restored).is_err());
}

/// USD/EUR 2 with a 10% bump gives 2.2 and its generated reverse 5/11.
/// A later 4 outright must imply 0.25. A subsequent 25% shock from the
/// replacement must therefore deliver 5 and 0.2, with neither original
/// observation left in the active scope.
#[test]
fn global_source_replacement_retires_only_its_generated_reverse() {
    use Currency::{EUR, JPY, USD};
    let on = Date::from_calendar_date(2025, time::Month::January, 15).expect("date");
    let policy = FxConversionPolicy::PeriodEnd;
    let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
    fx.set_quotes(&[(USD, EUR, 2.0)]).expect("global");
    let forward = FxQuery::new(USD, EUR, on, policy);
    let reverse = FxQuery::new(EUR, USD, on, policy);
    let shocked = fx.with_bumped_rate(forward, 0.1).expect("shock");
    assert_eq!(shocked.rate(forward).expect("forward").rate, 2.2);
    assert!((shocked.rate(reverse).expect("reverse").rate - 0.45454545454545453).abs() < 1e-15);
    // An invalid second rate must leave the entire previous publication intact.
    assert!(
        shocked
            .set_quotes(&[(USD, EUR, 4.0), (USD, JPY, 0.0)])
            .is_err()
    );
    assert_eq!(shocked.rate(forward).expect("unchanged").rate, 2.2);
    assert_eq!(
        shocked
            .get_serializable_state()
            .expect("retained")
            .generated
            .len(),
        1
    );

    shocked
        .set_quotes(&[(USD, EUR, 4.0)])
        .expect("replace source");
    assert_eq!(shocked.rate(reverse).expect("new inverse").rate, 0.25);
    let state = shocked.get_serializable_state().expect("published");
    assert!(state.generated.is_empty());
    assert_eq!(state.quotes, [(USD, EUR, 4.0)]);
    let next = shocked
        .with_bumped_rate(forward, 0.25)
        .expect("subsequent shock");
    assert_eq!(next.rate(forward).expect("forward").rate, 5.0);
    assert_eq!(next.rate(reverse).expect("reverse").rate, 0.2);

    // An explicit opposite in the same batch must survive both this
    // publication and a later one-sided update to the original source.
    next.set_quotes(&[(EUR, USD, 0.3), (USD, EUR, 4.0)])
        .expect("both");
    next.set_quotes(&[(USD, EUR, 8.0)]).expect("one");
    assert_eq!(next.rate(reverse).expect("independent").rate, 0.3);
}

/// A dated 2.0 pin and global 4.0 quote generate 0.4 and 0.2
/// respectively after +25%. Replacing the pin at 8.0 implies 0.125
/// under the same policy and cannot alter the other policy's 0.2.
#[test]
fn pin_replacement_retires_generated_reverse_only_at_matching_scope() {
    use Currency::{EUR, USD};
    let on = Date::from_calendar_date(2025, time::Month::January, 15).expect("date");
    let policy = FxConversionPolicy::PeriodEnd;
    let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
    fx.set_quotes(&[(USD, EUR, 4.0)]).expect("global");
    fx.set_quote_on(USD, EUR, on, policy, 2.0).expect("pin");
    let forward = FxQuery::new(USD, EUR, on, policy);
    let reverse = FxQuery::new(EUR, USD, on, policy);
    let global = FxQuery::new(EUR, USD, on, FxConversionPolicy::CashflowDate);
    let shocked = fx.with_bumped_rate(forward, 0.25).expect("shock");
    assert_eq!(shocked.rate(reverse).expect("reverse pin").rate, 0.4);
    assert!(shocked.set_quote_on(USD, EUR, on, policy, 0.0).is_err());
    assert_eq!(shocked.rate(reverse).expect("reverse pin").rate, 0.4);
    shocked
        .set_quote_on(USD, EUR, on, policy, 8.0)
        .expect("replace source");
    assert_eq!(shocked.rate(reverse).expect("new inverse").rate, 0.125);
    assert_eq!(shocked.rate(global).expect("global inverse").rate, 0.2);
    let state = shocked.get_serializable_state().expect("published");
    assert_eq!(state.pinned_quotes, [(USD, EUR, on, policy, 8.0)]);
    let [key] = state.generated.as_slice() else {
        panic!("only global attribution")
    };
    assert_eq!((key.from, key.to, key.scope), (EUR, USD, None));
    shocked
        .set_quote_on(EUR, USD, on, policy, 0.3)
        .expect("independent reverse");
    shocked
        .set_quote_on(USD, EUR, on, policy, 4.0)
        .expect("new direct");
    assert_eq!(shocked.rate(reverse).expect("independent").rate, 0.3);
}
