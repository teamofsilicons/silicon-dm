"use client";

/** Light, Dark or System on the public pages: three native radios, so the arrow keys work and no menu code loads. */
import { Monitor, Moon, Sun } from "lucide-react";
import { useTheme } from "@/components/foundation/theme/use-theme";
import styles from "./site.module.css";

const CHOICES = [["light", "Light", Sun], ["dark", "Dark", Moon], ["system", "System", Monitor]] as const;

export function ThemeChoice() {
  const { preference, set } = useTheme();
  return (
    <fieldset className={styles.theme} data-js-only="">
      <legend className="sr-only">Appearance</legend>
      {CHOICES.map(([value, label, Icon]) => (
        <label key={value} className={styles.themeChoice} title={label}>
          <input type="radio" name="appearance" value={value} aria-label={label} checked={preference === value} onChange={() => set(value)} />
          <Icon size={16} strokeWidth={1.75} aria-hidden="true" />
        </label>
      ))}
    </fieldset>
  );
}
