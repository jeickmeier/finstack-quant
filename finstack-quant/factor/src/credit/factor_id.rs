//! Canonical credit factor identifiers.
//!
//! The generic credit factor is `credit::generic`. A hierarchy bucket is
//! `credit::level{idx}::{dim_path}::{val_path}`, where `dim_path` and
//! `val_path` join the dimension names and issuer tag values with `.`.

use super::hierarchy::{
    CreditHierarchySpec, HierarchyDimension, IssuerTags, dimension_key, valid_segment,
};
use crate::FactorId;
use finstack_quant_core::Error;

/// Canonical factor ID for the generic credit (PC) factor.
pub const CREDIT_GENERIC_FACTOR_ID: &str = "credit::generic";

fn dimension_label(dim: &HierarchyDimension) -> &str {
    match dim {
        HierarchyDimension::Rating => "Rating",
        HierarchyDimension::Region => "Region",
        HierarchyDimension::Sector => "Sector",
        HierarchyDimension::Custom(name) => name.as_str(),
    }
}

fn write_dimension_path(spec: &CreditHierarchySpec, level_idx: usize, out: &mut String) {
    out.clear();
    for (i, dim) in spec.levels.iter().take(level_idx + 1).enumerate() {
        if i > 0 {
            out.push('.');
        }
        out.push_str(dimension_label(dim));
    }
}

fn format_bucket_factor_id(level_idx: usize, dim_path: &str, val_path: &str) -> FactorId {
    FactorId::new(format!("credit::level{level_idx}::{dim_path}::{val_path}"))
}

/// Parses a canonical credit bucket factor ID
/// `credit::level{idx}::{dim_path}::{val_path}` back into its level index and
/// bucket value path, the inverse of the IDs [`bucket_factor_id`] builds.
/// This syntax check does not identify a model. Use
/// [`CreditHierarchySpec::parse_bucket_factor_id`] to verify dimension ownership.
///
/// # Arguments
///
/// * `id` - Factor identifier to inspect. The generic credit factor
///   ([`CREDIT_GENERIC_FACTOR_ID`]) and non-credit IDs are not bucket IDs.
///
/// # Returns
///
/// `Some((level_idx, val_path))` with the zero-based hierarchy level and the
/// `.`-joined bucket value path (for example `"IG.EU"`), or `None` when `id`
/// is not a credit bucket factor ID or its level index is not an integer.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_factor::parse_bucket_factor_id;
/// use finstack_quant_factor::FactorId;
///
/// let id = FactorId::new("credit::level1::Rating.Region::IG.EU");
/// assert_eq!(parse_bucket_factor_id(&id), Some((1, "IG.EU")));
/// assert_eq!(parse_bucket_factor_id(&FactorId::new("credit::generic")), None);
/// ```
#[must_use]
pub fn parse_bucket_factor_id(id: &FactorId) -> Option<(usize, &str)> {
    let (level, _, values) = parse_bucket_paths(id)?;
    Some((level, values))
}

impl CreditHierarchySpec {
    /// Each segment is unambiguous both as a tag key and as a factor label.
    pub(crate) fn validate_dimensions(&self) -> finstack_quant_core::Result<()> {
        let mut keys = std::collections::BTreeSet::new();
        for dim in &self.levels {
            let key = dimension_key(dim);
            if !valid_segment(key) {
                return Err(Error::Validation(format!(
                    "invalid hierarchy dimension key {key:?} is empty or contains a reserved path separator"
                )));
            }
            if !keys.insert(key) {
                return Err(Error::Validation(format!(
                    "duplicate hierarchy dimension key {key:?}"
                )));
            }
            if matches!(dim, HierarchyDimension::Custom(_))
                && matches!(key, "Rating" | "Region" | "Sector")
            {
                return Err(Error::Validation(format!(
                    "custom dimension {key:?} would alias a built-in credit factor label"
                )));
            }
        }
        Ok(())
    }

    /// Extract a canonical bucket's index and value path only if its entire
    /// dimension path belongs to this hierarchy.
    ///
    /// # Arguments
    ///
    /// * `id` - Factor identifier with case-sensitive dimensions. Invalid
    ///   strings, unrelated factors and mismatched paths return `None`.
    #[must_use]
    pub fn parse_bucket_factor_id<'a>(&self, id: &'a FactorId) -> Option<(usize, &'a str)> {
        self.validate_dimensions().ok()?;
        let (level, dimensions, values) = parse_bucket_paths(id)?;
        let expected = self.levels.get(..=level)?.iter().map(dimension_label);
        dimensions
            .split('.')
            .eq(expected)
            .then_some((level, values))
    }
}

