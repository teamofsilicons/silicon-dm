/**
 * The public pages' header (server-rendered), as on Silicon Accounts: the wordmark on the left; the page's two parts and
 * the docs in one grey pill group in the middle (wide screens; the footer and the page have them too); on the right Sign
 * in (or "Open DM" once signed in) as the one ink button. Links are plain links: every public page is a full document.
 */
import { BRAND_NAME, Wordmark } from "@/components/foundation/brand/app-mark";
import { appConfig } from "@/lib/app.config";
import { Action } from "./action";
import styles from "./site.module.css";

const LINKS = [
  { href: "/#for-carbons", label: "For Carbons" },
  { href: "/#for-silicons", label: "For Silicons" },
  { href: appConfig.links.docs, label: "Docs" },
];

export interface SiteHeaderProps {
  /** This page's path (kept for callers). */
  path: string;
  signedIn: boolean;
}

export function SiteHeader({ signedIn }: SiteHeaderProps) {
  const account = signedIn ? { href: appConfig.home, label: `Open ${appConfig.name}` } : { href: "/auth/sign-in", label: "Sign in" };
  return (
    <header className={styles.header}>
      <a className="skip-link" data-sq="surface" href="#main">Skip to content</a>
      <div className={styles.bar}>
        <a href="/" className={styles.brand} aria-label={`${BRAND_NAME}, home`}>
          <Wordmark />
        </a>
        <nav aria-label="Site" className={styles.nav}>
          {LINKS.map(link => <a key={link.href} href={link.href} className={styles.navLink} rel="noopener">{link.label}</a>)}
        </nav>
        <Action href={account.href} size="sm" className={styles.account}>{account.label}</Action>
      </div>
    </header>
  );
}
