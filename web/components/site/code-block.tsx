/**
 * A code block on the public pages, as on the store and the developer site (silicon-apps/store/components/site and
 * developer/components/docs/code-block.tsx): a panel, a header with its title and Silicon UI's copy button, the source in
 * the monospace face, highlighted on the server (lib/highlight.ts) so the page ships plain spans. The copy button is
 * the one client island in the block; the command is plain, selectable text without it.
 */
import { CopyButton } from "@teamofsilicons/silicon-ui/copy-button";
import { highlight, languageLabel } from "@/lib/highlight";
import styles from "./code-block.module.css";

export function CodeBlock({ code, lang = "sh", title }: { code: string; lang?: string; title?: string }) {
  const tokens = highlight(code, lang);
  const label = languageLabel(lang);
  return (
    <figure className={styles.block} data-sq="clip" data-docs-code="">
      <figcaption className={styles.header}>
        <span className={styles.label}>
          {title ? <span className={styles.title}>{title}</span> : null}
          <span className={title ? styles.language : styles.languageOnly}>{label}</span>
        </span>
        <CopyButton value={code} label={title ? `Copy ${title}` : `Copy ${label} code`} iconOnly variant="plain" className={styles.copy} />
      </figcaption>
      <pre className={styles.pre} tabIndex={0} aria-label={title ?? `${label} code`} data-lang={lang || undefined}>
        <code>
          {tokens.map((token, index) => (token.k ? <span key={index} className={styles[token.k]}>{token.v}</span> : token.v))}
        </code>
      </pre>
    </figure>
  );
}
