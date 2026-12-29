//! Speech: every account's voice, spoken messages, rendering through the cache, listening.

use std::{sync::Arc, time::Duration};

use dashmap::DashMap;
use http::StatusCode;
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;

use super::{
    ports::{SpeechProvider, SynthesisRequest},
    state::AppState,
};
use crate::{
    AppError, AppResult,
    domain::{
        Account, ActorRef, Message, MessageCreate, PinnedVoice, Speech, Voice, VoiceCatalog, audio,
        speech::{
            MAX_SCRIPT_CHARACTERS, SpeechScope, cache_key, plain_text_script, validate_script,
        },
    },
    infrastructure::postgres::{
        AudioMeta, ChosenVoice, LimitExceeded, SpeechCharge, SpeechLease, SpeechRenderJob,
        limit_error,
    },
};

/// Characters of script being rendered at once in one process. A render holds its audio in
/// memory several times over while it is received and stored (up to about 22 KB for each
/// character of script, measured: 109 MB for a 4,983-character script), so this keeps
/// rendering under about 170 MB however many long scripts arrive together. One script of the
/// longest kind always fits, beside a few short ones.
const RENDER_CHARACTERS_AT_ONCE: usize = 7_500;
/// Longest a request waits for room to render before it is told to retry.
const RENDER_QUEUE_WAIT: Duration = Duration::from_secs(30);
/// Audio responses streaming at once in one process (each holds one window of the kept audio).
const STREAMS_AT_ONCE: usize = 64;
/// What one of those places may hold. A response with more in memory (audio decoded for a client
/// that asks for WAV) takes a place for each of these, so all of them hold at most 128 MB.
const STREAM_PLACE_BYTES: u64 = 2 * 1024 * 1024;
/// Seconds a client is asked to wait when rendering or listening is full.
const BUSY_RETRY_SECONDS: u64 = 5;

/// The speech provider (absent without a Deepgram key), the renders in flight in this process
/// (of its requests for the same audio, one asks the database for the render's lease), and the two budgets that keep the
/// process's memory flat whatever arrives: characters being rendered and audio being streamed.
#[derive(Clone)]
pub struct SpeechService {
    provider: Option<Arc<dyn SpeechProvider>>,
    flights: Arc<DashMap<[u8; 32], Arc<Mutex<()>>>>,
    rendering: Arc<Semaphore>,
    streaming: Arc<Semaphore>,
}

impl Default for SpeechService {
    fn default() -> Self {
        Self::new(None)
    }
}

impl SpeechService {
    /// A service rendering through `provider` (`None`: speech is not configured).
    #[must_use]
    pub fn new(provider: Option<Arc<dyn SpeechProvider>>) -> Self {
        Self {
            provider,
            flights: Arc::default(),
            rendering: Arc::new(Semaphore::new(RENDER_CHARACTERS_AT_ONCE)),
            streaming: Arc::new(Semaphore::new(STREAMS_AT_ONCE)),
        }
    }

    /// Room to render `script`: waits for it (`wait` `None`: as long as it takes, for the
    /// worker), else 503 `speech_unavailable` after `wait`.
    async fn render_room(
        &self,
        script: &str,
        wait: Option<Duration>,
    ) -> AppResult<OwnedSemaphorePermit> {
        let characters = script.chars().count().clamp(1, RENDER_CHARACTERS_AT_ONCE);
        let permits = u32::try_from(characters).unwrap_or(u32::MAX);
        let acquire = self.rendering.clone().acquire_many_owned(permits);
        let permit = match wait {
            Some(wait) => tokio::time::timeout(wait, acquire)
                .await
                .map_err(|_| busy("DM is rendering a lot of speech right now"))?,
            None => acquire.await,
        };
        permit.map_err(|_| busy("DM is shutting down"))
    }

    /// Room to stream one audio response that holds `bytes` in memory, or 503
    /// `speech_unavailable` when this process is already streaming as much as it allows.
    ///
    /// # Errors
    /// 503 `speech_unavailable` with `Retry-After`.
    pub fn stream_room(&self, bytes: u64) -> AppResult<OwnedSemaphorePermit> {
        let places = usize::try_from(bytes.div_ceil(STREAM_PLACE_BYTES))
            .unwrap_or(STREAMS_AT_ONCE)
            .clamp(1, STREAMS_AT_ONCE);
        self.streaming
            .clone()
            .try_acquire_many_owned(u32::try_from(places).unwrap_or(u32::MAX))
            .map_err(|_| busy("Many people are listening to DM right now"))
    }

