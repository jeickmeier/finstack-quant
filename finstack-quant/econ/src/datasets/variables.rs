//! Column conventions for normalized extracts.
//!
//! The fixed codebooks determine the exact CSV column order after the axes.
//! An empty catalogue codebook delegates selection to the caller, with the
//! release-specific restrictions enforced during validation.

use super::types::{DatasetKey, DatasetVariable};

pub(super) fn variables(key: DatasetKey) -> Vec<DatasetVariable> {
    let columns: &[(&str, &str, &str)] = match key {
        DatasetKey::Ddcg => &[
            ("y", "GDP per capita", "100 times natural log"),
            ("dem", "indicator", "democracy equals one"),
        ],
        DatasetKey::Denmark => &[
            ("LRM", "real money", "natural log"),
            ("LRY", "real income", "natural log"),
            ("LPY", "price index", "natural log"),
            ("IBO", "decimal bond rate", "level"),
            ("IDE", "decimal deposit rate", "level"),
        ],
        DatasetKey::FredMd | DatasetKey::FredQd | DatasetKey::Pwt => &[],
        DatasetKey::GnpHamilton => &[(
            "growth",
            "quarterly log points",
            "100 times first difference of log real GNP",
        )],
        DatasetKey::Grunfeld => &[
            ("invest", "million USD", "gross investment"),
            ("value", "million USD", "market value"),
            ("capital", "million USD", "plant and equipment"),
        ],
        DatasetKey::MpShocks => &[
            ("ygap", "percent", "output gap"),
            ("infl", "percent", "inflation"),
            ("ffr", "percent", "funds rate"),
            ("lpcom", "commodity price index", "natural log"),
            ("rr", "published shock units", "Romer and Romer narrative"),
            ("mp1", "published surprise units", "Gertler and Karadi"),
            ("ad", "published shock units", "Aruoba and Drechsel"),
            ("bzk_ist", "published news units", "Ben Zeev and Khan"),
        ],
        DatasetKey::Mpdta => &[
            ("lemp", "teen workers", "natural log"),
            ("lpop", "thousands of residents", "natural log"),
            ("first_treat", "calendar year", "zero if never treated"),
        ],
        DatasetKey::Mroz => &[
            ("inlf", "indicator", "labour force participation"),
            ("hours", "hours", "annual total"),
            ("kidslt6", "children", "under six"),
            ("kidsge6", "children", "ages six to eighteen"),
            ("age", "years", "level"),
            ("educ", "years", "education"),
            ("wage", "USD per hour", "earnings divided by hours"),
            ("repwage", "USD per hour", "interview wage"),
            ("hushrs", "hours", "annual total"),
            ("husage", "years", "level"),
            ("huseduc", "years", "education"),
            ("huswage", "USD per hour", "level"),
            ("faminc", "USD", "annual total"),
            ("mtr", "decimal", "marginal tax rate"),
            ("motheduc", "years", "education"),
            ("fatheduc", "years", "education"),
            ("unem", "percent", "county unemployment rate"),
            ("city", "indicator", "metropolitan residence"),
            ("exper", "years", "experience"),
            (
                "nwifeinc",
                "thousand USD",
                "family income excluding own earnings",
            ),
            ("lwage", "USD per hour", "natural log"),
            ("expersq", "years squared", "experience squared"),
        ],
        DatasetKey::Nile => &[("flow", "100 million cubic metres", "annual volume")],
        DatasetKey::Stackloss => &[
            ("Air.Flow", "plant air-flow units", "level"),
            ("Water.Temp", "degrees Celsius", "level"),
            (
                "Acid.Conc.",
                "coded concentration",
                "10 times the percentage concentration minus 500",
            ),
            (
                "stack.loss",
                "coded losses",
                "10 times percentage ammonia loss",
            ),
        ],
        DatasetKey::Wiot => &[
            ("Agriculture", "monetary units", "intermediate purchases"),
            ("Manufacturing", "monetary units", "intermediate purchases"),
            ("final_demand", "monetary units", "final sales"),
            ("value_added", "monetary units", "primary inputs"),
            ("output", "monetary units", "gross output"),
            ("employment", "jobs", "direct count"),
            ("CO2", "tonnes", "direct emissions"),
        ],
    };
    columns
        .iter()
        .map(|&(label, unit, transformation)| DatasetVariable {
            label: label.into(),
            unit: unit.into(),
            transformation: transformation.into(),
            agency: None,
        })
        .collect()
}
