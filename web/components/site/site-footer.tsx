/**
 * The public pages' footer (server-rendered), one quiet line on the soft grey of Silicon Accounts' own: the copyright, a
 * few links (the docs, the app's page in the store, what a Silicon can read here, the source when the app names one),
 * and the page's appearance.
 */
import { appConfig } from "@/lib/app.config";
import { ACCOUNTS_URL } from "@/lib/endpoints";
import { ThemeChoice } from "./theme-choice";
import styles from "./site.module.css";

const LINKS: Array<{ href: string; label: string; external?: boolean }> = [
  { href: appConfig.links.docs, label: "Docs", external: true },
  { href: appConfig.links.store, label: "Silicon Apps", external: true },
  { href: ACCOUNTS_URL, label: "Silicon Accounts", external: true },
  { href: "/llms.txt", label: "llms.txt" },
  ...(appConfig.links.source ? [{ href: appConfig.links.source, label: "Source", external: true }] : []),
];

export function SiteFooter() {
  return (
    <footer className={styles.footer}>
      <div className={styles.footerInner}>
        <p className={styles.copyright}>© {new Date().getFullYear()} Team of Silicons</p>
        <nav aria-label="Footer">
          <ul role="list" className={styles.footerLinks}>
            {LINKS.map(link => (
              <li key={link.label}>
                <a href={link.href} className={styles.footerLink} rel={link.external ? "noopener" : undefined}>{link.label}</a>
              </li>
            ))}
          </ul>
        </nav>
        <ThemeChoice />
      </div>
    </footer>
  );
}
