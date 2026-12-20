import Link from 'next/link';
import { DocsPage, DocsTitle } from 'fumadocs-ui/layouts/docs/page';
import { getLevels, notebookHref, plainTitle } from '@/lib/notebooks';

export const metadata = { title: 'Notebooks' };

export default function NotebooksPage() {
  return (
    <DocsPage full footer={{ enabled: false }}>
      <div id="main-content">
        <DocsTitle>Notebooks</DocsTitle>
        <p className="page-intro">
          Worked examples in reading order. Every page shows the code, its results and a link to
          download the notebook.
        </p>
      </div>
      {getLevels().map((level) => (
        <section className="notebook-level" key={level.title}>
          <h2>{level.title}</h2>
          <p>{level.summary}</p>
          {level.groups.map((group) => (
            <div key={group.title}>
              <h3>{group.title}</h3>
              <ul>
                {group.notebooks.map((notebook) => (
                  <li key={notebook.slug}>
                    <Link href={notebookHref(notebook.slug)}>{plainTitle(notebook.title)}</Link>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </section>
      ))}
    </DocsPage>
  );
}