    /// Whether speech and transcription can run.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.provider.is_some()
    }

    /// The provider.
    ///
    /// # Errors
    /// 503 `speech_not_configured`.
    pub fn provider(&self) -> AppResult<Arc<dyn SpeechProvider>> {
        self.provider.clone().ok_or_else(not_configured)
    }

    fn flight(&self, key: [u8; 32]) -> Arc<Mutex<()>> {
        self.flights.entry(key).or_default().clone()
    }

    fn land(&self, key: &[u8; 32]) {
        // Only the map still holds the flight: nobody is waiting for this render any more.
        self.flights
            .remove_if(key, |_, flight| Arc::strong_count(flight) <= 1);
    }
}

/// 503 `speech_unavailable` for a process that has no room for more speech right now.
fn busy(reason: &str) -> AppError {
    AppError::refused(
        StatusCode::SERVICE_UNAVAILABLE,
        "speech_unavailable",
        format!("{reason}, so it cannot start this one. Nothing was lost or charged."),
    )
    .with_retry_after(BUSY_RETRY_SECONDS)
    .with_hint("Retry the same request after the Retry-After delay.")
}

/// 503 `speech_not_configured`.
#[must_use]
pub fn not_configured() -> AppError {
    AppError::refused(
        StatusCode::SERVICE_UNAVAILABLE,
        "speech_not_configured",
        "This DM service has no speech provider configured (DM_DEEPGRAM_API_KEY is not set), so it cannot render speech or transcribe audio.",
    )
    .with_hint("Send text instead; speech works once the operator of this DM sets DM_DEEPGRAM_API_KEY. GET /api/v1/accounts says whether speech is enabled.")
}

/// 422 `invalid_speech_script`.
#[must_use]
pub fn invalid_script(message: String) -> AppError {
    AppError::refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_speech_script",
        message,
    )
    .with_hint("Scripts are plain words with cues in square brackets before the words they colour, such as [warmly] or [whispers] … [/whispers]; see `dm docs expressive`.")
}

/// 422 `voice_not_found`, listing the valid keys in `details.voices`.
#[must_use]
pub fn voice_not_found(key: &str, catalog: &VoiceCatalog) -> AppError {
    let keys = catalog.keys();
    AppError::refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "voice_not_found",
        format!(
            "There is no voice `{key}`. The voices are: {}.",
            keys.join(", ")
        ),
    )
    .with_hint("Use one of the keys in details.voices (GET /api/v1/voices describes each).")
    .with_details(serde_json::json!({ "voices": keys }))
}

/// 404 `nothing_to_speak`.
#[must_use]
pub fn nothing_to_speak() -> AppError {
    AppError::refused(
        StatusCode::NOT_FOUND,
        "nothing_to_speak",
        "This message has no speech and no text to read aloud (it holds only attachments, a GIF or a voice note).",
    )
    .with_hint("Play its voice note or open its attachments instead.")
}

/// 410 `message_deleted`.
#[must_use]
pub fn message_deleted() -> AppError {
    AppError::refused(
        StatusCode::GONE,
        "message_deleted",
        "This message was deleted; its content, speech included, is gone.",
    )
}

/// An account's voice now.
#[derive(Clone, Debug)]
pub struct AccountVoice {
    /// The voice it speaks in.
    pub voice: Voice,
    /// The stored choice behind it; `None` for the default voice (also when a stored choice
    /// names a voice that left the catalog).
    pub chosen: Option<ChosenVoice>,
}

/// The voice an account speaks in: its stored choice, else its default.
///
/// # Errors
/// Database failures.
pub async fn account_voice(state: &AppState, account_uuid: &str) -> AppResult<AccountVoice> {
    let catalog = &state.settings.speech.voices;
    if let Some(chosen) = state.store.chosen_voice(account_uuid).await?
        && let Some(voice) = catalog.get(&chosen.voice_key)
    {
        return Ok(AccountVoice {
            voice: voice.clone(),
            chosen: Some(chosen),
        });
    }
    Ok(AccountVoice {
        voice: catalog.default_for(account_uuid).clone(),
        chosen: None,
    })
}

