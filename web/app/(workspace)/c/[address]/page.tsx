/**
 * /c/<address>: one conversation (`c:ada::si:scout`, `g:product-design`, or a UUID for one kept for its history);
 * `#<code>` opens at a message, `?for=si:x` is a custodian's read-only view. Everything it shows comes from the
 * browser's cache and the service (components/chat/thread), so moving between conversations is instant. A page opened
 * by its address also brings its newest messages along, so they do not wait for the page's code to ask for them. Any other name
 * the service takes for a conversation (`si:scout`, `si:scout::c:ada`) moves to its own address
 * (components/chat/shell/conversation-route.tsx).
 */
import type { Metadata } from "next";
import { headers } from "next/headers";
import { ConversationRoute } from "@/components/chat/shell/conversation-route";
import { decodeAddress, encodeAddress } from "@/lib/chat/address";
import type { Message, Page } from "@/lib/chat/types";
import { tryApiFetch } from "@/lib/server/rsc";

export async function generateMetadata({ params }: { params: Promise<{ address: string }> }): Promise<Metadata> {
  const { address } = await params;
  return { title: decodeAddress(address) };
}

/** The newest messages; null when the service did not give them (the browser then asks, and shows what it answers). */
function newestMessages(address: string, view: string | string[] | undefined): Promise<Page<Message> | null> {
  return tryApiFetch<{ data: Page<Message> }>(`/api/v1/conversations/${encodeAddress(address)}/messages`, {
    query: { limit: 50, for: typeof view === "string" ? view : undefined },
    signal: AbortSignal.timeout(5_000),
  }).then(result => result.data?.data ?? null, () => null);
}

export default async function ConversationPage({ params, searchParams }: { params: Promise<{ address: string }>; searchParams: Promise<{ for?: string | string[] }> }) {
  const address = decodeAddress((await params).address);
  // Not awaited: they stream after the page. Moving here inside the chat, the browser's cache or its own question has them.
  const opened = (await headers()).get("sec-fetch-dest") === "document";
  const newest = opened ? newestMessages(address, (await searchParams).for) : undefined;
  // Another name for it (`si:scout` for your conversation with Scout) moves to the conversation's own address there.
  return <ConversationRoute address={address} newest={newest} />;
}
