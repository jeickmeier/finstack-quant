import init from '../../../finstack-quant-wasm/index.js';
import { runVintageForecast } from '../../../finstack-quant-wasm/examples/vintage-forecast.mjs';
import { checkVintageForecast } from '../vintage_forecast.mjs';

self.addEventListener('message', async ({ data }) => {
  try {
    await init();
    const result = checkVintageForecast(runVintageForecast(data), data.expected);
    self.postMessage({ status: 'passed', result });
  } catch (error) {
    self.postMessage({ status: 'failed', error: error?.stack ?? String(error) });
  }
});
