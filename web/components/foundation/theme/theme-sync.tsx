"use client";

import { useEffect } from "react";
import { applyTheme, currentTheme, subscribeTheme, themePreference } from "@/lib/theme";

/** Keeps the appearance in step with the system and with other tabs, on every page (the root layout mounts it). */
export function ThemeSync() {
  useEffect(() => {
    applyTheme(currentTheme(), themePreference());
    return subscribeTheme(() => {});
  }, []);
  return null;
}
