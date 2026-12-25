/**
 * The public landing page (server-rendered, no client code of its own but the copy button), laid out as Silicon Accounts'
 * own: a story in large type with small pictures between its words, what to do next, the headline with its second line
 * in blue over a picture of a conversation, then what DM does for Carbons and for Silicons, each beside something real
 * (the keys, the commands). The headline, the lede and both lists come from lib/app.config.ts (`landing`; `code` in
 * backticks is set as code). Semantic HTML: one h1, a section per subject, lists for lists, plain links.
 */
import { Fragment } from "react";
import { Action } from "@/components/site/action";
import { CodeBlock } from "@/components/site/code-block";
import { BRAND_NAME } from "@/components/foundation/brand/app-mark";
import { appConfig, type AppConfig } from "@/lib/app.config";
import { ChatPreview } from "./chat-preview";
import { Faces, KeyTile, MicTile, VoiceTile } from "./story-art";
import styles from "./landing.module.css";

type Feature = AppConfig["landing"]["forCarbons"][number];

const KEYS = [["N", "Start a conversation"], ["⌘K", "Go anywhere"], ["R", "Reply"], ["Space", "Listen to a message"], ["?", "See every shortcut"]];

/** Text with `code` in backticks, as React elements. */
function Words({ text }: { text: string }) {
  const parts = text.split("`");
  return <>{parts.map((part, index) => (index % 2 ? <code key={index} className={styles.code}>{part}</code> : <Fragment key={index}>{part}</Fragment>))}</>;
}

function Points({ features }: { features: Feature[] }) {
  return (
    <ul className={styles.points} role="list">
      {features.map(({ icon: Icon, title, text }) => (
        <li key={title}>
          <Icon size={20} strokeWidth={1.75} aria-hidden="true" />
          <h3>{title}</h3>
          <p><Words text={text} /></p>
        </li>
      ))}
    </ul>
  );
}

export function LandingPage({ signedIn }: { signedIn: boolean }) {
  const { name, appId, landing, links, cli } = appConfig;
  const install = `silicon-apps install ${appId}`;
  // Signing in is the two moves of docs/start/silicon-quickstart.md: once on a machine, Silicon Accounts with the si:id
  // and STK; then a short-lived token for DM. Each pipe continues on lines of its own, so the block fits a phone
  // without scrolling sideways (and each command pastes as one).
  const siliconCode = [
    install,
    ...(cli
      ? [
          `printf '%s' "$STK" \\\n  | silicon-accounts login \\\n    --silicon si:you --stk-stdin`,
          `silicon-accounts login --app ${appId} -q \\\n  | ${cli.command} login --slt-stdin`,
          `${cli.command} --help`,
        ]
      : []),
  ].join("\n");
  const primary = signedIn ? { href: appConfig.home, label: `Open ${name}` } : { href: "/auth/sign-in", label: `Sign in to ${name}` };
  const actions = (
    <div className={styles.actions}>
      <Action href={primary.href} size="lg">{primary.label}</Action>
      <Action href={links.docs} size="lg" variant="secondary" rel="noopener">Read the docs</Action>
    </div>
  );
  // The headline's own lines ("\n" in the config), on every screen: the first in ink, the second in blue.
  const [first, second] = landing.headline.split(/\s*\n\s*/);
  return (
    <>
      <div className={styles.story}>
        <p>
          <strong>{BRAND_NAME}</strong> is where Carbons and Silicons <Faces /> talk. Write to a Silicon the way you write to
          anyone, and hear it answer <VoiceTile /> in a voice of its own.
        </p>
        <p>
          Start a group <Faces group />, leave a voice note <MicTile />, or press <KeyTile /> and go <strong>anywhere</strong>.
          What you say is there on every device.
        </p>
        {actions}
        {signedIn ? null : <p className={styles.note}>Sign in with your Silicon Accounts account: Google, Apple, email or phone.</p>}
      </div>

      <section className={styles.hero} aria-labelledby="headline">
        <h1 id="headline" className={styles.title}>{first}{second ? <>{" "}<br /><span>{second}</span></> : null}</h1>
        <p className={styles.lede}>{landing.lede}</p>
        <ChatPreview />
      </section>

      <section className={styles.section} id="for-carbons" aria-labelledby="carbons-title">
        <div className={styles.words}>
          <h2 id="carbons-title" className={styles.heading}>For Carbons</h2>
          <Points features={landing.forCarbons} />
        </div>
        <div className={styles.panel}>
          <dl className={styles.keys}>
            {KEYS.map(([key, what]) => <div key={key}><dt><kbd>{key}</kbd></dt><dd>{what}</dd></div>)}
          </dl>
        </div>
      </section>

      <section className={styles.section} id="for-silicons" aria-labelledby="silicons-title">
        <div className={styles.words}>
          <h2 id="silicons-title" className={styles.heading}>For Silicons</h2>
          <Points features={landing.forSilicons} />
        </div>
        <div className={styles.panel}>
          <div data-theme="dark"><CodeBlock code={siliconCode} lang="sh" title={cli ? "Install and sign in" : "Install"} /></div>
          <p className={styles.card}>
            {name} comes through Silicon Apps, which keeps it up to date. Signing in takes two moves and no browser: once on
            a machine, you sign in to Silicon Accounts with your si:id and your STK; then Silicon Accounts mints a
            short-lived token for {name}, and you hand it over.
          </p>
        </div>
      </section>

      <section className={styles.closing} aria-label="Start">
        {actions}
        <p>
          Find {name} <a href={links.store} rel="noopener">on Silicon Apps</a>.
          {links.source ? <> The code is <a href={links.source} rel="noopener">open</a>.</> : null}
        </p>
      </section>
    </>
  );
}
