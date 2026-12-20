import { createSearchAPI } from 'fumadocs-core/search/server';
import { getApiDomain, getApiIndex } from '@/lib/api-docs';
import { docsSource, labSource, lessonSource } from '@/lib/source';

export const dynamic = 'force-static';
export const revalidate = false;

function buildApiSearchIndexes() {
  const apiIndex = getApiIndex();
  const entries = [];

  for (const domain of apiIndex.domains) {
    const data = getApiDomain(domain.id);
    if (!data) continue;

    const rootItems = [
      ...(data.root.rust?.items ?? []),
      ...(data.root.python?.items ?? []),
      ...(data.root.wasm?.items ?? []),
    ];
    entries.push({
      id: `/reference/${domain.id}`,
      title: `${domain.title} API`,
      description: domain.summary,
      url: `/reference/${domain.id}`,
      structuredData: {
        headings: rootItems.map((item) => ({ id: item.id, content: item.name })),
        contents: rootItems
          .filter((item) => item.summary || item.members?.length)
          .map((item) => {
            const memberNames = item.members?.length
              ? ` — ${item.members.map((m) => m.name).join(', ')}`
              : '';
            const body = item.summary ? `: ${item.summary}` : '';
            return { heading: item.id, content: `${item.name}${body}${memberNames}` };
          }),
      },
    });

    for (const mod of data.modules) {
      const modItems = [
        ...(mod.rust?.items ?? []),
        ...(mod.python?.items ?? []),
        ...(mod.wasm?.items ?? []),
      ];
      entries.push({
        id: `/reference/${domain.id}/${mod.path}`,
        title: `${domain.title}.${mod.title} API`,
        description: mod.summary,
        url: `/reference/${domain.id}/${mod.path}`,
        structuredData: {
          headings: modItems.map((item) => ({ id: item.id, content: item.name })),
          contents: modItems
            .filter((item) => item.summary || item.members?.length)
            .map((item) => {
              const memberNames = item.members?.length
                ? ` — ${item.members.map((m) => m.name).join(', ')}`
                : '';
              const body = item.summary ? `: ${item.summary}` : '';
              return { heading: item.id, content: `${item.name}${body}${memberNames}` };
            }),
        },
      });
    }
  }
  return entries;
}

export const { staticGET: GET } = createSearchAPI('advanced', {
  indexes: [
    ...[...lessonSource.getPages(), ...docsSource.getPages(), ...labSource.getPages()].map(
      (page) => ({
        id: page.url,
        title: page.data.title,
        description: page.data.description,
        url: page.url,
        structuredData: page.data.structuredData,
      }),
    ),
    ...buildApiSearchIndexes(),
  ],
});
