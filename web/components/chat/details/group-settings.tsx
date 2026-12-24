"use client";

/**
 * Group settings, for owners: what the group's members may do (change the name, the description, the picture; invite),
 * each a switch that saves at once, and, while inviting is kept to the owners, the members who may invite all the
 * same. It takes the details panel's place (details-panel.tsx) until Back. Owners always may do all of it, and the
 * service refuses a member whatever this browser shows.
 */
import { useEffect, useRef, useState } from "react";
import { ArrowLeft } from "lucide-react";
import { Button } from "@/components/silicon-ui/button/button";
import { Switch } from "@/components/silicon-ui/switch/switch";
import { ErrorAlert } from "@/components/foundation/feedback/error-alert";
import { accountName, sameAccount } from "@/lib/chat/address";
import { useGroup } from "@/lib/chat/hooks";
import type { AccountRef, GroupPermissions } from "@/lib/chat/types";
import { ApiError } from "@/lib/errors";
import { useChat } from "../shell/chat-context";
import { useGroupActions } from "./group-actions";
import styles from "./details.module.css";

const CHOICES = [
  ["name", "Change the group's name"],
  ["description", "Change the description"],
  ["picture", "Change the picture"],
  ["invite", "Invite others"],
] as const;

export function GroupSettingsPanel({ address, onBack }: { address: string; onBack: () => void }) {
  const { view } = useChat();
  const group = useGroup(address, view).data?.group;
  const actions = useGroupActions(address, view, group);
  // What was just switched shows at once; the service's answer (or its refusal) replaces it.
  const [switched, setSwitched] = useState<Partial<GroupPermissions>>({});
  const [error, setError] = useState<ApiError | null>(null);
  const back = useRef<HTMLButtonElement>(null);
  // The button that opened this is gone: the keyboard goes to Back (it would fall to the page).
  useEffect(() => back.current?.focus(), []);

  const permissions = group?.permissions ? { ...group.permissions, ...switched } : undefined;
  const save = (change: Partial<GroupPermissions>) => {
    setSwitched(change);
    setError(null);
    actions.update({ permissions: change }).catch(failure => setError(ApiError.from(failure))).finally(() => setSwitched({}));
  };
  const invited = permissions?.invite_members ?? [];
  const mayInvite = (member: AccountRef) => invited.some(account => sameAccount(account, member));
  const others = (group?.members ?? []).filter(member => !group?.owners.some(owner => sameAccount(owner, member)));

  return (
    <div className={styles.panel} data-details-panel="">
      <section className={styles.section} aria-labelledby="group-settings-title">
        <div><Button ref={back} size="sm" variant="ghost" onClick={onBack}><ArrowLeft size={16} strokeWidth={1.75} aria-hidden="true" />Back</Button></div>
        <h3 id="group-settings-title" className={styles.groupTitle}>Group settings</h3>
        <p className={styles.note}>{group ? `For ${group.name}. Only its owners see and change these; owners can always do all of it.` : "Loading the group's settings…"}</p>
      </section>

      {permissions ? (
        <section className={styles.section} aria-labelledby="group-settings-members">
          <h3 id="group-settings-members" className={styles.heading}>Members can</h3>
          <div className={styles.settingRows}>
            {CHOICES.map(([key, label]) => (
              <Switch key={key} className={styles.settingRow} label={label} checked={permissions[key] === "everyone"}
                onCheckedChange={on => save({ [key]: on ? "everyone" : "owners" })} />
            ))}
          </div>
          {error ? <ErrorAlert error={error} title="The setting was not changed" /> : null}
        </section>
      ) : null}

      {permissions?.invite === "owners" ? (
        <section className={styles.section} aria-labelledby="group-settings-inviters">
          <h3 id="group-settings-inviters" className={styles.heading}>Who else can invite</h3>
          <p className={styles.note}>{others.length ? "Only owners invite now. Switch on the members who can invite too." : "Only owners invite now. There are no other members yet."}</p>
          <div className={styles.settingRows}>
            {others.map(member => (
              <Switch key={member.uuid ?? member.id} className={styles.settingRow} label={accountName(member)} checked={mayInvite(member)}
                onCheckedChange={on => save({ invite_members: on ? [...invited, member] : invited.filter(account => !sameAccount(account, member)) })} />
            ))}
          </div>
        </section>
      ) : null}
    </div>
  );
}