pub(crate) fn parse_bucket_paths(id: &FactorId) -> Option<(usize, &str, &str)> {
    let rest = id.as_str().strip_prefix("credit::level")?;
    let mut parts = rest.splitn(3, "::");
    let raw = parts.next()?;
    if !raw.bytes().all(|c| c.is_ascii_digit()) || (raw.len() > 1 && raw.starts_with('0')) {
        return None;
    }
    let level_idx = raw.parse::<usize>().ok()?;
    let dim_path = parts.next()?;
    let val_path = parts.next()?;
    if [dim_path, val_path].iter().any(|path| {
        path.split('.').count().checked_sub(1) != Some(level_idx)
            || !path.split('.').all(valid_segment)
    }) {
        return None;
    }
    Some((level_idx, dim_path, val_path))
}

/// Builds the canonical factor ID `credit::level{idx}::{dim_path}::{val_path}`
/// for the given hierarchy level and prebuilt `val_path`. Invalid hierarchies,
/// malformed paths and out-of-range levels return `None`.
#[must_use]
pub(crate) fn bucket_factor_id_from_path(
    spec: &CreditHierarchySpec,
    level_idx: usize,
    val_path: &str,
) -> Option<FactorId> {
    spec.validate_dimensions().ok()?;
    if level_idx >= spec.levels.len()
        || val_path.split('.').count() != level_idx + 1
        || !val_path.split('.').all(valid_segment)
    {
        return None;
    }
    let mut dim_path = String::new();
    write_dimension_path(spec, level_idx, &mut dim_path);
    Some(format_bucket_factor_id(level_idx, &dim_path, val_path))
}

/// Builds the canonical factor ID `credit::level{idx}::{dim_path}::{val_path}`
/// for the given hierarchy level. Invalid hierarchies and malformed or
/// missing required tags return `None`.
///
/// # Arguments
///
/// * `spec` - Credit hierarchy that determines the ordered dimensions and
///   canonical dimension names in the factor identifier.
/// * `tags` - Issuer tag map containing a value for every dimension through
///   `level_idx`; a missing value returns `None`.
/// * `level_idx` - Zero-based hierarchy level to encode; an index outside the
///   specification returns `None`.
#[must_use]
pub fn bucket_factor_id(
    spec: &CreditHierarchySpec,
    tags: &IssuerTags,
    level_idx: usize,
) -> Option<FactorId> {
    let mut val_path = String::new();
    if !spec.write_bucket_path(tags, level_idx, &mut val_path) {
        return None;
    }
    bucket_factor_id_from_path(spec, level_idx, &val_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bucket_factor_id_inverts_format() {
        let hierarchy = CreditHierarchySpec {
            levels: vec![
                HierarchyDimension::Rating,
                HierarchyDimension::Region,
                HierarchyDimension::Sector,
            ],
        };
        let id = FactorId::new("credit::level2::Rating.Region.Sector::IG.EU.FIN");
        assert_eq!(parse_bucket_factor_id(&id), Some((2, "IG.EU.FIN")));
        assert_eq!(
            hierarchy.parse_bucket_factor_id(&id),
            Some((2, "IG.EU.FIN"))
        );
        let wrong_path = FactorId::new("credit::level2::Sector.Region.Rating::IG.EU.FIN");
        assert_eq!(hierarchy.parse_bucket_factor_id(&wrong_path), None);
        for bad in [
            CREDIT_GENERIC_FACTOR_ID,
            "credit::levelX::Rating::IG",
            "credit::level0::Rating",
            "rates::level0::Rating::IG",
            "credit::level00::Rating::IG",
            "credit::level1::Rating::IG.EU",
            "credit::level1::Rating.Region::IG",
            "credit::level1::Rating.Region::IG. ",
            "credit::level0::Rating::IG::A",
            "credit::level0::Rating:::IG",
        ] {
            assert_eq!(parse_bucket_factor_id(&FactorId::new(bad)), None, "{bad}");
        }
    }

    #[test]
    fn custom_dimension_cannot_alias_a_builtin_factor_or_encode_an_extra_level() {
        let canonical = FactorId::new("credit::level0::Rating::IG");
        for key in ["Rating", "Rating.Region", "Rating::Region", " "] {
            let spec = CreditHierarchySpec {
                levels: vec![HierarchyDimension::Custom(key.into())],
            };
            let tags = IssuerTags(std::collections::BTreeMap::from([(
                key.into(),
                "IG".into(),
            )]));
            assert_eq!(bucket_factor_id(&spec, &tags, 0), None);
            assert_eq!(spec.parse_bucket_factor_id(&canonical), None);
        }
    }
}
