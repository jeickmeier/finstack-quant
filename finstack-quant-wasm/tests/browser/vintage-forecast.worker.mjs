import init from '../../index.js';
import { checkVintageForecast, runVintageForecast } from '../../examples/vintage-forecast.mjs';

self.addEventListener('message', async ({ data }) => {
  try {
    await init();
    const result = checkVintageForecast(runVintageForecast(data), data.expected);
    self.postMessage({ status: 'passed', result });
  } catch (error) {
    self.postMessage({ status: 'failed', error: error?.stack ?? String(error) });
  }
});
