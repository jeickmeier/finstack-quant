import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, * as facade from 'finstack-quant-wasm';
import { checkCreditReview, creditFixture } from './credit_review_cases.mjs';

const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });

test('credit review reconciles point-in-time data, forecast errors, downside and allocation', () => {
  checkCreditReview(facade, JSON.parse(readFileSync(creditFixture, 'utf8')));
});
