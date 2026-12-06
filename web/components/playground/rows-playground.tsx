"use client";

/**
 * The row playground (/playground/rows, development only): the sidebar's conversation row four ways, each in a column
 * as wide as the sidebar, over the same made-up conversations (sidebar-data.ts). Click a row to pick it in every
 * column at once, so the picked, hovered and unread looks compare side by side.
 *
 *   now        The row as the website draws it today (sidebar.module.css), redrawn here for comparison: 66px tall, a
 *              42px photo, a 15px name, 1px between rows, a darker fill for the open row.
 *   list-row   Silicon UI's own SelectableList and ListRow, untouched: the name and a small photo on the first line,
 *              the time at its end, the last message under it (two lines at most). The kit's spacing, type and fills.
 *   compact    DM's shape (the photo beside two lines) on the compact tokens: a 36px photo, --label name, --small
 *              message, --caption time, 4px between rows, ListRow's picked and hover fills.
 *   dense      One line per conversation at the compact control height (36px): a 20px photo, the name, the message
 *              faded after it, the time. For long lists; the rail-like end of compact.
 */
import { useState, type MouseEvent } from "react";
import { Pin } from "lucide-react";
import { Avatar } from "@teamofsilicons/silicon-ui/avatar";
import { Badge } from "@teamofsilicons/silicon-ui/badge";
import { ListRow, ListRowText, SelectableList } from "@teamofsilicons/silicon-ui/list-row";
import { CONVERSATIONS, kindLabel } from "./sidebar-data";
import common from "../chat/common/common.module.css";
import sidebar from "../chat/sidebar/sidebar.module.css";
import styles from "./rows-playground.module.css";

const PIN = { size: 12, strokeWidth: 1.75, "aria-hidden": true } as const;

interface ColumnProps {
  picked: string;
  onPick: (id: string) => void;
}

function UnreadBadge({ count }: { count: number }) {
  return count ? <Badge size="sm" tone="blue" aria-label={`${count} unread`}>{count}</Badge> : null;
}

/** A row that is a link, as the sidebar's are: a plain click picks it here instead of leaving the page. */
const pick = (onPick: (id: string) => void, id: string) => (event: MouseEvent) => {
  event.preventDefault();
  onPick(id);
};

function NowColumn({ picked, onPick }: ColumnProps) {
  // The website's own row styles (sidebar.module.css, common.module.css), so this column is what the sidebar draws now.
  return (
    <ul className={sidebar.list} aria-label="Conversations, as now">
      {CONVERSATIONS.map(item => (
        <li key={item.id} className={sidebar.item}>
          <a href={`#${item.id}`} className={sidebar.row} data-sq="surface" data-row="" aria-current={item.id === picked ? "page" : undefined} onClick={pick(onPick, item.id)}>
            <Avatar name={item.name} size="md" status={item.online ? "online" : undefined} className={common.face} data-size="row" />
            <span className={sidebar.rowMain}>
              <span className={sidebar.rowTop}>
                <span className={sidebar.rowName}>{item.name}</span>
                <span className={sidebar.rowTime} data-unread={item.unread ? "" : undefined}>{item.when}</span>
              </span>
              <span className={sidebar.rowBottom}>
                <span className={sidebar.rowPreview} data-unread={item.unread ? "" : undefined}>{item.last}</span>
                {item.unread ? <span className={sidebar.badge} data-sq="surface">{item.unread}</span> : null}
              </span>
            </span>
          </a>
        </li>
      ))}
    </ul>
  );
}

function ListRowColumn({ picked, onPick }: ColumnProps) {
  return (
    <SelectableList label="Conversations, with ListRow" className={styles.kitList}>
      {CONVERSATIONS.map(item => (
        <ListRow
          key={item.id}
          selected={item.id === picked}
          unread={item.unread > 0}
          onSelect={() => onPick(item.id)}
          meta={(
            <>
              <Avatar name={item.name} size="xs" status={item.online ? "online" : undefined} />
              <ListRowText>{item.name}</ListRowText>
              {item.pinned ? <Pin {...PIN} className={styles.pin} /> : null}
            </>
          )}
          end={item.unread ? <span className={styles.kitEnd}>{item.when}<UnreadBadge count={item.unread} /></span> : item.when}
        >
          {item.last}
        </ListRow>
      ))}
    </SelectableList>
  );
}

