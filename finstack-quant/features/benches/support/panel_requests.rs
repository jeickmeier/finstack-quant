//! Requests that rank a panel and turn the ranks into weights.

use super::fixtures::FeaturePanel;
use finstack_quant_features::{CrossSectionalOp, PanelOperation, PanelTransformSpec};
use serde::Serialize;
use serde_json::json;

pub(crate) fn cross_section_step(
    name: &str,
    op: CrossSectionalOp,
    input: Option<&str>,
) -> PanelOperation {
    PanelOperation::CrossSectional {
        name: name.to_string(),
        op,
        params: None,
        input: input.map(str::to_string),
    }
}

/// Rank the raw values, then turn the ranks into weights.
fn rank_to_weights() -> Vec<PanelOperation> {
    vec![
        cross_section_step("rank", CrossSectionalOp::Rank, None),
        cross_section_step("weights", CrossSectionalOp::LongShortWeights, Some("rank")),
    ]
}

/// The rank and weights request that a Rust caller builds.
pub(crate) fn typed_request(panel: &FeaturePanel) -> PanelTransformSpec {
    PanelTransformSpec {
        values: panel.values.clone(),
        entity: None,
        order: None,
        time_key: Some(panel.time_key.clone()),
        operations: rank_to_weights(),
    }
}

/// The rank and weights request that a Python or WASM caller sends.
pub(crate) fn wire(values: impl Serialize, time_key: &[String]) -> String {
    json!({ "values": values, "time_key": time_key, "operations": rank_to_weights() }).to_string()
}
