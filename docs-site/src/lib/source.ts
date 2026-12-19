import { defineDocs } from 'fumadocs-mdx/macro';
import { loader } from 'fumadocs-core/source';
import { pageSchema } from 'fumadocs-core/source/schema';
import { z } from 'zod';

const lessons = defineDocs({
  dir: 'content/learn',
  docs: {
    async: false,
    schema: pageSchema.extend({
      id: z.string(),
      desk_question: z.string(),
      references: z.array(z.string()).default([]),
      api: z.array(z.string()).default([]),
      status: z.enum(['draft', 'published']),
    }),
  },
});

const docs = defineDocs({
  dir: 'content/docs',
  docs: { async: false },
});

const labs = defineDocs({
  dir: 'content/labs',
  docs: { async: false },
});

export const lessonSource = loader({
  baseUrl: '/learn',
  source: lessons.toFumadocsSource(),
  slugs: (file) => [(file.data as { id: string }).id],
});

export const docsSource = loader({ baseUrl: '/docs', source: docs.toFumadocsSource() });
export const labSource = loader({ baseUrl: '/labs', source: labs.toFumadocsSource() });
