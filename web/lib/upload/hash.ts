/**
 * A file's SHA-256 and that of its parts, computed in the browser before its upload (Silicon Briefcase reserves a file
 * by its size and SHA-256, and checks the digest when the bytes arrive; the browser is where the file can be read
 * twice: once to hash it, once to send it).
 *
 * - Small files (up to 8 MiB: photos, voice notes) are digested by WebCrypto at once.
 * - Anything larger is hashed in a Web Worker (./hash.worker.ts) that reads it in slices, so memory stays flat whatever
 *   the size and the page stays responsive; `onProgress(done, total)` follows it ("Preparing… 40%").
 * - Where a worker cannot start, the same slices are hashed here, between frames.
 *
 * A digest is remembered per Blob for the page's life (a WeakMap: it goes with the Blob), so Retry and a resend after a
 * lost connection never read the file twice more. Cancelling (`signal`) stops the worker at once.
 */
import { digestFile, toHex, type Digests } from "./sha256";

export interface HashOptions {
  signal?: AbortSignal;
  /** How much of the file is hashed (bytes), at most every 100 ms. */
  onProgress?: (done: number, total: number) => void;
}

/** Up to this size WebCrypto digests the whole file in one go (holding it in memory once is nothing at this size). */
const AT_ONCE = 8 * 1024 * 1024;

const known = new WeakMap<Blob, Digests>();

const aborted = () => new DOMException("The upload was cancelled.", "AbortError");

/** Why a file could not be read, in words a Carbon reads (a file moved, changed or deleted since it was chosen). */
export class UnreadableFile extends Error {
  constructor() {
    // A folder pasted or chosen where a file was expected reads the same way, so it is named too.
    super("This browser could not read the file: it is a folder, or it was moved, changed or deleted after you chose it.");
    this.name = "UnreadableFile";
  }
}

const unreadable = (error: unknown) => {
  const name = (error as { name?: unknown } | null)?.name;
  return name === "AbortError" ? error : name === "NotReadableError" || name === "NotFoundError" || name === "SecurityError" ? new UnreadableFile() : error;
};

async function atOnce(blob: Blob): Promise<Digests> {
  const sha256 = toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", await blob.arrayBuffer())));
  return { sha256, parts: [sha256] };
}

/** The slices hashed on this thread (no worker here). */
const here = (blob: Blob, options: HashOptions) =>
  digestFile(blob, done => {
    if (options.signal?.aborted) throw aborted();
    options.onProgress?.(done, blob.size);
  });

function startWorker(): Worker | null {
  if (typeof Worker === "undefined") return null;
  try {
    return new Worker(new URL("./hash.worker.ts", import.meta.url), { type: "module", name: "dm-upload-hash" });
  } catch {
    return null;
  }
}

function inWorker(worker: Worker, blob: Blob, options: HashOptions): Promise<Digests> {
  return new Promise((resolve, reject) => {
    const stop = () => {
      worker.terminate();
      reject(aborted());
    };
    const done = () => {
      worker.terminate();
      options.signal?.removeEventListener("abort", stop);
    };
    options.signal?.addEventListener("abort", stop, { once: true });
    worker.onmessage = (event: MessageEvent<{ type: string; done?: number; digests?: Digests; name?: string; message?: string }>) => {
      const message = event.data;
      if (message.type === "progress") options.onProgress?.(message.done ?? 0, blob.size);
      else if (message.type === "done" && message.digests) {
        done();
        resolve(message.digests);
      } else {
        done();
        reject(unreadable(Object.assign(new Error(message.message ?? "The file could not be read."), { name: message.name ?? "Error" })));
      }
    };
    // A worker that cannot run its script (a policy, a missing chunk) says so here: the file is hashed on this thread.
    worker.onerror = event => {
      event.preventDefault();
      done();
      here(blob, options).then(resolve, reject);
    };
    worker.postMessage({ blob });
  });
}

/** The file's SHA-256 and its parts', each as 64 lowercase hex characters. */
export async function digestsOf(blob: Blob, options: HashOptions = {}): Promise<Digests> {
  if (options.signal?.aborted) throw aborted();
  const remembered = known.get(blob);
  if (remembered) {
    options.onProgress?.(blob.size, blob.size);
    return remembered;
  }
  let digests: Digests;
  try {
    if (blob.size <= AT_ONCE && typeof crypto !== "undefined" && crypto.subtle) digests = await atOnce(blob);
    else {
      const worker = startWorker();
      digests = worker ? await inWorker(worker, blob, options) : await here(blob, options);
    }
  } catch (error) {
    throw unreadable(error);
  }
  if (options.signal?.aborted) throw aborted();
  known.set(blob, digests);
  options.onProgress?.(blob.size, blob.size);
  return digests;
}
