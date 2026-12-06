"use client";

/**
 * The sidebar playground (/playground/sidebar, development only): DM on Silicon UI's AppShell, three ways, so the
 * sidebar can be chosen by using it rather than from a sketch. Made-up conversations (sidebar-data.ts); nothing here
 * talks to the DM service.
 *
 *   places  The sidebar holds DM's places (Messages, Contacts, Requests, Settings) and the account; the conversation list
 *           is its own column in the page, a SelectableList of ListRows, as in a mail inbox.
 *   inbox   The sidebar is the conversation list: Pinned, Groups, People and Silicons as NavList sections, a photo per
 *           row (the rail shows photos). The places move to the account menu.
 *   mixed   The places at the top of the sidebar, recent conversations under them; the full list is the Messages page.
 *   calm    After the "Silicon DM v5" reference: the sidebar is the inbox itself, two-line rows (ListRow) under a search
 *           field with an ink compose button and All / Unread / Needs you. No rail: two-line rows don't fold to icons.
 *
 * Every layout shares the calm thread and details (calm-thread.tsx), so only the sidebar differs between them. The
 * playground's own switches float in a popover at the corner, away from the design.
 *
 * AppShell's own controls work in each: ⌘B (or the handle) folds the sidebar into a rail, ⌘K opens the palette, and
 * under 900px the sidebar is the menu sheet.
 */
import { useMemo, useState, type ReactNode } from "react";
import {
  ArrowLeft, CircleUserRound, Inbox, MessageCircle, PanelRight, Pin, Plus, Search, Settings2, SlidersHorizontal, SquarePen, Users,
} from "lucide-react";
import { AccountMenu, AccountMenuItem, AccountMenuSeparator } from "@teamofsilicons/silicon-ui/account-menu";
import { AppShell, useAppShell, type AppShellPlace } from "@teamofsilicons/silicon-ui/app-shell";
import { Avatar } from "@teamofsilicons/silicon-ui/avatar";
import { Badge } from "@teamofsilicons/silicon-ui/badge";
import { Button } from "@teamofsilicons/silicon-ui/button";
import type { CommandItem } from "@teamofsilicons/silicon-ui/command-palette";
import { ListRow, ListRowText, SelectableList } from "@teamofsilicons/silicon-ui/list-row";
import { NavItem, NavList, NavSection } from "@teamofsilicons/silicon-ui/nav-list";
import { Popover, PopoverContent, PopoverTrigger } from "@teamofsilicons/silicon-ui/popover";
import SegmentedControl from "@teamofsilicons/silicon-ui/segmented-control";
import { Tooltip } from "@teamofsilicons/silicon-ui/tooltip";
import { AppMark, Wordmark } from "@/components/foundation/brand/app-mark";
import { CalmComposer, CalmDetails, CalmThread } from "./calm-thread";
import { CONVERSATIONS, kindLabel, ME, type SampleConversation } from "./sidebar-data";
import styles from "./sidebar-playground.module.css";

type Layout = "calm" | "places" | "inbox" | "mixed";
type Filter = "all" | "unread" | "needs";

const LAYOUTS: Array<{ value: Layout; label: string }> = [
  { value: "calm", label: "Inbox (v5)" },
  { value: "places", label: "Places + list" },
  { value: "inbox", label: "Inbox sidebar" },
  { value: "mixed", label: "Places + recent" },
];

const ICON = { size: 16, strokeWidth: 1.75, "aria-hidden": true } as const;
const BAR_ICON = { size: 18, strokeWidth: 1.75, "aria-hidden": true } as const;
const unreadTotal = CONVERSATIONS.reduce((sum, item) => sum + item.unread, 0);

function UnreadBadge({ count }: { count: number }) {
  return count ? <Badge size="sm" tone="blue" aria-label={`${count} unread`}>{count}</Badge> : null;
}

/** Under the name: what the account is, and whether it is around (a group: who is in it). */
function subtitle(item: SampleConversation) {
  if (item.kind === "group") return `${item.address} · ${(item.members ?? []).join(", ")}`;
  const parts = [item.address, kindLabel(item.kind)];
  if (item.online) parts.push("online");
  return parts.join(" · ");
}

/** The calm sidebar's search: the shell's palette behind a quiet field, and the one ink button, a new conversation. */
function SearchRow() {
  const { openCommands } = useAppShell();
  return (
    <div className={styles.searchRow}>
      <Tooltip content="Search conversations and actions (⌘K)">
        <Button variant="secondary" size="sm" className={styles.find} onClick={openCommands}><Search {...ICON} />Search</Button>
      </Tooltip>
      <Tooltip content="New conversation">
        <Button size="sm" aria-label="New conversation" className={styles.compose}><SquarePen {...ICON} /></Button>
      </Tooltip>
    </div>
  );
}

const needsYou = (item: SampleConversation) => item.kind === "silicon" && item.unread > 0;

