import { Download } from 'lucide-react';
import Link from 'next/link';
import { notFound } from 'next/navigation';
import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/layouts/docs/page';
import { getMDXComponents } from '@/components/mdx';
import { getNotebooks, notebookHref, plainTitle } from '@/lib/notebooks';
import { withBasePath } from '@/lib/paths';
import { notebookSource } from '@/lib/source';

type Props = { params: Promise<{ slug: string[] }> };

export function generateStaticParams() {
  return notebookSource.generateParams();
}
export const dynamicParams = false;

export async function generateMetadata({ params }: Props) {
  const page = notebookSource.getPage((await params).slug);
  return { title: page?.data.title, description: page?.data.description };
}

export default async function NotebookPage({ params }: Props) {
  const { slug } = await params;
  const page = notebookSource.getPage(slug);
  if (!page) notFound();
  const Body = page.data.body;
  const name = slug.join('/');
  const notebooks = getNotebooks();
  const position = notebooks.findIndex((notebook) => notebook.slug === name);
  const previous = notebooks[position - 1];
  const next = notebooks[position + 1];
  return (
    <DocsPage toc={page.data.toc} footer={{ enabled: false }}>
      <div id="main-content">
        <DocsTitle>{page.data.title}</DocsTitle>
        <DocsDescription>{page.data.description}</DocsDescription>
        <a className="notebook-download" href={withBasePath(`/notebook-assets/${name}.ipynb`)} download>
          <Download size={14} aria-hidden="true" /> Download this notebook
        </a>
      </div>
      <DocsBody className="notebook-body">
        <Body components={getMDXComponents()} />
      </DocsBody>
      <nav className="notebook-pager" aria-label="Reading order">
        {previous && (
          <Link href={notebookHref(previous.slug)}>← {plainTitle(previous.title)}</Link>
        )}
        {next && <Link href={notebookHref(next.slug)}>{plainTitle(next.title)} →</Link>}
      </nav>
    </DocsPage>
  );
}
