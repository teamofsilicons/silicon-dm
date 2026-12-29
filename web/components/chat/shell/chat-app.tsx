"use client";

/**
 * The signed-in chat, mounted once by the workspace layout and kept while you move between conversations and the
 * settings: who you are (ChatProvider), the keyboard (ShortcutsProvider), the details panel's place (DetailsProvider),
 * what runs in the background (ChatRuntime: sync, presence, outbox, receipts, title, notifications), the global
 * shortcuts and the palette's entries, the frame (sidebar | page | details), the chat's dialogs, and where toasts sit
 * (ToastPlace: never over the composer).
 */
import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { useEffect, useState, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { later } from "@/components/foundation/later";
import type { SessionAccount } from "@/lib/account";
import { useCommandPaletteOpen } from "@/lib/commands";
import { ContactProvider } from "@/lib/chat/contacts";
import { callsService } from "@/lib/client/api";
import { useHydrated } from "@/lib/chat/hydrated";
import { chatKeys } from "@/lib/chat/keys";
import type { ConversationSummary, Invitation, Me, Page } from "@/lib/chat/types";
import { ShortcutsProvider } from "@/lib/shortcuts/react";
import { loadsFrom, type DirectFiles } from "@/lib/upload/display";
import { ChatDialogs } from "../dialogs/chat-dialogs";
import { openDialog } from "../dialogs/store";
import { ConversationsPane } from "../sidebar/conversations-pane";
import { ChatProvider } from "./chat-context";
import { ChatRuntime } from "./chat-runtime";
import { DetailsHost, DetailsProvider } from "./details";
import { GlobalCommands } from "./global-commands";
import { ToastPlace } from "./toast-place";
import { useLayoutMode } from "./use-layout-mode";
import styles from "./shell.module.css";

const CommandMenu = later<{ open: boolean }>(() => import("@/components/foundation/shell/command-menu").then(code => code.CommandMenu), ({ open }) => open);

export interface ChatAppProps {
  account: SessionAccount;
  accountsUrl: string;
  /** The Briefcase files the browser loads directly (lib/upload/display.ts loadsFrom). */
  files: DirectFiles | null;
  /** Where the browser calls DM's service itself (lib/client/api.ts callsService). */
  service?: string;
  tingOrigin?: string;
  /** GET /api/v1/me as the server read it (null when the service could not answer). */
  initialMe: Me | null;
  /** The first page of your conversations as the server read it, so the list paints with the page. */
  initialConversations: Page<ConversationSummary> | null;
  /** Your invitations as the server read it, so their line is there when the list paints (nothing moves after). */
  initialInvitations?: { items: Invitation[] } | null;
  children: ReactNode;
}

/**
 * `/c?new=1` and `/c?new=group` open the dialogs, so they have addresses of their own; `/c?stickers=<a pack's id>`
 * (where a pack's link, /stickers/<id>, lands), `?stickers=store` and `?stickers=new` open the stickers.
 */
function DialogFromAddress() {
  const params = useSearchParams();
  const router = useRouter();
  const pathname = usePathname();
  const wanted = params.get("new");
  const stickers = params.get("stickers");
  useEffect(() => {
    if (!wanted && !stickers) return;
    if (stickers) openDialog("stickers", { stickers });
    else openDialog(wanted === "group" ? "new-group" : "new-conversation");
    const rest = new URLSearchParams(params);
    rest.delete("new");
    rest.delete("stickers");
    router.replace(`${pathname}${rest.size ? `?${rest}` : ""}`, { scroll: false });
  }, [wanted, stickers, params, pathname, router]);
  return null;
}

function routeOf(pathname: string): "inbox" | "thread" | "settings" {
  if (pathname.startsWith("/settings")) return "settings";
  return pathname === "/c" || pathname === "/c/" ? "inbox" : "thread";
}

function Palette() {
  return <CommandMenu open={useCommandPaletteOpen()} />;
}

function ChatFrame({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  // One list at a time: on a phone the sidebar is hidden (the inbox page is the list), so its list is not kept alive
  // under the thread. The server and the first render keep both, so the page paints right at every width.
  const hydrated = useHydrated();
  const narrow = useLayoutMode() === "narrow";
  return (
    <div className={styles.app} data-route={routeOf(pathname)}>
      <a className="skip-link" data-sq="surface" href="#main">Skip to content</a>
      <div className={styles.sidebar}>
        {hydrated && narrow ? null : <ConversationsPane />}
      </div>
      <main id="main" className={styles.main} tabIndex={-1}>
        {children}
      </main>
      <DetailsHost />
    </div>
  );
}

export function ChatApp({ account, accountsUrl, files, service, tingOrigin, initialMe, initialConversations, initialInvitations = null, children }: ChatAppProps) {
  const queryClient = useQueryClient();
  // Seed the caches once, before anything reads them, with what the server already fetched.
  useState(() => {
    loadsFrom(files);
    if (typeof window !== "undefined") callsService(service ?? null, account.uuid);
    else callsService(service ?? null);
    if (initialMe && !queryClient.getQueryData(chatKeys.me)) queryClient.setQueryData(chatKeys.me, initialMe);
    if (initialConversations && !queryClient.getQueryData(chatKeys.conversations())) queryClient.setQueryData(chatKeys.conversations(), { pages: [initialConversations], pageParams: [null] });
    if (initialInvitations && !queryClient.getQueryData(chatKeys.invitations())) queryClient.setQueryData(chatKeys.invitations(), initialInvitations);
    return true;
  });
  return (
    <ChatProvider tingOrigin={tingOrigin} account={account} accountsUrl={accountsUrl} initialMe={initialMe}>
      <ContactProvider owner={account.uuid}><ShortcutsProvider>
        <DetailsProvider>
          <ChatRuntime />
          <GlobalCommands />
          <ChatFrame>{children}</ChatFrame>
          <Palette />
          <ChatDialogs />
          <DialogFromAddress />
          <ToastPlace />
        </DetailsProvider>
      </ShortcutsProvider></ContactProvider>
    </ChatProvider>
  );
}
