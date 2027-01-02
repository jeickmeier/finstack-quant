//! Non-evicting quotes owned independently by a matrix or its provider.
use super::provider::{FxProviderSnapshot, directional_rate, validate_stored_quote};
use super::{CurrencyPair, FxConversionPolicy, FxQuery};
use crate::{FxHashMap, currency::Currency, dates::Date};
use std::sync::{
    Mutex, RwLock, RwLockReadGuard,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

#[derive(Default)]
pub(super) struct QuoteStore {
    quotes: RwLock<FxHashMap<CurrencyPair, f64>>,
    pinned_quotes: RwLock<FxHashMap<FxQuery, f64>>,
    has_quotes: AtomicBool,
    has_pinned: AtomicBool,
    revision: AtomicU64,
    writer: Mutex<()>,
}

fn poisoned() -> crate::Error {
    crate::Error::Internal("FX quote store lock poisoned".into())
}

impl QuoteStore {
    // An interrupted first write may poison a map before publishing its
    // presence flag. Do not interpret such a map as an empty quote source.
    fn check_health(&self) -> crate::Result<()> {
        if self.writer.is_poisoned()
            || self.quotes.is_poisoned()
            || self.pinned_quotes.is_poisoned()
        {
            return Err(poisoned());
        }
        Ok(())
    }

    pub(super) fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(super) fn exhaust_revision(&self) {
        self.revision.store(u64::MAX, Ordering::Release);
    }

    // Serialize the exhaustion check with publication. Release the map only after
    // the new revision is visible. Matrix cache reclamation runs after return.
    fn publish<K: Eq + std::hash::Hash>(
        &self,
        map: &RwLock<FxHashMap<K, f64>>,
        present: &AtomicBool,
        batch: impl IntoIterator<Item = (K, f64)>,
        retired: impl IntoIterator<Item = K>,
    ) -> crate::Result<()> {
        self.check_health()?;
        let _writer = self.writer.lock().map_err(|_| poisoned())?;
        if self.revision() == u64::MAX {
            return Err(crate::Error::Validation(
                "FX quote revision exhausted; create a new quote store".into(),
            ));
        }
        let mut quotes = map.write().map_err(|_| poisoned())?;
        // Retire materialized inverse quotes and install explicit quotes
        // under the same write lock and revision. Batch entries win when
        // the caller supplies both orientations together.
        for key in retired {
            quotes.remove(&key);
        }
        quotes.extend(batch);
        present.store(!quotes.is_empty(), Ordering::Release);
        self.revision.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    pub(super) fn set_quotes(
        &self,
        quotes: &[(Currency, Currency, f64)],
        retired: impl IntoIterator<Item = CurrencyPair>,
    ) -> crate::Result<()> {
        let mut batch = FxHashMap::default();
        for &(from, to, rate) in quotes {
            validate_stored_quote(from, to, rate)?;
            if batch
                .insert(
                    CurrencyPair {
                        base: from,
                        quote: to,
                    },
                    rate,
                )
                .is_some()
            {
                return Err(crate::Error::Validation(format!(
                    "FX quote batch repeats {from}->{to}"
                )));
            }
        }
        self.publish(&self.quotes, &self.has_quotes, batch, retired)
    }

    pub(super) fn pin(
        &self,
        key: FxQuery,
        rate: f64,
        retired: Option<FxQuery>,
    ) -> crate::Result<()> {
        validate_stored_quote(key.from, key.to, rate)?;
        self.publish(
            &self.pinned_quotes,
            &self.has_pinned,
            [(key, rate)],
            retired,
        )
    }

    pub(super) fn set_pinned(
        &self,
        quotes: &[(Currency, Currency, Date, FxConversionPolicy, f64)],
        duplicate_prefix: &str,
    ) -> crate::Result<()> {
        let batch = validate_pinned_batch(quotes, duplicate_prefix)?;
        self.publish(&self.pinned_quotes, &self.has_pinned, batch, [])
    }

    pub(super) fn global_only(
        &self,
    ) -> crate::Result<Option<RwLockReadGuard<'_, FxHashMap<CurrencyPair, f64>>>> {
        self.check_health()?;
        (!self.has_pinned.load(Ordering::Acquire) && self.has_quotes.load(Ordering::Acquire))
            .then(|| self.quotes.read().map_err(|_| poisoned()))
            .transpose()
    }

    pub(super) fn snapshot(&self) -> crate::Result<FxProviderSnapshot> {
        self.check_health()?;
        let global = self.quotes.read().map_err(|_| poisoned())?;
        let pinned = self.pinned_quotes.read().map_err(|_| poisoned())?;
        Ok(FxProviderSnapshot {
            quotes: global
                .iter()
                .map(|(pair, &rate)| (pair.base, pair.quote, rate))
                .collect(),
            pinned_quotes: pinned
                .iter()
                .map(|(key, &rate)| (key.from, key.to, key.on, key.policy, rate))
                .collect(),
        })
    }

    /// Check authoritative quotes (exact date/policy pin, then
    /// pair-global quote), skipping empty stores lock-free.
    pub(super) fn rate(&self, query: FxQuery) -> crate::Result<Option<f64>> {
        self.check_health()?;
        let FxQuery {
            from,
            to,
            on,
            policy,
        } = query;
        if self.has_pinned.load(Ordering::Acquire) {
            let pinned = self.pinned_quotes.read().map_err(|_| poisoned())?;
            if let Some(rate) = directional_rate(
                |a, b| pinned.get(&FxQuery::new(a, b, on, policy)).copied(),
                from,
                to,
            )? {
                return Ok(Some(rate));
            }
        }
        if self.has_quotes.load(Ordering::Acquire) {
            let quotes = self.quotes.read().map_err(|_| poisoned())?;
            if let Some(rate) = directional_rate(
                |a, b| quotes.get(&CurrencyPair { base: a, quote: b }).copied(),
                from,
                to,
            )? {
                return Ok(Some(rate));
            }
        }
        Ok(None)
    }
}

/// Validate a batch of `(from, to, on, policy, rate)` quotes and reject duplicate keys.
fn validate_pinned_batch(
    quotes: &[(Currency, Currency, Date, FxConversionPolicy, f64)],
    duplicate_prefix: &str,
) -> crate::Result<FxHashMap<FxQuery, f64>> {
    let mut batch = crate::FxHashMap::default();
    for &(from, to, on, policy, rate) in quotes {
        let rate = validate_stored_quote(from, to, rate)?;
        if batch
            .insert(FxQuery::new(from, to, on, policy), rate)
            .is_some()
        {
            return Err(crate::Error::Validation(format!(
                "{duplicate_prefix} {from}->{to} on {on} ({policy})"
            )));
        }
    }
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::catch_unwind;

    #[test]
    fn interrupted_first_write_does_not_look_like_an_empty_store() {
        let store = QuoteStore::default();
        let _ = catch_unwind(|| {
            let _guard = store.pinned_quotes.write().unwrap();
            panic!("interrupted pinned publication");
        });
        let query = FxQuery::new(
            Currency::USD,
            Currency::EUR,
            Date::from_ordinal_date(2025, 1).unwrap(),
            FxConversionPolicy::CashflowDate,
        );
        assert_eq!(
            store.rate(query).unwrap_err().kind(),
            crate::ErrorKind::Computation
        );
        assert!(matches!(store.snapshot(), Err(crate::Error::Internal(_))));
        assert!(store.global_only().is_err());
        assert!(
            store
                .set_quotes(&[(Currency::USD, Currency::EUR, 1.0)], [])
                .is_err()
        );
    }
}
