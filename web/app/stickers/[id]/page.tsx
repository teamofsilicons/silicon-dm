/** A sticker pack's link (the `link` the service gives each pack): the pack opens over your conversations. */
import { redirect } from "next/navigation";

export default async function StickerPackLink({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  redirect(`/c?stickers=${encodeURIComponent(id)}`);
}
