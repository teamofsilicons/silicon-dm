#!/usr/bin/env python3
"""Fill in missing media dimensions and durations for messages sent before senders declared them.

Dependencies: scripts/media_dimensions_backfill.requirements.txt, and ffprobe (FFmpeg) on PATH.

    DATABASE_URL=postgres://... scripts/media_dimensions_backfill.py            # dry run
    DATABASE_URL=postgres://... scripts/media_dimensions_backfill.py --apply    # write

It probes every attachment, voice note and GIF that is missing a width, height or duration,
then fills in only the empty values. Migration 0056's guards refuse every other change to
sealed content. The dry run does the same writes inside transactions it rolls back, so it
exercises those guards too. Apps can keep running: each batch is a short transaction.

Links are user-supplied and this runs where the database is, inside the VPC, so the script
fetches each file itself: HTTPS only, connected to an address it has checked is public (no
second DNS lookup), and only the first and last 8 MiB (range requests), which
hold the headers and indexes ffprobe needs. Redirects are followed (at most three), each hop
checked and pinned the same way. ffprobe then reads that local copy only.
It prints counts and message ids only, never URLs.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import http.client
import ipaddress
import json
import os
import re
import socket
import ssl
import subprocess
import sys
import tempfile
from urllib.parse import urljoin, urlsplit

MAX_DURATION_MS = 48 * 60 * 60 * 1000
MAX_PIXELS = 2**31 - 1
BATCH = 200
CHUNK = 8 << 20
TIMEOUT = 20


def public_address(url):
    """The (host, port, address) to fetch a credential-free HTTPS URL from, provided every
    address its host resolves to is public; else None."""
    try:
        parts = urlsplit(url)
        if parts.scheme != "https" or not parts.hostname or parts.username or parts.password:
            return None
        port = parts.port or 443
        addresses = [info[4][0] for info in socket.getaddrinfo(parts.hostname, port, type=socket.SOCK_STREAM)]
    except (ValueError, OSError):
        return None
    if not addresses or not all(ipaddress.ip_address(a.split("%")[0]).is_global for a in addresses):
        return None
    return parts.hostname, port, addresses[0]


def public_https(url):
    return public_address(url) is not None


class PinnedHTTPSConnection(http.client.HTTPSConnection):
    """HTTPS to `host`, connected to the already-checked `address`; the certificate must
    still be valid for `host`."""

    def __init__(self, host, port, address):
        super().__init__(host, port, timeout=TIMEOUT, context=ssl.create_default_context())
        self.address = address

    def connect(self):
        sock = socket.create_connection((self.address, self.port), self.timeout)
        self.sock = self._context.wrap_socket(sock, server_hostname=self.host)


def get_range(url, first, last, hops=3):
    """(status, total size or None, body, final URL) for bytes first..last of `url`. Each
    redirect hop is checked and pinned like the first, at most `hops` of them."""
    for _ in range(hops + 1):
        pinned = public_address(url)
        if not pinned:
            return None, None, b"", url
        host, port, address = pinned
        parts = urlsplit(url)
        path = (parts.path or "/") + (f"?{parts.query}" if parts.query else "")
        connection = PinnedHTTPSConnection(host, port, address)
        try:
            connection.request("GET", path, headers={"Range": f"bytes={first}-{last}",
                                                     "User-Agent": "silicon-dm-media-backfill"})
            response = connection.getresponse()
            location = response.getheader("Location")
            if response.status in (301, 302, 303, 307, 308) and location:
                url = urljoin(url, location)
                continue
            body = response.read(last - first + 1) if response.status in (200, 206) else b""
            match = re.fullmatch(r"bytes \d+-\d+/(\d+)", response.getheader("Content-Range") or "")
            return response.status, int(match.group(1)) if match else None, body, url
        finally:
            connection.close()
    return None, None, b"", url


def download(url, path):
    """Writes the start (and, for a larger file, the end) of `url` into `path` at their real
    offsets, leaving the middle sparse. False when it cannot be fetched safely."""
    status, total, head, url = get_range(url, 0, CHUNK - 1)
    if status not in (200, 206) or not head:
        return False
    with open(path, "wb") as file:
        file.write(head)
        if status == 206 and total and total > len(head):
            tail_start = max(len(head), total - CHUNK)
            tail_status, _, tail, _ = get_range(url, tail_start, total - 1)
            if tail_status == 206:
                file.seek(tail_start)
                file.write(tail)
            file.truncate(total)
    return True


def ffprobe(path):
    """ffprobe's JSON report for a local file, or None when it cannot be read."""
    command = [
        "ffprobe", "-v", "error", "-protocol_whitelist", "file", "-of", "json",
        "-show_entries",
        "format=format_name,duration:stream=codec_type,width,height:"
        "stream_disposition=attached_pic:stream_side_data=rotation:stream_tags=rotate",
        path,
    ]
    try:
        result = subprocess.run(command, capture_output=True, timeout=60, check=False)
    except subprocess.TimeoutExpired:
        return None
    if result.returncode != 0:
        return None
    try:
        return json.loads(result.stdout)
    except ValueError:
        return None


