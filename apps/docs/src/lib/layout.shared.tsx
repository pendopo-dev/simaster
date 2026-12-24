import type { BaseLayoutProps } from "fumadocs-ui/layouts/shared";
import { appName, base, docsRoute, openApiRoute, repoUrl } from "./shared";

export function baseOptions(): BaseLayoutProps {
  return {
    nav: {
      title: (
        <>
          <img src={`${base}/favicon.svg`} alt="" className="size-7" />
          {appName}
        </>
      ),
      url: `${base}/`,
    },
    links: [
      { text: "Docs", url: docsRoute },
      { text: "Commands", url: `${docsRoute}/commands` },
      { text: "KKN", url: `${docsRoute}/kkn` },
      { text: "API", url: openApiRoute, external: true },
    ],
    githubUrl: repoUrl,
  };
}
