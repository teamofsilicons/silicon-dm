"use client";

/**
 * Moving from one conversation to another without asking the server. A conversation's page is drawn entirely in the
 * browser (components/chat/shell/conversation-route.tsx reads its address from the URL), so a router navigation only
 * added a round trip before anything changed: to the website's server, and from there (when Next decided to render
 * the workspace layout again) three more to the DM service. Far from the service that was half a second to a second
 * on every switch. From a conversation's page to another conversation in the same view, the address changes in place
 * (`history.pushState`, which Next's router follows: usePathname, Back and Forward), and the thread draws at once from
 * what the browser already has.
 *
 * Anything else (from the inbox, settings or contacts, or into or out of a custodian's view) is an ordinary
 * navigation, because a different page has to be drawn.
 */
import { useRouter } from "next/navigation";
import { useCallback } from "react";
import { addressFromPath } from "./address";

/** Switches to `href` in place when both it and the page now open are conversations in the same view; says whether it did. */
export function switchInPlace(href: string): boolean {
  if (typeof window === "undefined") return false;
  const here = new URL(window.location.href);
  const target = new URL(href, here);
  if (target.origin !== here.origin || !addressFromPath(here.pathname) || !addressFromPath(target.pathname)) return false;
  // `?for=si:x` is the custodian's view: its own list, its own rules, so a change of view is a page of its own.
  if (here.searchParams.get("for") !== target.searchParams.get("for")) return false;
  const next = `${target.pathname}${target.search}${target.hash}`;
  if (next === `${here.pathname}${here.search}${here.hash}`) return true;
  window.history.pushState(null, "", next);
  return true;
}

/**
 * Moves to another part of the page now open (`/settings` to `/settings#keyboard`): through the address's hash, so the
 * page hears it (`hashchange`), which a router push to the same page does not make. Says whether it did.
 */
export function moveWithinPage(href: string): boolean {
  if (typeof window === "undefined") return false;
  const here = new URL(window.location.href);
  const target = new URL(href, here);
  if (target.origin !== here.origin || target.pathname !== here.pathname || target.search !== here.search) return false;
  if (target.hash !== here.hash) window.location.hash = target.hash;
  return true;
}

/** Opens a conversation's address: in place from another conversation, otherwise through the router. */
export function useGoToConversation(): (href: string) => void {
  const router = useRouter();
  return useCallback((href: string) => {
    if (!switchInPlace(href) && !moveWithinPage(href)) router.push(href);
  }, [router]);
}
