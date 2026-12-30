// Pipe these WASM exhibits into the offline Matplotlib consumer with --stdin.
import { readFileSync } from 'node:fs';
import init, { econ } from 'finstack-quant-wasm';

const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });
const example = new URL('../../finstack-quant/econ/examples/publication.json', import.meta.url);
const { model, response, units, intervals, distribution } = JSON.parse(
  readFileSync(example, 'utf8')
);
const fit = econ.shocks(model);
const data = { shocks: { fit, units, view: 'response' } };
const { names } = model.spec;
const choices = [null, ...names.map((name) => [name])];
const responses = choices.flatMap((variables) =>
  choices.map((shocks) => econ.exhibit({ ...response, data, variables, shocks }))
);
const estimates = econ.quantile(distribution.x, distribution.y, distribution.spec);
const differences = econ.exhibit({
  ...distribution.figure,
  data: { quantile: { fit: estimates, units: ['USD', 'USD'] } },
});
const summary = econ.report({ model: { kind: 'quantile', fit: estimates, response: 'Amount' } });
process.stdout.write(
  JSON.stringify({
    names,
    responses,
    intervals: econ.exhibit(intervals),
    differences,
    summary: summary.text,
  })
);