/// Whether `caller` may choose `target`'s voice: the account itself, or a Silicon's custodian.
#[must_use]
pub fn may_change_voice(caller: &ActorRef, target: &Account) -> bool {
    target.uuid == caller.id.as_str()
        || (target.is_silicon() && target.custodian.as_deref() == Some(caller.id.as_str()))
}

/// Pins the voice of a message's speech, derives its transcript (the script without cues) and
/// returns the rendering to queue with it (its audio is kept for `conversation`). `previous`
/// is the message's speech before an edit: an edit that names no voice keeps the voice the
/// message already speaks in.
///
/// # Errors
/// `speech_not_configured`, `invalid_speech_script`, `voice_not_found`, a message with both a
/// voice note and speech, or database failures.
pub async fn prepare_message_speech(
    state: &AppState,
    sender: &ActorRef,
    conversation: uuid::Uuid,
    content: &mut MessageCreate,
    previous: Option<&Speech>,
) -> AppResult<Option<SpeechRenderJob>> {
    let Some(speech) = content.speech.as_mut() else {
        return Ok(None);
    };
    if !state.speech.enabled() {
        return Err(not_configured());
    }
    validate_script(&speech.script).map_err(invalid_script)?;
    if content.voice.is_some() {
        return Err(AppError::validation(
            "a message carries one recording: a voice note (voice) or speech, not both",
        ));
    }
    let settings = &state.settings.speech;
    let pinned = match &speech.voice {
        Some(key) => {
            let voice = settings
                .voices
                .get(key)
                .ok_or_else(|| voice_not_found(key, &settings.voices))?;
            pin(voice, &settings.model)
        }
        None => match previous.and_then(|speech| speech.pinned.clone()) {
            Some(pinned) => pinned,
            None => pin(
                &account_voice(state, sender.id.as_str()).await?.voice,
                &settings.model,
            ),
        },
    };
    let key = cache_key(
        SpeechScope::Conversation(conversation),
        &pinned.model,
        &pinned.voice_id,
        &speech.script,
    );
    let words = speech.spoken_words();
    // The words are the message's transcript, whatever a request said.
    content.voice_transcript = (!words.is_empty()).then_some(words);
    let job = SpeechRenderJob {
        cache_key: key,
        model: pinned.model.clone(),
        voice_id: pinned.voice_id.clone(),
        script: speech.script.clone(),
        cached: state.store.speech_audio_meta(&key).await?,
        charge: charge_for(state, &speech.script),
    };
    speech.pinned = Some(pinned);
    Ok(Some(job))
}

fn pin(voice: &Voice, model: &str) -> PinnedVoice {
    PinnedVoice {
        key: voice.key.clone(),
        name: voice.name.clone(),
        voice_id: voice.voice_id.clone(),
        model: model.to_owned(),
    }
}

fn charge_for(state: &AppState, script: &str) -> SpeechCharge {
    SpeechCharge {
        characters: u64::try_from(script.chars().count()).unwrap_or(u64::MAX),
        renders_per_minute: state.settings.speech.renders_per_minute,
        daily_characters: state.settings.speech.daily_characters,
    }
}

/// A rendering, from the cache or rendered now; its audio is read from the cache.
#[derive(Clone, Debug)]
pub struct Rendered {
    /// The cache key (`domain::speech::cache_key`).
    pub cache_key: [u8; 32],
    /// Its audio facts.
    pub meta: AudioMeta,
    /// Rendered by this request (else found in the cache).
    pub fresh: bool,
}

impl Rendered {
    /// Whether the audio came from the cache.
    #[must_use]
    pub fn hit(&self) -> bool {
        !self.fresh
    }
}

