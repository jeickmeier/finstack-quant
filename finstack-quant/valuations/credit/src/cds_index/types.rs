//! CDS Index types and implementations.
//!
//! This module defines the `CdsIndex` instrument along with its pricing
//! configuration and constituents. The index can be priced in two modes:
//! - `SingleCurve`: delegate to a synthetic single-name CDS priced off a
//!   single index hazard curve.
//! - `Constituents`: expand into per-name CDS positions with weights and
//!   aggregate results across names.

use crate::CreditParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_valuations_core::instruments::MarketDependencies;
use rust_decimal::Decimal;
use time::macros::date;

// Reuse CDS components for conventions and legs
use crate::cds::CreditDefaultSwap;
use crate::{PremiumLegSpec, ProtectionLegSpec};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::{CdsConvention, CdsValuationConvention};

use super::parameters::CdsIndexParams;
use finstack_quant_valuations_core::impl_instrument_base;

/// Pricing mode for CDS indices.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum IndexPricing {
    /// Price the index against a single index hazard curve (synthetic CDS)
    SingleCurve,
    /// Price each issuer separately and aggregate by weight
    Constituents,
}

/// Constituent in a CDS index with weight and credit parameters.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CdsIndexConstituent {
    /// Credit configuration for the issuer (includes hazard curve id and recovery)
    pub credit: CreditParams,
    /// Weight of the issuer in the index notional (e.g., 1/125.0 for CDX IG)
    pub weight: f64,
    /// Whether the constituent has defaulted. Defaulted names are excluded from the
    /// premium leg but their settled protection payment is already reflected in `index_factor`.
    /// Per O'Kane (2008) Ch. 7: "On default, the protection payment is settled and the
    /// name is removed from the index. The index factor adjusts to reflect the reduced notional."
    #[serde(default)]
    pub defaulted: bool,
}

impl CdsIndexConstituent {
    /// Construct an active (non-defaulted) constituent.
    ///
    /// Common case for new trades: `defaulted` defaults to `false`. Mark
    /// names as defaulted explicitly via the struct literal when modeling
    /// post-default state.
    pub fn active(credit: CreditParams, weight: f64) -> Self {
        Self {
            credit,
            weight,
            defaulted: false,
        }
    }

    /// Validate constituent credit parameters (`recovery_rate` in `[0.0, 1.0)`).
    ///
    /// # Errors
    ///
    /// Returns a validation error when `credit.recovery_rate` is non-finite or
    /// outside `[0.0, 1.0)`.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.credit.validate()
    }
}

/// CDS Index instrument definition
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct CdsIndex {
    /// Whether scheduled premium and actual upfront payable on the valuation date
    /// are still due. A booked trade must explicitly elect this boundary.
    pub include_valuation_date_cashflows: bool,
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Index name, e.g., "CDX.NA.IG", "CDX.NA.HY", "iTraxx Europe"
    pub index_name: String,
    /// Series number (e.g., 42)
    pub series: u16,
    /// Version number within series
    pub version: u16,
    /// Notional amount of the index
    pub notional: Money,
    /// Index factor (fraction of surviving notional since series inception)
    pub index_factor: f64,
    /// Protection buyer/seller perspective
    pub side: PayReceive,
    /// Regional ISDA convention
    pub convention: CdsConvention,
    /// Premium leg specification (coupon schedule and discounting)
    pub premium_leg: PremiumLegSpec,
    /// Protection leg specification (credit curve and settlement)
    pub protection_leg: ProtectionLegSpec,
    /// Pricing aggregation mode
    pub pricing: IndexPricing,
    /// Optional list of constituents when using `IndexPricing::Constituents`
    #[serde(default)]
    #[builder(default)]
    pub constituents: Vec<CdsIndexConstituent>,
    /// Number of reference entities in the index pool.
    ///
    /// Required for portfolio-level analytics (e.g. jump-to-default) when
    /// `constituents` is empty (`SingleCurve` mode), since the per-name
    /// risk number is `notional / N · LGD`. Index pool sizes drift with
    /// series — iTraxx Crossover has been 75 names only since Series 9,
    /// and CDX.NA.HY membership varies — so this is supplied explicitly
    /// rather than inferred from `index_name`. Standard presets populate
    /// it via `CdsIndex::from_preset`; set it directly with
    /// `with_num_constituents` for custom indices.
    #[serde(default)]
    #[builder(default)]
    pub num_constituents: Option<u32>,
    /// Contractual upfront payment `(payment date, amount)` on the index
    /// notional. A positive amount is paid by the protection buyer to the
    /// seller; a negative amount by the seller to the buyer. It is
    /// discounted from its payment date and dropped once that date is before
    /// the valuation date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<(finstack_quant_core::wire::DateWire, Money)>")
    )]
    #[builder(default)]
    pub upfront: Option<(Date, Money)>,
    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Valuation presentation convention.
    ///
    /// Defaults to Bloomberg CDSW clean. Set `IsdaDirty` only when
    /// reproducing academic ISDA Standard Model literature or dirty cash conservation.
    #[serde(default)]
    #[builder(default)]
    pub valuation_convention: CdsValuationConvention,
    /// Optional OTC margin specification for VM/IM.
    ///
    /// CDS indices are typically cleared through ICE Clear Credit. Use
    /// `OtcMarginSpec::cleared("ICE", Currency::USD)` for standard cleared
    /// indices. Bilateral SIMM indices must attach an explicit
    /// `SimmCreditClassification` rather than infer qualifying status from the
    /// index name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_spec: Option<OtcMarginSpec>,
    /// Attributes for tagging and selection
    #[serde(default)]
    #[builder(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(CdsIndex);

