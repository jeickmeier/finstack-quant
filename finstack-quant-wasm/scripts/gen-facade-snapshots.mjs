// Explicit generation only. Neither test runner can update its own reference.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { format, resolveConfig } from 'prettier';
import { GOLDEN, SNAPSHOT, readCases, runtimeSurface } from './facade-snapshots.mjs';

async function writeSnapshot(path, value) {
  const filepath = fileURLToPath(path);
  const formatted = await format(JSON.stringify(value, null, 2), {
    ...(await resolveConfig(filepath)),
    filepath,
  });
  if (!existsSync(path) || readFileSync(path, 'utf8') !== formatted) {
    writeFileSync(path, formatted);
  }
}

await Promise.all([
  writeSnapshot(GOLDEN, readCases().actual),
  writeSnapshot(SNAPSHOT, runtimeSurface()),
]);
