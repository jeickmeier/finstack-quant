//! Shared reference reader for Core integration tests and wasm32 Rust.

use finstack_quant_core::Error;
use finstack_quant_core::canonical::content_hash;
use finstack_quant_core::math::growth::{compound_rate, periodic_rate};
use std::collections::BTreeSet;

fn word(text: &str) -> u64 {
    let bits = u64::from_str_radix(text, 16).expect("binary64 word");
    assert_eq!(text, format!("{bits:016x}"));
    bits
}

/// Exercise both directions against the independent words in effective_rates.csv.
#[cfg_attr(not(target_arch = "wasm32"), test)]
pub fn check_effective_rates() {
    let fixture = include_str!("effective_rates.csv");
    assert_eq!(
        content_hash(&fixture).expect("reference words"),
        "sha256:12763451c9b896ed1fd8353104d25d82a85472a1a6a4f41e13384dd3247828e8"
    );
    assert_eq!(
        content_hash(&include_str!("effective_rates.bounds.csv")).expect("reference enclosures"),
        "sha256:43fa19dae38638ba34b19ae6c77704c723aa5f93033bb1fd73ee498811889d74"
    );
    let mut rows = fixture.lines();
    assert_eq!(rows.next(), Some("operation,rate,factor,expected"));
    let mut seen = BTreeSet::new();
    for line in rows {
        let mut fields = line.split(',');
        let operation = fields.next().expect("operation");
        let rate = word(fields.next().expect("rate"));
        let factor = word(fields.next().expect("factor"));
        let expected = fields.next().expect("expected");
        assert!(fields.next().is_none(), "{line}");
        assert!(seen.insert((operation, rate, factor)), "{line}");
        let rate = f64::from_bits(rate);
        let factor = f64::from_bits(factor);
        let actual = match operation {
            "periodic" => periodic_rate(rate, factor),
            "compound" => compound_rate(rate, factor),
            _ => panic!("unknown operation in {line}"),
        };
        match expected {
            "validation" => assert!(
                matches!(actual, Err(Error::Validation(_))),
                "{line}: {actual:?}"
            ),
            "range" => assert!(
                matches!(&actual, Err(Error::Internal(message)) if message.ends_with("calculation is not representable")),
                "{line}: {actual:?}"
            ),
            "collapse" => assert!(
                matches!(&actual, Err(Error::Internal(message)) if message.ends_with("lost its positive-growth or nonzero identity")),
                "{line}: {actual:?}"
            ),
            bits => assert_eq!(actual.expect(line).to_bits(), word(bits), "{line}"),
        }
    }
    assert_eq!(seen.len(), 284);
}
