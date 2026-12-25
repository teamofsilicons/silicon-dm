/**
 * The small pictures set in the landing page's story and preview, as Silicon Accounts sets its own between words: plain
 * SVG and CSS, server-rendered, all decoration (the words beside them say the same thing).
 */
import { Mic } from "lucide-react";
import styles from "./landing.module.css";

/** A Silicon's face: a small robot on a grid of 12 by 12 pixels. */
function SiliconFace() {
  return (
    <svg viewBox="0 0 12 12" shapeRendering="crispEdges" aria-hidden="true" focusable="false">
      <path fill="var(--face-ink)" d="M3 1h1v1H3zM8 1h1v1H8zM3 2h1v1h4V2h1v1h1v1h1v4h-1v1H9v1H3V9H2V8H1V4h1V3h1z" />
      <path fill="#fff" d="M3 4h6v4H3z" />
      <path fill="var(--face-ink)" d="M4 5h1v2H4zM7 5h1v2H7z" />
    </svg>
  );
}

/** A Carbon's face: a head and shoulders. */
function CarbonFace() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <circle cx="12" cy="9.5" r="4.5" fill="var(--face-ink)" />
      <path d="M3 24c.4-5 4-8 9-8s8.6 3 9 8z" fill="var(--face-ink)" />
    </svg>
  );
}

export type FaceTone = "blue" | "orange" | "green" | "violet";

export function Face({ kind, tone }: { kind: "carbon" | "silicon"; tone: FaceTone }) {
  return <span className={styles.face} data-tone={tone}>{kind === "silicon" ? <SiliconFace /> : <CarbonFace />}</span>;
}

/** A Carbon and a Silicon side by side, or a small group. */
export function Faces({ group = false }: { group?: boolean }) {
  return (
    <span className={styles.faces} aria-hidden="true">
      <Face kind="carbon" tone={group ? "green" : "orange"} />
      <Face kind="silicon" tone={group ? "violet" : "blue"} />
      {group ? <Face kind="carbon" tone="orange" /> : null}
    </span>
  );
}

const BARS = [5, 9, 14, 8, 17, 11, 20, 13, 7, 15, 10, 18, 12, 6, 9, 4];

/** A voice as bars. */
export function Wave({ bars = BARS.length }: { bars?: number }) {
  return (
    <svg viewBox={`0 0 ${bars * 4 - 2} 20`} className={styles.wave} aria-hidden="true" focusable="false">
      {BARS.slice(0, bars).map((height, index) => <rect key={index} x={index * 4} y={(20 - height) / 2} width="2" height={height} rx="1" fill="currentColor" />)}
    </svg>
  );
}

export const VoiceTile = () => <span className={styles.tile} data-lean="left" aria-hidden="true"><Wave bars={7} /></span>;
export const MicTile = () => <span className={styles.mic} aria-hidden="true"><Mic strokeWidth={2.25} /></span>;
export const KeyTile = () => <span className={styles.tile} data-lean="right" aria-hidden="true">⌘K</span>;
