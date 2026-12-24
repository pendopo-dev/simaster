import { useCopyButton } from "fumadocs-ui/utils/use-copy-button";

/** Prompts to paste into an AI agent. */
export function Prompts({ prompts }: { prompts: string[] }) {
  return (
    <section aria-label="Prompts" className="border bg-fd-card">
      <h2 className="border-b px-4 py-3 font-heading font-medium">
        Ask your agent
      </h2>
      <ul className="divide-y">
        {prompts.map((prompt) => (
          <Prompt key={prompt} text={prompt} />
        ))}
      </ul>
    </section>
  );
}

function Prompt({ text }: { text: string }) {
  const [copied, onCopy] = useCopyButton(() =>
    navigator.clipboard.writeText(text),
  );
  return (
    <li className="flex items-center gap-4 px-4 py-3">
      <p className="min-w-0 flex-1 wrap-break-word">{text}</p>
      <button
        type="button"
        onClick={onCopy}
        aria-label={copied ? "Copied" : `Copy prompt: ${text}`}
        className="w-20 shrink-0 border bg-fd-background py-1.5 text-sm font-medium transition-colors hover:bg-fd-accent"
      >
        {copied ? "Copied" : "Copy"}
      </button>
    </li>
  );
}