/// The audio under `key` (`script` in `voice_id`): from the cache, or rendered now and cached.
/// Only a render is charged to `payer` (cache hits never are), and a render the provider
/// fails gives the day's characters back. Concurrent requests for the same audio render it
/// once, in whichever copy of DM they arrive. Once the provider is asked, the render is
/// finished and kept even when the request that wanted it goes away. `wait` bounds how long a
/// request waits for room to render (`None`: the worker, which waits its turn).
///
/// # Errors
/// `speech_not_configured`, a speech limit (429), `speech_rejected`, `speech_unavailable`,
/// or database failures.
pub async fn render(
    state: &AppState,
    payer: Option<&ActorRef>,
    key: [u8; 32],
    script: &str,
    voice_id: &str,
    model: &str,
    wait: Option<Duration>,
) -> AppResult<Rendered> {
    if let Some(cached) = cached(state, key).await? {
        return Ok(cached);
    }
    let provider = state.speech.provider()?;
    // One of this process's requests asks for the render; its others wait here.
    let flight = state.speech.flight(key);
    let guard = flight.clone().lock_owned().await;
    let name = format!("speech:{}", hex(&key));
    let started = tokio::time::Instant::now();
    let holder = loop {
        // Someone may have rendered it while this request waited.
        if let Some(cached) = cached(state, key).await? {
            drop((guard, flight));
            state.speech.land(&key);
            return Ok(cached);
        }
        if let Some(holder) = state.store.take_lease(&name, RENDER_LEASE).await? {
            break holder;
        }
        if started.elapsed() >= PRE_RENDER_WAIT {
            return Err(crate::infrastructure::deepgram::unavailable(
                "This speech is still being rendered",
            ));
        }
        tokio::time::sleep(PRE_RENDER_POLL).await;
    };
    // Dropped with the request that wants this render.
    let wanted = CancellationToken::new();
    let _wanted = wanted.clone().drop_guard();
    let job = Render {
        state: state.clone(),
        provider,
        payer: payer.cloned(),
        key,
        script: script.to_owned(),
        voice_id: voice_id.to_owned(),
        model: model.to_owned(),
        wait,
        unwanted: wanted,
    };
    let state = state.clone();
    let task = state.lifecycle.tasks.clone().spawn(async move {
        let result = tokio::select! {
            result = job.run() => result,
            never = state.store.keep_lease(&name, holder, RENDER_LEASE) => match never {},
        };
        if let Err(error) = state.store.release_lease(&name, holder).await {
            tracing::warn!(code = error.code(), "giving back a render's lease failed");
        }
        drop((guard, flight));
        state.speech.land(&key);
        result
    });
    task.await.map_err(AppError::internal)?
}

async fn cached(state: &AppState, key: [u8; 32]) -> AppResult<Option<Rendered>> {
    let meta = state.store.speech_audio_meta(&key).await?;
    Ok(meta.map(|meta| Rendered {
        cache_key: key,
        meta,
        fresh: false,
    }))
}

fn hex(key: &[u8; 32]) -> String {
    blake3::Hash::from_bytes(*key).to_hex().to_string()
}

/// One render: who pays, what to say, in which voice, and how long to queue.
struct Render {
    state: AppState,
    provider: Arc<dyn SpeechProvider>,
    payer: Option<ActorRef>,
    key: [u8; 32],
    script: String,
    voice_id: String,
    model: String,
    wait: Option<Duration>,
    /// Cancelled when the request that asked for it is gone.
    unwanted: CancellationToken,
}

impl Render {
    async fn run(self) -> AppResult<Rendered> {
        // It may have landed between this request's last look and its lease.
        if let Some(cached) = cached(&self.state, self.key).await? {
            return Ok(cached);
        }
        let charged = match &self.payer {
            Some(payer) => {
                let charge = charge_for(&self.state, &self.script);
                match self.state.store.charge_speech(payer, charge).await? {
                    Ok(charged) => Some((payer, charged)),
                    Err(limit) => {
                        let allowed = match limit {
                            LimitExceeded::RendersPerMinute => u64::from(charge.renders_per_minute),
                            LimitExceeded::DailyCharacters
                            | LimitExceeded::TranscriptionsPerMinute => charge.daily_characters,
                        };
                        return Err(limit_error(limit, allowed));
                    }
                }
            }
            None => None,
        };
        let rendered = self
            .state
            .lifecycle
            .out_of_time
            .run_until_cancelled(self.synthesize())
            .await
            .unwrap_or_else(|| Err(busy("DM is restarting")));
        match rendered {
            Ok(meta) => Ok(Rendered {
                cache_key: self.key,
                meta,
                fresh: true,
            }),
            Err(error) => {
                // Nothing was rendered: the characters are the account's again (the render
                // still counts towards the per-minute limit, which paces retries).
                if let Some((payer, charged)) = &charged
                    && let Err(refund) = self
                        .state
                        .store
                        .refund_speech_characters(payer, charged)
                        .await
                {
                    tracing::warn!(
                        code = refund.code(),
                        "giving back a failed render's characters failed"
                    );
                }
                Err(error)
            }
        }
    }

