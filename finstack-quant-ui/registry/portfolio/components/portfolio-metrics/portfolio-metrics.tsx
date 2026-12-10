"use client";
import { useMemo, useState } from "react";
import type { ColumnDef } from "@tanstack/react-table";
import { barY, defineChart } from "@tanstack/charts";
import { scaleBand } from "@tanstack/charts/scales/band";
import { scaleLinear } from "@tanstack/charts/scales/linear";
import { tooltip } from "@tanstack/charts/tooltip";
import type {
  AggregatedMetric,
  MetricMetadata,
  PortfolioMetrics as PortfolioMetricsResult,
  MetricSeriesEntry,
} from "finstack-quant-wasm";
import { formatRaw } from "@/lib/finstack/format/format";
import { labelFor } from "@/lib/finstack/format/label.mjs";
import { FinstackChart } from "@/components/finstack/shared/chart/finstack-chart/finstack-chart";
import { EnumField } from "@/components/finstack/shared/primitives/enum-field/enum-field";
import { FinstackTable } from "@/components/finstack/shared/table/finstack-table/finstack-table";
import { ReportSection } from "@/components/finstack/shared/primitives/native-display/native-display";

/** The parts of a returned portfolio valuation the metrics view presents. */
export interface PortfolioMetricsData {
  /** Position ids in spec order (Portfolio#positionIds). */
  positionIds: readonly string[];
  /** Entity ids in registration order (Portfolio#entityIds); entity columns follow it. */
  entityIds: readonly string[];
  /** portfolio.aggregateMetrics as returned. */
  metrics: PortfolioMetricsResult;
}
/** One base metric's decoded series (portfolio.portfolioMetricsSeries), in the order Rust returned it. */
export interface PortfolioMetricSeriesData {
  base: string;
  entries: readonly MetricSeriesEntry[];
}
export interface PortfolioMetricsProps {
  /** The returned metrics; null while none are available. */
  report: PortfolioMetricsData | null;
  /** A bucketed series to chart; omitted or null shows no chart. */
  series?: PortfolioMetricSeriesData | null;
  /** Rust metricMetadata for the metric keys; labels the series base when present. */
  metadata?: readonly MetricMetadata[];
  /** Position shown first in the by-position table; omitted is the first position. */
  initialPosition?: string;
  /** Display text of a finite returned number; omitted shows every digit. */
  formatValue?: (value: number) => string;
  loading?: boolean;
  /** The native error message, shown instead of metrics. */
  error?: string;
  density?: "compact" | "comfortable";
}
/** Host display text for finite numbers; anything else is shown as returned. */
function display(value: unknown, format: (value: number) => string) {
  return typeof value === "number" && Number.isFinite(value)
    ? format(value)
    : formatRaw(value as string | number | null | undefined);
}
function basisLabel(
  basis: AggregatedMetric["basis"],
  currency?: string | null,
  days?: number | null,
) {
  const unit =
    basis.aggregation === "factor_quantity"
      ? "factor quantity"
      : (currency ?? basis.aggregation.replaceAll("_", " "));
  return [
    unit,
    basis.shock === "none" ? "" : basis.shock.replaceAll("_", " "),
    days == null ? "" : `${days} days`,
  ]
    .filter(Boolean)
    .join(" · ");
}
type SeriesPoint = { index: number; bucket: string; total: number };
/** Bars of one series group in the returned entry order; no tenor sort is applied. */
function seriesChart(
  points: readonly SeriesPoint[],
  valueLabel: string,
  format: (value: number) => string,
) {
  return defineChart({
    marks: [
      barY(points, {
        x: (p) => p.bucket,
        y: (p) => p.total,
        key: (p) => String(p.index),
        id: "metric-series",
      }),
    ],
    scales: {
      x: {
        scale: () =>
          scaleBand<string>()
            .domain(points.map((p) => p.bucket))
            .padding(0.3),
        axis: { label: "Bucket (Rust order)" },
      },
      y: { scale: scaleLinear, nice: true, axis: { label: valueLabel } },
    },
    tooltip: {
      use: tooltip,
      content: (marks) => ({
        rows: marks.map((m) => ({
          label: m.datum.bucket,
          value: format(m.datum.total),
        })),
      }),
    },
  });
}
/**
 * Presents native aggregated portfolio metrics: a bucketed series chart in
 * the order Rust returned it, the aggregated totals with their by-entity
 * values, position-sized risk and per-unit levels, and the unaggregated, skipped and
 * degraded lists. Nothing is summed, converted or sorted.
 */
