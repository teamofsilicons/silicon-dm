/**
 * The address the browser loads an attachment or a voice note from: Silicon Briefcase itself, for a public file of the
 * Briefcase this website is set up with (`loadsFrom`). Without that setting, and for any other link of that form, it is
 * this website's own origin (GET /api/uploads/file, which refuses every site but that Briefcase). Any other https link
 * is shown as it is.
 *
 * The composer area owns this module and the proxy route (app/api/uploads/**); the thread and the voice area call
 * `displayUrl` (or `previewUrl`, `posterUrl`, `speechUrl`) for every attachment and voice note they render.
 *
 * A Briefcase public file is recognised by its path, `/api/v1/public/{owner}/{path…}` (Briefcase's public route, the
 * form every upload's link has). Only the configured one's load directly, so a link that merely looks like Briefcase's
 * never tells its site who reads a message (`loadsByItself`). A picture, a recording or a video this tab just uploaded is
 * shown from the bytes it already has (a blob: URL, created when first shown), so your own photo or voice note appears
 * at once instead of being downloaded again; that memory is per tab, holds at most 64 MB, and starts empty on every
 * page load (so a server render and the first browser render always agree).
 *
 * Only those kinds, never anything else: a blob: URL belongs to DM's own origin, so an HTML page, an SVG or a script
 * opened from one would be a document of DM's, with none of the isolation the proxy gives every other file (nosniff,
 * a sandbox CSP, a download instead of a page).
 */
const LOCAL_TYPES = /^(image\/(png|jpeg|gif|webp|avif|bmp|apng)|audio\/[a-z0-9.+-]+|video\/[a-z0-9.+-]+)$/;
const essence = (type: string) => type.split(";")[0]!.trim().toLowerCase();
/*
 * The owner is named the way Briefcase names drive owners: a `c:`/`si:` id (the colon may be percent-encoded) or an
 * account uuid (what DM's own links use). Any other link that merely has a similar path is shown as it is, never sent
 * to the proxy (which would refuse it).
 */
