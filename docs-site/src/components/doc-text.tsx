import { splitDocText } from '@/lib/doc-text';

/** Docstring prose with its inline code spans set as code. */
export function DocText({ text }: { text: string }) {
  return splitDocText(text).map((part, idx) =>
    part.code ? (
      <code key={idx} className="doc-code">
        {part.text}
      </code>
    ) : (
      part.text
    ),
  );
}
