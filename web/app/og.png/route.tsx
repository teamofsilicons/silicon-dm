/**
 * GET /og.png: the app's Open Graph image (1200 by 630), in the landing page's look: the mark and the name, the headline
 * with its second line in blue, and the tagline. Everything comes from lib/app.config.ts, so it is drawn once at build
 * time. The faces are read from assets/og (two TrueType cuts of Allo: next/og cannot read the site's WOFF2 files; SIL
 * OFL 1.1).
 */
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { ImageResponse } from "next/og";
import { appConfig } from "@/lib/app.config";
import { markSvg, svgDataUri } from "@/lib/brand-svg";

export const dynamic = "force-static";

const PAGE = "#FCFCFC";
const INK = "#1B1B1B";
const SECONDARY = "#505050";
const BLUE = "#3460F0";

const fonts = (async () => {
  const [regular, semibold] = await Promise.all(["Allo-Regular.ttf", "Allo-SemiBold.ttf"].map(name => readFile(join(process.cwd(), "assets", "og", name))));
  return [
    { name: "Allo", data: regular, weight: 400 as const, style: "normal" as const },
    { name: "Allo", data: semibold, weight: 600 as const, style: "normal" as const },
  ];
})();

const clip = (text: string, max: number) => (text.length <= max ? text : `${text.slice(0, max - 1).trimEnd()}…`);
const name = appConfig.brandPrefix ? `${appConfig.brandPrefix} ${appConfig.name}` : appConfig.name;

export async function GET() {
  const lines = clip(appConfig.landing.headline, 64).split(/\s*\n\s*/);
  return new ImageResponse(
    (
      <div style={{ width: "100%", height: "100%", display: "flex", flexDirection: "column", justifyContent: "space-between", padding: "76px 88px", backgroundColor: PAGE, color: INK, fontFamily: "Allo" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 18, fontSize: 36, fontWeight: 600, letterSpacing: -1 }}>
          {/* eslint-disable-next-line @next/next/no-img-element -- next/og draws plain elements */}
          <img src={svgDataUri(markSvg())} width={56} height={56} alt="" style={{ borderRadius: 12 }} />
          <span>{name}</span>
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 28 }}>
          <div style={{ display: "flex", flexDirection: "column", fontSize: 104, fontWeight: 600, lineHeight: 1.04, letterSpacing: -5 }}>
            {lines.map((line, index) => <span key={line} style={{ color: index ? BLUE : INK }}>{line}</span>)}
          </div>
          <div style={{ fontSize: 34, color: SECONDARY, letterSpacing: -.5 }}>{clip(appConfig.tagline, 110)}</div>
        </div>
      </div>
    ),
    { width: 1200, height: 630, fonts: await fonts, headers: { "Cache-Control": "public, max-age=3600, stale-while-revalidate=86400" } },
  );
}