def measure(url):
    """Layout metadata for `url`, or {} when it cannot be fetched or read."""
    with tempfile.TemporaryDirectory() as directory:
        path = os.path.join(directory, "media")
        try:
            if not download(url, path):
                return {}
        except (OSError, http.client.HTTPException, ssl.SSLError):
            return {}
        return classify(ffprobe(path))


def classify(report):
    """The layout metadata in an ffprobe report: pixel size for pictures and video, and a
    duration for video and audio. Stills (including GIF and WebP) get no duration."""
    if not report:
        return {}
    streams = report.get("streams") or []
    fmt = report.get("format") or {}
    format_name = fmt.get("format_name") or ""
    video = next((s for s in streams if s.get("codec_type") == "video"
                  and not (s.get("disposition") or {}).get("attached_pic")
                  and s.get("width") and s.get("height")), None)
    audio = any(s.get("codec_type") == "audio" for s in streams)
    still = format_name in ("image2", "gif") or format_name.endswith("_pipe")
    found = {}
    if video:
        width, height = int(video["width"]), int(video["height"])
        rotation = (video.get("tags") or {}).get("rotate")
        for side in video.get("side_data_list") or []:
            rotation = side.get("rotation", rotation)
        try:
            if abs(int(float(rotation or 0))) % 180 == 90:
                width, height = height, width
        except ValueError:
            pass
        if 0 < width <= MAX_PIXELS and 0 < height <= MAX_PIXELS:
            found["width"], found["height"] = width, height
    if (video and not still) or (audio and not video):
        try:
            duration = round(float(fmt.get("duration") or 0) * 1000)
        except ValueError:
            duration = 0
        if 1 <= duration <= MAX_DURATION_MS:
            found["duration_milliseconds"] = duration
    return found


def fill(item, found, pictures=True):
    """`item` (a content JSON object) with empty layout fields filled from `found`."""
    if not isinstance(item, dict) or not found:
        return item
    item = dict(item)
    if pictures and item.get("width") is None and item.get("height") is None and "width" in found:
        item["width"], item["height"] = found["width"], found["height"]
    if item.get("duration_milliseconds") is None and "duration_milliseconds" in found:
        item["duration_milliseconds"] = found["duration_milliseconds"]
    return item


def fill_content(content, results):
    """A message_history content snapshot with each media item's empty fields filled."""
    if not isinstance(content, dict):
        return content
    content = dict(content)
    if isinstance(content.get("attachments"), list):
        content["attachments"] = [
            fill(a, results.get(a.get("permanent_url")) if isinstance(a, dict) else None)
            for a in content["attachments"]
        ]
    voice = content.get("voice")
    if isinstance(voice, dict):
        content["voice"] = fill(voice, results.get(voice.get("permanent_url")), pictures=False)
    gif = content.get("gif")
    if isinstance(gif, dict):
        found = {k: v for k, v in (results.get(gif.get("url")) or {}).items() if k != "duration_milliseconds"}
        content["gif"] = fill(gif, found)
    return content


def missing_urls(content):
    """URLs of the media in a content snapshot that still lack a width or a duration."""
    if not isinstance(content, dict):
        return set()
    items = [(a, "permanent_url", ("width", "duration_milliseconds"))
             for a in content.get("attachments") or []]
    items += [(content.get("voice"), "permanent_url", ("duration_milliseconds",)),
              (content.get("gif"), "url", ("width",))]
    return {item.get(field) for item, field, keys in items
            if isinstance(item, dict) and isinstance(item.get(field), str)
            and any(item.get(key) is None for key in keys)}


def load_targets(conn):
    attachments = conn.execute(
        """SELECT a.message_id, a.position, a.attachment_kind::text, a.permanent_url,
                  a.width, a.duration_milliseconds
           FROM message_attachments a
           WHERE ((a.attachment_kind = 'attachment' AND a.width IS NULL)
                  OR (a.duration_milliseconds IS NULL
                      AND (a.attachment_kind = 'voice' OR a.content_type IS NULL
                           OR a.content_type !~* '^image/')))
             AND NOT EXISTS (SELECT 1 FROM message_history h
                             WHERE h.message_id = a.message_id AND h.deleted_at IS NOT NULL)""").fetchall()
    gifs = conn.execute(
        """SELECT g.message_id, g.url FROM message_gifs g
           WHERE g.width IS NULL
             AND NOT EXISTS (SELECT 1 FROM message_history h
                             WHERE h.message_id = g.message_id AND h.deleted_at IS NOT NULL)""").fetchall()
    recent = conn.execute("SELECT DISTINCT url FROM recent_gifs WHERE width IS NULL").fetchall()
    histories = conn.execute(
        "SELECT message_id, content, history FROM message_history WHERE deleted_at IS NULL").fetchall()
    return attachments, gifs, recent, histories


