import { readFileSync } from 'node:fs';
import path from 'node:path';
import { cache } from 'react';
import { withBasePath } from './paths';

function headingSlug(heading: string): string {
  return heading
    .toLowerCase()
    .replace(/[^\w\s-]/g, '')
    .trim()
    .replace(/ /g, '-');
}

const referenceTitles = cache(() => {
  const markdown = readFileSync(path.join(process.cwd(), '..', 'docs', 'REFERENCES.md'), 'utf8');
  const titles = new Map<string, string>();

  for (const match of markdown.matchAll(/^#{1,6}[ \t]+([^\n]+)/gm)) {
    const title = match[1].trim();
    const slug = headingSlug(title);
    if (slug && !titles.has(slug)) {
      titles.set(slug, title);
    }
  }
  for (const match of markdown.matchAll(/<a id="([^"]+)"><\/a>\s*\n#+\s+([^\n]+)/g)) {
    titles.set(match[1], match[2].trim());
  }
  return titles;
});

export function referenceLink(reference: string) {
  const anchor = reference.split('#').at(-1) ?? reference;
  return {
    href: withBasePath(`/references.html#${anchor}`),
    title: referenceTitles().get(anchor) ?? anchor.replaceAll('-', ' '),
  };
}
