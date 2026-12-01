"use client";
import { useState } from "react";
import type { ColumnDef } from "@tanstack/react-table";
import type { CovenantReportWire } from "@/lib/finstack/generated/types/covenant_report";
import type { DatedCovenantReportsWire } from "@/lib/finstack/generated/types/dated_covenant_reports";
import { Button } from "@/components/ui/button";
import { FinstackTable } from "@/components/finstack/shared/table/finstack-table/finstack-table";
import {
  CovenantReport,
  type CovenantReportNumber,
} from "../covenant-report/covenant-report";

type Row = { key: string };
type StatementAssessmentView = {
  readonly periods: readonly {
    readonly date: string;
    readonly assessments: readonly {
      readonly covenant_id: string;
      readonly state: string;
      readonly missing_metric?: string | null;
      readonly report?: CovenantReportWire | null;
    }[];
  }[];
};
type CovenantComplianceData =
  | { series: readonly DatedCovenantReportsWire[]; assessment?: never }
  | { assessment: StatementAssessmentView; series?: never };
export type CovenantComplianceProps = CovenantComplianceData & {
  caption?: string;
  captionVisibility?: "visible" | "sr-only";
  /** Display text of a numeric field in the selected date's report. */
  formatValue?: (field: CovenantReportNumber, value: number) => string;
  density?: "compact" | "comfortable";
};
/**
 * Presents a native covenant series as a covenant × test-date grid of the
 * verdicts and availability states Rust returned. Covenants are listed in the order they
 * first appear; a covenant with no report on a date (not applicable there)
 * shows a dash. Selecting a test date shows that date's complete reports
 * below; the latest date is selected initially. A series wider than its
 * container scrolls horizontally inside the table. Nothing is computed.
 */
export function CovenantCompliance({
  series,
  assessment,
  caption = "Covenant compliance",
  captionVisibility,
  formatValue,
  density,
}: CovenantComplianceProps) {
  const [selected, setSelected] = useState<number | null>(null);
  const datedTests = assessment
    ? assessment.periods.map((period) => ({
        as_of: period.date,
        reports: Object.fromEntries(
          period.assessments.flatMap((test) =>
            test.report ? [[test.covenant_id, test.report]] : [],
          ),
        ),
        statuses: Object.fromEntries(
          period.assessments.map((test) => [test.covenant_id, test]),
        ),
      }))
    : series.map((row) => ({ ...row, statuses: undefined }));
  const index = selected ?? datedTests.length - 1;
  const active = datedTests[index];
  const rows: Row[] = [
    ...new Set(
      datedTests.flatMap((row) => Object.keys(row.statuses ?? row.reports)),
    ),
  ].map((key) => ({ key }));
  const columns: ColumnDef<{}, Row, any>[] = [
    {
      id: "covenant",
      header: "Covenant",
      accessorFn: (row) => row.key,
      meta: { className: "", rowHeader: true },
    },
    ...datedTests.map((dated, column): ColumnDef<{}, Row, any> => ({
      id: `date-${column}`,
      header: () => (
        <Button
          type="button"
          variant={column === index ? "secondary" : "ghost"}
          size="xs"
          className="px-1 tabular-nums"
          aria-pressed={column === index}
          onClick={() => setSelected(column)}
        >
          {dated.as_of}
        </Button>
      ),
      accessorFn: (row) => {
        const report = dated.reports[row.key];
        if (report != null) return report.passed ? "Passed" : "Failed";
        const test = dated.statuses?.[row.key];
        switch (test?.state) {
          case "incomplete":
            return test.missing_metric
              ? `Missing: ${test.missing_metric}`
              : "Incomplete";
          case "waived":
            return "Waived";
          case "untriggered":
            return "Not triggered";
          default:
            return "—";
        }
      },
      meta: { className: "whitespace-nowrap" },
      cell: ({ getValue }) =>
        getValue() === "Failed" ? (
          <span className="font-medium text-negative">Failed</span>
        ) : (
          getValue()
        ),
    })),
  ];
  return (
    <section
      aria-label={caption}
      className="min-w-0 max-w-full space-y-3 font-sans text-sm text-foreground"
    >
      <FinstackTable
        data={rows}
        columns={columns}
        getRowId={(row) => row.key}
        caption={caption}
        captionVisibility={captionVisibility}
        emptyState="No covenant reports returned"
        density={density}
      />
      {active && (
        <CovenantReport
          reports={active.reports}
          caption={`Covenant reports on ${active.as_of}`}
          formatValue={formatValue}
          density={density}
        />
      )}
    </section>
  );
}
