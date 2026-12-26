/**
 * How long a message's words may be: 100,000 characters, counted as the DM service counts them (Unicode characters, so
 * an emoji of two UTF-16 units is one). It refuses a longer message, edit or draft, so the composer says it before
 * anything is sent and keeps the words: a longer text goes as a file. Messages saved before this limit may be longer
 * and are shown whole.
 */
export const MAX_TEXT_CHARACTERS = 100_000;

/** The service answers a longer text with the same words. */
export const TOO_LONG = "This message is too long (over 100,000 characters). Please send it as a file instead.";

export function isTooLong(text: string): boolean {
  // One character is one or two UTF-16 units, so only a length between the two needs counting.
  if (text.length <= MAX_TEXT_CHARACTERS) return false;
  if (text.length > MAX_TEXT_CHARACTERS * 2) return true;
  let characters = 0;
  for (const character of text) characters += character ? 1 : 0;
  return characters > MAX_TEXT_CHARACTERS;
}

const TRANSCRIPT_ENDS = "… (the transcript ends here; the recording has the rest)";

/**
 * A voice message's transcript as it is sent: the recording always goes whole, and one with more words than a message
 * may have (some two hours of speech) keeps the first of them and says that it ends there.
 */
export function sendableTranscript(transcript: string): string {
  if (!isTooLong(transcript)) return transcript;
  return Array.from(transcript).slice(0, MAX_TEXT_CHARACTERS - TRANSCRIPT_ENDS.length).join("") + TRANSCRIPT_ENDS;
}
