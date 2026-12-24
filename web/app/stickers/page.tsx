/** The sticker store's address: it opens over your conversations. */
import { redirect } from "next/navigation";

export default function StickerStore() {
  redirect("/c?stickers=store");
}
