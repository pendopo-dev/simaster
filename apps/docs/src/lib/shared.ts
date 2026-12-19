const base = import.meta.env.BASE_URL.replace(/\/$/, '');

export const appName = 'simaster';
export const openApiRoute = `${base}/openapi/`;
export const docsRoute = `${base}/docs`;

export const gitConfig = {
  user: 'pendopo-dev',
  repo: 'simaster',
  branch: 'main',
};
