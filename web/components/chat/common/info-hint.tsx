"use client";

/**
 * ⓘ beside a label: the detail most people never need (an edge case, where else a setting shows up) one press away
 * instead of a second sentence under every row. A popover rather than a tooltip, so it opens by touch and by keyboard
 * and its words can be read at leisure.
 *
 * TEMPORARY (DM-side): Silicon UI has no info hint yet; proposed upstream as a label hint. Replace this when it ships.
 */
import type { ReactNode } from "react";
import { Info } from "lucide-react";
import { Button } from "@teamofsilicons/silicon-ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@teamofsilicons/silicon-ui/popover";
import styles from "./common.module.css";

export function InfoHint({ about, children }: { about: string; children: ReactNode }) {
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="xs" className={styles.infoHint} aria-label={`More about ${about}`}>
          <Info size={14} strokeWidth={1.75} aria-hidden="true" />
        </Button>
      </PopoverTrigger>
      <PopoverContent side="top" align="start" className={styles.infoHintPanel}>
        {children}
      </PopoverContent>
    </Popover>
  );
}
