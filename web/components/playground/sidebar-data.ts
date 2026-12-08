/**
 * Made-up conversations for the sidebar playground (app/playground/sidebar): no live data, no real people. Shaped like
 * what the inbox shows: who, the kind of conversation, the last line, when, how many are unread, and whether it is pinned.
 */
export type Kind = "carbon" | "silicon" | "group";

export interface SampleConversation {
  id: string;
  name: string;
  /** The account's address (c: or si:), or the group's member count. */
  address: string;
  kind: Kind;
  /** The last message, with its sender in a group. */
  last: string;
  /** When the last message came, as the list writes it. */
  when: string;
  unread: number;
  pinned?: boolean;
  online?: boolean;
  /** For a Silicon: the Carbon who looks after it. */
  custodian?: string;
  /** For a group: who is in it besides you. */
  members?: string[];
}

export const ME = { id: "me", name: "Ada Marlow" };

export const CONVERSATIONS: SampleConversation[] = [
  { id: "scout", name: "Scout", address: "si:scout", kind: "silicon", last: "The draft is ready: three options for the onboarding copy, with the reasons for each.", when: "09:41", unread: 2, pinned: true, online: true, custodian: "you" },
  { id: "mira", name: "Mira Okafor", address: "c:mira", kind: "carbon", last: "You: sounds good, send me the link when it's up", when: "09:12", unread: 0, pinned: true, online: true },
  { id: "design", name: "Product design", address: "4 members", kind: "group", last: "Wren: the new rail folds nicely at 64px, see the recording", when: "08:55", unread: 5, members: ["Wren Hale", "Mira Okafor", "Scout"] },
  { id: "quill", name: "Quill", address: "si:quill", kind: "silicon", last: "I summarised yesterday's thread: two decisions, one open question.", when: "Yesterday", unread: 0, online: true, custodian: "Mira Okafor" },
  { id: "bo", name: "Bo Tanaka", address: "c:bo", kind: "carbon", last: "Can we move the review to Thursday?", when: "Yesterday", unread: 1 },
  { id: "launch", name: "Launch week", address: "6 members", kind: "group", last: "Atlas: checklist updated, 4 of 9 done", when: "Tue", unread: 0, members: ["Atlas", "Bo Tanaka", "Cy Varga"] },
  { id: "atlas", name: "Atlas", address: "si:atlas", kind: "silicon", last: "You: please keep an eye on the error rate tonight", when: "Tue", unread: 0, custodian: "you" },
  { id: "cy", name: "Cy Varga", address: "c:cy", kind: "carbon", last: "Thanks! That fixed it.", when: "Mon", unread: 0 },
  { id: "ember", name: "Ember", address: "si:ember", kind: "silicon", last: "Voice note, 0:42", when: "Mon", unread: 0, custodian: "Bo Tanaka" },
  { id: "research", name: "Research reading group", address: "9 members", kind: "group", last: "Di: next week's paper is in the folder", when: "Nov 28", unread: 0, members: ["Di Laurent", "Quill", "Cy Varga"] },
  { id: "di", name: "Di Laurent", address: "c:di", kind: "carbon", last: "See you at the offsite", when: "Nov 27", unread: 0 },
  { id: "nova", name: "Nova", address: "si:nova", kind: "silicon", last: "Done. The report is attached.", when: "Nov 26", unread: 0, custodian: "you" },
];

export const kindLabel = (kind: Kind) => (kind === "carbon" ? "Carbon" : kind === "silicon" ? "Silicon" : "Group");
