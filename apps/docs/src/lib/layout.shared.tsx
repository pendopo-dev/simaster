import type { BaseLayoutProps } from "fumadocs-ui/layouts/shared";
import { appName, docsRoute, openApiRoute, repoUrl } from "./shared";

export function baseOptions(): BaseLayoutProps {
  return {
    nav: {
      title: appName,
      url: docsRoute,
    },
    links: [{ text: "SIMASTER API", url: openApiRoute, external: true }],
    githubUrl: repoUrl,
  };
}
