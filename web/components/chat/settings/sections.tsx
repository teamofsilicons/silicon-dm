"use client";

/**
 * The smaller settings: the Conversation list, Sending and Notifications (this browser's), the Account (from Silicon Accounts) and Report a
 * problem. Settings → Keyboard is keyboard-section.tsx; Voice and Listening come from the voice area
 * (components/chat/voice/settings-parts.tsx).
 */
import { useState, useSyncExternalStore } from "react";
import { ExternalLink } from "lucide-react";
import { Alert } from "@teamofsilicons/silicon-ui/alert";
import { Button } from "@teamofsilicons/silicon-ui/button";
import { Input } from "@teamofsilicons/silicon-ui/input";
import { RadioCards } from "@teamofsilicons/silicon-ui/radio-cards";
import { Switch } from "@teamofsilicons/silicon-ui/switch";
import { Textarea } from "@teamofsilicons/silicon-ui/textarea";
import { KindMarker } from "@/components/foundation/account/account-chip";
import { ButtonLink } from "@/components/foundation/button-link";
import { ErrorAlert } from "@/components/foundation/feedback/error-alert";
import { appConfig } from "@/lib/app.config";
import { accountName } from "@/lib/chat/address";
import { submitReport } from "@/lib/chat/api";
import { disableNotifications, enableNotifications, notificationState, type NotificationState } from "@/lib/chat/notifications";
import { subscribeTingConnection, tingConnection, serverTingConnection } from "@/lib/chat/ting-status";
import { ROW_STYLES, updateChatSettings, useChatSettings, type RowStyle } from "@/lib/chat/settings";
import { useSignOut } from "@/lib/client/session";
import { ApiError } from "@/lib/errors";
import { notify, notifyError } from "@/lib/notify";
import { usePlatform } from "@/lib/shortcuts/react";
import { useMediaQuery } from "../shell/use-layout-mode";
import { AccountAvatar } from "../common/avatars";
import { InfoHint } from "../common/info-hint";
import { listWords } from "../details/silicon-facts";
import { useShowWhenSet } from "../dialogs/show-when-set";
import { useChat } from "../shell/chat-context";
import { pullRequestProblem, WEB_VERSION } from "./report";
import styles from "./settings.module.css";

export { WEB_VERSION };

/* Conversation list ------------------------------------------------------------------------------------------------- */

const ROW_STYLE_TEXT: Array<{ value: RowStyle; label: string; description: string }> = [
  { value: "roomy", label: "Roomy", description: "Large photos" },
  { value: "compact", label: "Compact", description: "Smaller, closer" },
  { value: "inbox", label: "Inbox", description: "Two lines of message" },
  { value: "dense", label: "One line", description: "The most at once" },
];

/**
 * A drawing of three rows in one list style, the second one open, so the choice is seen rather than imagined. Bars stand
 * for the words; it is decoration (aria-hidden), the label and its few words say the same.
 */
function RowStylePreview({ style }: { style: RowStyle }) {
  return (
    <span className={styles.preview} data-style={style} aria-hidden="true">
      {[0, 1, 2].map(row => (
        <span key={row} className={styles.previewRow} data-open={row === 1 ? "" : undefined}>
          <span className={styles.previewFace} />
          <span className={styles.previewName} />
          <span className={styles.previewText} />
          {style === "inbox" ? <span className={styles.previewText} data-short="" /> : null}
        </span>
      ))}
    </span>
  );
}

const ROW_STYLE_OPTIONS = ROW_STYLE_TEXT.map(option => ({ ...option, meta: <RowStylePreview style={option.value} /> }));

export function ConversationListSection() {
  const settings = useChatSettings();
  return (
    <div className={styles.rows}>
      {/* Four across on a wide screen, two by two on a phone: few choices, each best judged by its picture. */}
      <RadioCards
        aria-label="How the conversation list looks"
        layout="grid"
        minColumnWidth={150}
        value={settings.rowStyle}
        onValueChange={value => updateChatSettings({ rowStyle: ROW_STYLES.find(style => style === value) ?? "roomy" })}
        options={ROW_STYLE_OPTIONS}
      />
    </div>
  );
}

/* Sending ----------------------------------------------------------------------------------------------------------- */