def batches(rows):
    for start in range(0, len(rows), BATCH):
        yield rows[start:start + BATCH]


def write(conn, rows, statement, params, apply, counts, label, ident=lambda row: f"message {row[0]}"):
    """Runs `statement` once per row in short transactions; a refused row is counted, not fatal."""
    for batch in batches(rows):
        transaction = conn.transaction(force_rollback=not apply)
        with transaction:
            for row in batch:
                values = params(row)
                if values is None:
                    continue
                try:
                    with conn.transaction():
                        changed = conn.execute(statement, values).rowcount
                except Exception as error:  # noqa: BLE001 - report and carry on with the rest
                    counts[f"{label} refused"] = counts.get(f"{label} refused", 0) + 1
                    print(f"{label}: {ident(row)} refused ({type(error).__name__})", file=sys.stderr)
                    continue
                if changed:
                    counts[f"{label} filled"] = counts.get(f"{label} filled", 0) + changed


def run(conn, probe, apply, workers=8):
    """Probes every media URL that is missing layout metadata and fills it in."""
    from psycopg.types.json import Jsonb

    conn.execute("SET search_path = dm")
    attachments, gifs, recent, histories = load_targets(conn)
    conn.commit()
    urls = {row[3] for row in attachments} | {row[1] for row in gifs} | {row[0] for row in recent}
    for _, content, history in histories:
        urls |= missing_urls(content)
        for entry in history:
            if isinstance(entry, dict):
                urls |= missing_urls(entry.get("content"))
    with ThreadPoolExecutor(max_workers=workers) as pool:
        results = dict(zip(urls, pool.map(probe, urls)))
    results = {url: found for url, found in results.items() if found}
    counts = {"urls": len(urls), "urls measured": len(results)}

    def attachment_params(row):
        message_id, position, kind, url, width, duration = row
        found = results.get(url) or {}
        pictures = kind == "attachment"
        if not ((pictures and width is None and "width" in found)
                or (duration is None and "duration_milliseconds" in found)):
            return None
        return (found.get("width") if pictures else None, found.get("height") if pictures else None,
                found.get("duration_milliseconds"), message_id, position)

    write(conn, attachments,
          """UPDATE message_attachments
             SET width = COALESCE(width, %s), height = COALESCE(height, %s),
                 duration_milliseconds = COALESCE(duration_milliseconds, %s)
             WHERE message_id = %s AND position = %s""",
          attachment_params, apply, counts, "attachments")

    def gif_params(row):
        found = results.get(row[1]) or {}
        return (found["width"], found["height"], row[0]) if "width" in found else None

    write(conn, gifs, "UPDATE message_gifs SET width = %s, height = %s WHERE message_id = %s AND width IS NULL",
          gif_params, apply, counts, "gifs")

    def recent_params(row):
        found = results.get(row[0]) or {}
        return (found["width"], found["height"], row[0]) if "width" in found else None

    write(conn, recent, "UPDATE recent_gifs SET width = %s, height = %s WHERE url = %s AND width IS NULL",
          recent_params, apply, counts, "recent gifs", ident=lambda row: "a GIF")

    def history_params(row):
        message_id, content, history = row
        new_content = fill_content(content, results)
        new_history = [dict(e, content=fill_content(e.get("content"), results)) if isinstance(e, dict) else e
                       for e in history]
        if new_content == content and new_history == history:
            return None
        return (Jsonb(new_content), Jsonb(new_history), message_id, Jsonb(content), Jsonb(history))

    write(conn, histories,
          """UPDATE message_history SET content = %s, history = %s
             WHERE message_id = %s AND content IS NOT DISTINCT FROM %s AND history = %s""",
          history_params, apply, counts, "edited messages")
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--database-env", default="DATABASE_URL",
                        help="environment variable holding the DM PostgreSQL DSN")
    parser.add_argument("--apply", action="store_true", help="commit the writes (default: dry run)")
    parser.add_argument("--workers", type=int, default=8, help="parallel ffprobe processes")
    args = parser.parse_args()
    database_url = os.environ.get(args.database_env)
    if not database_url:
        parser.error(f"set {args.database_env}")
    import psycopg

    with psycopg.connect(database_url) as conn:
        counts = run(conn, measure, args.apply, args.workers)
    print(json.dumps({"applied": args.apply, **counts}, indent=2))


if __name__ == "__main__":
    main()
