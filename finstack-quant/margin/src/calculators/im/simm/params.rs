//! SIMM version enum, parameter resolution, bucket/tenor helpers, and detail collector.

use crate::calculators::traits::{
    SimmBucketDetail, SimmComponentDetail, SimmDetail, SimmWeightedSensitivity,
};
use crate::registry::{MarginRegistry, SimmParams};
use crate::types::{SimmCreditSector, SimmRiskClass, ordered_pair, ordered_tenor_pair};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use std::collections::BTreeMap;

/// SIMM version identifier.
///
/// Version choice controls the registry-backed risk weights, correlations, and
/// concentration thresholds used by the calculator.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[schemars(inline)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SimmVersion {
    /// SIMM v2.6 (2023)
    #[default]
    V2_6,
}

impl SimmVersion {
    /// Stable lowercase identifier used in machine-readable APIs.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::V2_6 => "v2_6",
        }
    }
}

impl std::fmt::Display for SimmVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SimmVersion::V2_6 => write!(f, "SIMM v2.6"),
        }
    }
}

impl std::str::FromStr for SimmVersion {
    type Err = String;

    fn from_str(raw: &str) -> std::result::Result<Self, Self::Err> {
        match raw {
            "v2_6" => Ok(Self::V2_6),
            _ => Err(format!(
                "unknown SIMM version '{raw}' (expected 'v2_6'). Versions are \
                 selectable only when their ISDA-published parameter tables are \
                 shipped in the margin registry."
            )),
        }
    }
}

/// Canonical SIMM curvature breakdown/component label matching the Delta/Vega
/// prefix taxonomy (`IR`, `Credit_Qualifying`, `Credit_NonQualifying`,
/// `Equity`, `FX`, `Commodity`).
pub(super) const fn curvature_component_label(class: SimmRiskClass) -> &'static str {
    match class {
        SimmRiskClass::InterestRate => "IR_Curvature",
        SimmRiskClass::CreditQualifying => "Credit_Qualifying_Curvature",
        SimmRiskClass::CreditNonQualifying => "Credit_NonQualifying_Curvature",
        SimmRiskClass::Equity => "Equity_Curvature",
        SimmRiskClass::Fx => "FX_Curvature",
        SimmRiskClass::Commodity => "Commodity_Curvature",
    }
}

/// Currency groups in historical v2.6 paragraphs 33 and 75.
pub(super) fn ir_currency_group(currency: Currency) -> &'static str {
    match currency {
        Currency::USD | Currency::EUR | Currency::GBP => "regular_well_traded",
        Currency::AUD
        | Currency::CAD
        | Currency::CHF
        | Currency::DKK
        | Currency::HKD
        | Currency::KRW
        | Currency::NOK
        | Currency::NZD
        | Currency::SEK
        | Currency::SGD
        | Currency::TWD => "regular_less_traded",
        Currency::JPY => "low",
        _ => "high",
    }
}

pub(super) fn fx_high_volatility(currency: Currency) -> bool {
    matches!(currency, Currency::BRL | Currency::RUB | Currency::TRY)
}

pub(super) fn fx_category(currency: Currency) -> &'static str {
    match currency {
        Currency::USD
        | Currency::EUR
        | Currency::JPY
        | Currency::GBP
        | Currency::AUD
        | Currency::CHF
        | Currency::CAD => "1",
        Currency::BRL
        | Currency::CNY
        | Currency::HKD
        | Currency::INR
        | Currency::KRW
        | Currency::MXN
        | Currency::NOK
        | Currency::NZD
        | Currency::RUB
        | Currency::SEK
        | Currency::SGD
        | Currency::TRY
        | Currency::ZAR => "2",
        _ => "3",
    }
}

pub(super) fn concentration(raw_sensitivity: f64, threshold: f64) -> Result<f64> {
    if !raw_sensitivity.is_finite() || !threshold.is_finite() || threshold <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "SIMM concentration requires finite sensitivity ({raw_sensitivity}) and positive finite threshold ({threshold})"
        )));
    }
    let ratio = raw_sensitivity.abs() / threshold;
    if !ratio.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "SIMM concentration ratio overflowed".to_string(),
        ));
    }
    Ok(ratio.sqrt().max(1.0))
}

#[inline]
pub(super) fn concentration_ratio(a: f64, b: f64) -> f64 {
    if !a.is_finite() || !b.is_finite() || a <= 0.0 || b <= 0.0 {
        f64::NAN
    } else {
        a.min(b) / a.max(b)
    }
}

