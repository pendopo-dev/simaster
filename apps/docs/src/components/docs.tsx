import {
  type SerializedPageTree,
  useFumadocsLoader,
} from "fumadocs-core/source/client";
import type { TOCItemType } from "fumadocs-core/toc";
import { DocsLayout } from "fumadocs-ui/layouts/notebook";
import {
  DocsBody,
  DocsDescription,
  DocsPage,
  DocsTitle,
  MarkdownCopyButton,
  ViewOptionsPopover,
} from "fumadocs-ui/layouts/notebook/page";
import type { OpenAPIPageProps } from "fumadocs-openapi/ui";
import { OpenAPIPage } from "@/components/api-page";
import { Prompts } from "@/components/prompts";
import { Provider, type ProviderProps } from "@/components/provider";
import { baseOptions } from "@/lib/layout.shared";

export interface DocsProps extends ProviderProps {
  tree: SerializedPageTree;
  title: string;
  description?: string;
  prompts?: string[];
  toc: TOCItemType[];
  markdownUrl: string;
  githubUrl: string;
}

export interface ApiDocsProps extends ProviderProps {
  tree: SerializedPageTree;
  title: string;
  description?: string;
  toc: TOCItemType[];
  pageProps: OpenAPIPageProps;
}

/**
 * The React island of docs pages, the content is passed as children.
 */
export function Docs({
  tree,
  title,
  description,
  prompts,
  toc,
  markdownUrl,
  githubUrl,
  children,
  ...props
}: DocsProps) {
  const data = useFumadocsLoader({ tree });
  const { nav, ...options } = baseOptions();

  return (
    <Provider {...props}>
      <DocsLayout {...options} nav={{ ...nav, mode: "top" }} tree={data.tree}>
        <DocsPage toc={toc}>
          <DocsTitle>{title}</DocsTitle>
          <DocsDescription>{description}</DocsDescription>
          <div className="flex flex-row gap-2 items-center border-b -mt-4 pb-6">
            <MarkdownCopyButton markdownUrl={markdownUrl} />
            <ViewOptionsPopover
              markdownUrl={markdownUrl}
              githubUrl={githubUrl}
            />
          </div>
          {prompts && <Prompts prompts={prompts} />}
          {children}
        </DocsPage>
      </DocsLayout>
    </Provider>
  );
}

/**
 * The React island of OpenAPI reference pages.
 */
export function ApiDocs({
  tree,
  title,
  description,
  toc,
  pageProps,
  ...props
}: ApiDocsProps) {
  const data = useFumadocsLoader({ tree });
  const { nav, ...options } = baseOptions();

  return (
    <Provider {...props}>
      <DocsLayout {...options} nav={{ ...nav, mode: "top" }} tree={data.tree}>
        <DocsPage toc={toc} full>
          <DocsTitle>{title}</DocsTitle>
          <DocsDescription>{description}</DocsDescription>
          <DocsBody>
            <OpenAPIPage {...pageProps} />
          </DocsBody>
        </DocsPage>
      </DocsLayout>
    </Provider>
  );
}
