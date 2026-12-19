//! Aggregation shared by parallel and bucketed credit and rate risk.

// Credit tenors, rate tenors and curves all carry signed currency per bp.
// Retain small exposures even when the large long and short legs cancel.
pub(super) fn bucket_total<K>(series: &[(K, f64)]) -> finstack_quant_core::Result<f64> {
    finstack_quant_core::math::summation::neumaier_sum(series.iter().map(|(_, value)| *value))
}

#[cfg(test)]
mod tests {
    use super::bucket_total;

    #[test]
    fn offsetting_buckets_preserve_small_exposures() {
        // Unit exposures are smaller than one ULP of the offsetting positions.
        let buckets = [("1y", 1.0e16), ("2y", 1.0), ("3y", 1.0), ("5y", -1.0e16)];
        assert_eq!(bucket_total(&buckets).expect("finite exposures"), 2.0);
    }

    #[test]
    fn non_finite_bucket_cannot_be_reported_as_a_total() {
        assert!(bucket_total(&[("USD-OIS", 1.0), ("USD-SOFR", f64::NAN)]).is_err());
    }
}
