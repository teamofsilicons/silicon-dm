"use client";

/* eslint-disable @next/next/no-img-element -- stickers are DM's own art or the senders' own links, shown as they are (no image proxy). */

/**
 * A sticker's picture, and a sticker as a message. A picture that moves (an animated WebP or a GIF) shows its first
 * frame, drawn once into a canvas, on a device that asks for less motion. One that could not be loaded shows the emoji
 * it stands for, never an empty box.
 */
import { useEffect, useRef, useState } from "react";
import { useReducedMotion } from "motion/react";
import { safeHttpsUrl } from "@/lib/chat/media";
import { stickerSrc, stickerWords } from "@/lib/chat/stickers";
import type { MessageSticker, Sticker } from "@/lib/chat/types";
import { openDialog } from "../dialogs/store";
import styles from "./stickers.module.css";

export function StickerImage({ sticker, label }: { sticker: Pick<Sticker, "image_url" | "emoji">; /** Said by screen readers; leave it out where the picture sits in a named button. */ label?: string }) {
  const reduced = useReducedMotion();
  const canvas = useRef<HTMLCanvasElement>(null);
  const [failed, setFailed] = useState(false);
  const safe = safeHttpsUrl(sticker.image_url);
  const src = safe ? stickerSrc(safe) : null;
  useEffect(() => {
    if (!reduced || !src) return;
    const image = new Image();
    // No crossOrigin: the canvas only shows the frame, it never reads it back.
    image.onload = () => {
      const node = canvas.current;
      if (!node) return;
      node.width = image.naturalWidth;
      node.height = image.naturalHeight;
      node.getContext("2d")?.drawImage(image, 0, 0);
    };
    image.onerror = () => setFailed(true);
    image.src = src;
  }, [reduced, src]);
  if (!src || failed) return <span className={styles.fallback} role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : true}>{sticker.emoji || "Sticker"}</span>;
  if (reduced) return <canvas ref={canvas} className={styles.picture} role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : true} />;
  return <img src={src} alt={label ?? ""} className={styles.picture} loading="lazy" decoding="async" draggable={false} onError={() => setFailed(true)} />;
}

/** A sticker in the thread: pressing it shows its pack, with every sticker in it and a way to add it to yours. */
export function StickerMessage({ sticker, interactive = true }: { sticker: MessageSticker; interactive?: boolean }) {
  const words = stickerWords(sticker);
  if (!interactive) return <span className={styles.message}><StickerImage sticker={sticker} label={words} /></span>;
  return (
    <button type="button" className={styles.message} aria-label={`${words}. See its pack.`} title="See this sticker's pack" aria-haspopup="dialog" onClick={() => openDialog("stickers", { stickers: sticker.pack_id })}>
      <StickerImage sticker={sticker} />
    </button>
  );
}
