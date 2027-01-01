//! Price paths shared by the benches that build `Performance` from prices.

use super::fixtures::synthetic_returns;

/// `n + 1` prices from 100, compounded over `n` synthetic returns.
pub fn synthetic_prices(n: usize, seed: u64) -> Vec<f64> {
    let mut price = 100.0;
    let mut prices = Vec::with_capacity(n + 1);
    prices.push(price);
    for r in synthetic_returns(n, seed) {
        price *= 1.0 + r;
        prices.push(price);
    }
    prices
}