    async fn synthesize(&self) -> AppResult<AudioMeta> {
        // Until the provider is asked, a render that nobody waits for is not begun.
        let room = self
            .unwanted
            .run_until_cancelled(self.state.speech.render_room(&self.script, self.wait))
            .await
            .unwrap_or_else(|| Err(busy("The request that asked for this speech is gone")))?;
        let speech = self
            .provider
            .synthesize(SynthesisRequest {
                script: &self.script,
                voice_id: &self.voice_id,
                model: &self.model,
            })
            .await?;
        let duration = audio::duration_milliseconds(speech.pcm.len());
        let peaks = audio::peaks(&speech.pcm);
        // A rendering is paid for: one that does not encode is kept as WAV.
        let (file, compressed) =
            tokio::task::spawn_blocking(move || match audio::opus_from_pcm(&speech.pcm) {
                Ok(opus) => (opus, true),
                Err(error) => {
                    tracing::warn!(%error, "speech was not compressed; caching it as WAV");
                    (audio::wav_from_pcm_buffer(speech.pcm), false)
                }
            })
            .await
            .map_err(AppError::internal)?;
        let meta = self
            .state
            .store
            .store_speech_audio(&self.key, &file, compressed, duration, &peaks)
            .await?;
        drop(file);
        drop(room);
        Ok(meta)
    }
}

/// How long one copy's claim on rendering a piece of audio, or a spoken message, outlives that
/// copy; it is renewed while the render runs.
pub(crate) const RENDER_LEASE: Duration = Duration::from_secs(30);

/// Longest a listener waits for a spoken message's render under way elsewhere (a worker in
/// any process, or another listener) before it is told to retry; renders take seconds, the
/// longest scripts a minute or two, and the route is cut at 200 seconds.
const PRE_RENDER_WAIT: Duration = Duration::from_secs(150);
const PRE_RENDER_POLL: Duration = Duration::from_millis(500);
/// How long a listener leaves a pre-render that is due now to the worker about to take it
/// (workers poll every two seconds, and are woken at once) before rendering it itself.
const WORKER_GRACE: Duration = Duration::from_secs(5);

/// The audio of a message for `listener`. A spoken message plays its own rendering: from the
/// cache, or (while a worker or another listener renders it, in any process) as soon as that
/// render lands, or rendered now by this request under the rendering's lease, so it is never
/// rendered twice at once. The sender paid for it when sending, so the listener is never
/// charged for it. A text message is read in its sender's voice, rendered for and charged to
/// the listener.
///
/// # Errors
/// As [`render`] and [`message_speech_source`]; `speech_unavailable` when another render of
/// the same speech is still running after a long wait.
pub async fn message_audio(
    state: &AppState,
    listener: &ActorRef,
    message: &Message,
) -> AppResult<(SpeechSource, Rendered)> {
    let source = message_speech_source(state, message).await?;
    let scope = SpeechScope::Conversation(message.conversation_id);
    let rendered = match &source {
        SpeechSource::Speech { script, pinned } => {
            state.speech.provider()?;
            let key = cache_key(scope, &pinned.model, &pinned.voice_id, script);
            spoken_audio(state, message.id, key, script, pinned).await?
        }
        SpeechSource::Text { script, voice } => {
            let model = &state.settings.speech.model;
            let key = cache_key(scope, model, &voice.voice_id, script);
            render(
                state,
                Some(listener),
                key,
                script,
                &voice.voice_id,
                model,
                Some(RENDER_QUEUE_WAIT),
            )
            .await?
        }
    };
    Ok((source, rendered))
}

