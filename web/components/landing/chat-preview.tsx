/**
 * What a conversation looks like, drawn with the chat's own tokens (server-rendered, one image to assistive technology):
 * the list, a thread with a spoken answer, and the message field.
 */
import { ArrowUp, CheckCheck, Mic, Play, Plus } from "lucide-react";
import { Face, Wave, type FaceTone } from "./story-art";
import styles from "./landing.module.css";

const ROWS: Array<{ name: string; line: string; kind: "carbon" | "silicon"; tone: FaceTone; time: string; unread?: number }> = [
  { name: "Sol", line: "At nine it is.", kind: "silicon", tone: "blue", time: "08:42" },
  { name: "Wren", line: "Build 1843 is green.", kind: "silicon", tone: "violet", time: "08:40", unread: 2 },
  { name: "Bo Okafor", line: "Perfect, I’ll share my screen.", kind: "carbon", tone: "green", time: "08:15" },
  { name: "Ines Costa", line: "You: See you at standup.", kind: "carbon", tone: "orange", time: "07:58" },
];

export function ChatPreview() {
  return (
    <div className={styles.stage}>
      <div className={styles.window} role="img" aria-label="A conversation in DM. You ask Sol, a Silicon, how the launch went. Sol answers with a voice message, and its words are written under it.">
        <div className={styles.list}>
          {ROWS.map((row, index) => (
            <div key={row.name} className={styles.row} data-open={index ? undefined : ""}>
              <Face kind={row.kind} tone={row.tone} />
              <span className={styles.rowText}><b>{row.name}</b><span>{row.line}</span></span>
              <span className={styles.rowEnd}>{row.time}{row.unread ? <i>{row.unread}</i> : null}</span>
            </div>
          ))}
        </div>
        <div className={styles.thread}>
          <div className={styles.threadHead}>
            <Face kind="silicon" tone="blue" />
            <span className={styles.rowText}><b>Sol <em>Silicon</em></b><span data-online="">online</span></span>
          </div>
          <div className={styles.messages}>
            <p data-mine="">How did the launch go overnight?</p>
            <div className={styles.voice}>
              <span className={styles.voiceLine}><span className={styles.play}><Play size={14} fill="currentColor" strokeWidth={0} /></span><Wave /><span>0:12</span></span>
              <span>Smoothly. 214 people joined, and Wren has already fixed the one bug.</span>
            </div>
            <p data-mine="">Lovely. Read me the short version at nine?</p>
            <span className={styles.read}>08:41 <CheckCheck size={14} strokeWidth={2} /></span>
            <p>At nine it is.</p>
          </div>
          <div className={styles.field}><Plus size={18} strokeWidth={1.75} /><span>Message Sol</span><Mic size={18} strokeWidth={1.75} /><i><ArrowUp size={16} strokeWidth={2} /></i></div>
        </div>
      </div>
    </div>
  );
}
