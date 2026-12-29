import { getCollection } from "astro:content";
import { llms, loader } from "fumadocs-core/source";
import { toFumadocsSource } from "@fumadocs/astro/source";
import { openapi } from "./openapi";
import { docsRoute } from "./shared";

export const source = loader(
  {
    docs: toFumadocsSource(
      await getCollection("docs"),
      await getCollection("meta"),
    ),
    openapi: await openapi.staticSource({
      baseDir: "api",
      groupBy: "tag",
    }),
  },
  {
    baseUrl: docsRoute,
    plugins: [openapi.loaderPlugin()],
  },
);

export const docsLlms = llms(source, {
  renderPage: async (page) => {
    if (page.type === "openapi") {
      const { operations = [] } = page.data.getOpenAPIPageProps();
      const paths = page.data.getSchema().bundled.paths ?? {};
      const ops = operations.map(({ path, method }) => ({
        method: method.toUpperCase(),
        path,
        operation: paths[path]?.[method],
      }));
      return `# ${page.data.title} (${page.url})

${JSON.stringify(ops, null, 2)}`;
    }

    return `# ${page.data.title} (${page.url})

${await page.data.getText("processed")}`;
  },
});
