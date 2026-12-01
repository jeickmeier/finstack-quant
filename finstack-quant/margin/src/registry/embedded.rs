//! Loading, merging, and wire-format support for margin registry data.
//!
use finstack_quant_core::Result;
use finstack_quant_core::wire::parse_json;
use serde_json::Value;

const SCHEDULE_IM_PATH: &str = include_str!("../../data/margin/schedule_im.v1.json");
const COLLATERAL_SCHEDULES_PATH: &str =
    include_str!("../../data/margin/collateral_schedules.v1.json");
const DEFAULTS_PATH: &str = include_str!("../../data/margin/defaults.v1.json");
const CCP_PATH: &str = include_str!("../../data/margin/ccp_methodologies.v1.json");
const SIMM_PATH: &str = include_str!("../../data/margin/simm.v1.json");

const EMBEDDED_PARSE_CTX: &str = "Failed to parse embedded margin registry JSON";

/// Load all embedded margin registry JSON blobs into a single root object.
pub(crate) fn load_embedded_root() -> Result<Value> {
    Ok(serde_json::json!({
        "schedule_im": parse_json::<Value>(SCHEDULE_IM_PATH, EMBEDDED_PARSE_CTX)?,
        "collateral_schedules": parse_json::<Value>(COLLATERAL_SCHEDULES_PATH, EMBEDDED_PARSE_CTX)?,
        "defaults": parse_json::<Value>(DEFAULTS_PATH, EMBEDDED_PARSE_CTX)?,
        "ccp": parse_json::<Value>(CCP_PATH, EMBEDDED_PARSE_CTX)?,
        "simm": parse_json::<Value>(SIMM_PATH, EMBEDDED_PARSE_CTX)?,
    }))
}
