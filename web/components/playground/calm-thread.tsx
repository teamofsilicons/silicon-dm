"use client";

/**
 * The playground's thread and details, drawn after the "Silicon DM v5" reference (calm): others speak without a bubble,
 * a photo and a name beside their words; your own words sit in a soft bubble on the right. Work a Silicon does shows as
 * cards in the flow (a file, a task, a question that needs you). Silicons are told apart by violet, never by colour
 * alone: the word Silicon is always beside it. Made-up content, the same for every conversation.
 */
import { useState, type ReactNode } from "react";
import { ChevronRight, ExternalLink, FileSpreadsheet, ListChecks, Presentation, Server, ShieldCheck, Bell, Settings2 } from "lucide-react";
import { Avatar } from "@teamofsilicons/silicon-ui/avatar";
import { Button } from "@teamofsilicons/silicon-ui/button";
import { ChatComposer } from "@teamofsilicons/silicon-ui/chat-thread";
import { kindLabel, type SampleConversation } from "./sidebar-data";
import styles from "./calm-thread.module.css";

const ICON = { size: 16, strokeWidth: 1.75, "aria-hidden": true } as const;

type FileKind = "sheet" | "deck";

function FileCard({ name, detail, kind }: { name: string; detail: string; kind: FileKind }) {
  return (
    <a href={`#${name}`} className={styles.card}>
      <span className={styles.tile} data-kind={kind}>{kind === "sheet" ? <FileSpreadsheet {...ICON} /> : <Presentation {...ICON} />}</span>
      <span className={styles.cardText}>
        <span className={styles.cardName}>{name}</span>
        <span className={styles.cardDetail}>{detail}</span>
      </span>
    </a>
  );
}

function Pill({ tone, children }: { tone: "need" | "silicon" | "quiet"; children: ReactNode }) {
  return <span className={styles.pill} data-tone={tone}><span className={styles.square} aria-hidden="true" />{children}</span>;
}

function Theirs({ who, silicon, when, children }: { who: string; silicon: boolean; when: string; children: ReactNode }) {
  return (
    <li className={styles.message}>
      <Avatar name={who} size="sm" />
      <div className={styles.body}>
        <p className={styles.head}>
          <span className={styles.name} data-silicon={silicon || undefined}>{who}</span>
          <time className={styles.time}>{when}</time>
        </p>
        {children}
      </div>
    </li>
  );
}

function Mine({ children }: { children: ReactNode }) {
  return <li className={styles.mine}>{children}</li>;
}

export function CalmThread({ open }: { open: SampleConversation }) {
  const silicon = open.kind === "silicon";
  // In a group the work is done by its first member; elsewhere by the account itself.
  const speaker = open.kind === "group" ? (open.members?.[0] ?? open.name) : open.name;
  const speakerIsSilicon = silicon || /^(Scout|Quill|Atlas|Ember|Nova)$/.test(speaker);
  const [answer, setAnswer] = useState<string | null>(null);

  return (
    <ol className={styles.thread} aria-label={`Messages with ${open.name}`}>
      <li className={styles.day}>Today</li>
      <Mine>
        <p className={styles.bubble}>Can you turn the Q3 numbers into a deck for Monday&apos;s review?</p>
        <FileCard kind="sheet" name="Q3 numbers.xlsx" detail={`Version 1 · You, ${speaker}`} />
        <p className={styles.seen}>Read by {speaker}</p>
      </Mine>
      <Theirs who={speaker} silicon={speakerIsSilicon} when="10:02">
        <p className={styles.text}>On it. Nine slides. I&apos;ll check with you before the summary.</p>
        <a href="#q3-deck" className={styles.card}>
          <span className={styles.tile} data-kind="task"><ListChecks {...ICON} /></span>
          <span className={styles.cardText}>
            <span className={styles.cardName}>Q3 deck</span>
            <span className={styles.cardDetail}>{answer ? <Pill tone="silicon">Working</Pill> : <Pill tone="need">Waiting on you</Pill>}</span>
          </span>
        </a>
      </Theirs>
      <Theirs who={speaker} silicon={speakerIsSilicon} when="10:41">
        <p className={styles.text}>The first three slides are in.</p>
        <FileCard kind="deck" name="Q3 deck.pptx" detail={`Version 1 · You, ${speaker}`} />
        <section className={styles.ask} aria-label="Needs you">
          <p className={styles.askLabel}><Pill tone="need">Needs you</Pill></p>
          <p className={styles.askText}>Should the deck compare against last year too?</p>
          {answer ? (
            <p className={styles.answered} role="status">You answered: {answer}</p>
          ) : (
            <div className={styles.choices}>
              <Button variant="secondary" size="sm" onClick={() => setAnswer("Yes, add last year")}>Yes, add last year</Button>
              <Button variant="secondary" size="sm" onClick={() => setAnswer("No, this year only")}>No, this year only</Button>
              <Button variant="ghost" size="sm">Something else…</Button>
            </div>
          )}
        </section>
      </Theirs>
      {answer ? (
        <Mine><p className={styles.bubble}>{answer}</p></Mine>
      ) : null}
    </ol>
  );
}

