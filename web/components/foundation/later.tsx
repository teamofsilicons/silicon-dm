"use client";

/**
 * Code for something that is closed when a page opens (a dialog, the palette, the details panel): it comes in a file
 * of its own, fetched once the page has loaded and is idle, or at once when `wanted` says it is asked for. The page
 * paints without waiting for it, and by the time anyone opens it, it is there.
 */
import { useEffect, useState, type ComponentType } from "react";
import { notify } from "@/lib/notify";

const idle: Promise<void> = typeof window === "undefined" ? Promise.resolve() : new Promise(resolve => {
  // Safari has no requestIdleCallback.
  const soon = () => (window.requestIdleCallback ? window.requestIdleCallback(() => resolve()) : setTimeout(resolve, 500));
  if (document.readyState === "complete") soon();
  else window.addEventListener("load", soon, { once: true });
});

export function later<P extends object>(load: () => Promise<ComponentType<P>>, wanted: (props: P) => boolean = () => true): ComponentType<P> {
  let ready: ComponentType<P> | null = null;
  let loading: Promise<ComponentType<P>> | null = null;
  const get = () => (loading ??= load().then(code => (ready = code), error => {
    loading = null;
    throw error;
  }));
  if (typeof window !== "undefined") void idle.then(get).catch(() => {});
  return function Later(props: P) {
    const [Code, setCode] = useState<ComponentType<P> | null>(() => ready);
    const now = wanted(props);
    useEffect(() => {
      if (Code) return;
      let mounted = true;
      (now ? get() : idle.then(get)).then(
        code => { if (mounted) setCode(() => code); },
        () => { if (mounted && now) notify.error({ status: 0, code: "code_not_loaded", message: "Part of DM did not load.", hint: "Check your connection, then reload the page." }); },
      );
      return () => { mounted = false; };
    }, [Code, now]);
    return Code ? <Code {...props} /> : null;
  };
}
