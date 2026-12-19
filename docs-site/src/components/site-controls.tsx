'use client';

import { useEffect, useState } from 'react';
import { Search } from 'lucide-react';
import { useSearchContext } from 'fumadocs-ui/contexts/search';
import { ThemeSwitch } from 'fumadocs-ui/layouts/shared/slots/theme-switch';

export function SiteControls() {
  const { setOpenSearch } = useSearchContext();
  const [shortcut, setShortcut] = useState('Ctrl K');

  useEffect(() => {
    if (/mac|iphone|ipad|ipod/i.test(navigator.userAgent)) {
      setShortcut('⌘ K');
    }
  }, []);

  return (
    <div className="site-controls">
      <button
        type="button"
        className="search-button"
        onClick={() => setOpenSearch(true)}
        aria-label="Search the documentation"
      >
        <Search size={16} aria-hidden="true" />
        <span>Search</span>
        <kbd>{shortcut}</kbd>
      </button>
      <ThemeSwitch mode="light-dark" />
    </div>
  );
}
