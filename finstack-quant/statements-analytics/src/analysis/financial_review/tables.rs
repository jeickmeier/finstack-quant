//! Columnar views of a dated financial review.

use super::{FinancialQuarter, FinancialReview, ReviewTotals, ReviewVariance};
use finstack_quant_core::Result;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};

impl FinancialReview {
    /// Export one row per reviewed quarter in chronological order.
    ///
    /// Columns: `period`, `source`, `revision` and `available` (ISO date) of
    /// the selected filing; the filing's `revenue`, `free_cash_flow` and
    /// `operating_cash_flow`; `reported_ebitda`, `adjusted_ebitda` and
    /// `contractual_ebitda`; the decimal ratios `ebitda_margin`, `cogs_share`,
    /// `net_margin`, `debt_share`, `cash_share`, `cash_conversion` and
    /// `accruals`; the gaps `balance_gap`, `cash_gap` and
    /// `free_cash_flow_gap`; the peer EBITDA margin quartiles `peer_count`,
    /// `peer_q1_margin`, `peer_median_margin` and `peer_q3_margin` (null
    /// without a peer screen or with no admitted peer); and `flags` (warning
    /// flags joined by `"; "`). Amounts are in major units of
    /// [`currency`](Self::currency); unavailable measures are null.
    ///
    /// # Errors
    ///
    /// Returns an error if a count exceeds the signed 64-bit range or the
    /// columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.quarters;
        let number = |name: &str, read: fn(&FinancialQuarter) -> Option<f64>| {
            TableColumn::nullable_finite_f64(name, rows.iter().map(read))
        };
        let text = |name: &str, read: fn(&FinancialQuarter) -> String| {
            TableColumn::new(
                name,
                TableColumnData::String(rows.iter().map(read).collect()),
            )
        };
        let ttm = |name: &str, read: fn(&ReviewTotals) -> Option<f64>| {
            TableColumn::nullable_finite_f64(
                name,
                rows.iter().map(|row| row.ttm.as_ref().and_then(read)),
            )
        };
        fn margins(row: &FinancialQuarter) -> Option<&crate::analysis::PeerStats> {
            row.peers.as_ref().and_then(|peers| peers.margins.as_ref())
        }
        TableEnvelope::new(
            vec![
                text("period", |row| row.period.to_string()),
                text("source", |row| row.observation.source.clone()),
                TableColumn::try_nullable_i64(
                    "revision",
                    rows.iter().map(|row| row.observation.revision),
                )?,
                text("available", |row| row.observation.available.to_string()),
                number("revenue", |row| row.observation.revenue),
                number("reported_ebitda", |row| row.reported_ebitda),
                number("adjusted_ebitda", |row| row.adjusted_ebitda),
                number("contractual_ebitda", |row| row.contractual_ebitda),
                number("free_cash_flow", |row| row.observation.free_cash_flow),
                number("operating_cash_flow", |row| {
                    row.observation.operating_cash_flow
                }),
                number("ebitda_margin", |row| row.ebitda_margin),
                number("cogs_share", |row| row.cogs_share),
                number("net_margin", |row| row.net_margin),
                number("debt_share", |row| row.debt_share),
                number("cash_share", |row| row.cash_share),
                number("cash_conversion", |row| row.cash_conversion),
                number("accruals", |row| row.accruals),
                number("balance_gap", |row| row.balance_gap),
                number("cash_gap", |row| row.cash_gap),
                number("free_cash_flow_gap", |row| row.free_cash_flow_gap),
                TableColumn::new(
                    "peer_count",
                    TableColumnData::NullableInt64(
                        rows.iter()
                            .map(|row| {
                                margins(row)
                                    .map(|stats| i64::try_from(stats.count))
                                    .transpose()
                            })
                            .collect::<std::result::Result<_, _>>()
                            .map_err(|_| {
                                finstack_quant_core::Error::Validation(
                                    "peer count exceeds the signed 64-bit range".into(),
                                )
                            })?,
                    ),
                ),
                TableColumn::nullable_finite_f64(
                    "peer_q1_margin",
                    rows.iter().map(|row| margins(row).map(|stats| stats.q1)),
                ),
                TableColumn::nullable_finite_f64(
                    "peer_median_margin",
                    rows.iter()
                        .map(|row| margins(row).map(|stats| stats.median)),
                ),
                TableColumn::nullable_finite_f64(
                    "peer_q3_margin",
                    rows.iter().map(|row| margins(row).map(|stats| stats.q3)),
                ),
                ttm("ttm_revenue", |t| t.revenue),
                ttm("ttm_reported_ebitda", |t| t.reported_ebitda),
                ttm("ttm_adjusted_ebitda", |t| t.adjusted_ebitda),
                ttm("ttm_contractual_ebitda", |t| t.contractual_ebitda),
                ttm("ttm_free_cash_flow", |t| t.free_cash_flow),
                ttm("ttm_cash_conversion", |t| t.cash_conversion),
                ttm("ttm_net_leverage", |t| t.net_leverage),
                ttm("ttm_cash_interest_coverage", |t| t.cash_interest_coverage),
                ttm("ttm_dso", |t| t.dso),
                ttm("ttm_dio", |t| t.dio),
                ttm("ttm_dpo", |t| t.dpo),
                ttm("ttm_cash_conversion_cycle", |t| t.cash_conversion_cycle),
            ],
            Default::default(),
        )
    }

    /// Export the warning flags: one row per quarter and flag, in
    /// chronological order and then the order the review raised them.
    ///
    /// Columns: `period` (the reviewed quarter) and `flag` (the evidence
    /// for review, such as an unavailable denominator or a reconciliation
    /// break). A quarter without flags has no row.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns fail table validation.
    pub fn to_flags_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<(&FinancialQuarter, &String)> = self
            .quarters
            .iter()
            .flat_map(|quarter| quarter.flags.iter().map(move |flag| (quarter, flag)))
            .collect();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "period",
                    TableColumnData::String(
                        rows.iter().map(|(q, _)| q.period.to_string()).collect(),
                    ),
                ),
                TableColumn::new(
                    "flag",
                    TableColumnData::String(rows.iter().map(|(_, f)| (*f).clone()).collect()),
                ),
            ],
            Default::default(),
        )
    }

    /// Export one row per quarter and comparison, in chronological order and
    /// then `prior`, `year_ago`, `budget`, `forecast`; a comparison the
    /// quarter does not have is left out.
    ///
    /// Columns: `period` (the reviewed quarter), `comparison` (one of the four
    /// labels above), `compared_period`, `source` and `available` (ISO date)
    /// of the filing or plan compared against; `revenue_change`,
    /// `ebitda_change` and `free_cash_flow_change` (actual less comparison,
    /// major units); `revenue_growth` and `ebitda_growth` (decimal); and the
    /// sales bridge `sales_price`, `sales_volume`, `sales_mix`,
    /// `sales_interaction`, `sales_unexplained` and `sales_change` (null
    /// without product sales on both sides).
    ///
    /// # Errors
    ///
    /// Returns an error if the columns fail table validation.
    pub fn to_variance_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<(&FinancialQuarter, &str, &ReviewVariance)> = self
            .quarters
            .iter()
            .flat_map(|quarter| {
                [
                    ("prior", quarter.prior.as_ref()),
                    ("year_ago", quarter.year_ago.as_ref()),
                    ("budget", quarter.budget.as_ref()),
                    ("forecast", quarter.forecast.as_ref()),
                ]
                .into_iter()
                .filter_map(move |(label, variance)| variance.map(|v| (quarter, label, v)))
            })
            .collect();
        let text = |name: &str, read: fn(&(&FinancialQuarter, &str, &ReviewVariance)) -> String| {
            TableColumn::new(
                name,
                TableColumnData::String(rows.iter().map(read).collect()),
            )
        };
        let number = |name: &str, read: fn(&ReviewVariance) -> Option<f64>| {
            TableColumn::nullable_finite_f64(name, rows.iter().map(|(_, _, v)| read(v)))
        };
        let bridge = |name: &str, read: fn(&super::SalesBridge) -> f64| {
            TableColumn::nullable_finite_f64(
                name,
                rows.iter()
                    .map(|(_, _, v)| v.sales_bridge.as_ref().map(read)),
            )
        };
        TableEnvelope::new(
            vec![
                text("period", |(quarter, _, _)| quarter.period.to_string()),
                text("comparison", |(_, label, _)| (*label).to_owned()),
                text("compared_period", |(_, _, v)| v.period.to_string()),
                text("source", |(_, _, v)| v.source.clone()),
                text("available", |(_, _, v)| v.available.to_string()),
                number("revenue_change", |v| v.revenue_change),
                number("revenue_growth", |v| v.revenue_growth),
                number("ebitda_change", |v| v.ebitda_change),
                number("ebitda_growth", |v| v.ebitda_growth),
                number("free_cash_flow_change", |v| v.free_cash_flow_change),
                bridge("sales_price", |b| b.price),
                bridge("sales_volume", |b| b.volume),
                bridge("sales_mix", |b| b.mix),
                bridge("sales_interaction", |b| b.interaction),
                bridge("sales_unexplained", |b| b.unexplained),
                bridge("sales_change", |b| b.change),
            ],
            Default::default(),
        )
    }
}