export function SendingSection() {
  const settings = useChatSettings();
  const platform = usePlatform();
  const mod = platform === "mac" ? "⌘" : "Ctrl";
  // On a touch screen Enter always starts a new line and the send button sends (composer.tsx): the choice here is
  // for a keyboard attached to it, and ⌘/Ctrl+Enter is the one that sends from there.
  const touch = useMediaQuery("(pointer: coarse)");
  return (
    <div className={styles.rows}>
      {touch ? <p className={styles.sectionNote}>On a touch screen the send button sends. This is for an attached keyboard.</p> : null}
      <RadioCards
        aria-label="How a message is sent"
        layout="grid"
        minColumnWidth={240}
        value={settings.sendWith}
        onValueChange={value => updateChatSettings({ sendWith: value === "mod-enter" ? "mod-enter" : "enter" })}
        options={[
          { value: "enter", label: "Enter sends", description: "Shift+Enter for a new line." },
          { value: "mod-enter", label: `${mod}+Enter sends`, description: "Enter for a new line." },
        ]}
      />
    </div>
  );
}

/* Notifications ----------------------------------------------------------------------------------------------------- */

const subscribeNothing = () => () => undefined;

export function NotificationsSection() {
  const settings = useChatSettings();
  const { tingOrigin, me } = useChat();
  const delivery = useSyncExternalStore(subscribeTingConnection, tingConnection, serverTingConnection);
  const deliveryText = delivery?.state === "connected"
    ? "Connected through Ting."
    : delivery?.state === "sign-in"
      ? `Sign in to Ting as ${me.account.id}, then return here. DM keeps checking for messages meanwhile.`
      : !delivery || delivery.state === "connecting"
        ? "Connecting to Ting…"
        : "Ting is unavailable. DM keeps checking for messages and will reconnect automatically.";
  const initial = useSyncExternalStore(subscribeNothing, notificationState, () => "default" as NotificationState);
  const [state, setState] = useState<NotificationState | null>(null);
  const current = state ?? initial;
  const on = settings.notifications && current === "granted";
  const why =
    current === "unsupported" ? "This browser cannot show notifications."
      : current === "denied" ? "Blocked by this browser. Allow notifications in the site's settings (the icon left of the address)."
        : "When this tab is hidden or another conversation is open.";
  const test = () => {
    try {
      new Notification("DM", { body: "This is how a new message shows. Choose it to open the conversation.", tag: "dm:test", icon: "/apple-icon" });
    } catch {
      notify.info("This browser shows notifications only from installed apps", "New messages still show in the tab's title as (n) DM.");
    }
  };
  return (
    <div className={styles.rows}>
      <div className={styles.row}>
        <div className={styles.rowText}>
          <span className={styles.labelLine}><span className={styles.rowLabel} id="notify-label">Notify me about new messages</span><InfoHint about="notifications">Never for your own messages or the conversation on screen. A notification shows what this tab already has; the tab&apos;s title counts what is unread either way.</InfoHint></span>
          <span className={styles.rowDescription} id="notify-description">{why}</span>
        </div>
        <Switch
          checked={on}
          disabled={current === "unsupported" || current === "denied"}
          aria-labelledby="notify-label"
          aria-describedby="notify-description"
          onCheckedChange={async next => {
            if (next) setState(await enableNotifications());
            else disableNotifications();
          }}
        />
      </div>
      {tingOrigin && me.delivery.ting_enabled ? <div className={styles.row}>
        <div className={styles.rowText}>
          <span className={styles.rowLabel}>Live updates</span>
          <span className={styles.rowDescription} role="status">{deliveryText}</span>
        </div>
        {delivery?.state === "sign-in" ? <ButtonLink variant="secondary" size="sm" href={`${tingOrigin}/v1/session/login`} target="_blank" rel="noopener noreferrer">Sign in to Ting</ButtonLink> : null}
      </div> : null}
      {on ? <div><Button size="sm" variant="ghost" onClick={test}>Show a test notification</Button></div> : null}
    </div>
  );
}

/* Account ----------------------------------------------------------------------------------------------------------- */

