//! Deterministic JSON wire representation for FRTB sensitivities.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::types::CurveId;

use super::types::{DrcPosition, FrtbSensitivities, RraoPosition};

type YieldDelta = (Currency, CurveId, String, f64);
type CurrencyValue = (Currency, f64);
type CurrencyVega = (Currency, String, String, f64);
type CurrencyCurvature = (Currency, f64, f64);
type LabelBucketBasis = (String, u8, String, String, f64);
type LabelBucketTenor = (String, u8, String, f64);
type LabelBucketCurvature = (String, u8, f64, f64);
type CurrencyPairValue = (Currency, Currency, f64);
type CurrencyPairVega = (Currency, Currency, String, f64);
type CurrencyPairCurvature = (Currency, Currency, f64, f64);

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[schemars(rename = "FrtbSensitivities")]
#[serde(deny_unknown_fields)]
pub(super) struct FrtbSensitivitiesWire {
    base_currency: Currency,
    #[serde(default)]
    girr_delta: Vec<YieldDelta>,
    #[serde(default)]
    girr_inflation_delta: Vec<CurrencyValue>,
    #[serde(default)]
    girr_xccy_basis_delta: Vec<CurrencyValue>,
    #[serde(default)]
    girr_vega: Vec<CurrencyVega>,
    #[serde(default)]
    girr_curvature: Vec<CurrencyCurvature>,
    #[serde(default)]
    csr_nonsec_delta: Vec<LabelBucketBasis>,
    #[serde(default)]
    csr_nonsec_vega: Vec<LabelBucketTenor>,
    #[serde(default)]
    csr_nonsec_curvature: Vec<LabelBucketCurvature>,
    #[serde(default)]
    csr_sec_ctp_delta: Vec<LabelBucketBasis>,
    #[serde(default)]
    csr_sec_ctp_vega: Vec<LabelBucketTenor>,
    #[serde(default)]
    csr_sec_ctp_curvature: Vec<LabelBucketCurvature>,
    #[serde(default)]
    csr_sec_nonctp_delta: Vec<LabelBucketBasis>,
    #[serde(default)]
    csr_sec_nonctp_vega: Vec<LabelBucketTenor>,
    #[serde(default)]
    csr_sec_nonctp_curvature: Vec<LabelBucketCurvature>,
    #[serde(default)]
    equity_delta: Vec<(String, u8, f64)>,
    #[serde(default)]
    equity_repo_delta: Vec<(String, u8, f64)>,
    #[serde(default)]
    equity_vega: Vec<LabelBucketTenor>,
    #[serde(default)]
    equity_curvature: Vec<LabelBucketCurvature>,
    #[serde(default)]
    commodity_delta: Vec<LabelBucketBasis>,
    #[serde(default)]
    commodity_vega: Vec<LabelBucketTenor>,
    #[serde(default)]
    commodity_curvature: Vec<LabelBucketCurvature>,
    #[serde(default)]
    fx_delta: Vec<CurrencyPairValue>,
    #[serde(default)]
    fx_vega: Vec<CurrencyPairVega>,
    #[serde(default)]
    fx_curvature: Vec<CurrencyPairCurvature>,
    #[serde(default)]
    drc_positions: Vec<DrcPosition>,
    #[serde(default)]
    rrao_exotic_notionals: Vec<RraoPosition>,
}

