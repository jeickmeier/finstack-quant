import type * as PageTree from 'fumadocs-core/page-tree';
import { getApiIndex } from './api-docs';
import { getLessons, groups } from './curriculum';

export function getNavigation(): PageTree.Root {
  const lessons = getLessons();
  const apiIndex = getApiIndex();

  return {
    name: 'Finstack Quant',
    children: [
      { type: 'page', name: 'Overview', url: '/' },
      { type: 'page', name: 'Set up your workspace', url: '/docs/setup' },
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
      {
        type: 'folder',
        name: 'Analyst Program',
        defaultOpen: false,
        children: groups.map((group): PageTree.Folder => ({
          type: 'folder',
          name: `${group.label} · ${group.title}`,
          defaultOpen: false,
          children: lessons
            .filter((lesson) => lesson.part === group.id)
            .map((lesson) => ({
              type: 'page',
              name: (
                <span className="nav-lesson">
                  <span>{lesson.id === 'capstone' ? '↗' : lesson.id}</span>
                  <span>{lesson.title}</span>
                </span>
              ),
              url: `/learn/${lesson.id}`,
            })),
        })),
      },
      { type: 'page', name: 'Companion labs', url: '/labs' },
    ],
  };
}