export function AccountSection() {
  const { me, account, accountsUrl } = useChat();
  const { signOut, pending } = useSignOut();
  const name = account.display_name || account.id;
  return (
    <div className={styles.stack}>
      <div className={styles.accountRow}>
        <AccountAvatar account={me.account} size="row" decorative />
        <span className={styles.accountText}>
          <span className={styles.accountName}>{name}</span>
          <span className={styles.accountMeta}><span>{account.id}</span><KindMarker kind={account.kind} size="xs" /></span>
        </span>
      </div>
      {me.custodian_of.length ? (
        <p className={styles.labelLine}>
          <span className={styles.text}>You look after {listWords(me.custodian_of.map(accountName))}.</span>
          <InfoHint about="the Silicons you look after">You choose their voices in Voice and can read their conversations with Viewing as, under the conversation list.</InfoHint>
        </p>
      ) : null}
      <p className={styles.text}>
        Your name, photo and sign-in are managed in Silicon Accounts.
      </p>
      <div className={styles.buttons}>
        <ButtonLink href={accountsUrl} variant="secondary" external target="_blank" rel="noopener">Manage your account<ExternalLink size={14} strokeWidth={1.75} aria-hidden="true" /></ButtonLink>
        <Button variant="ghost" loading={pending} onClick={() => void signOut().catch(failure => notifyError(failure, "Could not sign out"))}>Sign out of this browser</Button>
      </div>
    </div>
  );
}

/* Report a problem -------------------------------------------------------------------------------------------------- */

const MESSAGE = "report-message";
const PULL_REQUEST = "report-pr";

export function ReportSection() {
  const { account } = useChat();
  const [message, setMessage] = useState("");
  const [messageProblem, setMessageProblem] = useState<string | null>(null);
  const [pr, setPr] = useState("");
  const [prProblem, setPrProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);
  const [sent, setSent] = useState<{ repository: string; simulated: boolean } | null>(null);
  const errorBox = useShowWhenSet<HTMLDivElement>(error);
  const send = async () => {
    if (busy) return;
    // Each problem is said at its field, and the keyboard goes there.
    if (!message.trim()) {
      setMessageProblem("Say what happened first: what you did, what you expected, and what happened instead.");
      document.getElementById(MESSAGE)?.focus();
      return;
    }
    const linkProblem = pullRequestProblem(pr);
    if (linkProblem) {
      setPrProblem(linkProblem);
      document.getElementById(PULL_REQUEST)?.focus();
      return;
    }
    setBusy(true);
    setError(null);
    setSent(null);
    try {
      const result = await submitReport(message.trim(), `web-${WEB_VERSION}`, pr.trim() || null);
      setSent({ repository: result.repository, simulated: result.notification === "simulated" });
      setMessage("");
      setPr("");
    } catch (failure) {
      setError(ApiError.from(failure));
    } finally {
      setBusy(false);
    }
  };
  return (
    <form className={styles.stack} noValidate onSubmit={event => { event.preventDefault(); void send(); }}>
      <Textarea id={MESSAGE} label="What happened?" placeholder="What you did, what you expected, what happened instead" value={message} rows={4} maxLength={20000}
        error={messageProblem ?? undefined} onChange={event => { setMessage(event.target.value); setMessageProblem(null); setSent(null); }} />
      <Input id={PULL_REQUEST} label="Pull request (optional)" placeholder="Link to a fix in teamofsilicons/silicon-dm"
        value={pr} inputMode="url" autoComplete="off" spellCheck={false} error={prProblem ?? undefined}
        onChange={event => { setPr(event.target.value); setPrProblem(null); }} onBlur={() => setPrProblem(pullRequestProblem(pr))} />
      <p className={styles.labelLine}>
        <span className={styles.note}>Sent with your words, the website&apos;s version and your id. Nothing else.</span>
        <InfoHint about="what a report carries"><span className={styles.whole}>web-{WEB_VERSION}</span> and <span className={styles.whole}>{account.id}</span>. {appConfig.name} records no telemetry.</InfoHint>
      </p>
      {error ? <div ref={errorBox}><ErrorAlert error={error} title="The report was not sent" /></div> : null}
      {sent ? (
        <Alert tone="success" title="Report sent" role="status">
          {sent.simulated
            ? "Thank you. The report was sent to this DM service, which keeps it without emailing anyone: it has no email set up for reports."
            : `Thank you. The report was sent; the people who build DM get it by email. DM's code is at ${sent.repository}.`}
        </Alert>
      ) : null}
      <div><Button type="submit" loading={busy}>Send report</Button></div>
    </form>
  );
}
