"use client";

/**
 * Signing in with a code (SIGN_IN=device, for running this site on your own machine against the live DM service): the
 * Carbon gets a short code, approves it at Silicon Accounts in another tab, and this page notices and carries on. The
 * flow and why it exists are in lib/server/device.ts; this is only the page's side. The page never sees a device code or
 * a token: POST /auth/device and /auth/device/poll keep them in sealed cookies on the server.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowRight, CircleAlert, ExternalLink, RefreshCw } from "lucide-react";
import { Button } from "@teamofsilicons/silicon-ui/button";
import { ButtonLink } from "@teamofsilicons/silicon-ui/button-link";
import { CopyButton } from "@teamofsilicons/silicon-ui/copy-button";
import styles from "./sign-in.module.css";

interface Started {
  user_code: string;
  verification_uri: string;
  verification_uri_complete: string | null;
  expires_at: string;
}

type State =
  | { kind: "idle" }
  | { kind: "resuming" }
  | { kind: "starting" }
  | { kind: "waiting"; started: Started }
  | { kind: "done" }
  | { kind: "failed"; message: string };

interface ErrorBody { error?: { message?: string; hint?: string } }

const words = (body: ErrorBody, fallback: string) => [body.error?.message, body.error?.hint].filter(Boolean).join(" ") || fallback;

async function post(path: string, body?: unknown): Promise<{ status: number; body: Record<string, unknown> }> {
  const response = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify(body ?? {}),
    cache: "no-store",
  });
  return { status: response.status, body: (await response.json().catch(() => ({}))) as Record<string, unknown> };
}

export function DeviceSignIn({ returnTo, label, resume = false }: { returnTo: string; label: string; resume?: boolean }) {
  const [state, setState] = useState<State>(resume ? { kind: "resuming" } : { kind: "idle" });
  const timer = useRef<number | null>(null);
  const polling = useRef(false);
  // The next poll is scheduled through a ref, so the poll can schedule itself.
  const next = useRef<() => void>(() => undefined);

  const stop = useCallback(() => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
  }, []);

  const poll = useCallback(async () => {
    if (polling.current) return;
    polling.current = true;
    stop();
    let wait: number | null = 5;
    try {
      const { status, body } = await post("/auth/device/poll");
      const data = (body.data ?? {}) as { interval?: number; return_to?: string };
      if (status === 200 && body.type === "device.signed_in") {
        wait = null;
        setState({ kind: "done" });
        window.location.assign(new URL(data.return_to ?? "/", window.location.origin).href);
      } else if (status === 200) {
        wait = typeof data.interval === "number" && data.interval > 0 ? data.interval : 5;
      } else if (status >= 400 && status < 500) {
        wait = null;
        setState({ kind: "failed", message: words(body as ErrorBody, "The sign-in did not finish. Get a new code.") });
      }
      // 5xx and network failures: keep waiting; the route has already said whether Accounts was unreachable.
    } catch {
      wait = 5;
    } finally {
      polling.current = false;
    }
    if (wait !== null) timer.current = window.setTimeout(() => next.current(), wait * 1000);
  }, [stop]);

  useEffect(() => {
    next.current = () => void poll();
  }, [poll]);

  const start = useCallback(async () => {
    stop();
    setState({ kind: "starting" });
    try {
      const { status, body } = await post("/auth/device", { return_to: returnTo });
      if (status !== 200 || body.type !== "device.started") {
        setState({ kind: "failed", message: words(body as ErrorBody, "Silicon Accounts did not give a sign-in code. Try again.") });
        return;
      }
      const started = body.data as Started & { interval?: number };
      setState({ kind: "waiting", started });
      timer.current = window.setTimeout(() => void poll(), (started.interval ?? 5) * 1000);
    } catch {
      setState({ kind: "failed", message: "This page could not reach its own server. Check your connection, then try again." });
    }
  }, [poll, returnTo, stop]);

  // Coming back from the Accounts tab: check at once (the route still keeps to Accounts' interval).
  useEffect(() => {
    if (state.kind !== "waiting") return;
    const back = () => { if (document.visibilityState === "visible") void poll(); };
    document.addEventListener("visibilitychange", back);
    return () => document.removeEventListener("visibilitychange", back);
  }, [poll, state.kind]);

  useEffect(() => stop, [stop]);

  // A sign-in started earlier in this browser is still waiting (its code was approved in this tab, say): check it now.
  useEffect(() => {
    if (!resume) return;
    const soon = window.setTimeout(() => next.current(), 0);
    return () => window.clearTimeout(soon);
  }, [resume]);

  if (state.kind === "resuming") {
    return (
      <div className={styles.device}>
        <p className={styles.notice} data-sq="surface" role="status">
          <RefreshCw size={16} strokeWidth={1.75} aria-hidden="true" />Finishing the sign-in you started. This page carries on by itself once Silicon Accounts has your approval.
        </p>
        <Button variant="ghost" size="lg" className={styles.cta} onClick={() => void start()}>Get a new code</Button>
      </div>
    );
  }

  if (state.kind === "waiting" || state.kind === "done") {
    const started = state.kind === "waiting" ? state.started : null;
    return (
      <div className={styles.device}>
        {started ? (
          <>
            <div className={styles.codeBox} data-sq="surface">
              <p className={styles.codeLabel}>Your code for {label}</p>
              <div className={styles.codeRow}>
                <p className={styles.code} aria-label={`Your code: ${started.user_code.split("").join(" ")}`}>{started.user_code}</p>
                <CopyButton value={started.user_code} label="Copy the code" iconOnly variant="plain" />
              </div>
              <Expires at={started.expires_at} />
            </div>
            <ButtonLink href={started.verification_uri_complete ?? started.verification_uri} target="_blank" rel="noopener" size="lg" className={styles.cta}>
              Approve at Silicon Accounts<ExternalLink size={16} strokeWidth={1.75} aria-hidden="true" />
            </ButtonLink>
          </>
        ) : null}
        <p className={styles.waiting} role="status">
          <span className={styles.pulse} aria-hidden="true" />
          {state.kind === "done" ? "Signed in. Opening DM…" : "Waiting for your approval…"}
        </p>
        {state.kind === "waiting" ? <Button variant="ghost" size="sm" className={styles.again} onClick={() => void start()}>Get a new code</Button> : null}
      </div>
    );
  }

  return (
    <div className={styles.device}>
      {state.kind === "failed" ? (
        <p className={styles.notice} data-sq="surface" data-tone="danger" role="alert"><CircleAlert size={16} strokeWidth={1.75} aria-hidden="true" />{state.message}</p>
      ) : (
        <ol className={styles.steps}>
          <li className={styles.step}>Get a one-time code here</li>
          <li className={styles.step}>Check it and approve it at Silicon Accounts</li>
          <li className={styles.step}>Come back: this page carries on by itself</li>
        </ol>
      )}
      <Button size="lg" className={styles.cta} loading={state.kind === "starting"} onClick={() => void start()}>
        {state.kind === "failed" ? "Get a new code" : "Get a sign-in code"}<ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" />
      </Button>
    </div>
  );
}

/** How long the code has left, a minute at a time (Accounts gives it 10 minutes). */
function Expires({ at }: { at: string }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const tick = window.setInterval(() => setNow(Date.now()), 15_000);
    return () => window.clearInterval(tick);
  }, []);
  const minutes = Math.ceil((new Date(at).getTime() - now) / 60_000);
  return <p className={styles.expires}>{minutes > 1 ? `Works for ${minutes} more minutes` : minutes === 1 ? "Works for about a minute more" : "This code has expired: get a new one"}</p>;
}
