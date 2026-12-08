import { defineConfig, globalIgnores } from "eslint/config";
import nextVitals from "eslint-config-next/core-web-vitals";
import nextTs from "eslint-config-next/typescript";
import siliconUi from "@teamofsilicons/silicon-ui/eslint";

export default defineConfig([
  ...nextVitals,
  ...nextTs,
  globalIgnores([".next/**", ".next-*/**", "out/**", "build/**", "next-env.d.ts", "public/**", "test-results/**", "playwright-report/**", "screens/**", ".mig/**"]),
  {
    // The public pages (the landing page, sign-in, not-found) are plain HTML documents: their links are plain <a>
    // elements on purpose, so a visit loads no client router state and nothing is prefetched (components/site).
    files: ["components/site/**", "components/landing/**", "app/page.tsx", "app/sign-in/**", "app/not-found.tsx", "app/error.tsx", "app/global-error.tsx"],
    rules: { "@next/next/no-html-link-for-pages": "off" },
  },
  // Silicon UI's guardrails (docs/guardrails.md in silicon-ui): no raw <button>, <input>, <select>, <textarea> or
  // <dialog>, no borrowed component CSS, no local component copies. The controls DM built before it moved onto the
  // package are recorded in eslint-suppressions.json; that file may only shrink (redesign/priorities.md).
  // The ⌘K palette's temporary copy (components/foundation/shell/command-palette, web/README.md) is the one exception.
  // Experimental parts DM already used from its vendored copy, as the account site allows them: dropdown-menu's parts
  // (the + menu, the thread's and a message's menus, Appearance), nav-list (the settings' sections) and
  // segmented-control's xs size (the player's speed). The photo lightbox is drawn like Silicon UI's file preview (the
  // docs' code view): Button and ButtonLink's soft and muted look for its bar, and Dialog's hideHeader so the bar is
  // its head (components/chat/thread/attachments.tsx).
  ...siliconUi({ allowExperimental: ["account-menu", "app-shell", "avatar", "button", "button-link", "dialog", "dropdown-menu", "list-row", "nav-list", "page-bar", "segmented-control"], ignores: ["components/foundation/shell/command-palette/**"] }),
]);
