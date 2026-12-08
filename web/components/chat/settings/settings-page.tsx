"use client";

/**
 * Settings (G S): Voice & listening, the Conversation list, Sending, Direct messages, Keyboard, Notifications, Account and Report a problem, one at a time.
 * On wide screens Silicon UI's nav list beside it picks the section; narrower, a line of the sections' names under the
 * title does (no sideways scrolling). Every section has an address (`/settings#keyboard`), so the palette, the
 * keyboard (G V) and links open one. An address that names no section (`#reach`, which DM 0.17.0 and older linked
 * to) opens the first.
 */
import { useEffect, useMemo, useRef, useSyncExternalStore, type MouseEvent, type ReactNode } from "react";
import { ArrowLeft, Bell, Bug, CircleUserRound, Keyboard, Rows3, Send, Volume2 } from "lucide-react";
import { Badge } from "@teamofsilicons/silicon-ui/badge";
import { NavItem, NavList } from "@teamofsilicons/silicon-ui/nav-list";
import { ButtonLink } from "@/components/foundation/button-link";
import { inboxHref } from "@/lib/chat/address";
import { useTitle } from "@/lib/chat/title";
import { VoiceSettings } from "../voice/settings-parts";
import { useChat } from "../shell/chat-context";
import { DirectSettings } from "../contacts/requests";
import { KeyboardSection } from "./keyboard-section";
import { AccountSection, ConversationListSection, NotificationsSection, ReportSection, SendingSection } from "./sections";
import styles from "./settings.module.css";

interface SectionSpec {
  id: string;
  title: string;
  /** The nav's shorter name, when the title is long. */
  short?: string;
  /** One line, only where the title alone does not say what the section is for. */
  description?: string;
  /** Where its choices are kept: this browser, or the account (so every browser and the CLI share them). */
  scope?: "browser" | "account";
  icon: ReactNode;
  body: ReactNode;
}

const SCOPE_TIPS = {
  browser: "Kept in this browser only: other browsers and devices keep their own.",
  account: "Kept with your account: the same in every browser, and for the CLI.",
} as const;

const SCROLL = "settings-scroll";

function subscribeHash(onChange: () => void) {
  window.addEventListener("hashchange", onChange);
  return () => window.removeEventListener("hashchange", onChange);
}

/**
 * The section on screen: the one the address names (`/settings#keyboard`), else the first. Following the address
 * keeps every old link, the palette and G V working, and Back returns to the section before.
 */
function useCurrentSection(ids: string[]): string {
  const asked = useSyncExternalStore(subscribeHash, () => decodeURIComponent(window.location.hash.slice(1)), () => "");
  // Listening was a section of its own before 0.18: its links open Voice & listening.
  const hash = asked === "listening" ? "voice" : asked;
  return ids.includes(hash) ? hash : ids[0] ?? "";
}

export function SettingsPage() {
  const { view } = useChat();
  useTitle("Settings · DM");
  const icon = (Icon: typeof Bell) => <Icon size={16} strokeWidth={1.75} />;
  const sections: SectionSpec[] = [
    { id: "voice", title: "Voice & listening", short: "Voice", icon: icon(Volume2), body: <VoiceSettings /> },
    { id: "list", title: "Conversation list", short: "List", scope: "browser", icon: icon(Rows3), body: <ConversationListSection /> },
    { id: "sending", title: "Sending", scope: "browser", icon: icon(Send), body: <SendingSection /> },
    { id: "direct-messages", title: "Direct messages", scope: "account", icon: icon(Send), body: <DirectSettings /> },
    { id: "keyboard", title: "Keyboard", scope: "browser", icon: icon(Keyboard), body: <KeyboardSection /> },
    { id: "notifications", title: "Notifications", scope: "browser", icon: icon(Bell), body: <NotificationsSection /> },
    { id: "account", title: "Account", icon: icon(CircleUserRound), body: <AccountSection /> },
    { id: "report", title: "Report a problem", short: "Report", description: "Tell the DM team what went wrong.", icon: icon(Bug), body: <ReportSection /> },
  ];
  const key = sections.map(section => section.id).join(" ");
  // The ids change only with the list of sections (the key), not with each render.
  const ids = useMemo(() => key.split(" "), [key]);
  const current = useCurrentSection(ids);
  const shown = sections.find(section => section.id === current) ?? sections[0];

  // A section's link opens it in place: the column starts at its top, and the keyboard moves to its title (so Tab
  // continues there). The address changes with it, so the section can be linked to and Back goes to the one before.
  const onSectionLink = (id: string) => (event: MouseEvent<HTMLElement>) => {
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    focusTitle.current = id;
    if (id !== current) window.location.hash = id;
    else document.getElementById(`${id}-title`)?.focus({ preventScroll: true });
    // The page scrolls on a phone; on a wide screen only the section's column does.
    document.getElementById(SCROLL)?.scrollTo({ top: 0 });
    sectionsRef.current?.scrollTo({ top: 0 });
  };
  const sectionsRef = useRef<HTMLDivElement>(null);
  // Once the section asked for is drawn, its title takes the keyboard.
  const focusTitle = useRef<string | null>(null);
  useEffect(() => {
    if (focusTitle.current !== current) return;
    focusTitle.current = null;
    document.getElementById(`${current}-title`)?.focus({ preventScroll: true });
  }, [current]);

  return (
    <div className={styles.page} id={SCROLL}>
      <div className={styles.layout}>
        <header className={styles.header}>
          <ButtonLink href={inboxHref(view)} variant="ghost" size="sm" className={styles.back}><ArrowLeft size={16} strokeWidth={1.75} aria-hidden="true" /> Conversations</ButtonLink>
          <h1 className={styles.title}>Settings</h1>
          <nav className={styles.jumps} aria-label="Settings sections">
            <ul role="list">
              {sections.map(section => (
                <li key={section.id}>
                  <ButtonLink href={`#${section.id}`} variant={current === section.id ? "soft" : "ghost"} size="sm" aria-current={current === section.id ? "page" : undefined} onClick={onSectionLink(section.id)}>{section.short ?? section.title}</ButtonLink>
                </li>
              ))}
            </ul>
          </nav>
        </header>
        <div className={styles.toc} onClickCapture={event => {
          const link = (event.target as HTMLElement).closest<HTMLAnchorElement>("a[href^='#']");
          if (link) onSectionLink(link.getAttribute("href")!.slice(1))(event);
        }}>
          <NavList label="Settings sections">
            {sections.map(section => <NavItem key={section.id} href={`#${section.id}`} icon={section.icon} active={current === section.id}>{section.title}</NavItem>)}
          </NavList>
        </div>
        <div className={styles.sections} ref={sectionsRef}>
          {shown ? (
            <section key={shown.id} id={shown.id} className={styles.section} aria-labelledby={`${shown.id}-title`}>
              <div className={styles.sectionHead}>
                <div className={styles.sectionTitleLine}>
                  <h2 id={`${shown.id}-title`} className={styles.sectionTitle} tabIndex={-1}>{shown.title}</h2>
                  {/* A tag, not a sentence: where the choices are kept is the one thing nobody can guess. */}
                  {shown.scope ? <Badge size="sm" tone="neutral" title={SCOPE_TIPS[shown.scope]}>{shown.scope === "browser" ? "This browser" : "Your account"}</Badge> : null}
                </div>
                {shown.description ? <p className={styles.sectionDescription}>{shown.description}</p> : null}
              </div>
              {shown.body}
            </section>
          ) : null}
        </div>
      </div>
    </div>
  );
}