impl From<&FrtbSensitivities> for FrtbSensitivitiesWire {
    fn from(value: &FrtbSensitivities) -> Self {
        let mut girr_delta: Vec<_> = value
            .girr_delta
            .iter()
            .map(|((currency, curve, tenor), amount)| {
                (*currency, curve.clone(), tenor.clone(), *amount)
            })
            .collect();
        girr_delta.sort_by(|left, right| {
            (left.0, left.1.as_str(), &left.2).cmp(&(right.0, right.1.as_str(), &right.2))
        });

        let mut girr_inflation_delta: Vec<_> = value
            .girr_inflation_delta
            .iter()
            .map(|(currency, amount)| (*currency, *amount))
            .collect();
        girr_inflation_delta.sort_by_key(|entry| entry.0);

        let mut girr_xccy_basis_delta: Vec<_> = value
            .girr_xccy_basis_delta
            .iter()
            .map(|(currency, amount)| (*currency, *amount))
            .collect();
        girr_xccy_basis_delta.sort_by_key(|entry| entry.0);

        let mut girr_vega: Vec<_> = value
            .girr_vega
            .iter()
            .map(|((currency, maturity, tenor), amount)| {
                (*currency, maturity.clone(), tenor.clone(), *amount)
            })
            .collect();
        girr_vega.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| left.1.cmp(&right.1))
                .then_with(|| left.2.cmp(&right.2))
        });

        let mut girr_curvature: Vec<_> = value
            .girr_curvature
            .iter()
            .map(|(currency, (up, down))| (*currency, *up, *down))
            .collect();
        girr_curvature.sort_by_key(|entry| entry.0);

        let csr_nonsec_delta = label_bucket_basis(&value.csr_nonsec_delta);
        let mut csr_nonsec_vega = label_bucket_tenor(&value.csr_nonsec_vega);
        let mut csr_nonsec_curvature = label_bucket_curvature(&value.csr_nonsec_curvature);
        let csr_sec_ctp_delta = label_bucket_basis(&value.csr_sec_ctp_delta);
        let mut csr_sec_ctp_vega = label_bucket_tenor(&value.csr_sec_ctp_vega);
        let mut csr_sec_ctp_curvature = label_bucket_curvature(&value.csr_sec_ctp_curvature);
        let csr_sec_nonctp_delta = label_bucket_basis(&value.csr_sec_nonctp_delta);
        let mut csr_sec_nonctp_vega = label_bucket_tenor(&value.csr_sec_nonctp_vega);
        let mut csr_sec_nonctp_curvature = label_bucket_curvature(&value.csr_sec_nonctp_curvature);
        let mut equity_vega = label_bucket_tenor(&value.equity_vega);
        let mut equity_curvature = label_bucket_curvature(&value.equity_curvature);
        let commodity_delta = label_bucket_basis(&value.commodity_delta);
        let mut commodity_vega = label_bucket_tenor(&value.commodity_vega);
        let mut commodity_curvature = label_bucket_curvature(&value.commodity_curvature);
        for entries in [
            &mut csr_nonsec_vega,
            &mut csr_sec_ctp_vega,
            &mut csr_sec_nonctp_vega,
            &mut equity_vega,
            &mut commodity_vega,
        ] {
            sort_label_bucket_tenor(entries);
        }
        for entries in [
            &mut csr_nonsec_curvature,
            &mut csr_sec_ctp_curvature,
            &mut csr_sec_nonctp_curvature,
            &mut equity_curvature,
            &mut commodity_curvature,
        ] {
            sort_label_bucket_curvature(entries);
        }

        let mut equity_delta: Vec<_> = value
            .equity_delta
            .iter()
            .map(|((label, bucket), amount)| (label.clone(), *bucket, *amount))
            .collect();
        equity_delta.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));

        let mut equity_repo_delta: Vec<_> = value
            .equity_repo_delta
            .iter()
            .map(|((label, bucket), amount)| (label.clone(), *bucket, *amount))
            .collect();
        equity_repo_delta
            .sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));

        let mut fx_delta: Vec<_> = value
            .fx_delta
            .iter()
            .map(|((base, quote), amount)| (*base, *quote, *amount))
            .collect();
        fx_delta.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));

        let mut fx_vega: Vec<_> = value
            .fx_vega
            .iter()
            .map(|((base, quote, maturity), amount)| (*base, *quote, maturity.clone(), *amount))
            .collect();
        fx_vega.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| left.1.cmp(&right.1))
                .then_with(|| left.2.cmp(&right.2))
        });

        let mut fx_curvature: Vec<_> = value
            .fx_curvature
            .iter()
            .map(|((base, quote), (up, down))| (*base, *quote, *up, *down))
            .collect();
        fx_curvature.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));

        Self {
            base_currency: value.base_currency,
            girr_delta,
            girr_inflation_delta,
            girr_xccy_basis_delta,
            girr_vega,
            girr_curvature,
            csr_nonsec_delta,
            csr_nonsec_vega,
            csr_nonsec_curvature,
            csr_sec_ctp_delta,
            csr_sec_ctp_vega,
            csr_sec_ctp_curvature,
            csr_sec_nonctp_delta,
            csr_sec_nonctp_vega,
            csr_sec_nonctp_curvature,
            equity_delta,
            equity_repo_delta,
            equity_vega,
            equity_curvature,
            commodity_delta,
            commodity_vega,
            commodity_curvature,
            fx_delta,
            fx_vega,
            fx_curvature,
            drc_positions: value.drc_positions.clone(),
            rrao_exotic_notionals: value.rrao_exotic_notionals.clone(),
        }
    }
}

impl TryFrom<FrtbSensitivitiesWire> for FrtbSensitivities {
    type Error = finstack_quant_core::Error;