#[inline]
pub(super) fn clamp_signed_sum(sum: f64, k: f64) -> Result<f64> {
    if !k.is_finite() || k < 0.0 || !sum.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "SIMM bucket aggregation produced invalid values (sum={sum}, k={k})"
        )));
    }
    Ok(sum.clamp(-k, k))
}

/// Optional collector for per-bucket aggregation detail. `None` on the
/// margin-only paths, so they build no detail rows.
pub(super) type BucketSink<'a> = Option<&'a mut Vec<SimmBucketDetail>>;

/// Serde label of a credit sector, used as its bucket label.
pub(super) fn sector_label(sector: SimmCreditSector) -> String {
    finstack_quant_core::wire::serde_label(&sector).unwrap_or_else(|_| format!("{sector:?}"))
}

/// Accumulates [`SimmComponentDetail`] rows, breakdown entries, and risk-class margins.
pub(super) struct DetailCollector {
    pub(super) currency: Currency,
    /// Buckets of the component currently being aggregated.
    pub(super) scratch: Vec<SimmBucketDetail>,
    pub(super) components: Vec<SimmComponentDetail>,
    pub(super) curvature: Vec<SimmComponentDetail>,
    pub(super) breakdown: BTreeMap<String, Money>,
    pub(super) risk_class_margins: FxHashMap<SimmRiskClass, f64>,
}

impl DetailCollector {
    pub(super) fn new(currency: Currency) -> Self {
        Self {
            currency,
            scratch: Vec::new(),
            components: Vec::new(),
            curvature: Vec::new(),
            breakdown: BTreeMap::new(),
            risk_class_margins: FxHashMap::default(),
        }
    }

    /// Bucket sink for the next delta or vega component.
    pub(super) fn sink(&mut self) -> BucketSink<'_> {
        Some(&mut self.scratch)
    }

    /// Close the component whose buckets were just written to [`Self::sink`].
    /// Components with no positive margin are dropped, matching `breakdown`.
    pub(super) fn record(
        &mut self,
        component: &str,
        risk_class: SimmRiskClass,
        historical_volatility_ratio: f64,
        margin: f64,
    ) -> Result<()> {
        let buckets = std::mem::take(&mut self.scratch);
        if !margin.is_finite() || margin < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SIMM component '{component}' produced invalid margin {margin}"
            )));
        }
        if margin > 0.0 {
            self.components.push(SimmComponentDetail {
                component: component.to_owned(),
                risk_class,
                historical_volatility_ratio,
                buckets,
                margin,
            });
            self.breakdown
                .insert(component.to_owned(), Money::new(margin, self.currency)?);
            let total = self.risk_class_margins.entry(risk_class).or_insert(0.0);
            *total += margin;
            if !total.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SIMM risk-class margin overflowed for {risk_class}"
                )));
            }
        }
        Ok(())
    }

    pub(super) fn finish(
        mut self,
        mpor_scale: f64,
    ) -> Result<(BTreeMap<String, Money>, SimmDetail)> {
        self.curvature.retain(|component| component.margin > 0.0);
        self.curvature.sort_by_key(|component| component.risk_class);
        self.components.append(&mut self.curvature);
        for value in self.breakdown.values_mut() {
            *value = value.checked_mul_f64(mpor_scale)?;
        }
        let risk_class_margins = self
            .risk_class_margins
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        Ok((
            self.breakdown,
            SimmDetail {
                components: self.components,
                risk_class_margins,
                mpor_scale,
            },
        ))
    }
}

/// Single-bucket detail: `K_b` is the component margin itself.
pub(super) fn single_bucket(
    bucket: &str,
    weighted_sensitivities: Vec<SimmWeightedSensitivity>,
    k: f64,
) -> Result<SimmBucketDetail> {
    let sum: f64 = weighted_sensitivities
        .iter()
        .map(|row| row.weighted_sensitivity)
        .sum();
    let signed_sum = clamp_signed_sum(sum, k)?;
    Ok(SimmBucketDetail {
        bucket: bucket.to_owned(),
        weighted_sensitivities,
        k,
        signed_sum,
    })
}

