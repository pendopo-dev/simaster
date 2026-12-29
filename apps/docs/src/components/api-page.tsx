import { createOpenAPIPage, type OpenAPIPageProps } from "fumadocs-openapi/ui";

function ExtensionMeta({
  status,
  liveTested,
  provenance,
}: {
  status: unknown;
  liveTested: unknown;
  provenance: unknown;
}) {
  const hasAny =
    status !== undefined ||
    liveTested !== undefined ||
    provenance !== undefined;
  if (!hasAny) return null;

  return (
    <dl className="my-4 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 rounded-lg border bg-fd-card px-4 py-3 text-xs not-prose">
      {status !== undefined && (
        <>
          <dt className="font-mono text-fd-muted-foreground">x-status</dt>
          <dd className="font-mono text-fd-foreground">
            <span className="inline-flex items-center rounded border border-fd-ring/40 bg-fd-accent px-1.5 py-0.5 font-medium">
              {String(status)}
            </span>
          </dd>
        </>
      )}
      {liveTested !== undefined && (
        <>
          <dt className="font-mono text-fd-muted-foreground">x-live-tested</dt>
          <dd className="font-mono text-fd-foreground">
            <span className="inline-flex items-center rounded border bg-fd-secondary px-1.5 py-0.5 font-medium">
              {String(Boolean(liveTested))}
            </span>
          </dd>
        </>
      )}
      {provenance !== undefined && (
        <>
          <dt className="font-mono text-fd-muted-foreground">x-provenance</dt>
          <dd className="text-fd-foreground">{String(provenance)}</dd>
        </>
      )}
    </dl>
  );
}

const BaseOpenAPIPage = createOpenAPIPage({
  playground: {
    enabled: false,
  },
  content: {
    renderOperationLayout(slots, { operation }) {
      const ext = operation as Record<string, unknown>;
      return (
        <div className="flex flex-col gap-x-6 gap-y-4 @4xl:flex-row @4xl:items-start">
          <div className="min-w-0 flex-1 prose-no-margin">
            {slots.header}
            <ExtensionMeta
              status={ext["x-status"]}
              liveTested={ext["x-live-tested"]}
              provenance={ext["x-provenance"]}
            />
            {slots.description}
            {slots.apiPlayground}
            {slots.authSchemes}
            {slots.parameters}
            {slots.body}
            {slots.responses}
            {slots.callbacks}
          </div>
          <div className="@4xl:sticky @4xl:top-[calc(var(--fd-docs-row-3,0px)+1rem)] @4xl:flex @4xl:max-h-[calc(var(--fd-docs-height,100dvh)-var(--fd-docs-row-3,0px)-2rem)] @4xl:w-[400px] @4xl:flex-col">
            {slots.apiExample}
          </div>
        </div>
      );
    },
  },
});

export function OpenAPIPage(props: OpenAPIPageProps) {
  return <BaseOpenAPIPage {...props} />;
}
