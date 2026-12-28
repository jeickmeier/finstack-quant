//! The supported currency catalogue against the pinned SIX ISO 4217 lists.
//!
//! `fixtures/iso_4217_six.csv` is normalized by `normalize_iso_4217.py` from
//! the List One and List Three editions pinned (URL, retrieval date, SHA-256)
//! in `finstack-quant/core/data/iso_4217.provenance.json`. Record
//! CORE-CONVENTIONS-012 #12-#14: every supported current code carries List
//! One's numeric code and minor units, every historical identity is on List
//! Three with its numeric code, the stated exclusions are the only List One
//! codes outside the selection and do not parse, and numeric lookup succeeds
//! only for a unique supported match.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use finstack_quant_core::currency::Currency;

/// List One codes the provenance file excludes from the maintained selection.
const EXCLUDED: [&str; 23] = [
    "BOV", "CHE", "CHW", "COU", "MXV", "USN", "UYI", "UYW", "XAG", "XAU", "XPD", "XPT", "XAD",
    "XBA", "XBB", "XBC", "XBD", "XDR", "XSU", "XUA", "XTS", "XXX", "SVC",
];

/// Historical identities the provenance file admits from List Three.
const HISTORICAL: [&str; 6] = ["ANG", "BGN", "CUC", "HRK", "SLL", "ZWL"];

struct SixLists {
    /// List One: code to (numeric, minor units); `None` when SIX gives none.
    current: BTreeMap<String, (u16, Option<u8>)>,
    /// List Three: code to every numeric code it was withdrawn under.
    historical: BTreeMap<String, BTreeSet<u16>>,
}

fn six_lists() -> SixLists {
    let mut lists = SixLists {
        current: BTreeMap::new(),
        historical: BTreeMap::new(),
    };
    for line in include_str!("fixtures/iso_4217_six.csv").lines().skip(1) {
        let fields: Vec<&str> = line.split(',').collect();
        let [list, code, numeric, minor, _withdrawn] = fields[..] else {
            panic!("malformed fixture row {line}");
        };
        let numeric: u16 = numeric.parse().expect("numeric code");
        match list {
            "one" => {
                let minor = (!minor.is_empty()).then(|| minor.parse().expect("minor units"));
                let previous = lists.current.insert(code.to_owned(), (numeric, minor));
                assert!(previous.is_none(), "List One repeats {code}");
            }
            "three" => {
                lists
                    .historical
                    .entry(code.to_owned())
                    .or_default()
                    .insert(numeric);
            }
            other => panic!("unknown list {other}"),
        }
    }
    lists
}

#[test]
fn supported_currencies_match_pinned_six_lists() {
    let six = six_lists();
    let mut supported = BTreeSet::new();
    for currency in Currency::iter() {
        let code = currency.code();
        supported.insert(code.to_owned());
        if HISTORICAL.contains(&code) {
            assert!(
                !six.current.contains_key(code),
                "{code} is historical but on List One"
            );
            let numerics = six
                .historical
                .get(code)
                .unwrap_or_else(|| panic!("{code} is not on List Three"));
            assert!(
                numerics.contains(&currency.numeric()),
                "{code} numeric {} not among List Three {numerics:?}",
                currency.numeric()
            );
        } else {
            let &(numeric, minor) = six.current.get(code).unwrap_or_else(|| {
                panic!("{code} is neither on List One nor a stated historical identity")
            });
            assert_eq!(currency.numeric(), numeric, "{code} numeric code");
            assert_eq!(Some(currency.decimals()), minor, "{code} minor units");
        }
    }
    for code in HISTORICAL {
        assert!(
            supported.contains(code),
            "historical identity {code} is not supported"
        );
    }
    let outside: BTreeSet<&str> = six
        .current
        .keys()
        .map(String::as_str)
        .filter(|code| !supported.contains(*code))
        .collect();
    let excluded: BTreeSet<&str> = EXCLUDED.into_iter().collect();
    assert_eq!(
        outside, excluded,
        "List One codes outside the selection must be the stated exclusions"
    );
    for code in EXCLUDED {
        assert!(
            Currency::from_str(code).is_err(),
            "excluded {code} must not parse"
        );
    }
}

#[test]
fn numeric_lookup_requires_a_unique_supported_match() {
    let six = six_lists();
    let mut by_numeric: BTreeMap<u16, Vec<Currency>> = BTreeMap::new();
    for currency in Currency::iter() {
        by_numeric
            .entry(currency.numeric())
            .or_default()
            .push(currency);
    }
    for (numeric, currencies) in &by_numeric {
        match currencies.as_slice() {
            [only] => assert_eq!(
                Currency::try_from(*numeric).ok(),
                Some(*only),
                "numeric {numeric}"
            ),
            shared => {
                let message = Currency::try_from(*numeric)
                    .expect_err("a shared numeric code is ambiguous")
                    .to_string();
                for currency in shared {
                    assert!(
                        message.contains(currency.code()),
                        "{message} must name {currency}"
                    );
                }
            }
        }
    }
    // SIX amendment 176 gives XCG the numeric code 532 of withdrawn ANG.
    assert_eq!(six.current.get("XCG").map(|entry| entry.0), Some(532));
    assert!(
        six.historical
            .get("ANG")
            .is_some_and(|numerics| numerics.contains(&532))
    );
    assert_eq!(
        by_numeric.get(&532).map(Vec::len),
        Some(2),
        "ANG and XCG share 532"
    );
    assert_eq!(Currency::try_from(840).ok(), Some(Currency::USD));
    // 999 is List One's XXX (excluded) and 0 is unassigned.
    for unknown in [0_u16, 999] {
        let message = Currency::try_from(unknown)
            .expect_err("an unsupported numeric code is an error")
            .to_string();
        assert!(
            message.contains(&unknown.to_string()),
            "{message} must name {unknown}"
        );
    }
}

#[test]
fn alphabetic_parsing_normalizes_case_without_trimming() {
    assert_eq!(Currency::from_str("usd").ok(), Some(Currency::USD));
    assert_eq!(Currency::from_str("xCg").ok(), Some(Currency::XCG));
    for text in [" USD", "USD ", "US D", "", "ABC", "USDX"] {
        let message = Currency::from_str(text)
            .expect_err("an unknown or padded code is an error")
            .to_string();
        assert!(
            message.contains(text.trim()),
            "{message} must name {text:?}"
        );
    }
}
