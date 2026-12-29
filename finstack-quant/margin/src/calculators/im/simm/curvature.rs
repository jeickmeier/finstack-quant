//! Historical SIMM v2.6 paragraph 11: scale expiries before factor netting.

use super::calculator::SimmCalculator;
use super::params::{SIMM_CURVATURE_Z, clamp_signed_sum, curvature_component_label};
use crate::aggregation::{correlated_norm, inter_bucket_pairwise};
use crate::calculators::traits::{SimmBucketDetail, SimmComponentDetail, SimmWeightedSensitivity};
use crate::types::simm_curvature::{fx_pair, tenor_days};
use crate::types::{SimmCreditSector, SimmRiskClass};
use crate::types::{SimmCurvatureSensitivity, commodity_bucket_id, ordered_tenor_pair};
use finstack_quant_core::{Error, FxHashMap, Result, currency::Currency};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FactorKey {
    class: SimmRiskClass,
    bucket: String,
    factor: String,
    tenor: Option<String>,
}

struct BucketMargin {
    bucket: String,
    k: f64,
    signed: f64,
    sum: f64,
    absolute_sum: f64,
}

fn curvature_charge(sum: f64, absolute_sum: f64, norm: f64) -> f64 {
    if !sum.is_finite() || !absolute_sum.is_finite() || !norm.is_finite() {
        return f64::NAN;
    }
    if absolute_sum == 0.0 {
        return 0.0;
    }
    let ratio = sum / absolute_sum;
    if !ratio.is_finite() {
        return f64::NAN;
    }
    let theta = ratio.min(0.0);
    let lambda = (SIMM_CURVATURE_Z * SIMM_CURVATURE_Z - 1.0) * (1.0 + theta) - theta;
    let charge = sum + lambda * norm;
    if !charge.is_finite() {
        f64::NAN
    } else if charge <= 0.0 {
        0.0
    } else {
        charge
    }
}

