import Link from "fumadocs-core/link";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import { Prompts } from "@/components/prompts";
import { Provider, type ProviderProps } from "@/components/provider";
import { baseOptions } from "@/lib/layout.shared";
import { base, docsRoute, repoUrl } from "@/lib/shared";

const links = [
  {
    title: "KKN",
    description: "Logbook, hours, reports, attendance, and group check-in.",
    href: `${docsRoute}/kkn`,
  },
  {
    title: "Schedule, grades, and exams",
    description: "Classes, IPS and IPK, attendance, and UTS and UAS seats.",
    href: `${docsRoute}/commands`,
  },
  {
    title: "Scripts and AI agents",
    description: "JSON output and documented exit codes.",
    href: `${docsRoute}/scripting`,
  },
];

const prompts = [
  `Install simaster from ${repoUrl}, help me sign in, then show my classes this week.`,
  'Use simaster to rate all my lecturers "Sangat Baik".',
  "Use simaster to record my KKN attendance for today.",
];

const scheduleDemo = `DAY     TIME         CODE       CLASS  ROOM             COURSE
Monday  07:30-10:00  MII212501  KOMA   Ruang Kelas 201  Basis Data (Dosen Satu)
Monday  13:00-14:40  MII212203  KOMB   Ruang Kelas 103  Jaringan Komputer (Dosen Dua)`;

const hoursDemo = `PROGRAMS  ATTENDED  DPL APPROVED  UNATTENDED
Own         42h30m         8h00m       2h00m
Assisted    18h00m         6h00m       0h00m`;

export function Home(props: ProviderProps) {
  return (
    <Provider {...props}>
      <HomeLayout {...baseOptions()}>
        <section className="border-b">
          <div className="relative mx-auto flex w-full max-w-(--fd-layout-width) px-4">
            <div className="z-1 flex max-w-xl flex-col items-start gap-6 py-16 lg:py-24">
              <img
                src={`${base}/favicon.svg`}
                alt=""
                className="size-20 xl:hidden"
              />
              <h1 className="font-heading text-5xl font-medium tracking-tighter text-balance md:text-7xl">
                SIMASTER, from your terminal
              </h1>
              <p className="text-lg text-fd-muted-foreground">
                Read your schedule, grades, and KKN logbook without opening the
                website. Unofficial and open source.
              </p>
              <div className="flex flex-wrap gap-3">
                <Link
                  href={docsRoute}
                  className="border border-fd-primary bg-fd-primary px-5 py-2.5 font-medium text-fd-primary-foreground transition-opacity hover:opacity-90"
                >
                  Get started
                </Link>
                <Link
                  href={repoUrl}
                  className="border px-5 py-2.5 font-medium transition-colors hover:bg-fd-accent"
                >
                  View on GitHub
                </Link>
              </div>
            </div>
            <PixelArt />
          </div>
        </section>
        <section className="mx-auto flex w-full max-w-(--fd-layout-width) flex-col gap-4 px-4 py-12">
          <Prompts prompts={prompts} />
          <Terminal command={`cargo install --git ${repoUrl}`} />
          <Terminal command="simaster schedule today" output={scheduleDemo} />
          <Terminal command="simaster kkn hours" output={hoursDemo} />
        </section>
        <nav className="mx-auto mb-16 grid w-full max-w-(--fd-layout-width) gap-4 px-4 md:grid-cols-3">
          {links.map(({ title, description, href }) => (
            <Link
              key={title}
              href={href}
              className="border bg-fd-card p-6 transition-colors hover:border-fd-ring"
            >
              <h2 className="font-heading text-xl font-medium tracking-tight">
                {title}
              </h2>
              <p className="mt-2 text-fd-muted-foreground">{description}</p>
            </Link>
          ))}
        </nav>
      </HomeLayout>
    </Provider>
  );
}

function Terminal({ command, output }: { command: string; output?: string }) {
  return (
    <pre className="overflow-x-auto border bg-fd-card p-4 font-mono text-sm leading-relaxed">
      <span className="text-fd-ring select-none">$ </span>
      {command}
      {output && (
        <span className="text-fd-muted-foreground">{`\n${output}`}</span>
      )}
    </pre>
  );
}

/** Each character is one square: `.` empty or behind the cap, `1`-`3` light to strong. */
const pixels = ["..1.32", "1..3.1", ".1..32", "....13", "..1.23"];
const fills: Record<string, string> = {
  1: "fill-pixel-1",
  2: "fill-pixel-2",
  3: "fill-pixel-3",
};

function PixelArt() {
  return (
    <div
      aria-hidden
      className="absolute inset-y-0 end-4 hidden aspect-6/5 xl:block"
    >
      <svg viewBox="0 0 6 5" shapeRendering="crispEdges" className="size-full">
        {pixels.flatMap((row, y) =>
          [...row].map(
            (cell, x) =>
              cell !== "." && (
                <rect
                  key={`${x}-${y}`}
                  x={x}
                  y={y}
                  width={1}
                  height={1}
                  className={fills[cell]}
                />
              ),
          ),
        )}
      </svg>
      <img
        src={`${base}/favicon.svg`}
        alt=""
        className="absolute start-1/3 top-2/5 w-1/3"
      />
    </div>
  );
}
