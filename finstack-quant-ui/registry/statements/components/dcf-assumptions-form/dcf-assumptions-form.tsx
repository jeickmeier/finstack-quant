"use client";
import { useCallback, useState } from "react";
import type { statements_analytics as wire } from "finstack-quant-wasm/types";
import { Button } from "@/components/ui/button";
import { labelFor } from "@/lib/finstack/format/label.mjs";
import {
  SchemaForm,
  type SchemaFormProps,
} from "@/components/finstack/core/components/schema-form/schema-form";
import { DecimalInput } from "@/components/finstack/core/primitives/decimal-input/decimal-input";
import { EnumField } from "@/components/finstack/shared/primitives/enum-field/enum-field";
import { IdCombobox } from "@/components/finstack/shared/primitives/id-combobox/id-combobox";
import { dcfOptionsModule } from "./dcf-options";
import {
  passThrough,
  typedNumber,
} from "@/components/finstack/shared/primitives/native-display/native-display";

/** Rust TerminalValueSpec: Gordon growth, exit multiple or H-model. */
export type TerminalValueSpec = wire.TerminalValueSpec;
type TerminalType = TerminalValueSpec["type"];
/**
 * The TerminalValueSpec variants and their fields, in Rust's declaration
 * order. TerminalValueSpec is not a published contract root, so this wire
 * union is written here; Rust validates every value.
 */
const terminalFields: Record<TerminalType, readonly string[]> = {
  gordon_growth: ["stable_growth_rate"],
  exit_multiple: ["multiple", "terminal_metric"],
  h_model: ["high_growth_rate", "stable_growth_rate", "half_life_years"],
};
const terminalHelp: Record<string, string> = {
  stable_growth_rate: "Perpetual growth, decimal (0.02 = 2%); below the WACC.",
  multiple: "Turns of the terminal metric (10 = 10x).",
  terminal_metric:
    "Metric value the multiple applies to; Rust replaces it with the trailing year of the exit-multiple metric node when the options name one.",
  high_growth_rate: "Initial growth, decimal.",
  half_life_years: "Half-life of the growth fade, years.",
};
/** Authored valuation cut, projection and optional direction-specific shocks. */
export interface DcfAssumptions {
  request: wire.CorporateDcfRequest;
  shocks?: wire.DcfSensitivityShocks;
}
export interface DcfAssumptionsFormProps {
  /** Initial assumptions; remount to load others. Omitted starts empty. */
  defaultAssumptions?: DcfAssumptions;
  /** Model node ids offered for the UFCF and exit-multiple metric nodes. */
  nodeIds: readonly string[];
  /** Initial valuation date from the model workbench, when available. */
  asOf?: string;
  /** WACC field text when the host holds it, so a rate can be set without remounting the rest of the form; undefined, the form holds it and shows `defaultAssumptions.wacc`. Pass undefined, not `""`, until the host has text: `""` is an empty field. */
  wacc?: string;
  /** Receives each edit of a host-held WACC field. */
  onWaccChange?: (wacc: string) => void;
  /** Receives the assumptions on Calculate; Rust validates them when it values the model. */
  onSubmit(submission: DcfAssumptions): void;
  submitLabel?: string;
  disabled?: boolean;
  density?: "compact" | "comfortable";
}
const text = (value: number | undefined) =>
  value === undefined ? "" : String(value);
