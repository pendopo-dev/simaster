import type { APIRoute, GetStaticPaths, InferGetStaticPropsType } from "astro";
import { docsLlms } from "@/lib/source";

export const prerender = true;

const base = import.meta.env.BASE_URL.replace(/\/$/, "");

// Page markdown URLs carry the base path, while llms.txt and llms-full.txt don't.
// Astro adds the base itself, so strip it from the route and keep the full URL to serve.
export const getStaticPaths = (async () =>
  (await docsLlms.files()).map((file) => ({
    params: {
      path: decodeURI(
        file.startsWith(`${base}/`)
          ? file.slice(base.length + 1)
          : file.slice(1),
      ),
    },
    props: { file },
  }))) satisfies GetStaticPaths;

type Props = InferGetStaticPropsType<typeof getStaticPaths>;

export const GET: APIRoute<Props> = async ({ props }) =>
  (await docsLlms.serve(props.file)) ?? new Response(null, { status: 404 });