// Lookup helpers for SimmParams fields.
impl SimmParams {
    pub(super) fn correlation(&self, a: SimmRiskClass, b: SimmRiskClass) -> Result<f64> {
        if a == b {
            return Ok(1.0);
        }
        let key = ordered_pair(a, b);
        self.risk_class_correlations
            .get(&key)
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "SIMM params missing risk_class_correlations for ({a:?}, {b:?})"
                ))
            })
    }

    pub(super) fn cq_bucket_weight(&self, sector: SimmCreditSector) -> Result<f64> {
        self.cq_bucket_weights.get(&sector).copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "SIMM params missing cq_bucket_weights for {sector:?}"
            ))
        })
    }

    pub(super) fn cq_inter_bucket_correlation(
        &self,
        a: SimmCreditSector,
        b: SimmCreditSector,
    ) -> Result<f64> {
        if a == b {
            return Ok(1.0);
        }
        let key = ordered_pair(a, b);
        self.cq_inter_bucket_correlations
            .get(&key)
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "SIMM params missing cq_inter_bucket_correlations for ({a:?}, {b:?})"
                ))
            })
    }

    /// Look up 1-based SIMM commodity buckets in the row-major registry matrix.
    pub(super) fn commodity_inter_bucket_correlation(&self, a: u8, b: u8) -> Result<f64> {
        let count = usize::from(crate::types::SIMM_COMMODITY_BUCKET_COUNT);
        let a_idx = usize::from(a);
        let b_idx = usize::from(b);
        if a_idx == 0 || b_idx == 0 || a_idx > count || b_idx > count {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SIMM commodity bucket id out of range 1..={count}: ({a}, {b})"
            )));
        }
        let idx = (a_idx - 1) * count + (b_idx - 1);
        self.commodity_inter_bucket_correlations
            .get(idx)
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "SIMM params missing commodity_inter_bucket_correlations entry for ({a}, {b})"
                ))
            })
    }
}

pub(super) fn resolve_simm_params(
    version: SimmVersion,
    registry: &MarginRegistry,
) -> finstack_quant_core::Result<&SimmParams> {
    if let Some(found) = registry.simm.values().find(|p| p.version == version) {
        return Ok(found);
    }
    let available: Vec<String> = registry
        .simm
        .values()
        .map(|p| format!("{:?}", p.version))
        .collect();
    Err(finstack_quant_core::Error::Validation(format!(
        "SIMM registry does not contain version {:?}. Available versions: [{}]. \
         Update the registry overlay or pass a supported SimmVersion.",
        version,
        available.join(", ")
    )))
}

/// One-sided 99.5% standard-normal quantile `Φ⁻¹(0.995)`, used in the ISDA
/// SIMM curvature `λ` scaling. ISDA specifies this exact constant.
pub(super) const SIMM_CURVATURE_Z: f64 = 2.575_829_303_548_900_4;

/// Pre-computed flat correlation matrix for IR tenor lookups.
/// Avoids per-lookup String allocations in the O(n^2) delta/vega loops.
#[derive(Debug, Clone)]
pub(super) struct IrTenorCorrelationMatrix {
    pub(super) tenor_to_idx: FxHashMap<String, usize>,
    pub(super) matrix: Vec<f64>,
    pub(super) n: usize,
}

impl IrTenorCorrelationMatrix {
    pub(super) fn build(params: &SimmParams) -> Result<Self> {
        let mut tenors: Vec<String> = params.ir_delta_weights.keys().cloned().collect();
        tenors.sort_unstable();
        let n = tenors.len();
        let mut tenor_to_idx = FxHashMap::default();
        for (i, t) in tenors.iter().enumerate() {
            tenor_to_idx.insert(t.clone(), i);
        }

        let mut matrix = vec![1.0; n * n];
        for (i, tenor_i) in tenors.iter().enumerate() {
            for (j, tenor_j) in tenors.iter().enumerate() {
                if i == j {
                    continue;
                }
                let key = ordered_tenor_pair(tenor_i, tenor_j);
                let rho = params
                    .ir_tenor_correlations
                    .get(&key)
                    .copied()
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "SIMM params missing ir_tenor_correlations for ({}, {})",
                            key.0, key.1
                        ))
                    })?;
                if let Some(cell) = matrix.get_mut(i * n + j) {
                    *cell = rho;
                }
            }
        }

        Ok(Self {
            tenor_to_idx,
            matrix,
            n,
        })
    }

    pub(super) fn correlation(&self, idx_a: usize, idx_b: usize) -> Result<f64> {
        if idx_a >= self.n || idx_b >= self.n {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SIMM IR tenor correlation index ({idx_a}, {idx_b}) out of bounds for size {}",
                self.n
            )));
        }
        if idx_a == idx_b {
            return Ok(1.0);
        }
        idx_a
            .checked_mul(self.n)
            .and_then(|row| row.checked_add(idx_b))
            .and_then(|idx| self.matrix.get(idx).copied())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "SIMM IR tenor correlation matrix storage out of bounds for ({idx_a}, {idx_b})"
                ))
            })
    }
}
