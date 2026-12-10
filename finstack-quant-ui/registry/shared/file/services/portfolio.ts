import type { portfolio } from "finstack-quant-wasm";
import type { PortfolioApi } from "../finstack-contract";
import type { ServiceContext } from "./context";
/** portfolio facade members this slice reads; the Portfolio handle comes from the context cache. */
export type PortfolioNative = {
  portfolio: Pick<
    typeof portfolio,
    | "valuePortfolioWithMetrics"
    | "portfolioMetricsSeries"
    | "scenarioPnl"
    | "applyScenarioAndRevalue"
    | "portfolioMargin"
    | "computeFactorSensitivities"
    | "attributePortfolioPnlWithReport"
    | "twrrLinked"
    | "twrrModifiedDietz"
    | "mwrXirr"
    | "brinsonLinked"
    | "primitiveExposures"
  >;
};
/** PortfolioApi over the portfolio facade namespace and the shared handle caches. */
export function createPortfolioService(
  native: PortfolioNative,
  context: ServiceContext,
): PortfolioApi {
  return {
    valuePortfolio(request) {
      return context.result(() => {
        const book = context.portfolio(request.specJson).handle;
        const market = context.market(request.marketJson).handle;
        // Omitted options stay unset so Rust applies its own defaults.
        const { valuation, metrics } =
          native.portfolio.valuePortfolioWithMetrics(
            book,
            market,
            request.strictRisk ?? undefined,
            request.metrics == null ? undefined : [...request.metrics],
          );
        return {
          positionIds: book.positionIds,
          entityIds: book.entityIds,
          valuation,
          metrics,
        };
      });
    },
    portfolioMetricsSeries(request) {
      return context.result(() =>
        native.portfolio.portfolioMetricsSeries(request.metrics, request.base),
      );
    },
    validatePortfolio(specJson) {
      return context.result(() => context.portfolio(specJson).json);
    },
    scenarioPnl(request) {
      return context.result(() => {
        const book = context.portfolio(request.specJson).handle;
        const market = context.market(request.marketJson).handle;
        // The scenario texts are joined into one JSON array; none is parsed here.
        const items = native.portfolio.scenarioPnl(
          book,
          `[${request.scenarioJsons.join(",")}]`,
          market,
        );
        return { positionIds: book.positionIds, items };
      });
    },
    applyScenarioAndRevalue(request) {
      return context.result(() => {
        const book = context.portfolio(request.specJson).handle;
        const market = context.market(request.marketJson).handle;
        return {
          positionIds: book.positionIds,
          entityIds: book.entityIds,
          view: native.portfolio.applyScenarioAndRevalue(
            book,
            request.scenarioJson,
            market,
          ),
        };
      });
    },
    portfolioMargin(request) {
      return context.result(() =>
        // Omitted collateral stays unset; Rust treats it as none held.
        native.portfolio.portfolioMargin(
          context.portfolio(request.specJson).handle,
          context.market(request.marketJson).handle,
          request.asOf,
          request.currentImCollateral ?? undefined,
        ),
      );
    },
    attributePortfolioPnl(request) {
      return context.result(() => {
        const { positionDetails, ...report } =
          native.portfolio.attributePortfolioPnlWithReport(
            context.portfolio(request.specJson).handle,
            context.market(request.marketT0Json).handle,
            context.market(request.marketT1Json).handle,
            request.asOfT0,
            request.asOfT1,
            request.method,
            { reconciliationTolerance: request.reconciliationTolerance },
          );
        return {
          ...report,
          // finstack-compose: Reuse each native position with its report details in JavaScript's enumeration order.
          positions: Object.entries(report.attribution.by_position).map(
            ([positionId, position]) => ({
              positionId,
              attribution: position,
              ...positionDetails[positionId]!,
            }),
          ),
        };
      });
    },
    computeFactorSensitivities(request) {
      return context.result(() =>
        // The factor and bump JSON pass through; an omitted bump config stays unset.
        native.portfolio.computeFactorSensitivities(
          context.portfolio(request.specJson).handle,
          request.factorsJson,
          context.market(request.marketJson).handle,
          request.asOf,
          request.bumpConfigJson ?? undefined,
        ),
      );
    },
    twrrLinked(request) {
      return context.result(() =>
        native.portfolio.twrrLinked([...request.returns], request.horizonYears),
      );
    },
    twrrModifiedDietz(period) {
      return context.result(() => native.portfolio.twrrModifiedDietz(period));
    },
    mwrXirr(cashflows) {
      return context.result(() => native.portfolio.mwrXirr([...cashflows]));
    },
    primitiveExposures(request) {
      return context.result(() =>
        native.portfolio.primitiveExposures(
          context.portfolio(request.specJson).handle,
          context.market(request.marketJson).handle,
          [...request.metrics],
        ),
      );
    },
    brinsonLinked(request) {
      return context.result(() =>
        native.portfolio.brinsonLinked(
          request.periods.map((period) => [...period]),
        ),
      );
    },
  };
}