/** Authors a CorporateDcfRequest and an optional shock election for Rust. */
export function DcfAssumptionsForm({
  defaultAssumptions,
  nodeIds,
  asOf: hostAsOf,
  wacc: hostWacc,
  onWaccChange,
  onSubmit,
  submitLabel = "Value",
  disabled,
  density = "compact",
}: DcfAssumptionsFormProps) {
  const initial = defaultAssumptions?.request;
  const initialShocks = defaultAssumptions?.shocks;
  const [valuationDate, setValuationDate] = useState(
    initial?.cut.as_of ?? hostAsOf ?? "",
  );
  const [observedThrough, setObservedThrough] = useState(
    initial?.cut.observed_through ?? "",
  );
  const [currency, setCurrency] = useState<string>(initial?.cut.currency ?? "");
  const [terminalDate, setTerminalDate] = useState(
    initial?.projection.terminal_date ?? "",
  );
  const [remainder, setRemainder] = useState(
    initial?.projection.forward_remainder_node ?? "",
  );
  const [ceiling, setCeiling] = useState(
    text(initial?.projection.stable_growth_ceiling ?? undefined),
  );
  const initialBasis = initial?.projection.normalized_annual_fcff;
  const [basis, setBasis] = useState(initialBasis?.kind ?? "trailing_additive");
  const [annualFcff, setAnnualFcff] = useState(
    initialBasis?.kind === "authored" ? initialBasis.amount.amount : "",
  );
  const [includeShocks, setIncludeShocks] = useState(
    initialShocks !== undefined,
  );
  const [waccLow, setWaccLow] = useState(initialShocks?.wacc.low ?? "");
  const [waccHigh, setWaccHigh] = useState(initialShocks?.wacc.high ?? "");
  const [terminalLow, setTerminalLow] = useState(
    initialShocks?.terminal.shocks.low ?? "",
  );
  const [terminalHigh, setTerminalHigh] = useState(
    initialShocks?.terminal.shocks.high ?? "",
  );
  const initialTerminal = initialShocks?.terminal;
  const [multipleShockKind, setMultipleShockKind] = useState(
    initialTerminal?.parameter === "exit_multiple"
      ? initialTerminal.shocks.kind
      : "absolute",
  );
  const [ownWacc, setOwnWacc] = useState(text(initial?.inputs.wacc));
  const wacc = hostWacc ?? ownWacc;
  const [type, setType] = useState<TerminalType>(
    initial?.inputs.terminal_value.type ?? "gordon_growth",
  );
  // Field text per variant, so switching variants keeps what was typed.
  const [terminal, setTerminal] = useState<Record<string, string>>(() =>
    Object.fromEntries(
      Object.entries(initial?.inputs.terminal_value ?? {})
        .filter(([key]) => key !== "type")
        .map(([key, value]) => [
          `${initial!.inputs.terminal_value.type}.${key}`,
          text(value as number),
        ]),
    ),
  );
  const [ufcfNode, setUfcfNode] = useState(initial?.inputs.ufcf_node ?? "");
  const [netDebt, setNetDebt] = useState(
    text(initial?.inputs.net_debt_override ?? undefined),
  );
  const [optionsJson, setOptionsJson] = useState<string | null>(null);
  const metricNode = useCallback<NonNullable<SchemaFormProps["renderField"]>>(
    ({ form, path, label, value }) =>
      path === "exit_multiple_metric_node" ? (
        <IdCombobox
          label={label}
          help="Flow node whose complete trailing year supplies the exit-multiple metric; empty leaves it unset."
          value={typeof value === "string" ? value : ""}
          onValueChange={(next) =>
            form.setFieldValue(path, next === "" ? undefined : next)
          }
          options={nodeIds}
        />
      ) : undefined,
    [nodeIds],
  );
  // The options SchemaForm renders its own <form>, so this editor is a
  // section and Calculate a plain button rather than an enclosing form.
  const submit = () => {
    if (optionsJson === null) return;
    const terminalValue = {
      type,
      ...Object.fromEntries(
        terminalFields[type].flatMap((field) => {
          const value = terminal[`${type}.${field}`] ?? "";
          return field === "terminal_metric" && value.trim() === ""
            ? []
            : [[field, typedNumber(value)]];
        }),
      ),
    } as TerminalValueSpec;
    const electedCurrency = currency as wire.StatementValuationCut["currency"];
    const projection: wire.DcfProjection = {
      terminal_date: terminalDate,
      forward_remainder_node: remainder.trim() || undefined,
      stable_growth_ceiling:
        type === "exit_multiple" || ceiling.trim() === ""
          ? undefined
          : typedNumber(ceiling),
    };
    if (type !== "exit_multiple") {
      projection.normalized_annual_fcff =
        basis === "authored"
          ? {
              kind: "authored",
              amount: { amount: annualFcff, currency: electedCurrency },
            }
          : { kind: "trailing_additive" };
    }
    onSubmit({
      request: {
        cut: {
          as_of: valuationDate,
          observed_through: observedThrough,
          currency: electedCurrency,
        },
        inputs: {
          wacc: typedNumber(wacc),
          terminal_value: terminalValue,
          ufcf_node: ufcfNode.trim() || undefined,
          net_debt_override:
            netDebt.trim() === "" ? undefined : typedNumber(netDebt),
        },
        projection,
        options: JSON.parse(optionsJson) as wire.DcfOptions,
      },
      ...(includeShocks
        ? {
            shocks: {
              wacc: { low: waccLow, high: waccHigh },
              terminal:
                type === "exit_multiple"
                  ? {
                      parameter: "exit_multiple",
                      shocks: {
                        kind: multipleShockKind,
                        low: terminalLow,
                        high: terminalHigh,
                      },
                    }
                  : {
                      parameter: "stable_growth",
                      shocks: { low: terminalLow, high: terminalHigh },
                    },
            },
          }
        : {}),
    });
  };
  return (
    <section
      aria-label="DCF assumptions"
      data-density={density}
      className="@container space-y-4 font-sans text-sm text-foreground"
    >
      <fieldset className="space-y-3 rounded-md border border-border p-3">
        <legend className="px-1 text-sm font-medium">Valuation cut</legend>
        <div className="grid gap-4 @lg:grid-cols-3">
          <label className="grid gap-1">
            Valuation date
            <input
              type="date"
              value={valuationDate}
              onChange={(event) => setValuationDate(event.target.value)}
            />
          </label>
          <label className="grid gap-1">
            Observed through
            <input
              type="date"
              value={observedThrough}
              onChange={(event) => setObservedThrough(event.target.value)}
            />
          </label>
          <label className="grid gap-1">
            Currency
            <input
              type="text"
              value={currency}
              onChange={(event) => setCurrency(event.target.value)}
            />
          </label>
        </div>
      </fieldset>
      <div className="grid gap-4 @lg:grid-cols-3">
        <DecimalInput
          label="WACC"
          help="Weighted average cost of capital, decimal (0.10 = 10%)."
          value={wacc}
          onValueChange={(value) => {
            setOwnWacc(value);
            onWaccChange?.(value);
          }}
        />
        <IdCombobox
          label="UFCF node"
          help="Monetary unlevered free cash flow in model currency; empty uses Rust's ufcf."
          value={ufcfNode}
          onValueChange={setUfcfNode}
          options={nodeIds}
        />
        <DecimalInput
          label="Net debt override"
          help="Flat net debt in model currency; empty derives it from the model's debt and cash."
          value={netDebt}
          onValueChange={setNetDebt}
        />
      </div>
      <fieldset className="space-y-3 rounded-md border border-border p-3">
        <legend className="px-1 text-sm font-medium">Terminal value</legend>
        <div className="grid gap-4 @lg:grid-cols-3">
          <label className="grid gap-1">
            Terminal date
            <input
              type="date"
              value={terminalDate}
              onChange={(event) => setTerminalDate(event.target.value)}
            />
          </label>
          <IdCombobox
            label="Forward remainder node"
            help="Monetary cash flow for the portion of a forecast period after the valuation cut."
            value={remainder}
            onValueChange={setRemainder}
            options={nodeIds}
          />
          {type !== "exit_multiple" && (
            <DecimalInput
              label="Stable growth ceiling"
              help="Optional maximum stable growth as an annual decimal."
              value={ceiling}
              onValueChange={setCeiling}
            />
          )}
        </div>
        <EnumField
          label="Method"
          layout="radio"
          value={type}
          onValueChange={(value) => setType(value as TerminalType)}
          options={(Object.keys(terminalFields) as TerminalType[]).map(
            (value) => ({ value, label: labelFor(value) }),
          )}
        />
        <div className="grid gap-4 @lg:grid-cols-3">
          {terminalFields[type].map((field) => (
            <DecimalInput
              key={`${type}.${field}`}
              label={labelFor(field)}
              help={terminalHelp[field]}
              value={terminal[`${type}.${field}`] ?? ""}
              onValueChange={(value) =>
                setTerminal((prior) => ({
                  ...prior,
                  [`${type}.${field}`]: value,
                }))
              }
            />
          ))}
        </div>
        {type !== "exit_multiple" && (
          <>
            <EnumField
              label="Annual FCFF basis"
              layout="radio"
              value={basis}
              onValueChange={(value) => setBasis(value as typeof basis)}
              options={[
                { value: "trailing_additive", label: "Trailing 12 months" },
                { value: "authored", label: "Authored annual cash flow" },
              ]}
            />
            {basis === "authored" && (
              <DecimalInput
                label="Annual terminal FCFF"
                help="Exact amount in valuation currency."
                value={annualFcff}
                onValueChange={setAnnualFcff}
              />
            )}
          </>
        )}
      </fieldset>
      <fieldset className="space-y-3 rounded-md border border-border p-3">
        <legend className="px-1 text-sm font-medium">Sensitivity</legend>
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={includeShocks}
            onChange={(event) => setIncludeShocks(event.target.checked)}
          />
          Price sensitivity shocks
        </label>
        {includeShocks && (
          <>
            {type === "exit_multiple" && (
              <EnumField
                label="Exit multiple shock units"
                layout="radio"
                value={multipleShockKind}
                onValueChange={(value) =>
                  setMultipleShockKind(value as typeof multipleShockKind)
                }
                options={[
                  { value: "absolute", label: "Turns" },
                  { value: "relative", label: "Proportion" },
                ]}
              />
            )}
            <div className="grid gap-4 @lg:grid-cols-2">
              <DecimalInput
                label="WACC low shock distance"
                help="Positive decimal decrease."
                value={waccLow}
                onValueChange={setWaccLow}
              />
              <DecimalInput
                label="WACC high shock distance"
                help="Positive decimal increase."
                value={waccHigh}
                onValueChange={setWaccHigh}
              />
              <DecimalInput
                label="Terminal low shock distance"
                help="Positive decrease in the elected terminal units."
                value={terminalLow}
                onValueChange={setTerminalLow}
              />
              <DecimalInput
                label="Terminal high shock distance"
                help="Positive increase in the elected terminal units."
                value={terminalHigh}
                onValueChange={setTerminalHigh}
              />
            </div>
          </>
        )}
      </fieldset>
      <details className="rounded-md border border-border p-3">
        <summary className="cursor-pointer text-sm font-medium">
          DCF options
        </summary>
        <div className="pt-3">
          <SchemaForm
            module={dcfOptionsModule}
            defaultValues={initial?.options}
            layout="basic"
            actions={false}
            explicitNull={false}
            renderField={metricNode}
            validate={passThrough}
            onSubmit={() => {}}
            onInputJson={setOptionsJson}
          />
        </div>
      </details>
      <Button
        type="button"
        onClick={submit}
        disabled={disabled || optionsJson === null}
      >
        {submitLabel}
      </Button>
    </section>
  );
}
