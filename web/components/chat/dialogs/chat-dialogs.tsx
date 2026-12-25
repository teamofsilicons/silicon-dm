"use client";

/** The chat's dialogs, mounted once; components/chat/dialogs/store.ts says which one is open. */
import { later } from "@/components/foundation/later";
import { useOpenDialog } from "./store";

const isOpen = ({ open }: { open: boolean }) => open;
const NewConversationDialog = later(() => import("./new-conversation-dialog").then(code => code.NewConversationDialog), isOpen);
const NewGroupDialog = later(() => import("./new-group-dialog").then(code => code.NewGroupDialog), isOpen);
const InvitationsDialog = later(() => import("./invitations-dialog").then(code => code.InvitationsDialog), isOpen);
const InviteToChatDialog = later(() => import("./invite-to-chat-dialog").then(code => code.InviteToChatDialog), isOpen);
const Cheatsheet = later(() => import("../keyboard/cheatsheet").then(code => code.Cheatsheet), isOpen);
const StickersDialog = later(() => import("../stickers/stickers-dialog").then(code => code.StickersDialog), isOpen);
const SignOutDialog = later(() => import("./sign-out-dialog").then(code => code.SignOutDialog), isOpen);

export function ChatDialogs() {
  const open = useOpenDialog();
  return (
    <>
      <NewConversationDialog open={open === "new-conversation"} />
      <NewGroupDialog open={open === "new-group"} />
      <InvitationsDialog open={open === "invitations"} />
      <InviteToChatDialog open={open === "invite-to-chat"} />
      <Cheatsheet open={open === "shortcuts"} />
      <StickersDialog open={open === "stickers"} />
      <SignOutDialog open={open === "sign-out"} />
    </>
  );
}
