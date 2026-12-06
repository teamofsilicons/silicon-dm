"use client";

/**
 * The public pages' one behaviour island, as on the store and the developer site (their components/site/enhancer.tsx,
 * cut to what the kit's public pages use). The pages are server-rendered HTML that works without script; this adds,
 * by delegation over the markup, so no part of the page has to hydrate: the menu (#site-menu) closes when one of its
 * links only moves within this page. (Code blocks copy with Silicon UI's CopyButton, components/site/code-block.tsx.)
 */
import { useEffect } from "react";

export function Enhancer() {
  useEffect(() => {
    const onClick = (event: MouseEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (!target) return;

      // A menu link that only moves within this page leaves the page under the open menu: close it.
      const link = target.closest<HTMLAnchorElement>("#site-menu a[href]");
      if (link && link.pathname === window.location.pathname && link.hash) {
        const menu = document.getElementById("site-menu") as (HTMLElement & { hidePopover?: () => void }) | null;
        menu?.hidePopover?.();
      }
    };
    document.addEventListener("click", onClick);
    return () => {
      document.removeEventListener("click", onClick);
    };
  }, []);

  return null;
}
