"use client";

/** Starts signing out, apart from the dialog it may open (sign-out-dialog.tsx), whose code loads later. */
import { unsentCount } from "@/lib/chat/outbox-store";
import { notifyError } from "@/lib/notify";
import { openDialog } from "./store";

/** Signs out at once, or first asks when messages have not gone yet. Resolves when it has signed out or asked. */
export async function askToSignOut(signOut: () => Promise<void>): Promise<void> {
  if (unsentCount() > 0) {
    openDialog("sign-out");
    return;
  }
  try {
    await signOut();
  } catch (failure) {
    notifyError(failure, "Could not sign out");
  }
}