/** Silicon UI's composer on its own (the + for files, the field, Send), in the thread's column. */
export function CalmComposer({ name }: { name: string }) {
  return (
    <div className={styles.composer}>
      <ChatComposer onSend={() => undefined} placeholder={`Message ${name}`} allowAttachments />
    </div>
  );
}

function Row({ icon, label, detail, end, external }: { icon: ReactNode; label: string; detail?: ReactNode; end?: ReactNode; external?: boolean }) {
  return (
    <a href={`#${label}`} className={styles.row} target={external ? "_blank" : undefined} rel={external ? "noopener" : undefined}>
      <span className={styles.rowIcon}>{icon}</span>
      <span className={styles.rowText}>
        <span className={styles.rowLabel}>{label}</span>
        {detail ? <span className={styles.rowDetail}>{detail}</span> : null}
      </span>
      {end ? <span className={styles.rowEnd}>{end}</span> : null}
      {external ? <ExternalLink {...ICON} className={styles.chevron} /> : <ChevronRight {...ICON} className={styles.chevron} />}
    </a>
  );
}

export function CalmDetails({ open }: { open: SampleConversation }) {
  const silicon = open.kind === "silicon";
  const looked = open.custodian === "you" ? "You look after it" : open.custodian ? `${open.custodian} looks after it` : null;
  return (
    <div className={styles.details}>
      <div className={styles.who}>
        <Avatar name={open.name} size="xl" status={open.online ? "online" : undefined} />
        <h2 className={styles.whoName}>{open.name}</h2>
        <p className={styles.address}>{open.kind === "group" ? open.address : `${open.address}${silicon ? ".lumen" : ""}`}</p>
        <p className={styles.whoDetail}>{[kindLabel(open.kind), looked].filter(Boolean).join(" · ")}</p>
      </div>
      {silicon ? (
        <div className={styles.status}>
          <Server {...ICON} />
          <span>Lives on the Lumen server</span>
          <span className={styles.statusEnd}>{open.online ? "Awake" : "Asleep"}</span>
        </div>
      ) : null}
      <section className={styles.group}>
        <h3 className={styles.groupTitle}>Now</h3>
        <Row icon={<span className={styles.tile} data-kind="task"><ListChecks {...ICON} /></span>} label="Q3 deck" detail="Waiting on you" />
      </section>
      <section className={styles.group}>
        <h3 className={styles.groupTitle}>In this conversation</h3>
        <Row icon={<span className={styles.tile} data-kind="sheet"><FileSpreadsheet {...ICON} /></span>} label="Q3 numbers.xlsx" detail="Version 1 · Q3 launch" />
        <Row icon={<span className={styles.tile} data-kind="sheet"><FileSpreadsheet {...ICON} /></span>} label="Market figures.csv" detail="Version 1 · Atlas's drive" />
        <Row icon={<span className={styles.tile} data-kind="deck"><Presentation {...ICON} /></span>} label="Q3 deck.pptx" detail="Version 1 · Q3 launch" />
      </section>
      <section className={styles.group}>
        <Row icon={<ShieldCheck {...ICON} />} label={`Who can message ${open.name}`} end="3" />
        <Row icon={<Bell {...ICON} />} label="Notify you" end="Everything" />
        {silicon ? <Row icon={<Settings2 {...ICON} />} label={`Manage ${open.name} in Silicon Accounts`} external /> : null}
      </section>
    </div>
  );
}