function CompactColumn({ picked, onPick }: ColumnProps) {
  return (
    <ul className={styles.compactList} aria-label="Conversations, compact">
      {CONVERSATIONS.map(item => (
        <li key={item.id}>
          <a href={`#${item.id}`} className={styles.compactRow} aria-current={item.id === picked ? "page" : undefined} data-unread={item.unread ? "" : undefined} onClick={pick(onPick, item.id)}>
            <Avatar name={item.name} size="md" status={item.online ? "online" : undefined} />
            <span className={styles.compactMain}>
              <span className={styles.compactTop}>
                <span className={styles.compactName}>{item.name}</span>
                {item.pinned ? <Pin {...PIN} className={styles.pin} /> : null}
                <span className={styles.compactTime}>{item.when}</span>
              </span>
              <span className={styles.compactBottom}>
                <span className={styles.compactPreview}>{item.last}</span>
                <UnreadBadge count={item.unread} />
              </span>
            </span>
          </a>
        </li>
      ))}
    </ul>
  );
}

function DenseColumn({ picked, onPick }: ColumnProps) {
  return (
    <ul className={styles.denseList} aria-label="Conversations, dense">
      {CONVERSATIONS.map(item => (
        <li key={item.id}>
          <a href={`#${item.id}`} className={styles.denseRow} aria-current={item.id === picked ? "page" : undefined} data-unread={item.unread ? "" : undefined} onClick={pick(onPick, item.id)} title={`${item.name}, ${kindLabel(item.kind)}: ${item.last}`}>
            <Avatar name={item.name} size="xs" status={item.online ? "online" : undefined} />
            <span className={styles.denseText}>
              <span className={styles.denseName}>{item.name}</span>
              <span className={styles.densePreview}>{item.last}</span>
            </span>
            {item.unread ? <UnreadBadge count={item.unread} /> : <span className={styles.denseTime}>{item.when}</span>}
          </a>
        </li>
      ))}
    </ul>
  );
}

const COLUMNS: Array<{ id: string; title: string; note: string; Column: (props: ColumnProps) => React.JSX.Element }> = [
  { id: "now", title: "Now", note: "The website today: 66px rows, a 42px photo, a 15px name, 1px apart, a darker fill when open.", Column: NowColumn },
  { id: "list-row", title: "Silicon UI ListRow", note: "SelectableList and ListRow as they ship: a small photo and the name on the first line, two lines of message.", Column: ListRowColumn },
  { id: "compact", title: "Compact, photo beside", note: "Today's shape on the compact tokens: a 36px photo, --label name, --small message, --caption time, 4px apart.", Column: CompactColumn },
  { id: "dense", title: "Dense, one line", note: "One line at the compact control height (36px): a 20px photo, the name, the message faded after it.", Column: DenseColumn },
];

export function RowsPlayground() {
  const [picked, setPicked] = useState(CONVERSATIONS[1]!.id);
  return (
    <main className={styles.page}>
      <header className={styles.head}>
        <h1 className={styles.title}>Conversation rows</h1>
        <p className={styles.lede}>Four compact rows over the same conversations. Click a row to pick it in every column; hover to compare the fills. Switch Light and Dark from your system or the account menu.</p>
      </header>
      <div className={styles.columns}>
        {COLUMNS.map(({ id, title, note, Column }) => (
          <section key={id} className={styles.column} aria-labelledby={`rows-${id}`}>
            <div className={styles.columnHead}>
              <h2 className={styles.columnTitle} id={`rows-${id}`}>{title}</h2>
              <p className={styles.columnNote}>{note}</p>
            </div>
            <div className={styles.sidebar}>
              <Column picked={picked} onPick={setPicked} />
            </div>
          </section>
        ))}
      </div>
    </main>
  );
}