export function PortfolioMetrics({
  report,
  loading,
  error,
  ...props
}: PortfolioMetricsProps) {
  if (error)
    return (
      <p role="alert" className="font-sans text-sm text-error">
        {error}
      </p>
    );
  if (loading)
    return (
      <p role="status" className="font-sans text-sm text-muted-foreground">
        Aggregating metrics…
      </p>
    );
  if (!report)
    return (
      <p role="status" className="font-sans text-sm text-muted-foreground">
        No portfolio metrics
      </p>
    );
  return <MetricsView report={report} {...props} />;
}
function MetricsView({
  report,
  series,
  metadata,
  initialPosition,
  formatValue = String,
  density = "compact",
}: Omit<PortfolioMetricsProps, "report" | "loading" | "error"> & {
  report: PortfolioMetricsData;
}) {
  const { metrics, entityIds, positionIds } = report;
  const [selected, setSelected] = useState(
    initialPosition ?? positionIds[0] ?? "",
  );
  const baseLabel = series
    ? labelFor(
        metadata?.find((entry) => entry.key === series.base)?.metric ??
          series.base,
      )
    : "";
  // Group by the first key component (the curve); entries keep Rust order within and across groups.
  const groups = useMemo(() => {
    if (!series) return [];
    const byGroup = Map.groupBy(
      series.entries.flatMap((entry, index) =>
        entry.complete && Number.isFinite(entry.total)
          ? [
              {
                group: entry.components.length > 1 ? entry.components[0]! : "",
                point: {
                  index,
                  bucket: (entry.components.length > 1
                    ? entry.components.slice(1)
                    : entry.components
                  ).join(" · "),
                  total: entry.total,
                },
              },
            ]
          : [],
      ),
      (item) => item.group,
    );
    return [...byGroup].map(([group, items]) => ({
      group,
      definition: seriesChart(
        items.map((item) => item.point),
        `${baseLabel} total`,
        formatValue,
      ),
    }));
  }, [series, baseLabel, formatValue]);
  const aggregatedColumns = useMemo<ColumnDef<{}, AggregatedMetric, any>[]>(
    () => [
      {
        id: "metric",
        header: "Metric",
        accessorFn: (row) => row.metric_id,
        meta: { className: "text-left font-mono" },
      },
      {
        id: "basis",
        header: "Unit and basis",
        accessorFn: (row) =>
          basisLabel(row.basis, row.currency, row.theta_period_days),
      },
      {
        id: "total",
        header: "Total",
        accessorFn: (row) => row.total,
        cell: ({ getValue }) => display(getValue(), formatValue),
        meta: { className: "text-right finstack-numeric" },
      },
      ...entityIds.map((entity): ColumnDef<{}, AggregatedMetric, any> => ({
        id: `entity:${entity}`,
        header: entity,
        accessorFn: (row) => row.by_entity[entity],
        cell: ({ getValue }) => display(getValue(), formatValue),
        meta: { className: "text-right finstack-numeric" },
      })),
    ],
    [entityIds, formatValue],
  );
  const subtotalColumns = useMemo<ColumnDef<{}, AggregatedMetric, any>[]>(
    () => [
      ...aggregatedColumns,
      {
        id: "coverage",
        header: "Coverage",
        accessorFn: (row) =>
          row.missing_positions?.length
            ? `Missing ${row.missing_positions.join(", ")}`
            : "Separate basis",
      },
    ],
    [aggregatedColumns],
  );
  const positionColumns = useMemo<
    ColumnDef<{}, { key: string; value: number; basis: string }, any>[]
  >(
    () => [
      {
        id: "metric",
        header: "Metric",
        accessorFn: (row) => row.key,
        meta: { className: "text-left font-mono" },
      },
      {
        id: "basis",
        header: "Unit and basis",
        accessorFn: (row) => row.basis,
      },
      {
        id: "value",
        header: "Value",
        accessorFn: (row) => row.value,
        cell: ({ getValue }) => display(getValue(), formatValue),
        meta: { className: "text-right finstack-numeric" },
      },
    ],
    [formatValue],
  );
  const position = metrics.by_position[selected];
  const unaggregated = metrics.unaggregated_metrics ?? [];
  const subtotals = Object.values(metrics.subtotals ?? {}).flat();
  const inapplicable = Object.entries(metrics.inapplicable_positions ?? {});
  const skipped = metrics.skipped_metrics ?? [];
  const degraded = metrics.degraded_positions ?? [];
  return (
    <section
      aria-label="Portfolio metrics"
      data-density={density}
      className="@container space-y-6 font-sans text-sm text-foreground"
    >
      {series && (
        <ReportSection title={`${baseLabel} by bucket`}>
          {groups.length ? (
            <div className="grid gap-4 @3xl:grid-cols-2">
              {groups.map(({ group, definition }) => (
                <figure key={group} className="min-w-0 space-y-1">
                  {group && (
                    <figcaption className="font-mono text-xs text-muted-foreground">
                      {group}
                    </figcaption>
                  )}
                  <FinstackChart
                    definition={definition}
                    ariaLabel={`${series.base}${group ? ` ${group}` : ""} portfolio totals by bucket`}
                    height={220}
                  />
                </figure>
              ))}
            </div>
          ) : (
            <p role="status">No complete finite series entries returned</p>
          )}
          <p className="text-xs text-muted-foreground">
            Complete totals appear in the order Rust returned them. See risk
            subtotals for partial or mixed-basis buckets.
          </p>
        </ReportSection>
      )}
      <ReportSection title="Aggregation notes">
        <dl className="grid gap-2 @lg:grid-cols-3">
          <div className="space-y-1">
            <dt className="text-xs text-muted-foreground">
              Unaggregated metrics
            </dt>
            <dd className="font-mono">
              {unaggregated.length ? unaggregated.join(", ") : "None"}
            </dd>
          </div>
          <div className="space-y-1">
            <dt className="text-xs text-muted-foreground">Skipped values</dt>
            <dd>
              {skipped.length ? (
                <ul>
                  {skipped.map((entry) => (
                    <li
                      key={`${entry.position_id}|${entry.metric_id}`}
                      className="font-mono"
                    >
                      {entry.position_id} · {entry.metric_id} ·{" "}
                      {formatRaw(entry.value)}
                    </li>
                  ))}
                </ul>
              ) : (
                "None"
              )}
            </dd>
          </div>
          <div className="space-y-1">
            <dt className="text-xs text-muted-foreground">
              Degraded positions
            </dt>
            <dd className="font-mono">
              {degraded.length ? degraded.join(", ") : "None"}
            </dd>
          </div>
          {inapplicable.length > 0 && (
            <div className="space-y-1">
              <dt className="text-xs text-muted-foreground">
                No applicable calculator
              </dt>
              <dd className="font-mono">
                <ul>
                  {inapplicable.map(([id, holdings]) => (
                    <li key={id}>
                      {id} · {holdings.join(", ")}
                    </li>
                  ))}
                </ul>
              </dd>
            </div>
          )}
        </dl>
      </ReportSection>
      <ReportSection title="Aggregated metrics">
        <FinstackTable
          data={Object.values(metrics.aggregated)}
          columns={aggregatedColumns}
          getRowId={(row) => row.metric_id}
          caption="Complete portfolio totals by unit, shock basis and entity"
          captionVisibility="sr-only"
          density={density}
          emptyState="No aggregated metrics returned"
        />
      </ReportSection>
      {subtotals.length > 0 && (
        <ReportSection title="Risk subtotals">
          <FinstackTable
            data={subtotals}
            columns={subtotalColumns}
            getRowId={(row) =>
              JSON.stringify([
                row.metric_id,
                row.basis,
                row.currency,
                row.theta_period_days,
              ])
            }
            caption="Separate risk groups by basis and coverage"
            captionVisibility="sr-only"
            density={density}
          />
        </ReportSection>
      )}
      <ReportSection title="Metrics by position">
        <div className="max-w-xs">
          <EnumField
            label="Position"
            value={selected}
            onValueChange={setSelected}
            options={positionIds.map((id) => ({ value: id, label: id }))}
            layout="select"
          />
        </div>
        {position ? (
          <>
            <p className="text-xs text-muted-foreground">
              Position-sized risk and per-unit levels. Native currency{" "}
              {position.currency}.
            </p>
            {position.metric_failure && (
              <p>Risk withheld · {position.metric_failure.message}</p>
            )}
            {Boolean(position.unrepresentable_metrics?.length) && (
              <p>
                Outside native numeric range ·{" "}
                {position.unrepresentable_metrics?.join(", ")}
              </p>
            )}
            <FinstackTable
              data={Object.entries(position.metrics).map(([key, value]) => {
                const basis = position.metric_bases?.[key];
                return {
                  key,
                  value,
                  basis: basis
                    ? basisLabel(
                        basis,
                        basis.aggregation === "position_only"
                          ? null
                          : position.currency,
                      )
                    : "Per unit",
                };
              })}
              columns={positionColumns}
              getRowId={(row) => row.key}
              caption={`Metrics of position ${selected}`}
              captionVisibility="sr-only"
              density={density}
              emptyState="No metrics returned for this position"
            />
          </>
        ) : (
          <p role="status">No metrics returned for this position</p>
        )}
      </ReportSection>
    </section>
  );
}
