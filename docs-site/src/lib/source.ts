import { defineDocs } from 'fumadocs-mdx/macro';
import { loader } from 'fumadocs-core/source';

const docs = defineDocs({
  dir: 'content/docs',
  docs: { async: false },
});

const notebooks = defineDocs({
  dir: 'content/notebooks',
  docs: { async: false },
});

export const docsSource = loader({ baseUrl: '/docs', source: docs.toFumadocsSource() });
export const notebookSource = loader({ baseUrl: '/notebooks', source: notebooks.toFumadocsSource() });
