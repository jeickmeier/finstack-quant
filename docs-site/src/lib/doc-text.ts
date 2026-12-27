/** One piece of a docstring: prose, or the content of an inline code span. */
export type DocTextPart = { code: boolean; text: string };

// A code span opens and closes with the same run of one or two backticks, which
// covers Markdown (Rust, WASM) and reST literals (Python). Longer runs are fences.
// It never crosses a blank line, so a stray backtick cannot swallow a paragraph.
const CODE_SPAN = /(?<!`)(`{1,2})(?!`)((?:(?!\n\s*\n)[\s\S])*?[^`])\1(?!`)/g;

/** Split a docstring into prose and inline code. Unpaired backticks stay in the prose. */
export function splitDocText(text: string): DocTextPart[] {
  const parts: DocTextPart[] = [];
  let end = 0;
  for (const match of text.matchAll(CODE_SPAN)) {
    if (match.index > end) parts.push({ code: false, text: text.slice(end, match.index) });
    parts.push({ code: true, text: match[2].replace(/\s*\n\s*/g, ' ').trim() });
    end = match.index + match[0].length;
  }
  if (end < text.length) parts.push({ code: false, text: text.slice(end) });
  return parts;
}

/** The docstring without code markers, for page metadata, search and filters. */
export function plainDocText(text: string): string {
  return splitDocText(text)
    .map((part) => part.text)
    .join('');
}
