"use client";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { CovenantEngineEditor } from "@/components/finstack/covenants/components/covenant-engine-editor/covenant-engine-editor";
import { CovenantCompliance } from "@/components/finstack/covenants/components/covenant-compliance/covenant-compliance";
import { CovenantBreachForecast } from "@/components/finstack/covenants/components/covenant-breach-forecast/covenant-breach-forecast";
import { useCovenantEngineValidator } from "@/hooks/covenants/use-covenant-engine-validator/use-covenant-engine-validator";
import { useCovenantTemplate } from "@/hooks/covenants/use-covenant-template/use-covenant-template";
import { useAssessStatementCovenants } from "@/hooks/covenants/use-assess-statement-covenants/use-assess-statement-covenants";
import { useForecastStatementCovenants } from "@/hooks/covenants/use-forecast-statement-covenants/use-forecast-statement-covenants";

function CovenantSpecEditor({
  label,
  initial,
  onSubmit,
}: {
  label: string;
  initial?: string;
  onSubmit(text: string): void;
}) {
  const [draft, setDraft] = useState(initial ?? "");
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit(draft);
      }}
    >
      <label className="block text-sm">
        {label}
        <textarea
          className="mt-1 block w-full rounded-md border bg-background p-2 font-mono"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          rows={5}
        />
      </label>
      <Button type="submit" className="mt-2" disabled={!draft.trim()}>
        Apply specification
      </Button>
    </form>
  );
}

/** Test and forecast covenants on explicitly selected, sourced statement observations. */
export function CovenantsPanel({
  modelJson,
  marketJson,
  asOf,
  nodeIds,
  defaultEngineJson,
  defaultAssessmentSpecJson,
  defaultForecastSpecJson,
  density,
}: {
  modelJson: string;
  marketJson?: string;
  asOf?: string;
  nodeIds: readonly string[];
  defaultEngineJson?: string;
  defaultAssessmentSpecJson?: string;
  defaultForecastSpecJson?: string;
  density: "compact" | "comfortable";
}) {
  const validate = useCovenantEngineValidator();
  const loadTemplate = useCovenantTemplate();
  const [engineJson, setEngineJson] = useState(defaultEngineJson ?? null);
  const [specJson, setSpecJson] = useState(defaultAssessmentSpecJson ?? null);
  const [forecastSpecJson, setForecastSpecJson] = useState(
    defaultForecastSpecJson ?? null,
  );
  const [configJson, setConfigJson] = useState<string | null>(null);
  const observations = { modelJson, marketJson, asOf };
  const compliance = useAssessStatementCovenants(
    engineJson && specJson ? { engineJson, specJson, ...observations } : null,
  );
  const forecast = useForecastStatementCovenants(
    engineJson && forecastSpecJson && configJson
      ? { engineJson, specJson: forecastSpecJson, configJson, ...observations }
      : null,
  );
  return (
    <div className="max-w-5xl space-y-6">
      <h3 className="text-base font-medium">Covenants</h3>
      <CovenantEngineEditor
        defaultJson={defaultEngineJson}
        validate={validate}
        loadTemplate={loadTemplate}
        onSubmit={setEngineJson}
        metricIds={nodeIds}
        density={density}
      />
      {engineJson !== null && (
        <>
          <CovenantSpecEditor
            label="Assessment specification JSON"
            initial={defaultAssessmentSpecJson}
            onSubmit={setSpecJson}
          />
          {compliance.error ? (
            <p role="alert" className="text-error">
              {compliance.error.message}
            </p>
          ) : compliance.data ? (
            <CovenantCompliance
              assessment={compliance.data}
              density={density}
            />
          ) : compliance.isFetching ? (
            <p role="status" className="text-sm text-muted-foreground">
              Assessing covenants…
            </p>
          ) : null}
          <div className="space-y-2">
            <h3 className="text-base font-medium">Breach forecast</h3>
            <p className="text-sm text-muted-foreground">
              Select projected test periods in the specification and supply a
              reference date in the forecast configuration.
            </p>
            <CovenantSpecEditor
              label="Forecast specification JSON"
              initial={defaultForecastSpecJson}
              onSubmit={setForecastSpecJson}
            />
            {forecastSpecJson !== null && (
              <CovenantBreachForecast
                onSubmit={setConfigJson}
                breaches={forecast.data?.breaches ?? null}
                loading={forecast.isFetching}
                error={forecast.error?.message}
                density={density}
              />
            )}
            {forecast.data && (
              <CovenantCompliance
                assessment={forecast.data.assessment}
                caption="Forecast observation coverage"
                density={density}
              />
            )}
          </div>
        </>
      )}
    </div>
  );
}
