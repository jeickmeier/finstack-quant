import Link from 'next/link';
import { ArrowUpRight } from 'lucide-react';
import { DocsPage, DocsTitle } from 'fumadocs-ui/layouts/docs/page';
import { getLessonLabs, getLessons, labHref, labSlug, labTitle } from '@/lib/curriculum';
import { labSource } from '@/lib/source';

export const metadata = { title: 'Companion labs' };

export default function LabsPage() {
  const lessons = getLessons();
  const labLessons = new Map<string, string[]>();
  for (const lesson of lessons) {
    for (const lab of getLessonLabs(lesson)) {
      const existing = labLessons.get(lab);
      if (existing) {
        existing.push(lesson.id);
      } else {
        labLessons.set(lab, [lesson.id]);
      }
    }
  }
  const labs = [...labLessons.keys()];

  return (
    <DocsPage full footer={{ enabled: false }}>
      <div id="main-content">
        <p className="section-eyebrow">Read · run · investigate</p>
        <DocsTitle>Companion labs</DocsTitle>
        <p className="page-intro">
          The working notebooks behind the program. Open a rendered lab, then download it to
          explore the calculations in your own workspace.
        </p>
      </div>
      <div className="lab-directory">
        {labs.map((lab) => {
          const title = labTitle(lab);
          const ownerIds = labLessons.get(lab)?.join(' · ') ?? '';
          const isBuilt = Boolean(labSource.getPage(labSlug(lab).split('/')));
          if (!isBuilt) {
            return (
              <div className="pending-lab lab-directory-pending" key={lab}>
                <div>
                  <strong>{title}</strong>
                  <small>{ownerIds}</small>
                </div>
                <span>Awaiting validation</span>
              </div>
            );
          }
          return (
            <Link href={labHref(lab)} key={lab}>
              <span>
                <strong>{title}</strong>
                <small>{ownerIds}</small>
              </span>
              <ArrowUpRight size={18} aria-hidden="true" />
            </Link>
          );
        })}
      </div>
    </DocsPage>
  );
}
