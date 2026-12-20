import Link from 'next/link';

export default function NotFound() {
  return (
    <main id="main-content" className="not-found">
      <p className="section-eyebrow">404 · Page not found</p>
      <h1>There is no page at this address.</h1>
      <p>Search the site, or find what you need in the list of notebooks.</p>
      <Link className="primary-link" href="/notebooks">
        Browse the notebooks →
      </Link>
    </main>
  );
}