impl SimmCalculator {
    /// Curvature is part of each risk-class margin before risk-class correlation.
    pub(super) fn curvature_by_risk_class(
        &self,
        inputs: &[SimmCurvatureSensitivity],
        mut detail: Option<&mut Vec<SimmComponentDetail>>,
    ) -> Result<FxHashMap<SimmRiskClass, f64>> {
        let mut by_factor: FxHashMap<FactorKey, Vec<f64>> = FxHashMap::default();
        for input in inputs {
            let mut factor = input.factor.clone();
            let bucket = match input.risk_class {
                SimmRiskClass::InterestRate => input
                    .bucket
                    .parse::<Currency>()
                    .map_err(|e| Error::Validation(e.to_string()))?
                    .to_string(),
                SimmRiskClass::CreditQualifying => finstack_quant_core::wire::serde_label(
                    &input
                        .bucket
                        .parse::<SimmCreditSector>()
                        .map_err(Error::Validation)?,
                )?,
                SimmRiskClass::Commodity => commodity_bucket_id(&input.bucket)
                    .ok_or_else(|| Error::Validation("invalid curvature commodity bucket".into()))?
                    .to_string(),
                SimmRiskClass::Fx => {
                    let (a, b) = fx_pair(&factor)?;
                    factor = format!("{a}/{b}");
                    "fx".into()
                }
                _ => input.bucket.clone(),
            };
            let days = tenor_days(&input.expiry_tenor)
                .ok_or_else(|| Error::Validation("invalid curvature expiry tenor".into()))?;
            let cvr = input.volatility_weighted_vega * 0.5 * (14.0 / days).min(1.0);
            let key = FactorKey {
                class: input.risk_class,
                bucket,
                factor,
                tenor: input.risk_tenor.clone(),
            };
            by_factor.entry(key).or_default().push(cvr);
        }

        // Sum in canonical order after SF; raw opposite vegas never net early.
        let mut factors: Vec<_> = by_factor
            .into_iter()
            .map(|(key, mut values)| {
                values.sort_by(f64::total_cmp);
                (key, values.iter().sum::<f64>())
            })
            .collect();
        factors.sort_by(|(a, _), (b, _)| {
            (a.class as u8, &a.bucket, &a.factor, &a.tenor).cmp(&(
                b.class as u8,
                &b.bucket,
                &b.factor,
                &b.tenor,
            ))
        });
        if factors.iter().any(|(_, amount)| !amount.is_finite()) {
            return Err(Error::Validation(
                "SIMM curvature factor sum overflowed".into(),
            ));
        }
        let mut by_class: FxHashMap<SimmRiskClass, Vec<BucketMargin>> = FxHashMap::default();
        let mut detail_by_class: FxHashMap<SimmRiskClass, Vec<SimmBucketDetail>> =
            FxHashMap::default();
        for entries in factors.chunk_by(|(a, _), (b, _)| a.class == b.class && a.bucket == b.bucket)
        {
            let Some((first, _)) = entries.first() else {
                continue;
            };
            for (i, (key_i, _)) in entries.iter().enumerate() {
                for (key_j, _) in entries.iter().skip(i + 1) {
                    self.curvature_factor_correlation(key_i, key_j)?;
                }
            }
            let amounts: Vec<_> = entries.iter().map(|(_, value)| *value).collect();
            let k = correlated_norm(&amounts, |i, j| {
                let (Some((a, _)), Some((b, _))) = (entries.get(i), entries.get(j)) else {
                    return f64::NAN;
                };
                self.curvature_factor_correlation(a, b)
                    .map(|rho| rho * rho)
                    .unwrap_or(f64::NAN)
            });
            let sum = amounts.iter().sum::<f64>();
            let signed = clamp_signed_sum(sum, k)?;
            if detail.is_some() {
                detail_by_class
                    .entry(first.class)
                    .or_default()
                    .push(SimmBucketDetail {
                        bucket: first.bucket.clone(),
                        weighted_sensitivities: entries
                            .iter()
                            .map(|(key, value)| SimmWeightedSensitivity {
                                risk_factor: key.factor.clone(),
                                tenor: key.tenor.clone(),
                                sensitivity: *value,
                                risk_weight: 1.0,
                                concentration_factor: 1.0,
                                weighted_sensitivity: *value,
                            })
                            .collect(),
                        k,
                        signed_sum: signed,
                    });
            }
            by_class.entry(first.class).or_default().push(BucketMargin {
                bucket: first.bucket.clone(),
                k,
                signed,
                sum,
                absolute_sum: amounts.iter().map(|v| v.abs()).sum(),
            });
        }
        let mut result = FxHashMap::default();
        for (class, buckets) in by_class {
            let mut non_residual = Vec::new();
            let mut residual = 0.0;
            for bucket in &buckets {
                if bucket.bucket == "residual" {
                    residual += curvature_charge(bucket.sum, bucket.absolute_sum, bucket.k);
                } else {
                    non_residual.push(bucket);
                }
            }
            #[derive(Clone, Copy)]
            enum CurvBucketKey {
                Sector(SimmCreditSector),
                Commodity(u8),
                Other,
            }
            let mut keys = Vec::with_capacity(non_residual.len());
            let mut pair_inputs = Vec::with_capacity(non_residual.len());
            for bucket in &non_residual {
                let key = match class {
                    SimmRiskClass::CreditQualifying => CurvBucketKey::Sector(
                        bucket
                            .bucket
                            .parse::<SimmCreditSector>()
                            .map_err(Error::Validation)?,
                    ),
                    SimmRiskClass::Commodity => CurvBucketKey::Commodity(
                        bucket
                            .bucket
                            .parse::<u8>()
                            .map_err(|e| Error::Validation(e.to_string()))?,
                    ),
                    _ => CurvBucketKey::Other,
                };
                keys.push(key);
                pair_inputs.push((bucket.k, bucket.signed));
            }
            for (i, &key_i) in keys.iter().enumerate() {
                for &key_j in keys.iter().skip(i + 1) {
                    match (class, key_i, key_j) {
                        (
                            SimmRiskClass::CreditQualifying,
                            CurvBucketKey::Sector(a),
                            CurvBucketKey::Sector(b),
                        ) => {
                            self.params.cq_inter_bucket_correlation(a, b)?;
                        }
                        (
                            SimmRiskClass::Commodity,
                            CurvBucketKey::Commodity(a),
                            CurvBucketKey::Commodity(b),
                        ) => {
                            self.params.commodity_inter_bucket_correlation(a, b)?;
                        }
                        _ => {}
                    }
                }
            }
            let inter_k = inter_bucket_pairwise(&pair_inputs, |i, j| {
                let (Some(&key_i), Some(&key_j)) = (keys.get(i), keys.get(j)) else {
                    return f64::NAN;
                };
                let rho = match (class, key_i, key_j) {
                    (SimmRiskClass::InterestRate, _, _) => {
                        self.params.ir_inter_currency_correlation
                    }
                    (
                        SimmRiskClass::CreditQualifying,
                        CurvBucketKey::Sector(a),
                        CurvBucketKey::Sector(b),
                    ) => self
                        .params
                        .cq_inter_bucket_correlation(a, b)
                        .unwrap_or(f64::NAN),
                    (
                        SimmRiskClass::Commodity,
                        CurvBucketKey::Commodity(a),
                        CurvBucketKey::Commodity(b),
                    ) => self
                        .params
                        .commodity_inter_bucket_correlation(a, b)
                        .unwrap_or(f64::NAN),
                    _ => 0.0,
                };
                rho * rho
            });
            let sum = non_residual.iter().map(|b| b.sum).sum();
            let absolute_sum = non_residual.iter().map(|b| b.absolute_sum).sum();
            let mut margin = residual + curvature_charge(sum, absolute_sum, inter_k);
            if class == SimmRiskClass::InterestRate {
                margin /= self.params.ir_historical_volatility_ratio.powi(2);
            }
            if !margin.is_finite() {
                return Err(Error::Validation("SIMM curvature margin overflowed".into()));
            }
            if let Some(sink) = detail.as_deref_mut() {
                sink.push(SimmComponentDetail {
                    component: curvature_component_label(class).to_owned(),
                    risk_class: class,
                    historical_volatility_ratio: if class == SimmRiskClass::InterestRate {
                        self.params.ir_historical_volatility_ratio
                    } else {
                        1.0
                    },
                    buckets: detail_by_class.remove(&class).unwrap_or_default(),
                    margin,
                });
            }
            result.insert(class, margin);
        }
        Ok(result)
    }

