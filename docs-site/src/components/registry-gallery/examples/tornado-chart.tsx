"use client";
import type { ExampleProps } from "./props";
import type { TornadoEntry } from "finstack-quant-wasm";
import { TornadoChart } from "@/components/finstack/statements/components/tornado-chart/tornado-chart";
import { statementSensitivity } from "../fixtures";

const entries = statementSensitivity.tornado as TornadoEntry[];

export function Example({ density = "compact" }: ExampleProps) {
  return (
    <TornadoChart
      entries={entries}
      valueLabel="Change in target metric"
      caption="Statement sensitivity by assumption"
      density={density}
    />
  );
}