const BRIEFCASE_PUBLIC = /^\/(?:[^/]+\/)*api\/(?:v1\/)?public\/(?:(?:c|si)(?::|%3a)[a-z0-9_-]+|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\/[^/]/i;

/** Whether a link is a Silicon Briefcase public file (one this website shows through its own proxy). */
export function isBriefcaseFile(url: string): boolean {
  try {
    const parsed = new URL(url);
    return (parsed.protocol === "https:" || parsed.protocol === "http:") && !parsed.username && !parsed.password && BRIEFCASE_PUBLIC.test(parsed.pathname);
  } catch {
    return false;
  }
}

/** The configured Briefcase's public files: what links in messages start with, and where the browser loads them from. */
export interface DirectFiles {
  links: string;
  /** The same address, except for a plain-http stand-in on this machine (DM's service takes only https links). */
  files: string;
}

let direct: DirectFiles | null = null;

/**
 * Says which Briefcase's files load directly (null: none). The workspace says so as it renders, on the server and in the
 * browser alike, before anything shows a file; it is one setting of the whole website, never an account's.
 */
export function loadsFrom(briefcase: DirectFiles | null): void {
  direct = briefcase;
}

/**
 * The configured Briefcase's own address of a file, as `view`; null when it must come through this website. With
 * `direct=true` Briefcase sends the browser on to a copy near it for a file of 1 MiB or more.
 */
function directUrl(url: string, view: "inline" | "preview" | "attachment"): string | null {
  if (!direct || !isBriefcaseFile(url)) return null;
  const { origin, pathname } = new URL(url);
  const address = `${origin}${pathname}`;
  return address.startsWith(direct.links) ? `${direct.files}${address.slice(direct.links.length)}?view=${view}&direct=true` : null;
}

/** Whether this page may read the bytes at an address `displayUrl` gave (not only show or play them). */
export const readable = (shown: string) => shown.startsWith("/") || (direct !== null && shown.startsWith(direct.files));

/** A stored upload's name: "20261017-153212-k3f9a2-" (lib/server/briefcase.ts storedName), then the file's own. */
const STORED = /^\d{8}-\d{6}-[0-9a-z]{6}-(.+)$/;

/** The file's own name again, from a stored one (downloads are named after the file, not after its stored name). */
export const originalName = (stored: string) => STORED.exec(stored)?.[1] ?? stored;

/* Files this tab uploaded: url → their bytes (oldest first, so the oldest go when the memory is full). */
const LOCAL_MAX_BYTES = 64 * 1024 * 1024;
const LOCAL_MAX_FILE = 24 * 1024 * 1024;
const local = new Map<string, { blob: Blob; objectUrl: string | null }>();
let localBytes = 0;

/** Whether this tab may show its own upload of this type from its bytes (raster images, audio, video). */
export const showsFromLocalBytes = (type: string) => LOCAL_TYPES.test(essence(type));

/**
 * Remembers the bytes of a picture, recording or video this tab just uploaded (lib/upload/client.ts calls it), so it
 * shows without a download. Other files are not remembered: they open through the proxy like anyone else's.
 */
export function rememberUploaded(url: string, blob: Blob): void {
  if (typeof window === "undefined" || typeof URL.createObjectURL !== "function" || blob.size > LOCAL_MAX_FILE || local.has(url) || !showsFromLocalBytes(blob.type)) return;
  local.set(url, { blob, objectUrl: null });
  localBytes += blob.size;
  for (const [key, entry] of local) {
    if (localBytes <= LOCAL_MAX_BYTES) break;
    if (entry.objectUrl) URL.revokeObjectURL(entry.objectUrl);
    local.delete(key);
    localBytes -= entry.blob.size;
  }
}

function shownAs(url: string, view: "inline" | "preview"): string {
  const mine = typeof window === "undefined" ? undefined : local.get(url);
  if (mine) {
    mine.objectUrl ??= URL.createObjectURL(mine.blob);
    return mine.objectUrl;
  }
  return directUrl(url, view) ?? (isBriefcaseFile(url) ? `/api/uploads/file?url=${encodeURIComponent(url)}` : url);
}

export const displayUrl = (url: string): string => shownAs(url, "inline");

/** A photo as the conversation shows it: Briefcase's small copy of it (the photo itself until there is one). */
export const previewUrl = (url: string): string => shownAs(url, "preview");

/** A video's picture before it plays: a frame of it, when Briefcase has one (never the video itself). */
export const posterUrl = (url: string): string | undefined => directUrl(url, "preview") ?? undefined;

/** Speech to listen to: Briefcase's light copy of a long recording, for a browser that plays it (`opus`). */
export function speechUrl(url: string, opus: boolean): string {
  const shown = displayUrl(url);
  return opus && direct && shown.startsWith(direct.files) ? `${shown}&light=true` : shown;
}

/** The same file as a download (named after the file, never shown in place). */
export function downloadUrl(url: string): string {
  const file = directUrl(url, "attachment");
  if (file) {
    let stored = "";
    try {
      stored = decodeURIComponent(new URL(url).pathname.split("/").pop()!);
    } catch {
      // Not valid percent-encoding: Briefcase names the download itself.
    }
    return stored ? `${file}&filename=${encodeURIComponent(originalName(stored))}` : file;
  }
  return isBriefcaseFile(url) ? `/api/uploads/file?url=${encodeURIComponent(url)}&download=1` : url;
}

/** Giphy's own media hosts: the GIFs DM's GIF search finds, served by Giphy (only Giphy sees who loads one). */
const GIPHY_MEDIA = /^(?:media\d*|i)\.giphy\.com$/i;

/**
 * Whether a message's picture, video or sound may load by itself as the message is shown: a Silicon Briefcase file
 * (from Briefcase or through this website), one this tab uploaded (its own bytes), or a GIF from Giphy's media. Any other address was
 * chosen by the sender, and loading it would tell that site who opened the message, from where and when (a tracking
 * picture), so it should load only when the reader asks, or open as a link. `displayUrl` still answers every address
 * as it is: the thread decides (it decides how a photo, a video or a GIF is shown).
 */
export function loadsByItself(url: string): boolean {
  if (isBriefcaseFile(url) || (typeof window !== "undefined" && local.has(url))) return true;
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" && !parsed.username && !parsed.password && GIPHY_MEDIA.test(parsed.hostname);
  } catch {
    return false;
  }
}

/** The site another address would load from ("images.example.com"), to name it before the reader asks; null when it loads by itself or is not a link. */
export function remoteSite(url: string): string | null {
  if (loadsByItself(url)) return null;
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.hostname : null;
  } catch {
    return null;
  }
}
