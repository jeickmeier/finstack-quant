import { readFileSync } from 'node:fs';
import path from 'node:path';
import { cache } from 'react';

export type NotebookLink = { slug: string; title: string };
export type NotebookLevel = {
  title: string;
  summary: string;
  groups: { title: string; notebooks: NotebookLink[] }[];
};

/** Notebook levels in reading order, written by `gen/build_notebooks.py`. */
export const getLevels = cache((): NotebookLevel[] => {
  const file = path.join(process.cwd(), '.build', 'notebook-index.json');
  return JSON.parse(readFileSync(file, 'utf8')) as NotebookLevel[];
});

export const getNotebooks = cache((): NotebookLink[] =>
  getLevels().flatMap((level) => level.groups.flatMap((group) => group.notebooks)),
);

export const notebookHref = (slug: string) => `/notebooks/${slug}`;

/** Notebook titles may carry inline code marks, which plain labels drop. */
export const plainTitle = (title: string) => title.replaceAll('`', '');