    fn curvature_factor_correlation(&self, a: &FactorKey, b: &FactorKey) -> Result<f64> {
        match a.class {
            SimmRiskClass::InterestRate => {
                let tenor_rho = if a.tenor == b.tenor {
                    1.0
                } else {
                    let pair = ordered_tenor_pair(
                        a.tenor.as_deref().unwrap_or_default(),
                        b.tenor.as_deref().unwrap_or_default(),
                    );
                    self.params
                        .ir_tenor_correlations
                        .get(&pair)
                        .copied()
                        .ok_or_else(|| {
                            Error::Validation(format!(
                                "SIMM params missing ir_tenor_correlations for ({}, {})",
                                pair.0, pair.1
                            ))
                        })?
                };
                Ok(tenor_rho
                    * if a.factor == b.factor {
                        1.0
                    } else {
                        self.params.ir_subcurve_correlation
                    })
            }
            SimmRiskClass::CreditQualifying => Ok(if a.bucket == "residual" {
                self.params.credit_residual_correlation
            } else if a.factor == b.factor {
                self.params.cq_same_issuer_correlation
            } else {
                self.params.cq_intra_bucket_correlation
            }),
            SimmRiskClass::CreditNonQualifying => Ok(self.params.credit_residual_correlation),
            SimmRiskClass::Equity => Ok(0.0),
            SimmRiskClass::Commodity => self
                .params
                .commodity_intra_bucket_correlations
                .get(&a.bucket)
                .copied()
                .ok_or_else(|| {
                    Error::Validation(format!(
                        "SIMM params missing commodity_intra_bucket_correlations for bucket '{}'",
                        a.bucket
                    ))
                }),
            SimmRiskClass::Fx => {
                let rho = self.params.fx_vega_correlation;
                if !rho.is_finite() || !(-1.0..=1.0).contains(&rho) {
                    return Err(Error::Validation(format!(
                        "simm.fx_vega_correlation must be in [-1,1], got {rho}"
                    )));
                }
                Ok(rho)
            }
        }
    }
}
