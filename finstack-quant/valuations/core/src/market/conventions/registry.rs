//! Global registry for market conventions.

use super::defs::{
    CdsConventionSpec, ConventionFamily, DatedConvention, InflationSwapConventions,
    IrFutureConventions, RateIndexConventions, SwaptionConventions, XccyConventions,
};
use super::ids::{
    CdsConventionKey, InflationSwapConventionId, IrFutureContractId, SwaptionConventionId,
    XccyConventionId,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::{Error, Result};
use std::sync::OnceLock;

/// Immutable snapshot of all six embedded market convention registries.
///
/// Every entry carries its positive source data edition, half-open effective
/// interval `[effective_from, effective_to)`, and authority/source provenance.
/// Lookups are exact and case-sensitive with no wildcard or regional fallbacks.
#[derive(Debug)]
pub struct ConventionRegistry {
    editions: [u32; 6],
    rate_index: FxHashMap<IndexId, Vec<DatedConvention<RateIndexConventions>>>,
    cds: FxHashMap<CdsConventionKey, Vec<DatedConvention<CdsConventionSpec>>>,
    swaption: FxHashMap<SwaptionConventionId, Vec<DatedConvention<SwaptionConventions>>>,
    inflation_swap:
        FxHashMap<InflationSwapConventionId, Vec<DatedConvention<InflationSwapConventions>>>,
    ir_future: FxHashMap<IrFutureContractId, Vec<DatedConvention<IrFutureConventions>>>,
    xccy: FxHashMap<XccyConventionId, Vec<DatedConvention<XccyConventions>>>,
}

impl ConventionRegistry {
    fn not_found(id: impl Into<String>) -> Error {
        finstack_quant_core::InputError::NotFound { id: id.into() }.into()
    }

    fn family_index(family: ConventionFamily) -> usize {
        match family {
            ConventionFamily::RateIndex => 0,
            ConventionFamily::Cds => 1,
            ConventionFamily::Swaption => 2,
            ConventionFamily::InflationSwap => 3,
            ConventionFamily::IrFuture => 4,
            ConventionFamily::Xccy => 5,
        }
    }

    /// Positive data edition of the specified registry family.
    ///
    /// # Arguments
    ///
    /// * `family` - Registry family whose edition number to inspect.
    #[must_use]
    pub fn edition(&self, family: ConventionFamily) -> u32 {
        self.editions[Self::family_index(family)]
    }

    /// Access the global singleton registry initialized from embedded JSON.
    ///
    /// # Errors
    ///
    /// Returns an error if any embedded convention dataset fails strict metadata,
    /// duplicate-key, interval, provenance, or cross-reference validation.
    pub fn try_global() -> Result<&'static Self> {
        static REGISTRY: OnceLock<Result<ConventionRegistry>> = OnceLock::new();
        REGISTRY
            .get_or_init(Self::build_global)
            .as_ref()
            .map_err(Clone::clone)
    }

    fn build_global() -> Result<Self> {
        tracing::debug!("initializing ConventionRegistry from embedded JSON");
        let (rate_index_ed, rate_index) = super::loaders::rate_index::load_registry()?;
        let cds_tables = super::loaders::cds::load_registry()?;
        let (swaption_ed, swaption) = super::loaders::swaption::load_registry()?;
        let (inflation_ed, inflation_swap) = super::loaders::inflation_swap::load_registry()?;
        let (ir_future_ed, ir_future) = super::loaders::ir_future::load_registry()?;
        let (xccy_ed, xccy) = super::loaders::xccy::load_registry()?;
        let registry = ConventionRegistry {
            editions: [
                rate_index_ed,
                cds_tables.edition,
                swaption_ed,
                inflation_ed,
                ir_future_ed,
                xccy_ed,
            ],
            rate_index,
            cds: cds_tables.entries,
            swaption,
            inflation_swap,
            ir_future,
            xccy,
        };
        registry.validate_cross_references()?;
        Ok(registry)
    }

    #[cfg(test)]
    fn from_json_sources(
        rate_index_json: &str,
        cds_json: &str,
        swaption_json: &str,
        inflation_json: &str,
        ir_future_json: &str,
        xccy_json: &str,
    ) -> Result<Self> {
        let (rate_index_ed, rate_index) =
            super::loaders::rate_index::load_registry_from_str(rate_index_json)?;
        let cds_tables = super::loaders::cds::load_registry_from_str(cds_json)?;
        let (swaption_ed, swaption) =
            super::loaders::swaption::load_registry_from_str(swaption_json)?;
        let (inflation_ed, inflation_swap) =
            super::loaders::inflation_swap::load_registry_from_str(inflation_json)?;
        let (ir_future_ed, ir_future) =
            super::loaders::ir_future::load_registry_from_str(ir_future_json)?;
        let (xccy_ed, xccy) = super::loaders::xccy::load_registry_from_str(xccy_json)?;
        let registry = ConventionRegistry {
            editions: [
                rate_index_ed,
                cds_tables.edition,
                swaption_ed,
                inflation_ed,
                ir_future_ed,
                xccy_ed,
            ],
            rate_index,
            cds: cds_tables.entries,
            swaption,
            inflation_swap,
            ir_future,
            xccy,
        };
        registry.validate_cross_references()?;
        Ok(registry)
    }

    fn interval_covered_by(
        rows: &[DatedConvention<RateIndexConventions>],
        req_from: Option<Date>,
        req_to: Option<Date>,
    ) -> bool {
        let mut cursor = req_from;
        for row in rows {
            if let (Some(rt), Some(c)) = (row.effective_to, cursor)
                && rt <= c
            {
                continue;
            }
            let covers_start = match (row.effective_from, cursor) {
                (None, _) => true,
                (Some(rf), Some(c)) => rf <= c,
                (Some(_), None) => false,
            };
            if !covers_start {
                continue;
            }
            match (row.effective_to, req_to) {
                (None, _) => return true,
                (Some(rt), Some(t)) if rt >= t => return true,
                (Some(rt), _) => cursor = Some(rt),
            }
        }
        false
    }

    fn validate_cross_references(&self) -> Result<()> {
        for (id, entries) in &self.swaption {
            for entry in entries {
                let idx_id = IndexId::new(entry.record.float_leg_index.as_str());
                let idx_rows = self.rate_index.get(&idx_id).ok_or_else(|| {
                    Error::Validation(format!(
                        "Swaption convention '{id}' references unknown float_leg_index '{}'",
                        entry.record.float_leg_index
                    ))
                })?;
                if !Self::interval_covered_by(idx_rows, entry.effective_from, entry.effective_to) {
                    return Err(Error::Validation(format!(
                        "Swaption convention '{id}' effective interval [{:?}, {:?}) is not covered by rate index '{}'",
                        entry.effective_from, entry.effective_to, entry.record.float_leg_index
                    )));
                }
            }
        }
        for (id, entries) in &self.ir_future {
            for entry in entries {
                let idx_rows = self.rate_index.get(&entry.record.index_id).ok_or_else(|| {
                    Error::Validation(format!(
                        "IR future convention '{id}' references unknown index_id '{}'",
                        entry.record.index_id
                    ))
                })?;
                if !Self::interval_covered_by(idx_rows, entry.effective_from, entry.effective_to) {
                    return Err(Error::Validation(format!(
                        "IR future convention '{id}' effective interval [{:?}, {:?}) is not covered by rate index '{}'",
                        entry.effective_from, entry.effective_to, entry.record.index_id
                    )));
                }
            }
        }
        for (id, entries) in &self.xccy {
            for entry in entries {
                for (role, idx_id, expected_currency) in [
                    (
                        "base_index_id",
                        &entry.record.base_index_id,
                        entry.record.base_currency,
                    ),
                    (
                        "quote_index_id",
                        &entry.record.quote_index_id,
                        entry.record.quote_currency,
                    ),
                ] {
                    let idx_rows = self.rate_index.get(idx_id).ok_or_else(|| {
                        Error::Validation(format!(
                            "XCCY convention '{id}' references unknown {role} '{idx_id}'"
                        ))
                    })?;
                    if !Self::interval_covered_by(
                        idx_rows,
                        entry.effective_from,
                        entry.effective_to,
                    ) {
                        return Err(Error::Validation(format!(
                            "XCCY convention '{id}' effective interval [{:?}, {:?}) is not covered by {role} '{idx_id}'",
                            entry.effective_from, entry.effective_to
                        )));
                    }
                    for idx_row in idx_rows {
                        if super::loaders::json::intervals_overlap(
                            idx_row.effective_from,
                            idx_row.effective_to,
                            entry.effective_from,
                            entry.effective_to,
                        ) && idx_row.record.currency != expected_currency
                        {
                            return Err(Error::Validation(format!(
                                "XCCY convention '{id}' {role} '{idx_id}' currency {} does not match pair currency {expected_currency}",
                                idx_row.record.currency
                            )));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn select_on<'a, T>(
        rows: Option<&'a Vec<DatedConvention<T>>>,
        id: &str,
        governing_date: Date,
    ) -> Result<&'a DatedConvention<T>> {
        let rows = rows.ok_or_else(|| Self::not_found(id))?;
        let mut matched: Option<&DatedConvention<T>> = None;
        for row in rows {
            if row.is_effective_on(governing_date) {
                if matched.is_some() {
                    return Err(Error::Validation(format!(
                        "Ambiguous convention '{id}' on {governing_date}: multiple effective entries"
                    )));
                }
                matched = Some(row);
            }
        }
        matched.ok_or_else(|| {
            Error::Validation(format!(
                "Convention '{id}' has no effective entry covering governing date {governing_date}"
            ))
        })
    }

    fn select_open_ended<'a, T>(
        rows: Option<&'a Vec<DatedConvention<T>>>,
        id: &str,
    ) -> Result<&'a T> {
        let rows = rows.ok_or_else(|| Self::not_found(id))?;
        if rows.len() != 1 || !rows[0].is_open_ended() {
            return Err(Error::Validation(format!(
                "Convention '{id}' has bounded or multiple dated entries; pass an explicit governing date"
            )));
        }
        Ok(&rows[0].record)
    }

    /// Resolve a dated rate-index convention effective on `governing_date`.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive rate-index identifier.
    /// * `governing_date` - Owner-selected trade, issue, contract, or rule-application date.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if no
    /// single entry covers `governing_date`.
    pub fn require_rate_index_on(
        &self,
        id: &IndexId,
        governing_date: Date,
    ) -> Result<&DatedConvention<RateIndexConventions>> {
        Self::select_on(self.rate_index.get(id), id.as_ref(), governing_date)
    }

    /// Resolve an open-ended rate-index convention by exact identifier.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive rate-index identifier.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if the
    /// entry has dated bounds or multiple editions.
    pub fn require_rate_index(&self, id: &IndexId) -> Result<&RateIndexConventions> {
        Self::select_open_ended(self.rate_index.get(id), id.as_ref())
    }

    /// Contractual reset lag of a registered rate index `id`, in fixing business days.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact benchmark identifier of the term coupon's index.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is not registered, or `Error::Validation`
    /// if the entry requires an explicit governing date.
    pub fn term_reset_lag_days(&self, id: &IndexId) -> Result<i32> {
        Ok(self.require_rate_index(id)?.default_reset_lag_days)
    }

    /// Resolve an exact CDS convention effective on `governing_date`.
    ///
    /// No `ANY` wildcard, missing-currency North America fallback, or
    /// Australia/New Zealand remapping to Asia is performed.
    ///
    /// # Arguments
    ///
    /// * `key` - Exact currency and documentation clause pair.
    /// * `governing_date` - Owner-selected trade, issue, contract, or rule-application date.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` when `key` is not explicitly registered, or
    /// `Error::Validation` when no single entry covers `governing_date`.
    pub fn resolve_cds_on(
        &self,
        key: &CdsConventionKey,
        governing_date: Date,
    ) -> Result<&DatedConvention<CdsConventionSpec>> {
        Self::select_on(self.cds.get(key), &key.to_string(), governing_date)
    }

    /// Resolve an exact open-ended CDS convention.
    ///
    /// No `ANY` wildcard, missing-currency North America fallback, or
    /// Australia/New Zealand remapping to Asia is performed.
    ///
    /// # Arguments
    ///
    /// * `key` - Exact currency and documentation clause pair.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` when `key` is not explicitly registered, or
    /// `Error::Validation` when the entry requires an explicit governing date.
    pub fn resolve_cds(&self, key: &CdsConventionKey) -> Result<&CdsConventionSpec> {
        Self::select_open_ended(self.cds.get(key), &key.to_string())
    }

    /// Resolve a dated swaption convention effective on `governing_date`.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive swaption convention identifier.
    /// * `governing_date` - Owner-selected governing convention date.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if no
    /// single entry covers `governing_date`.
    pub fn require_swaption_on(
        &self,
        id: &SwaptionConventionId,
        governing_date: Date,
    ) -> Result<&DatedConvention<SwaptionConventions>> {
        Self::select_on(self.swaption.get(id), &id.to_string(), governing_date)
    }

    /// Resolve an open-ended swaption convention by exact identifier.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive swaption convention identifier.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if the
    /// entry requires an explicit governing date.
    pub fn require_swaption(&self, id: &SwaptionConventionId) -> Result<&SwaptionConventions> {
        Self::select_open_ended(self.swaption.get(id), &id.to_string())
    }

    /// Resolve a dated inflation-swap convention effective on `governing_date`.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive inflation-swap convention identifier.
    /// * `governing_date` - Owner-selected governing convention date.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if no
    /// single entry covers `governing_date`.
    pub fn require_inflation_swap_on(
        &self,
        id: &InflationSwapConventionId,
        governing_date: Date,
    ) -> Result<&DatedConvention<InflationSwapConventions>> {
        Self::select_on(self.inflation_swap.get(id), &id.to_string(), governing_date)
    }

    /// Resolve an open-ended inflation-swap convention by exact identifier.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive inflation-swap convention identifier.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if the
    /// entry requires an explicit governing date.
    pub fn require_inflation_swap(
        &self,
        id: &InflationSwapConventionId,
    ) -> Result<&InflationSwapConventions> {
        Self::select_open_ended(self.inflation_swap.get(id), &id.to_string())
    }

    /// Resolve a dated interest-rate future convention effective on `governing_date`.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive IR future contract identifier.
    /// * `governing_date` - Owner-selected governing convention date.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if no
    /// single entry covers `governing_date`.
    pub fn require_ir_future_on(
        &self,
        id: &IrFutureContractId,
        governing_date: Date,
    ) -> Result<&DatedConvention<IrFutureConventions>> {
        Self::select_on(self.ir_future.get(id), &id.to_string(), governing_date)
    }

    /// Resolve an open-ended interest-rate future convention by exact identifier.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive IR future contract identifier.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if the
    /// entry requires an explicit governing date.
    pub fn require_ir_future(&self, id: &IrFutureContractId) -> Result<&IrFutureConventions> {
        Self::select_open_ended(self.ir_future.get(id), &id.to_string())
    }

    /// Resolve a dated cross-currency swap convention effective on `governing_date`.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive cross-currency convention identifier.
    /// * `governing_date` - Owner-selected governing convention date.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if no
    /// single entry covers `governing_date`.
    pub fn require_xccy_on(
        &self,
        id: &XccyConventionId,
        governing_date: Date,
    ) -> Result<&DatedConvention<XccyConventions>> {
        Self::select_on(self.xccy.get(id), &id.to_string(), governing_date)
    }

    /// Resolve an open-ended cross-currency swap convention by exact identifier.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact case-sensitive cross-currency convention identifier.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` if `id` is unknown, or `Error::Validation` if the
    /// entry requires an explicit governing date.
    pub fn require_xccy(&self, id: &XccyConventionId) -> Result<&XccyConventions> {
        Self::select_open_ended(self.xccy.get(id), &id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::conventions::CdsConvention;
    use crate::market::conventions::ids::CdsDocClause;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::StubKind;
    use time::macros::date;

    const RATE_INDEX_JSON: &str = r#"{
        "schema": "finstack_quant.calibration.conventions.registry.v1",
        "namespace": "calibration.rate_index",
        "version": 2,
        "entries": [
            {
                "ids": ["USD-TEST"],
                "effective_from": "2020-01-01",
                "effective_to": "2023-06-30",
                "provenance": { "authority": "Test", "source_version": "v1", "scope": "early" },
                "record": {
                    "currency": "USD",
                    "kind": "term",
                    "tenor": "3M",
                    "day_count": "act_360",
                    "default_payment_frequency": "3M",
                    "default_payment_lag_days": 0,
                    "default_reset_lag_days": 2,
                    "ois_compounding": null,
                    "market_calendar_id": "usny",
                    "fixing_calendar_id": "usny",
                    "market_settlement_days": 2,
                    "market_business_day_convention": "modified_following",
                    "default_fixed_leg_day_count": "30_360",
                    "default_fixed_leg_frequency": "6M",
                    "swap_end_of_month": true,
                    "swap_stub": "short_front"
                }
            },
            {
                "ids": ["USD-TEST"],
                "effective_from": "2023-06-30",
                "effective_to": "2026-01-01",
                "provenance": { "authority": "Test", "source_version": "v2", "scope": "late" },
                "record": {
                    "currency": "USD",
                    "kind": "term",
                    "tenor": "3M",
                    "day_count": "act_365f",
                    "default_payment_frequency": "3M",
                    "default_payment_lag_days": 1,
                    "default_reset_lag_days": 45,
                    "ois_compounding": null,
                    "market_calendar_id": "usny",
                    "fixing_calendar_id": "usny",
                    "market_settlement_days": 2,
                    "market_business_day_convention": "modified_following",
                    "default_fixed_leg_day_count": "30_360",
                    "default_fixed_leg_frequency": "6M",
                    "swap_end_of_month": true,
                    "swap_stub": "short_front"
                }
            }
        ]
    }"#;

    const EMPTY_CDS_JSON: &str = r#"{
        "schema": "finstack_quant.instruments.cds.conventions.registry.v2",
        "namespace": "instruments.cds.market_conventions",
        "version": 5,
        "entries": []
    }"#;

    const EMPTY_SWAPTION_JSON: &str = r#"{
        "schema": "finstack_quant.instruments.swaption.conventions.registry.v1",
        "namespace": "instruments.swaption.market_conventions",
        "version": 2,
        "entries": []
    }"#;

    const EMPTY_INFLATION_JSON: &str = r#"{
        "schema": "finstack_quant.instruments.inflation.conventions.registry.v1",
        "namespace": "instruments.inflation.market_conventions",
        "version": 2,
        "entries": []
    }"#;

    const EMPTY_IR_FUTURE_JSON: &str = r#"{
        "schema": "finstack_quant.calibration.conventions.registry.v1",
        "namespace": "calibration.ir_future",
        "version": 1,
        "entries": []
    }"#;

    const EMPTY_XCCY_JSON: &str = r#"{
        "schema": "finstack_quant.instruments.xccy.conventions.registry.v1",
        "namespace": "instruments.xccy.market_conventions",
        "version": 1,
        "entries": []
    }"#;

    #[test]
    fn dated_lookup_enforces_half_open_intervals_and_rejects_undated() {
        let reg = ConventionRegistry::from_json_sources(
            RATE_INDEX_JSON,
            EMPTY_CDS_JSON,
            EMPTY_SWAPTION_JSON,
            EMPTY_INFLATION_JSON,
            EMPTY_IR_FUTURE_JSON,
            EMPTY_XCCY_JSON,
        )
        .expect("dated registry");
        assert_eq!(reg.edition(ConventionFamily::RateIndex), 2);
        let id = IndexId::new("USD-TEST");

        // Before effective_from
        assert!(
            reg.require_rate_index_on(&id, date!(2019 - 12 - 31))
                .is_err()
        );
        // Inclusive lower bound
        let early = reg
            .require_rate_index_on(&id, date!(2020 - 01 - 01))
            .expect("early");
        assert_eq!(early.provenance.source_version, "v1");
        assert_eq!(early.edition, 2);
        assert_eq!(
            early.record.day_count,
            finstack_quant_core::dates::DayCount::Act360
        );
        // Shared boundary selects the later interval [2023-06-30, 2026-01-01)
        let late = reg
            .require_rate_index_on(&id, date!(2023 - 06 - 30))
            .expect("late");
        assert_eq!(late.provenance.source_version, "v2");
        assert_eq!(late.record.default_reset_lag_days, 45);
        assert_eq!(
            late.record.day_count,
            finstack_quant_core::dates::DayCount::Act365F
        );
        // Exclusive upper bound rejected
        assert!(
            reg.require_rate_index_on(&id, date!(2026 - 01 - 01))
                .is_err()
        );
        // Undated lookup rejected for multi-row dated entries
        assert!(reg.require_rate_index(&id).is_err());
    }

    #[test]
    fn duplicate_raw_keys_blank_ids_schema_zero_and_wrong_namespace_rejected() {
        let dup_json = r#"{
            "schema": "finstack_quant.instruments.inflation.conventions.registry.v1",
            "namespace": "instruments.inflation.market_conventions",
            "version": 1,
            "version": 2,
            "entries": []
        }"#;
        assert!(super::super::loaders::inflation_swap::load_registry_from_str(dup_json).is_err());

        let schema_zero = r#"{
            "schema": "finstack_quant.instruments.inflation.conventions.registry.v0",
            "namespace": "instruments.inflation.market_conventions",
            "version": 1,
            "entries": []
        }"#;
        assert!(
            super::super::loaders::inflation_swap::load_registry_from_str(schema_zero).is_err()
        );

        let wrong_ns = r#"{
            "schema": "finstack_quant.instruments.inflation.conventions.registry.v1",
            "namespace": "calibration.ir_future",
            "version": 1,
            "entries": []
        }"#;
        assert!(super::super::loaders::inflation_swap::load_registry_from_str(wrong_ns).is_err());

        let blank_id = r#"{
            "schema": "finstack_quant.instruments.inflation.conventions.registry.v1",
            "namespace": "instruments.inflation.market_conventions",
            "version": 1,
            "entries": [{
                "ids": ["   "],
                "effective_from": null,
                "effective_to": null,
                "provenance": { "authority": "ISDA", "source_version": "v1", "scope": "test" },
                "record": {
                    "calendar_id": "usny",
                    "settlement_days": 2,
                    "business_day_convention": "modified_following",
                    "day_count": "one_one",
                    "inflation_lag": "3M",
                    "interpolation": "linear"
                }
            }]
        }"#;
        assert!(super::super::loaders::inflation_swap::load_registry_from_str(blank_id).is_err());

        let padded_id = blank_id.replace("\"   \"", "\" USD-CPI \"");
        assert!(super::super::loaders::inflation_swap::load_registry_from_str(&padded_id).is_err());

        let zero_edition = EMPTY_INFLATION_JSON.replace("\"version\": 2", "\"version\": 0");
        assert!(
            super::super::loaders::inflation_swap::load_registry_from_str(&zero_edition).is_err()
        );
    }

    #[test]
    fn overlapping_intervals_and_bad_cross_refs_are_rejected() {
        let overlapping = RATE_INDEX_JSON.replace(
            "2023-06-30\",\n                \"effective_to\": \"2026-01-01",
            "2023-06-29\",\n                \"effective_to\": \"2026-01-01",
        );
        assert!(super::super::loaders::rate_index::load_registry_from_str(&overlapping).is_err());

        let bad_swaption = r#"{
            "schema": "finstack_quant.instruments.swaption.conventions.registry.v1",
            "namespace": "instruments.swaption.market_conventions",
            "version": 2,
            "entries": [{
                "ids": ["USD"],
                "effective_from": null,
                "effective_to": null,
                "provenance": { "authority": "ISDA", "source_version": "v1", "scope": "test" },
                "record": {
                    "calendar_id": "usny",
                    "settlement_days": 2,
                    "business_day_convention": "modified_following",
                    "fixed_leg_frequency": "1Y",
                    "fixed_leg_day_count": "act_360",
                    "float_leg_index": "NONEXISTENT-INDEX"
                }
            }]
        }"#;
        assert!(
            ConventionRegistry::from_json_sources(
                RATE_INDEX_JSON,
                EMPTY_CDS_JSON,
                bad_swaption,
                EMPTY_INFLATION_JSON,
                EMPTY_IR_FUTURE_JSON,
                EMPTY_XCCY_JSON,
            )
            .is_err()
        );
    }

    #[test]
    fn interval_coverage_skips_disjoint_prior_intervals_without_rewinding_cursor() {
        let gapped_rate_index = RATE_INDEX_JSON
            .replace(
                "\"effective_to\": \"2023-06-30\"",
                "\"effective_to\": \"2022-01-01\"",
            )
            .replace(
                "\"effective_from\": \"2023-06-30\"",
                "\"effective_from\": \"2023-01-01\"",
            );
        let swaption_in_later_interval = r#"{
            "schema": "finstack_quant.instruments.swaption.conventions.registry.v1",
            "namespace": "instruments.swaption.market_conventions",
            "version": 2,
            "entries": [{
                "ids": ["USD"],
                "effective_from": "2023-01-01",
                "effective_to": "2025-01-01",
                "provenance": { "authority": "ISDA", "source_version": "v1", "scope": "test" },
                "record": {
                    "calendar_id": "usny",
                    "settlement_days": 2,
                    "business_day_convention": "modified_following",
                    "fixed_leg_frequency": "1Y",
                    "fixed_leg_day_count": "act_360",
                    "float_leg_index": "USD-TEST"
                }
            }]
        }"#;
        assert!(
            ConventionRegistry::from_json_sources(
                &gapped_rate_index,
                EMPTY_CDS_JSON,
                swaption_in_later_interval,
                EMPTY_INFLATION_JSON,
                EMPTY_IR_FUTURE_JSON,
                EMPTY_XCCY_JSON,
            )
            .is_ok(),
            "disjoint prior [2020, 2022) must not rewind cursor for [2023, 2025)"
        );

        let swaption_across_gap =
            swaption_in_later_interval.replace("\"2023-01-01\"", "\"2021-01-01\"");
        assert!(
            ConventionRegistry::from_json_sources(
                &gapped_rate_index,
                EMPTY_CDS_JSON,
                &swaption_across_gap,
                EMPTY_INFLATION_JSON,
                EMPTY_IR_FUTURE_JSON,
                EMPTY_XCCY_JSON,
            )
            .is_err(),
            "interval spanning gap [2022, 2023) must be rejected"
        );
    }

    #[test]
    fn term_reset_lag_days_errors_on_unknown_id() {
        let registry = ConventionRegistry::try_global().expect("registry");
        assert_eq!(
            registry
                .term_reset_lag_days(&IndexId::new("USD-SOFR-3M"))
                .expect("known"),
            2
        );
        assert!(
            registry
                .term_reset_lag_days(&IndexId::new("CUSTOM-SERIES"))
                .is_err()
        );
    }

    #[test]
    fn resolve_cds_requires_exact_registered_rows_with_no_fallbacks() {
        let registry = ConventionRegistry::try_global().expect("registry");

        let usd_cr14 = registry
            .resolve_cds(&CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::Cr14,
            })
            .expect("explicit USD CR14 row");
        assert_eq!(usd_cr14.family, CdsConvention::IsdaNa);
        assert_eq!(usd_cr14.calendar_id, "usny");
        assert_eq!(
            usd_cr14.business_day_convention,
            finstack_quant_core::dates::BusinessDayConvention::Following
        );
        assert_eq!(usd_cr14.settlement_days, 3);
        assert_eq!(usd_cr14.stub, StubKind::ShortFront);

        let eur_mm14 = registry
            .resolve_cds(&CdsConventionKey {
                currency: Currency::EUR,
                doc_clause: CdsDocClause::Mm14,
            })
            .expect("explicit EUR MM14 row");
        assert_eq!(eur_mm14.family, CdsConvention::IsdaEu);
        assert_eq!(eur_mm14.calendar_id, "target2");
        assert_eq!(eur_mm14.settlement_days, 1);

        let aud_as = registry
            .resolve_cds(&CdsConventionKey {
                currency: Currency::AUD,
                doc_clause: CdsDocClause::IsdaAs,
            })
            .expect("explicit AUD IsdaAs row");
        assert_eq!(aud_as.calendar_id, "auce");

        // No Au/Nz -> As remapping and no ANY / NA missing-currency fallback.
        for (currency, doc_clause) in [
            (Currency::AUD, CdsDocClause::IsdaAu),
            (Currency::NZD, CdsDocClause::IsdaNz),
            (Currency::BRL, CdsDocClause::Cr14),
            (Currency::BRL, CdsDocClause::IsdaNa),
            (Currency::CAD, CdsDocClause::Cr14),
        ] {
            let err = registry
                .resolve_cds(&CdsConventionKey {
                    currency,
                    doc_clause,
                })
                .expect_err("unregistered CDS key must not fall back");
            assert!(
                matches!(
                    err,
                    Error::Input(finstack_quant_core::InputError::NotFound { .. })
                ),
                "expected NotFound for {currency}:{doc_clause:?}, got {err}"
            );
        }
    }

    #[test]
    fn ir_future_and_usd_calendars_are_validated() {
        let registry = ConventionRegistry::try_global().expect("registry");
        assert_eq!(
            registry
                .require_swaption(&SwaptionConventionId::new("USD"))
                .expect("USD swaption")
                .calendar_id,
            "usny"
        );
        assert_eq!(
            registry
                .require_inflation_swap(&InflationSwapConventionId::new("USD-CPI"))
                .expect("USD CPI")
                .calendar_id,
            "usny"
        );
    }

    #[test]
    fn rate_index_rejects_negative_payment_and_settlement_lags() {
        let neg_pay = RATE_INDEX_JSON.replace(
            "\"default_payment_lag_days\": 0",
            "\"default_payment_lag_days\": -1",
        );
        assert!(super::super::loaders::rate_index::load_registry_from_str(&neg_pay).is_err());

        let neg_settle = RATE_INDEX_JSON.replace(
            "\"market_settlement_days\": 2",
            "\"market_settlement_days\": -1",
        );
        assert!(super::super::loaders::rate_index::load_registry_from_str(&neg_settle).is_err());
    }
}
