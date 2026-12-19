"""Check the distinction between fractions and percentage points."""

from scripts.checks.check_percentage_units import violations


def test_fraction_and_ambiguous_units_fail() -> None:
    """Reject conflicting examples and missing units."""
    source = """
    /// Signed decimal fraction (0.05 for 5%).
    pub limit_pct: f64,
    /// Share of assets (0.02 = 2%).
    pub pct_of_assets: Option<f64>,
    /// Annual growth.
    #[serde(default)]
    pub growth_percentage: Decimal,
    pub percent: f32,
    """
    assert [name for _, name in violations(source)] == ["limit_pct", "pct_of_assets", "growth_percentage", "percent"]


def test_public_variants_inherit_visibility() -> None:
    """An enum's named fields have no pub keyword of their own."""
    source = """
    enum Private { Entry { pct: f64 } }
    pub enum Payment {
        Fixed { amount: Money },
        Variable {
            /// Decimal fraction of remaining balance.
            pct: f64,
        },
    }
    """
    assert list(violations(source)) == [(7, "pct")]


def test_percentage_points_quotes_and_nonnumeric_metadata_pass() -> None:
    """Allow explicit percentages, quotes and unrelated fields."""
    source = """
    /// Quoted per 100 of current face.
    #[serde(default)]
    pub clean_price_pct: Option<f64>,
    /// Relative shock in percent (0.5 for 0.5%).
    pub shock_pct: f64,
    /// Gross share (5.0 = 5%).
    pub pct_of_total: f64,
    pub loss_fraction: f64,
    pub growth_pct_date: Option<Date>,
    pub nav_pct: MetricFieldUnit,
    // pub misleading_pct: f64,
    const EXAMPLE: &str = "pub misleading_pct: f64,";
    """
    assert list(violations(source)) == []
