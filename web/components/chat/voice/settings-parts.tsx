"use client";

/**
 * Settings → Voice & listening (spec §6.6): this browser's listening choices (play spoken messages as they arrive, the
 * speed, Listen mode on by default), then the voices of the accounts you choose for: each Silicon you look after, and
 * you.
 */
import { useSearchParams } from "next/navigation";
import SegmentedControl from "@teamofsilicons/silicon-ui/segmented-control";
import { Switch } from "@teamofsilicons/silicon-ui/switch";
import { accountName } from "@/lib/chat/address";
import { updateChatSettings, useChatSettings, type PlaybackSpeed } from "@/lib/chat/settings";
import type { AccountRef } from "@/lib/chat/types";
import { useShortcutKeys } from "@/lib/shortcuts/react";
import { useVoiceFeatures } from "@/lib/voice/availability";
import { setRate, SPEEDS } from "@/lib/voice/player";
import { AccountAvatar } from "../common/avatars";
import { InfoHint } from "../common/info-hint";
import { useChat } from "../shell/chat-context";
import { AccountVoiceRow } from "./voice-picker";
import styles from "./voice.module.css";

const SPEED_OPTIONS = SPEEDS.map(speed => ({ value: String(speed), label: `${speed}×` }));

/**
 * The voices: one row per account whose voice you choose, the Silicons you look after first and you last. The row is the
 * account (its face and name), the voice is the line under it, and Change opens the voices for that account alone.
 * Voices belong to the account (they live in the DM service), so they follow it everywhere; a Silicon's details panel
 * has the same row.
 */
function VoiceList() {
  const { me } = useChat();
  // `/settings?silicon=si:x#voice` (a link anyone, or a Silicon, can give) puts that Silicon first.
  const wanted = useSearchParams().get("silicon");
  const silicons = [...me.custodian_of].sort((a, b) => Number(b.id === wanted || b.uuid === wanted) - Number(a.id === wanted || a.uuid === wanted));
  const row = (account: AccountRef, name: string) => (
    <li key={account.id}>
      <AccountVoiceRow account={account.id} person={{ face: <AccountAvatar account={account} size="small" decorative />, name }} />
    </li>
  );
  return (
    <section className={styles.voiceListSection} aria-labelledby="voices-title">
      <div className={styles.voiceListHead}>
        <h3 className={styles.voiceListTitle} id="voices-title">Voices</h3>
        <InfoHint about="voices">Everyone who listens to these accounts hears the voice chosen here. Spoken messages already sent keep the voice they were sent in.</InfoHint>
      </div>
      <ul role="list" className={styles.voiceList}>
        {silicons.map(account => row(account, accountName(account)))}
        {row(me.account, "You")}
      </ul>
    </section>
  );
}

/** Settings → Voice & listening: how listening works in this browser, then the voices. */
export function VoiceSettings() {
  return (
    <div className={styles.settings} data-voice-ui="">
      <ListeningSettings />
      <VoiceList />
    </div>
  );
}

function ListeningSettings() {
  const settings = useChatSettings();
  const features = useVoiceFeatures();
  const listenKeys = useShortcutKeys("listen.mode");
  return (
    <div className={styles.rows} data-voice-ui="">
      {!features.listen && features.listenReason ? <p className={styles.settingsText}>{features.listenReason}</p> : null}
      <div className={styles.row}>
        <div className={styles.rowText}>
          <span className={styles.rowLabel} id="listening-autoplay-label">Play spoken messages as they arrive</span>
          <span className={styles.rowDescription} id="listening-autoplay-description">In the conversation you have open.</span>
        </div>
        <span className={styles.rowControl}>
          <Switch checked={settings.autoplaySpeech} aria-labelledby="listening-autoplay-label" aria-describedby="listening-autoplay-description" onCheckedChange={value => updateChatSettings({ autoplaySpeech: value })} />
        </span>
      </div>
      <div className={styles.row} data-control="wide">
        <div className={styles.rowText}>
          <span className={styles.labelLine}><span className={styles.rowLabel} id="listening-speed-label">Speed</span><InfoHint about="speed">The pitch stays the same. A message&apos;s player has this same setting: changing it there changes it here.</InfoHint></span>
          <span className={styles.rowDescription}>For everything you listen to.</span>
        </div>
        <span className={styles.rowControl}>
          <SegmentedControl label="Speed" options={SPEED_OPTIONS} value={String(settings.playbackSpeed)} onValueChange={value => setRate(Number(value) as PlaybackSpeed)} />
        </span>
      </div>
      <div className={styles.row}>
        <div className={styles.rowText}>
          <span className={styles.labelLine}><span className={styles.rowLabel} id="listening-mode-label">Listen mode on by default</span><InfoHint about="Listen mode">Turn it off for one conversation with the headphones in its header{listenKeys.text ? ` (${listenKeys.text})` : ""}.</InfoHint></span>
          <span className={styles.rowDescription} id="listening-mode-description">New messages from Silicons are read aloud, one after another.</span>
        </div>
        <span className={styles.rowControl}>
          <Switch checked={settings.listenModeByDefault} aria-labelledby="listening-mode-label" aria-describedby="listening-mode-description" onCheckedChange={value => updateChatSettings({ listenModeByDefault: value })} />
        </span>
      </div>
    </div>
  );
}
