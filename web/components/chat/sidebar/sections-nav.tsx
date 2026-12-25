"use client";

/** Chats, Contacts and Requests: over the conversation list, and on a phone over the Contacts and Requests pages too. */
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useBook, useRequests } from "@/lib/chat/contacts";
import styles from "./sidebar.module.css";

export function SectionsNav() {
  const router = useRouter();
  // Fetched when someone reaches for a section, not on every page.
  const section = (href: string) => ({ href, prefetch: false, onPointerEnter: () => router.prefetch(href), onFocus: () => router.prefetch(href), "aria-current": current(href) });
  const pathname = usePathname();
  const waiting = useRequests(useBook().owner).data?.items.length ?? 0;
  const current = (href: string) => (pathname === href ? "page" as const : pathname.startsWith(`${href}/`) ? "true" as const : undefined);
  return (
    <nav aria-label="Inbox sections" className={styles.sections}>
      <Link {...section("/c")}>Chats</Link>
      <Link {...section("/contacts")}>Contacts</Link>
      <Link {...section("/requests")}>
        Requests{waiting ? <span className={styles.sectionCount}>{waiting}<span className="sr-only"> waiting</span></span> : null}
      </Link>
    </nav>
  );
}
