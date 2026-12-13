//! Non-evicting quotes owned independently by a matrix or its provider.
use super::provider::{FxProviderSnapshot, directional_rate, validate_stored_quote};
use super::{CurrencyPair, FxConversionPolicy, FxQuery};
use crate::{FxHashMap, currency::Currency, dates::Date, recover_lock};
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

impl QuoteStore {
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
    ) -> crate::Result<()> {
        let _writer = recover_lock(self.writer.lock());
        if self.revision() == u64::MAX {
            return Err(crate::Error::Validation(
                "FX quote revision exhausted; create a new quote store".into(),
            ));
        }
        let mut quotes = recover_lock(map.write());
        quotes.extend(batch);
        present.store(!quotes.is_empty(), Ordering::Release);
        self.revision.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    pub(super) fn set_quotes(&self, quotes: &[(Currency, Currency, f64)]) -> crate::Result<()> {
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
        self.publish(&self.quotes, &self.has_quotes, batch)
    }

    pub(super) fn pin(&self, key: FxQuery, rate: f64) -> crate::Result<()> {
        validate_stored_quote(key.from, key.to, rate)?;
        self.publish(&self.pinned_quotes, &self.has_pinned, [(key, rate)])
    }

    pub(super) fn set_pinned(
        &self,
        quotes: &[(Currency, Currency, Date, FxConversionPolicy, f64)],
        duplicate_prefix: &str,
    ) -> crate::Result<()> {
        let batch = validate_pinned_batch(quotes, duplicate_prefix)?;
        self.publish(&self.pinned_quotes, &self.has_pinned, batch)
    }

    pub(super) fn global_only(&self) -> Option<RwLockReadGuard<'_, FxHashMap<CurrencyPair, f64>>> {
        (!self.has_pinned.load(Ordering::Acquire) && self.has_quotes.load(Ordering::Acquire))
            .then(|| recover_lock(self.quotes.read()))
    }

    pub(super) fn snapshot(&self) -> FxProviderSnapshot {
        let global = recover_lock(self.quotes.read());
        let pinned = recover_lock(self.pinned_quotes.read());
        FxProviderSnapshot {
            quotes: global
                .iter()
                .map(|(pair, &rate)| (pair.base, pair.quote, rate))
                .collect(),
            pinned_quotes: pinned
                .iter()
                .map(|(key, &rate)| (key.from, key.to, key.on, key.policy, rate))
                .collect(),
        }
    }

    /// Check authoritative quotes (exact date/policy pin, then
    /// pair-global quote), skipping empty stores lock-free.
    pub(super) fn rate(&self, query: FxQuery) -> crate::Result<Option<f64>> {
        let FxQuery {
            from,
            to,
            on,
            policy,
        } = query;
        if self.has_pinned.load(Ordering::Acquire) {
            let pinned = recover_lock(self.pinned_quotes.read());
            if let Some(rate) = directional_rate(
                |a, b| pinned.get(&FxQuery::new(a, b, on, policy)).copied(),
                from,
                to,
            )? {
                return Ok(Some(rate));
            }
        }
        if self.has_quotes.load(Ordering::Acquire) {
            let quotes = recover_lock(self.quotes.read());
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