async fn spoken_audio(
    state: &AppState,
    message_id: uuid::Uuid,
    key: [u8; 32],
    script: &str,
    pinned: &PinnedVoice,
) -> AppResult<Rendered> {
    let started = tokio::time::Instant::now();
    let deadline = started + PRE_RENDER_WAIT;
    loop {
        if let Some(meta) = state.store.speech_audio_meta(&key).await? {
            return Ok(Rendered {
                cache_key: key,
                meta,
                fresh: false,
            });
        }
        match state
            .store
            .lease_speech_render(
                message_id,
                &key,
                RENDER_LEASE,
                started.elapsed() < WORKER_GRACE,
            )
            .await?
        {
            SpeechLease::Busy => {}
            lease => {
                let store = &state.store;
                let rendering = Box::pin(render(
                    state,
                    None,
                    key,
                    script,
                    &pinned.voice_id,
                    &pinned.model,
                    Some(RENDER_QUEUE_WAIT),
                ));
                let rendered = if let SpeechLease::Taken(lease_id) = lease {
                    tokio::select! {
                        rendered = rendering => rendered,
                        never = store.keep_speech_lease(message_id, &key, lease_id, RENDER_LEASE) => match never {},
                    }
                } else {
                    rendering.await
                };
                if let SpeechLease::Taken(lease_id) = lease {
                    let finished = match &rendered {
                        Ok(rendered) => {
                            store
                                .complete_speech_render(message_id, &key, &rendered.meta)
                                .await
                        }
                        Err(_) => Ok(()),
                    };
                    let released = store.release_speech_lease(message_id, &key, lease_id).await;
                    for outcome in [finished, released] {
                        // The audio is cached either way; the next listener or the worker
                        // sets the record straight.
                        if let Err(error) = outcome {
                            tracing::warn!(
                                code = error.code(),
                                "recording a listener's render failed"
                            );
                        }
                    }
                }
                return rendered;
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(crate::infrastructure::deepgram::unavailable(
                "This spoken message is still being rendered",
            ));
        }
        tokio::time::sleep(PRE_RENDER_POLL).await;
    }
}

/// What listening to a message plays.
#[derive(Clone, Debug)]
pub enum SpeechSource {
    /// A spoken message: its script in the voice pinned on it.
    Speech {
        /// The script.
        script: String,
        /// The pinned voice.
        pinned: PinnedVoice,
    },
    /// A text message read in its sender's current voice.
    Text {
        /// The text as a script (brackets made literal, links read as "link").
        script: String,
        /// The sender's voice now.
        voice: Voice,
    },
}

impl SpeechSource {
    /// The catalog key of the voice.
    #[must_use]
    pub fn voice_key(&self) -> &str {
        match self {
            Self::Speech { pinned, .. } => &pinned.key,
            Self::Text { voice, .. } => &voice.key,
        }
    }
}

/// What listening to `message` plays.
///
/// # Errors
/// `message_deleted` (410), `nothing_to_speak` (404), `speech_too_long` (422) for text over
/// 5,000 characters, or database failures.
pub async fn message_speech_source(state: &AppState, message: &Message) -> AppResult<SpeechSource> {
    if message.deleted_at.is_some() {
        return Err(message_deleted());
    }
    if let Some(speech) = &message.speech
        && let Some(pinned) = &speech.pinned
    {
        return Ok(SpeechSource::Speech {
            script: speech.script.clone(),
            pinned: pinned.clone(),
        });
    }
    let script = plain_text_script(message.text.as_deref().unwrap_or_default());
    if script.is_empty() {
        return Err(nothing_to_speak());
    }
    let characters = script.chars().count();
    if characters > MAX_SCRIPT_CHARACTERS {
        return Err(AppError::refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "speech_too_long",
            format!(
                "This message has {characters} characters to read; DM reads at most {MAX_SCRIPT_CHARACTERS} aloud."
            ),
        )
        .with_hint("Read it instead; listening works for messages up to 5,000 characters."));
    }
    Ok(SpeechSource::Text {
        script,
        voice: account_voice(state, message.sender.id.as_str())
            .await?
            .voice,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_held_in_memory_takes_listeners_places_by_its_size() {
        let speech = SpeechService::default();
        let listeners = |bytes: u64| -> Vec<_> {
            std::iter::from_fn(|| speech.stream_room(bytes).ok()).collect()
        };
        assert_eq!(listeners(0).len(), 64);
        assert_eq!(listeners(256 * 1024).len(), 64);
        assert_eq!(listeners(15 * 1024 * 1024).len(), 8);
        assert_eq!(listeners(u64::MAX).len(), 1, "one always fits");
    }
}