    fn try_from(wire: FrtbSensitivitiesWire) -> Result<Self, Self::Error> {
        let mut value = Self::new(wire.base_currency);
        for (currency, curve_id, tenor, amount) in wire.girr_delta {
            let key = (currency, curve_id.clone(), tenor.clone());
            if value.girr_delta.contains_key(&key) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "duplicate FRTB girr_delta sensitivity for {currency} {curve_id} {tenor}"
                )));
            }
            value.add_girr_delta(currency, curve_id, &tenor, amount)?;
        }
        for (currency, amount) in wire.girr_inflation_delta {
            insert_unique(
                &mut value.girr_inflation_delta,
                currency,
                amount,
                "girr_inflation_delta",
                |c| c.to_string(),
            )?;
        }
        for (currency, amount) in wire.girr_xccy_basis_delta {
            insert_unique(
                &mut value.girr_xccy_basis_delta,
                currency,
                amount,
                "girr_xccy_basis_delta",
                |c| c.to_string(),
            )?;
        }
        for (currency, maturity, tenor, amount) in wire.girr_vega {
            insert_unique(
                &mut value.girr_vega,
                (currency, maturity, tenor),
                amount,
                "girr_vega",
                |(c, m, t)| format!("{c} {m} {t}"),
            )?;
        }
        for (currency, up, down) in wire.girr_curvature {
            insert_unique(
                &mut value.girr_curvature,
                currency,
                (up, down),
                "girr_curvature",
                |c| c.to_string(),
            )?;
        }
        extend_unique_label_bucket_basis(
            &mut value.csr_nonsec_delta,
            wire.csr_nonsec_delta,
            "csr_nonsec_delta",
        )?;
        extend_unique_label_bucket_tenor(
            &mut value.csr_nonsec_vega,
            wire.csr_nonsec_vega,
            "csr_nonsec_vega",
        )?;
        extend_unique_label_bucket_curvature(
            &mut value.csr_nonsec_curvature,
            wire.csr_nonsec_curvature,
            "csr_nonsec_curvature",
        )?;
        extend_unique_label_bucket_basis(
            &mut value.csr_sec_ctp_delta,
            wire.csr_sec_ctp_delta,
            "csr_sec_ctp_delta",
        )?;
        extend_unique_label_bucket_tenor(
            &mut value.csr_sec_ctp_vega,
            wire.csr_sec_ctp_vega,
            "csr_sec_ctp_vega",
        )?;
        extend_unique_label_bucket_curvature(
            &mut value.csr_sec_ctp_curvature,
            wire.csr_sec_ctp_curvature,
            "csr_sec_ctp_curvature",
        )?;
        extend_unique_label_bucket_basis(
            &mut value.csr_sec_nonctp_delta,
            wire.csr_sec_nonctp_delta,
            "csr_sec_nonctp_delta",
        )?;
        extend_unique_label_bucket_tenor(
            &mut value.csr_sec_nonctp_vega,
            wire.csr_sec_nonctp_vega,
            "csr_sec_nonctp_vega",
        )?;
        extend_unique_label_bucket_curvature(
            &mut value.csr_sec_nonctp_curvature,
            wire.csr_sec_nonctp_curvature,
            "csr_sec_nonctp_curvature",
        )?;
        for (label, bucket, amount) in wire.equity_delta {
            insert_unique(
                &mut value.equity_delta,
                (label, bucket),
                amount,
                "equity_delta",
                |(l, b)| format!("{l} bucket {b}"),
            )?;
        }
        for (label, bucket, amount) in wire.equity_repo_delta {
            insert_unique(
                &mut value.equity_repo_delta,
                (label, bucket),
                amount,
                "equity_repo_delta",
                |(l, b)| format!("{l} bucket {b}"),
            )?;
        }
        extend_unique_label_bucket_tenor(&mut value.equity_vega, wire.equity_vega, "equity_vega")?;
        extend_unique_label_bucket_curvature(
            &mut value.equity_curvature,
            wire.equity_curvature,
            "equity_curvature",
        )?;
        extend_unique_label_bucket_basis(
            &mut value.commodity_delta,
            wire.commodity_delta,
            "commodity_delta",
        )?;
        extend_unique_label_bucket_tenor(
            &mut value.commodity_vega,
            wire.commodity_vega,
            "commodity_vega",
        )?;
        extend_unique_label_bucket_curvature(
            &mut value.commodity_curvature,
            wire.commodity_curvature,
            "commodity_curvature",
        )?;
        for (base, quote, amount) in wire.fx_delta {
            insert_unique(
                &mut value.fx_delta,
                (base, quote),
                amount,
                "fx_delta",
                |(a, b)| format!("{a}/{b}"),
            )?;
        }
        for (base, quote, maturity, amount) in wire.fx_vega {
            insert_unique(
                &mut value.fx_vega,
                (base, quote, maturity),
                amount,
                "fx_vega",
                |(a, b, m)| format!("{a}/{b} {m}"),
            )?;
        }
        for (base, quote, up, down) in wire.fx_curvature {
            insert_unique(
                &mut value.fx_curvature,
                (base, quote),
                (up, down),
                "fx_curvature",
                |(a, b)| format!("{a}/{b}"),
            )?;
        }
        value.drc_positions = wire.drc_positions;
        value.rrao_exotic_notionals = wire.rrao_exotic_notionals;
        value.validate()?;
        Ok(value)
    }
}