impl CdsIndex {
    /// Create a canonical example CDS Index for testing and documentation.
    ///
    /// Returns a CDX.NA.IG series 42 index with standard conventions.
    pub fn example() -> finstack_quant_core::Result<Self> {
        let convention = CdsConvention::IsdaNa;
        let day_count = convention.get_spec()?.day_count;
        let frequency = convention.get_spec()?.frequency;
        let business_day_convention = convention.get_spec()?.business_day_convention;
        let stub = convention.get_spec()?.stub;

        Ok(Self {
            id: InstrumentId::new("CDX-IG-42"),
            include_valuation_date_cashflows: false,
            index_name: "CDX.NA.IG".to_string(),
            series: 42,
            version: 1,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            index_factor: 1.0,
            side: PayReceive::Pay,
            convention,
            premium_leg: PremiumLegSpec {
                date_regime: crate::CdsDateRegime::Standard,
                start: date!(2024 - 03 - 20),
                end: date!(2029 - 12 - 20),
                frequency,
                stub,
                business_day_convention,
                calendar_id: Some(convention.get_spec()?.calendar_id.as_str().into()),
                day_count,
                coupon_bp: Decimal::from(60),
                discount_curve_id: CurveId::new("USD-OIS"),
            },
            protection_leg: ProtectionLegSpec {
                credit_curve_id: CurveId::new("CDX.NA.IG.HAZARD"),
                recovery_rate: 0.40,
                settlement_delay: convention.get_spec()?.settlement_days,
            },
            pricing: IndexPricing::SingleCurve,
            constituents: Vec::new(),
            num_constituents: Some(125),
            upfront: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            valuation_convention: CdsValuationConvention::default(),
            margin_spec: None,
            attributes: Attributes::new(),
        })
    }

