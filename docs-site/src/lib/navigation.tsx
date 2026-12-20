import type * as PageTree from 'fumadocs-core/page-tree';
import { getApiIndex } from './api-docs';
import { getLevels, notebookHref, plainTitle } from './notebooks';

export function getNavigation(): PageTree.Root {
  const apiIndex = getApiIndex();

  return {
    name: 'Finstack Quant',
    children: [
      { type: 'page', name: 'Overview', url: '/' },
      { type: 'page', name: 'Set up your workspace', url: '/docs/setup' },
      {
        type: 'folder',
        name: 'Notebooks',
        defaultOpen: true,
        index: { type: 'page', name: 'All notebooks', url: '/notebooks' },
        children: getLevels().map((level): PageTree.Folder => ({
          type: 'folder',
          name: level.title,
          defaultOpen: false,
          children: level.groups.flatMap((group): PageTree.Node[] => [
            { type: 'separator', name: group.title },
            ...group.notebooks.map(
              (notebook): PageTree.Item => ({
                type: 'page',
                name: plainTitle(notebook.title),
                url: notebookHref(notebook.slug),
              }),
            ),
          ]),
        })),
      },
      {
        type: 'folder',
        name: 'API Reference',
        defaultOpen: false,
        index: { type: 'page', name: 'All Domains', url: '/reference' },
        children: apiIndex.domains.map((domain): PageTree.Node => {
          if (domain.modules.length === 0) {
            return { type: 'page', name: domain.title, url: `/reference/${domain.id}` };
          }
          return {
            type: 'folder',
            name: domain.title,
            defaultOpen: false,
            index: { type: 'page', name: `${domain.title} overview`, url: `/reference/${domain.id}` },
            children: domain.modules.map((mod) => ({
              type: 'page',
              name: mod.title,
              url: `/reference/${domain.id}/${mod.path}`,
            })),
          };
        }),
      },
    ],
  };
}