pub(super) fn serialize<S>(value: &FrtbSensitivities, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    serde::Serialize::serialize(&FrtbSensitivitiesWire::from(value), serializer)
}

pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<FrtbSensitivities, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let wire = <FrtbSensitivitiesWire as serde::Deserialize>::deserialize(deserializer)?;
    FrtbSensitivities::try_from(wire).map_err(serde::de::Error::custom)
}

fn label_bucket_tenor(
    map: &finstack_quant_core::FxHashMap<(String, u8, String), f64>,
) -> Vec<LabelBucketTenor> {
    map.iter()
        .map(|((label, bucket, tenor), amount)| (label.clone(), *bucket, tenor.clone(), *amount))
        .collect()
}

fn sort_label_bucket_tenor(entries: &mut [LabelBucketTenor]) {
    entries.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.cmp(&right.1))
            .then_with(|| left.2.cmp(&right.2))
    });
}

fn label_bucket_curvature(
    map: &finstack_quant_core::FxHashMap<(String, u8), (f64, f64)>,
) -> Vec<LabelBucketCurvature> {
    map.iter()
        .map(|((label, bucket), (up, down))| (label.clone(), *bucket, *up, *down))
        .collect()
}

fn sort_label_bucket_curvature(entries: &mut [LabelBucketCurvature]) {
    entries.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
}

fn insert_unique<K, V>(
    map: &mut finstack_quant_core::FxHashMap<K, V>,
    key: K,
    val: V,
    field: &str,
    describe: impl FnOnce(&K) -> String,
) -> finstack_quant_core::Result<()>
where
    K: Eq + std::hash::Hash,
{
    if map.contains_key(&key) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "duplicate FRTB {field} sensitivity for {}",
            describe(&key)
        )));
    }
    map.insert(key, val);
    Ok(())
}

fn extend_unique_label_bucket_tenor(
    map: &mut finstack_quant_core::FxHashMap<(String, u8, String), f64>,
    entries: Vec<LabelBucketTenor>,
    field: &str,
) -> finstack_quant_core::Result<()> {
    for (label, bucket, tenor, amount) in entries {
        insert_unique(map, (label, bucket, tenor), amount, field, |(l, b, t)| {
            format!("{l} bucket {b} {t}")
        })?;
    }
    Ok(())
}

fn extend_unique_label_bucket_curvature(
    map: &mut finstack_quant_core::FxHashMap<(String, u8), (f64, f64)>,
    entries: Vec<LabelBucketCurvature>,
    field: &str,
) -> finstack_quant_core::Result<()> {
    for (label, bucket, up, down) in entries {
        insert_unique(map, (label, bucket), (up, down), field, |(l, b)| {
            format!("{l} bucket {b}")
        })?;
    }
    Ok(())
}

fn label_bucket_basis(
    map: &finstack_quant_core::FxHashMap<(String, u8, String, String), f64>,
) -> Vec<LabelBucketBasis> {
    let mut entries: Vec<_> = map
        .iter()
        .map(|((name, bucket, tenor, basis), amount)| {
            (name.clone(), *bucket, tenor.clone(), basis.clone(), *amount)
        })
        .collect();
    entries.sort_by(|a, b| (&a.0, a.1, &a.2, &a.3).cmp(&(&b.0, b.1, &b.2, &b.3)));
    entries
}

fn extend_unique_label_bucket_basis(
    map: &mut finstack_quant_core::FxHashMap<(String, u8, String, String), f64>,
    entries: Vec<LabelBucketBasis>,
    field: &str,
) -> finstack_quant_core::Result<()> {
    for (name, bucket, tenor, basis, amount) in entries {
        insert_unique(
            map,
            (name, bucket, tenor, basis),
            amount,
            field,
            |(n, b, t, basis)| format!("{n} bucket {b} {t} {basis}"),
        )?;
    }
    Ok(())
}
