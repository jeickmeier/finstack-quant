//! Wire form of the money-market day counts a repo rate can be quoted on.

use finstack_quant_core::dates::DayCount;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum RepoDayCountWire {
    #[serde(rename = "act_360")]
    Act360,
    #[serde(rename = "act_365f")]
    Act365F,
}

impl From<RepoDayCountWire> for DayCount {
    fn from(value: RepoDayCountWire) -> Self {
        match value {
            RepoDayCountWire::Act360 => Self::Act360,
            RepoDayCountWire::Act365F => Self::Act365F,
        }
    }
}

impl TryFrom<DayCount> for RepoDayCountWire {
    type Error = finstack_quant_core::Error;

    fn try_from(value: DayCount) -> std::result::Result<Self, Self::Error> {
        match value {
            DayCount::Act360 => Ok(Self::Act360),
            DayCount::Act365F => Ok(Self::Act365F),
            unsupported => Err(finstack_quant_core::Error::Validation(format!(
                "bond-future repo_day_count must be act_360 or act_365f, got {unsupported:?}"
            ))),
        }
    }
}

pub(super) fn serialize<S>(value: &DayCount, serializer: S) -> std::result::Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    RepoDayCountWire::try_from(*value)
        .map_err(serde::ser::Error::custom)?
        .serialize(serializer)
}

pub(super) fn deserialize<'de, D>(deserializer: D) -> std::result::Result<DayCount, D::Error>
where
    D: serde::Deserializer<'de>,
{
    RepoDayCountWire::deserialize(deserializer).map(Into::into)
}
