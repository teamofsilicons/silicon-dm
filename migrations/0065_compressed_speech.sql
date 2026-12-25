-- Rendered speech is cached as Ogg Opus, about a twelfth of the WAV it replaces. Audio cached
-- before this stays WAV until it is evicted. The column keeps its name, `wav`, so the previous
-- version still runs on this schema; it would serve an Opus row as WAV, so rolling back also
-- needs `DELETE FROM dm.speech_audio WHERE encoding = 'opus'` (it is rendered again on demand).
ALTER TABLE dm.speech_audio ADD COLUMN encoding text NOT NULL DEFAULT 'wav'
    CONSTRAINT speech_audio_encoding CHECK (encoding IN ('wav', 'opus'));
