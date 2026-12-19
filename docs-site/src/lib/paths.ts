export const BASE_PATH = (process.env.NEXT_PUBLIC_BASE_PATH ?? '').replace(/\/+$/, '');

export function withBasePath(href: string): string {
  if (!href.startsWith('/')) {
    return href;
  }
  if (!BASE_PATH) {
    return href;
  }
  if (href === BASE_PATH || href.startsWith(`${BASE_PATH}/`)) {
    return href;
  }
  return `${BASE_PATH}${href}`;
}
