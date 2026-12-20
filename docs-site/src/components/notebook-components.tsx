import { readFileSync } from 'node:fs';
import path from 'node:path';
import { cache, type ReactNode } from 'react';
import { withBasePath } from '@/lib/paths';

type Output =
  | { type: 'text'; text: string }
  | { type: 'html'; html: string }
  | { type: 'image'; src: string };

const readOutputs = cache((notebook: string): Record<string, Output[]> => {
  const root = path.join(process.cwd(), 'public', 'notebook-assets');
  const file = path.resolve(root, notebook, 'outputs.json');
  if (!file.startsWith(root + path.sep)) {
    throw new Error(`Notebook outputs must stay below ${root}: ${notebook}`);
  }
  return JSON.parse(readFileSync(file, 'utf8')) as Record<string, Output[]>;
});

export function NotebookSetup({ title, children }: { title: string; children: ReactNode }) {
  return (
    <details className="notebook-setup">
      <summary>{title}</summary>
      {children}
    </details>
  );
}

export function NotebookOutput({ notebook, cell }: { notebook: string; cell: string }) {
  const outputs = readOutputs(notebook)[cell];
  if (!outputs) throw new Error(`${notebook}: no captured output for cell ${cell}`);
  return (
    <div className="notebook-output not-prose">
      {outputs.map((output, index) => {
        if (output.type === 'html') {
          // Tables come from this repository's own notebooks, executed by the site build.
          return <div className="notebook-table" key={index} dangerouslySetInnerHTML={{ __html: output.html }} />;
        }
        if (output.type === 'image') {
          return <img src={withBasePath(output.src)} alt="Chart produced by the code above" loading="lazy" key={index} />;
        }
        return <pre key={index}>{output.text.trimEnd()}</pre>;
      })}
    </div>
  );
}
