//! Rates projection and index identifiers share one wire vocabulary: the
//! rates projection curve and the commodity price curve are
//! `forward_curve_id`, the rate-index identity is `index_id: IndexId` (the
//! convention-registry key, which replaced the CMS `swap_convention` enum),
//! the observed index tenor is `index_tenor`, the financing curve is
//! `repo_curve_id` and the CMS reference-swap fixed-leg day count is
//! `swap_fixed_day_count`. Each retired spelling is rejected by
//! `deny_unknown_fields`.

use finstack_quant_valuations::instruments::commodity::commodity_future::CommodityFuture;
use finstack_quant_valuations::instruments::commodity::commodity_swap::CommoditySwap;
use finstack_quant_valuations::instruments::exotics::range_accrual::RangeAccrual;
use finstack_quant_valuations::instruments::exotics::snowball::Snowball;
use finstack_quant_valuations::instruments::exotics::tarn::Tarn;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use finstack_quant_valuations::instruments::rates::cms_option::CmsOption;
use finstack_quant_valuations::instruments::rates::cms_spread_option::CmsSpreadOption;
use finstack_quant_valuations::instruments::rates::cms_swap::CmsSwap;
use finstack_quant_valuations::instruments::rates::ir_future::InterestRateFuture;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Serialize `instrument`, insert `retired` with `value` into the object at
/// `pointer` (JSON pointer, `""` for the root), and require a rejection that
/// names the retired key.
fn assert_rejects_at<T: Serialize + DeserializeOwned>(
    instrument: &T,
    pointer: &str,
    retired: &str,
    value: Value,
) {
    let mut json = serde_json::to_value(instrument).expect("serialize");
    json.pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("{pointer} must be an object"))
        .insert(retired.to_string(), value);
    let err = serde_json::from_value::<T>(json)
        .err()
        .unwrap_or_else(|| panic!("retired key {retired} must be rejected"));
    assert!(err.to_string().contains(retired), "{retired}: {err}");
}

/// JSON pointer of the first object (depth-first) that holds `key`.
fn pointer_of_object_with(value: &Value, key: &str, at: String) -> Option<String> {
    match value {
        Value::Object(map) => {
            if map.contains_key(key) {
                return Some(at);
            }
            map.iter()
                .find_map(|(k, v)| pointer_of_object_with(v, key, format!("{at}/{k}")))
        }
        Value::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(i, v)| pointer_of_object_with(v, key, format!("{at}/{i}"))),
        _ => None,
    }
}

#[test]
// schema-rejection-test: CMS `swap_convention`, `swap_day_count`
fn cms_retired_convention_keys_are_rejected() {
    for (retired, value) in [
        ("swap_convention", serde_json::json!("usd_sofr")),
        ("swap_day_count", serde_json::json!("act_360")),
    ] {
        assert_rejects_at(
            &CmsSwap::example().expect("example"),
            "",
            retired,
            value.clone(),
        );
        assert_rejects_at(
            &CmsOption::example().expect("example"),
            "",
            retired,
            value.clone(),
        );
        assert_rejects_at(
            &CmsSpreadOption::example().expect("example"),
            "",
            retired,
            value,
        );
    }
}

#[test]
fn cms_index_id_is_a_registry_key_string() {
    let json = serde_json::to_value(CmsSwap::example().expect("example")).expect("serialize");
    assert_eq!(json["index_id"], serde_json::json!("USD-SOFR-OIS"));
    let mut unknown = json;
    unknown["index_id"] = serde_json::json!("XXX-NOT-AN-INDEX");
    let swap: CmsSwap = serde_json::from_value(unknown).expect("any registry key deserializes");
    assert!(
        swap.reference_swap().resolved_fixed_frequency().is_err(),
        "an unregistered index_id must fail at convention resolution"
    );
}

#[test]
// schema-rejection-test: Snowball/Tarn `floating_index_id`, `floating_tenor`
fn snowball_and_tarn_retired_index_keys_are_rejected() {
    let tenor = serde_json::json!({"count": 6, "unit": "months"});
    assert_rejects_at(
        &Snowball::example().expect("example"),
        "",
        "floating_index_id",
        serde_json::json!("USD-SOFR-6M"),
    );
    assert_rejects_at(
        &Snowball::example().expect("example"),
        "",
        "floating_tenor",
        tenor.clone(),
    );
    assert_rejects_at(
        &Tarn::example().expect("example"),
        "",
        "floating_index_id",
        serde_json::json!("USD-SOFR-6M"),
    );
    assert_rejects_at(
        &Tarn::example().expect("example"),
        "",
        "floating_tenor",
        tenor,
    );
}

#[test]
// schema-rejection-test: RangeAccrual `rate_index_id`, `projection_curve_id`, `reference_tenor`
fn range_accrual_retired_rate_keys_are_rejected() {
    let range = RangeAccrual::example().expect("example");
    assert_rejects_at(&range, "", "rate_index_id", serde_json::json!("SOFR"));
    assert_rejects_at(
        &range,
        "",
        "projection_curve_id",
        serde_json::json!("USD-OIS"),
    );
    assert_rejects_at(
        &range,
        "",
        "reference_tenor",
        serde_json::json!({"count": 3, "unit": "months"}),
    );
}

#[test]
// schema-rejection-test: InterestRateFuture `fixing_index_id`
fn ir_future_retired_fixing_index_key_is_rejected() {
    let future = InterestRateFuture::example().expect("example");
    assert_rejects_at(
        &future,
        "",
        "fixing_index_id",
        serde_json::json!("USD-SOFR"),
    );
}

#[test]
// schema-rejection-test: CommodityFuture `price_curve_id`, CommoditySwap `floating_index_id`
fn commodity_retired_price_curve_keys_are_rejected() {
    let future = CommodityFuture::example().expect("example");
    assert_rejects_at(&future, "", "price_curve_id", serde_json::json!("WTI-FWD"));
    assert_rejects_at(
        &CommoditySwap::example().expect("example"),
        "",
        "floating_index_id",
        serde_json::json!("NG-SPOT-AVG"),
    );
}

#[test]
// schema-rejection-test: Bond `funding_curve_id`
fn bond_retired_funding_curve_key_is_rejected() {
    let bond = Bond::example().expect("example");
    assert_rejects_at(&bond, "", "funding_curve_id", serde_json::json!("USD-REPO"));
}

#[test]
fn floating_rate_specs_require_an_independent_index_on_the_wire() {
    for mut json in [
        serde_json::to_value(Bond::example_floating().expect("bond")).expect("serialize bond"),
        serde_json::to_value(TermLoan::example_floating_with_ddtl().expect("loan"))
            .expect("serialize loan"),
    ] {
        let pointer =
            pointer_of_object_with(&json, "index_id", String::new()).expect("floating rate spec");
        let spec = json.pointer_mut(&pointer).expect("rate spec");
        spec["forward_curve_id"] = serde_json::json!("PROXY");
        let decoded: finstack_quant_cashflows::builder::FloatingRateSpec =
            serde_json::from_value(spec.clone()).expect("distinct projection curve");
        assert_eq!(
            decoded.forward_curve_id.expect("proxy curve").as_str(),
            "PROXY"
        );
        spec.as_object_mut().expect("object").remove("index_id");
        assert!(
            serde_json::from_value::<finstack_quant_cashflows::builder::FloatingRateSpec>(
                spec.clone()
            )
            .unwrap_err()
            .to_string()
            .contains("index_id")
        );
    }
}