export function SidebarPlayground() {
  const [layout, setLayout] = useState<Layout>("calm");
  const [filter, setFilter] = useState<Filter>("all");
  const [openId, setOpenId] = useState<string>("scout");
  // Phones (the list is the page): whether a conversation is open over it.
  const [phoneThread, setPhoneThread] = useState(false);
  const [details, setDetails] = useState(true);
  const [theme, setTheme] = useState<"light" | "dark">("light");
  const open = CONVERSATIONS.find(item => item.id === openId) ?? CONVERSATIONS[0]!;

  const choose = (id: string) => {
    setOpenId(id);
    setPhoneThread(true);
  };
  const changeTheme = (next: string) => {
    const value = next === "dark" ? "dark" : "light";
    setTheme(value);
    document.documentElement.dataset.theme = value;
  };

  const commands: CommandItem[] = useMemo(() => [
    { id: "new", label: "New conversation", group: "Actions", icon: <Plus {...ICON} />, shortcut: "N" },
    ...CONVERSATIONS.map(item => ({ id: `open:${item.id}`, label: item.name, description: kindLabel(item.kind), group: "Conversations", keywords: [item.kind] })),
  ], []);

  const brand = <a href="/playground/sidebar" className={styles.brand} aria-label="DM, playground home"><Wordmark /></a>;
  const brandMark = <a href="/playground/sidebar" className={styles.brand} aria-label="DM, playground home"><AppMark /></a>;

  const account = (place: AppShellPlace) => (
    <AccountMenu name={ME.name} detail="c:ada · Carbon" presentation={place === "menu" ? "list" : "menu"}>
      {layout === "inbox" ? (
        <>
          <AccountMenuItem href="#contacts" icon={<CircleUserRound {...ICON} />}>Contacts</AccountMenuItem>
          <AccountMenuItem href="#requests" icon={<Inbox {...ICON} />} trailing={<Badge size="sm">2</Badge>}>Requests</AccountMenuItem>
          <AccountMenuItem href="#settings" icon={<Settings2 {...ICON} />}>Settings</AccountMenuItem>
          <AccountMenuSeparator />
        </>
      ) : null}
      <AccountMenuItem href="#viewing-as" icon={<Users {...ICON} />} description="Scout, Atlas, Nova">View as a Silicon</AccountMenuItem>
      <AccountMenuItem href="#sign-out">Sign out</AccountMenuItem>
    </AccountMenu>
  );

  const places = (current: string) => (
    <>
      <NavItem href="#messages" icon={<MessageCircle {...ICON} />} active={current === "messages"} trailing={<UnreadBadge count={unreadTotal} />}>Messages</NavItem>
      <NavItem href="#contacts" icon={<CircleUserRound {...ICON} />}>Contacts</NavItem>
      <NavItem href="#requests" icon={<Inbox {...ICON} />} trailing={<Badge size="sm">2</Badge>}>Requests</NavItem>
      <NavItem href="#settings" icon={<Settings2 {...ICON} />}>Settings</NavItem>
    </>
  );

  const conversationItem = (item: SampleConversation) => (
    <NavItem
      key={item.id}
      onSelect={() => choose(item.id)}
      active={item.id === openId}
      icon={<Avatar name={item.name} size="xs" />}
      trailing={item.unread ? <UnreadBadge count={item.unread} /> : <span className={styles.when}>{item.when}</span>}
    >
      {item.name}
    </NavItem>
  );

  const newConversation = <NavItem onSelect={() => undefined} icon={<SquarePen {...ICON} />}>New conversation</NavItem>;

  const shown = filter === "unread" ? CONVERSATIONS.filter(item => item.unread > 0) : filter === "needs" ? CONVERSATIONS.filter(needsYou) : CONVERSATIONS;
  const rowsOf = (items: SampleConversation[]) => items.map(item => (
    <ListRow
      key={item.id}
      selected={item.id === openId}
      unread={item.unread > 0}
      onSelect={() => choose(item.id)}
      meta={
        <>
          <Avatar name={item.name} size="xs" />
          <ListRowText>{item.name}</ListRowText>
          {item.pinned ? <Pin size={12} strokeWidth={1.75} aria-label="Pinned" className={styles.pin} /> : null}
          {item.unread ? <UnreadBadge count={item.unread} /> : null}
        </>
      }
      end={item.when}
    >
      {item.last}
    </ListRow>
  ));
  const filters = (
    <SegmentedControl
      label="Show"
      size="xs"
      className={styles.filter}
      options={[
        { value: "all", label: "All" },
        { value: "unread", label: "Unread" },
        { value: "needs", label: `Needs you · ${CONVERSATIONS.filter(needsYou).length}` },
      ]}
      value={filter}
      onValueChange={value => setFilter(value as Filter)}
    />
  );

  let nav: ReactNode;
  if (layout === "calm") {
    nav = (
      <div className={styles.inbox}>
        {filters}
        <SelectableList label="Conversations" className={styles.inboxRows}>{rowsOf(shown)}</SelectableList>
      </div>
    );
  } else if (layout === "places") {
    nav = <NavList label="DM">{newConversation}{places("messages")}</NavList>;
  } else if (layout === "inbox") {
    const section = (label: string, rows: SampleConversation[]) => (rows.length ? <NavSection label={label} collapsible>{rows.map(conversationItem)}</NavSection> : null);
    const rest = CONVERSATIONS.filter(item => !item.pinned);
    nav = (
      <NavList label="Conversations">
        {newConversation}
        {section("Pinned", CONVERSATIONS.filter(item => item.pinned))}
        {section("Groups", rest.filter(item => item.kind === "group"))}
        {section("People", rest.filter(item => item.kind === "carbon"))}
        {section("Silicons", rest.filter(item => item.kind === "silicon"))}
      </NavList>
    );
  } else {
    nav = (
      <NavList label="DM">
        {newConversation}
        {places("")}
        <NavSection label="Recent">{CONVERSATIONS.slice(0, 7).map(conversationItem)}</NavSection>
      </NavList>
    );
  }

  const iconButton = (label: string, icon: ReactNode, onClick?: () => void, pressed?: boolean) => (
    <Tooltip content={label}>
      <Button variant="ghost" size="sm" aria-label={label} aria-pressed={pressed} onClick={onClick} className={styles.iconButton}>{icon}</Button>
    </Tooltip>
  );

  const thread = (
    <section className={styles.thread} aria-label={open.name}>
      <header className={styles.header}>
        {layout === "places" ? (
          <span className={styles.back}>{iconButton("Back to Messages", <ArrowLeft {...BAR_ICON} />, () => setPhoneThread(false))}</span>
        ) : null}
        <Avatar name={open.name} size="md" status={open.online ? "online" : undefined} />
        <div className={styles.headerText}>
          <h2 className={styles.headerName}>{open.name}</h2>
          <p className={styles.headerDetail}>{subtitle(open)}</p>
        </div>
        <div className={styles.headerActions}>
          {iconButton("Search in this conversation", <Search {...BAR_ICON} />)}
          <span className={styles.detailsToggle}>{iconButton(details ? "Hide details" : "Show details", <PanelRight {...BAR_ICON} />, () => setDetails(value => !value), details)}</span>
        </div>
      </header>
      <div className={styles.scroll}><CalmThread key={open.id} open={open} /></div>
      <CalmComposer name={open.name} />
    </section>
  );

  const list = (
    <section className={styles.list} aria-label="Messages">
      <div className={styles.listHead}>
        <h1 className={styles.listTitle}>Messages</h1>
        {iconButton("New conversation", <SquarePen {...BAR_ICON} />)}
      </div>
      {filters}
      <SelectableList label="Conversations" className={styles.rows}>{rowsOf(shown)}</SelectableList>
    </section>
  );

  const panel = details ? (
    <aside className={styles.details} aria-label="Details"><CalmDetails open={open} /></aside>
  ) : null;

  return (
    <AppShell
      brand={brand}
      brandMark={brandMark}
      nav={nav}
      account={account}
      rail={layout !== "calm"}
      search={layout === "calm" ? <SearchRow /> : undefined}
      // The calm inbox needs room for a name and a two-line preview: the reference's 272 to 336 px.
      steps={layout === "calm" ? [272, 304, 336] : undefined}
      storageKey={layout === "calm" ? "dm-playground-calm" : "dm-playground-sidebar"}
      commands={commands}
      commandsLabel="Search DM"
      commandsPlaceholder="Search conversations and actions"
      sidebarLabel="DM"
      menuLabel="Menu"
    >
      <div className={styles.page} data-layout={layout} data-phone-thread={phoneThread || undefined} data-details={details || undefined}>
        {layout === "places" ? list : null}
        {thread}
        {panel}
      </div>
      <Popover>
        <PopoverTrigger asChild>
          <Button variant="secondary" size="sm" className={styles.dockTrigger}><SlidersHorizontal {...ICON} />Playground</Button>
        </PopoverTrigger>
        <PopoverContent side="top" align="end" className={styles.dock}>
          <p className={styles.dockTitle}>Sidebar</p>
          <SegmentedControl label="Sidebar layout" options={LAYOUTS} value={layout} onValueChange={value => setLayout(value as Layout)} size="xs" />
          <p className={styles.dockTitle}>Appearance</p>
          <SegmentedControl label="Appearance" options={[{ value: "light", label: "Light" }, { value: "dark", label: "Dark" }]} value={theme} onValueChange={changeTheme} size="xs" />
        </PopoverContent>
      </Popover>
    </AppShell>
  );
}