    /// Construct a `CdsIndex` from a preset descriptor and the trade terms.
    ///
    /// The preset supplies the index name, series, version, running coupon,
    /// constituent count and regional ISDA convention (schedule terms and
    /// settlement lag); `params` supplies the trade terms. Trade state that is
    /// orthogonal to the preset (constituents, index factor) is attached via
    /// the chained `with_*` methods on the returned instrument.
    ///
    /// # Arguments
    ///
    /// * `preset` - Standard index series descriptor, e.g.
    ///   [`CdsIndexParams::cdx_na_ig`].
    /// * `params` - Trade id, notional, side, start and end dates, recovery
    ///   rate, discount curve and index hazard curve.
    ///
    /// # Example
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::types::{CurveId, InstrumentId};
    /// use finstack_quant_valuations_core::instruments::PayReceive;
    /// use finstack_quant_valuations_credit::cds::CdsTradeParams;
    /// use finstack_quant_valuations_credit::cds_index::{CdsIndex, CdsIndexParams};
    /// use time::macros::date;
    ///
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let idx = CdsIndex::from_preset(
    ///     &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
    ///     CdsTradeParams {
    ///         id: InstrumentId::new("CDX-IG-42"),
    ///         notional: Money::from((10_000_000_i64, Currency::USD)),
    ///         side: PayReceive::Pay,
    ///         include_valuation_date_cashflows: false,
    ///         start: date!(2024 - 03 - 20),
    ///         end: date!(2029 - 06 - 20),
    ///         recovery_rate: 0.40,
    ///         discount_curve_id: CurveId::new("USD-OIS"),
    ///         credit_curve_id: CurveId::new("CDX.NA.IG.HAZARD"),
    ///     },
    /// )?
    /// .with_index_factor(0.96);
    /// assert_eq!(idx.series, 42);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if `preset.coupon_bp` cannot be represented
    /// as `Decimal`.
    pub fn from_preset(
        preset: &CdsIndexParams,
        params: crate::cds::CdsTradeParams,
    ) -> finstack_quant_core::Result<Self> {
        let crate::cds::CdsTradeParams {
            id,
            notional,
            side,
            include_valuation_date_cashflows,
            start,
            end,
            recovery_rate,
            discount_curve_id,
            credit_curve_id,
        } = params;
        let convention = preset.convention;
        let day_count = convention.get_spec()?.day_count;
        let frequency = convention.get_spec()?.frequency;
        let business_day_convention = convention.get_spec()?.business_day_convention;
        let stub = convention.get_spec()?.stub;

        let coupon_bp = finstack_quant_core::decimal::f64_to_decimal(preset.coupon_bp)?;

        let index = Self {
            id,
            index_name: preset.index_name.clone(),
            series: preset.series,
            version: preset.version,
            notional,
            include_valuation_date_cashflows,
            index_factor: 1.0,
            side,
            convention,
            premium_leg: PremiumLegSpec {
                date_regime: crate::CdsDateRegime::Standard,
                start,
                end,
                frequency,
                stub,
                business_day_convention,
                calendar_id: Some(convention.get_spec()?.calendar_id.as_str().into()),
                day_count,
                coupon_bp,
                discount_curve_id,
            },
            protection_leg: ProtectionLegSpec {
                credit_curve_id,
                recovery_rate,
                settlement_delay: convention.get_spec()?.settlement_days,
            },
            pricing: IndexPricing::SingleCurve,
            constituents: Vec::new(),
            num_constituents: preset.num_constituents,
            upfront: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            valuation_convention: CdsValuationConvention::default(),
            margin_spec: None,
            attributes: Attributes::new(),
        };
        index.validate()?;
        Ok(index)
    }

    /// Set the number of reference entities in the index pool.
    ///
    /// Use this for custom or off-series indices whose membership count is
    /// not carried by a standard preset. Required for jump-to-default and
    /// other per-name analytics when `constituents` is empty.
    pub fn with_num_constituents(mut self, num_constituents: u32) -> Self {
        self.num_constituents = Some(num_constituents);
        self
    }

    /// Set the index factor (fraction of original notional surviving).
    ///
    /// Defaults to 1.0. Set to less than 1.0 when modeling an index after
    /// one or more constituents have defaulted; pair with `defaulted=true`
    /// on the corresponding `CdsIndexConstituent`s. Validation occurs at
    /// pricing time and rejects `index_factor` values that exceed
    /// `1 − Σ defaulted weights`.
    pub fn with_index_factor(mut self, factor: f64) -> Self {
        self.index_factor = factor;
        self
    }

    /// Validate trade-state invariants shared by all pricing modes.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_date_range_strict(
            self.premium_leg.start,
            self.premium_leg.end,
            "CDS Index premium",
        )?;
        finstack_quant_core::validation::validate_recovery_rate(self.protection_leg.recovery_rate)?;
        if !self.index_factor.is_finite() || !(0.0..=1.0).contains(&self.index_factor) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS Index '{}' has invalid index_factor {} (must be finite and within [0, 1])",
                self.id, self.index_factor
            )));
        }
        if !self.notional.amount().is_finite() || self.notional.amount() == 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS Index '{}' notional must be finite and non-zero, got {}",
                self.id,
                self.notional.amount()
            )));
        }
        if self.pricing == IndexPricing::Constituents {
            if self.constituents.is_empty() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CDS Index '{}' has pricing=Constituents but no constituents supplied",
                    self.id
                )));
            }
            for (i, constituent) in self.constituents.iter().enumerate() {
                if !constituent.weight.is_finite() || constituent.weight <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CDS Index '{}' constituent #{} ('{}') has invalid weight {} \
                         (must be finite and > 0)",
                        self.id,
                        i + 1,
                        constituent.credit.credit_curve_id,
                        constituent.weight
                    )));
                }
                finstack_quant_core::validation::validate_recovery_rate(
                    constituent.credit.recovery_rate,
                )?;
            }
        }
        if let Some(margin_spec) = &self.margin_spec {
            margin_spec.validate_for_credit()?;
        }
        if let Some((_, upfront)) = self.upfront
            && upfront.currency() != self.notional.currency()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS Index '{}' upfront currency {} must match notional currency {}",
                self.id,
                upfront.currency(),
                self.notional.currency()
            )));
        }
        Ok(())
    }

    /// Map this index to a synthetic single-name CDS for valuation reuse.
    ///
    /// The synthetic CDS notional reflects `notional × index_factor`, i.e.
    /// the surviving notional. Pricing this synthetic CDS directly therefore
    /// produces the same dollar leg PVs as `IndexPricing::SingleCurve` mode
    /// on the index itself.
    pub fn to_synthetic_cds(&self) -> finstack_quant_core::Result<CreditDefaultSwap> {
        Ok(CreditDefaultSwap {
            id: self.id.to_owned(),
            include_valuation_date_cashflows: self.include_valuation_date_cashflows,
            notional: Money::new(
                self.notional.amount() * self.index_factor,
                self.notional.currency(),
            )?,
            side: self.side,
            convention: self.convention,
            premium_leg: self.premium_leg.clone(),
            protection_leg: self.protection_leg.clone(),
            instrument_pricing_overrides: self.instrument_pricing_overrides.clone(),
            metric_pricing_overrides: self.metric_pricing_overrides.clone(),
            scenario_pricing_overrides: self.scenario_pricing_overrides.clone(),
            valuation_convention: self.valuation_convention,
            upfront: None,
            doc_clause: None,
            protection_effective_date: None,
            margin_spec: self.margin_spec.clone(),
            attributes: self.attributes.clone(),
        })
    }

    /// Distinct credit curve identifiers consumed under the current pricing mode.
    pub(crate) fn credit_curve_ids(&self) -> Vec<CurveId> {
        match self.pricing {
            IndexPricing::SingleCurve => vec![self.protection_leg.credit_curve_id.clone()],
            IndexPricing::Constituents => {
                let mut curve_ids = Vec::new();
                for constituent in self
                    .constituents
                    .iter()
                    .filter(|constituent| !constituent.defaulted)
                {
                    let curve_id = &constituent.credit.credit_curve_id;
                    if !curve_ids.contains(curve_id) {
                        curve_ids.push(curve_id.clone());
                    }
                }
                curve_ids
            }
        }
    }

    /// Configure explicit constituents with custom weights.
    pub fn with_constituents(mut self, constituents: Vec<CdsIndexConstituent>) -> Self {
        if constituents.is_empty() {
            self.constituents.clear();
            self.pricing = IndexPricing::SingleCurve;
        } else {
            self.constituents = constituents;
            self.pricing = IndexPricing::Constituents;
        }
        self
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CdsIndex {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.include_valuation_date_cashflows
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CdsIndex,
        crate::CREDIT
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        CdsIndex::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::HazardRate
    }

    fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
        Some(self)
    }
    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut deps = MarketDependencies::new();
        deps.add_discount_curve(self.premium_leg.discount_curve_id.clone());
        for credit_id in self.credit_curve_ids() {
            deps.add_credit_curve(credit_id);
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        self.npv(curves, as_of)
    }

    fn valuation_details(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        crate::family::credit_derivative_details(
            finstack_quant_valuations_core::pricer::ModelKey::HazardRate,
            Some("isda_standard_model"),
        )
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.premium_leg.end)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CdsIndex {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let schedule = self.build_projected_schedule(curves, as_of)?;
        Ok(schedule.with_representation(
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
        ))
    }
}

// In Constituents mode, include per-constituent credit curves so that DV01/BucketedDV01
// correctly bump all credit curves, not just the index-level one.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simm_margin_spec_without_credit_classification_is_rejected() {
        let mut index = CdsIndex::example().expect("example");
        index.margin_spec = Some(
            finstack_quant_margin::types::OtcMarginSpec::usd_bilateral().expect("margin spec"),
        );

        let error = index.validate().expect_err("classification is mandatory");
        assert!(error.to_string().contains("simm_credit_classification"));
    }

    #[test]
    fn classified_simm_margin_spec_is_valid() {
        let mut index = CdsIndex::example().expect("example");
        index.margin_spec = Some(
            finstack_quant_margin::types::OtcMarginSpec::usd_bilateral()
                .expect("margin spec")
                .with_simm_credit_classification(
                    finstack_quant_margin::types::SimmCreditClassification::Qualifying {
                        sector: finstack_quant_margin::types::SimmCreditSector::Residual,
                    },
                ),
        );

        index.validate().expect("classified index");
    }
}
