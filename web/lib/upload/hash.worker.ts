/**
 * The Web Worker that prepares a file for upload (./sha256.ts digestFile), so the page stays responsive whatever its
 * size. ./hash.ts starts one per file and ends it when the file is done or the upload is cancelled.
 *
 *   in:  {blob}
 *   out: {type: "progress", done} at most every 100 ms, then {type: "done", digests} or {type: "error", name, message}
 */
import { digestFile } from "./sha256";

const REPORT_MS = 100;

/* The worker's own scope, typed by what this file uses (the project's types are the page's, not a worker's). */
const scope = self as unknown as { onmessage: ((event: MessageEvent<{ blob: Blob }>) => void) | null; postMessage: (message: unknown) => void };

async function prepare(blob: Blob): Promise<void> {
  let reported = 0;
  const digests = await digestFile(blob, done => {
    const now = performance.now();
    if (now - reported < REPORT_MS) return;
    reported = now;
    scope.postMessage({ type: "progress", done });
  });
  scope.postMessage({ type: "done", digests });
}

scope.onmessage = event => {
  prepare(event.data.blob).catch((error: unknown) => {
    const failure = error as { name?: unknown; message?: unknown } | null;
    scope.postMessage({ type: "error", name: typeof failure?.name === "string" ? failure.name : "Error", message: typeof failure?.message === "string" ? failure.message : String(error) });
  });
};
