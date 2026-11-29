---
id: document.foundation.product-requirements
class: DOCUMENT
domain: foundation
role: CONTRACT
authority: CANONICAL
lifecycle: ACTIVE
---

# TranslateIT — Product Requirements

**Status:** Active Policy  
**Updated:** 2026-11-29  
**Scope:** Windows local-first Indonesian ↔ English translator; built-in Meeting voices + optional My Voice

This file contains **current law only**. Superseded choices belong in `docs/knowledge/decisions/history-legacy.md`, not as competing active requirements here.

## 1. Product priority

### PR-001 — Primary use case
**MUST:** TranslateIT primarily support simple Indonesian ↔ English translation for online meetings.

### PR-002 — Internal translation verification
**MUST:** Direct text translation remain an internal worker/developer verification mechanism only. Do not expose a Text workspace, navigation entry, setup shortcut or standalone native application command.

### PR-003 — Reliability before breadth
**MUST:** Translation completeness, meaning, safe delivery and truthful readiness outrank extra features/modes.

### PR-004 — Product boundary
**MUST:** Normal top-level product remain `Meeting | My Voice | Settings`.

**NOT CURRENT CORE:** Document Translation, unrelated general chat History UI, Audio Studio, Push to Talk, Pause/Resume, Realtime/Quality user modes, Auto/Casual tone styles, additional languages, partial translated subtitles, incoming Indonesian TTS, imported-audio/quick-clone My Voice, multiple normal voice engines/providers. Session-bound Saved Meeting navigation and Project categories are core organization features, not a new translation runtime. Style selectors, Spoken Terms, Preferred Words, Meeting Presets and Text floating captions are retired from active product behavior.

### PR-005 — Visual identity and desktop hierarchy
**MUST:** TranslateIT use the approved white custom "Ti" monogram on a flat cobalt-blue `#2453D8` rounded square. The canonical vector is `EngineData/Frontend/RustApp/src/components/brand/translateit-ti-approved.svg`. App surfaces, Quick Access, and shipped icon variants must express that same mark; the older speech-bubble and geometric T variants are retired.

**SHOULD:** Desktop UX use familiar, Discord-like interaction principles without copying Discord identity. Use exactly two workspace columns: one persistent left sidebar (approved Ti logo; HOME with Start Meeting and My Voice; RECENT MEETINGS with View All; PROJECTS with user-named categories; persistent bottom user controls) and one main content area. A Meeting channel is created from the native session ID only after a verified Start; one active Meeting remains owned by Rust. Project/category names and pinned state are metadata, not copies or renamed transcript folders. Recent shows every Pinned Meeting above five newest unpinned Meetings, regardless of Project membership. Each Project lists its Pinned members first while preserving the native newest-first order within both groups. Unpin restores chronological position; only the clicked Recent or Project channel entry has an active navigation highlight, while native Live indicators remain independent. View All expands the full Saved Meeting archive within the existing Recent list; opening an archive selects its saved channel without creating a third sidebar. Do not add a separate global icon rail or a third Settings/category sidebar. Settings categories share the existing sidebar, and opening saved conversations replaces the main content rather than stacking cards below Live Meeting. The transcript is the central Meeting content, with distinct left/right bilingual bubbles, original and translation in one bubble, and truthful timestamps. The persistent centered Meeting footer contains one actionable Start (with a one-sentence calling-app setup hint when Ready), Stop Meeting, or Retry Stop, while a single Live Meeting header contains Audio Sent (TranslateIT/Original), one compact More menu for Floating Captions and Quick Access, and one Live status. The existing Transcript heading owns the compact Display selector (Both / Translation); it must not create another full toolbar. Never stack redundant channel/status/toolbars. The bottom-left sidebar user bar contains the verified Voice Actor, one Mute split button with both halves red when muted, audio-device menu and Settings; Deafen is not a product control. Put editable, locally persisted **display-only** transcript preferences (Cozy/Compact spacing, Original/Translation order, timestamp visibility, speaker icons, follow-latest and routine playback labels) and existing persisted floating-caption preferences under Meeting & Transcript. They apply to Live/Last/Saved views and never store conversation content or hide errors; Translation only must reveal the original when a translation is pending/failed; a failed preference save must not claim success. Keep a separate Appearance category for truthful global visual defaults, not fake preference toggles. Group device choices, calling-app microphone instructions and recovery actions by purpose; progressively disclose experimental/infrequent options.

**MUST:** Preserve actionable runtime warnings, uncertain device/save states, Meeting Stop/Retry Stop and audio resource locks on every active-session workspace. A mute control silences the native virtual output, not necessarily physical microphone capture. Browsing Recent Meetings, Project channels, View All / Saved Meeting, Settings or My Voice must not silently terminate a session or hide recovery access. Do not display a participant identity for combined incoming audio, claim app-level delivery from local playback, falsely report readiness or change native audio behavior.

## 2. Platform and runtime

### PR-010 — Platform
**MUST:** Windows is the current supported/validated platform.

### PR-011 — Local-first
**MUST:** After required assets are installed, ASR, translation, Meeting voice synthesis operate without a required cloud speech/translation/voice API.

### PR-012 — No silent cloud fallback
**MUST NOT:** Local failure silently route speech/text/voice data to cloud services.

### PR-013 — One runtime architecture
**MUST:** One Tauri/Rust desktop application, one inference scheduler and one native CUDA owner run Qwen3-ASR, Hy-MT2 and selected ZONOS3-Mini synthesis. The native cutover supersedes production Python inference and personal GPT-SoVITS training; historical data remains protected.

**MUST NOT:** Add a second normal translator/TTS engine, provider router, shell or compatibility runtime merely to avoid solving an integration defect.

## 3. Languages and directions

### PR-020 — Languages
**MUST:** Support Indonesian ↔ English only.

### PR-021 — Internal translation directions
**MUST:** Internal worker fixtures support ID→EN and EN→ID independently of audio, to diagnose the Meeting translation stage.

### PR-022 — Required outbound Meeting flow
**MUST:**

```text
Indonesian speech
→ final Indonesian transcript
→ English translation
→ selected Meeting voice (Built-in or approved My Voice)
→ TranslateIT Meeting Microphone
```

### PR-023 — Optional incoming
**SHOULD:** English Meeting Sound → final English transcript → Indonesian text.

**MUST:** Incoming failure never block otherwise healthy outbound.

### PR-024 — Exclusions
**MUST NOT:** Claim participant identity from mixed/device-level incoming audio.

## 4. First use and readiness

### PR-025 — Minimal setup
**MUST:** First use explain only required concepts: microphone, optional Meeting Sound, TranslateIT Meeting Microphone, selected Meeting voice and local translation readiness.

### PR-026 — Microphone verification
**MUST:** Functionally check an explicit microphone before replacing a known working preference. `Follow Windows Default` preserves default-device intent. A missing pinned mic never silently switches to another.

### PR-027 — Meeting Sound
**MUST:** Meeting Sound represent the Windows output source used by optional incoming. Its failure is scoped to incoming.

### PR-028 — Functional outbound readiness
**MUST:** Readiness verify the actual required local ASR → translation → selected-Meeting-voice synthesis contract, not file presence only.

**MUST NOT:** Missing/failed selected voice silently substitute another engine/voice/cloud path.

### PR-029 — Returning use
**MUST:** Returning users go directly to Meeting with bounded product-level preflight when setup and a selected Meeting voice are available.

## 5. Meeting speech boundary

### PR-030 — Session Listening
**MUST:** One explicitly started continuous Session Listening mode remain the normal capture model.

### PR-031 — Lifecycle
**MUST:** `Ready → Starting → Live → Stopping → Ended` remain the normal lifecycle.

### PR-032 — Final speech truth
**MUST:** Normal translation/TTS/transcript output use finalized stable utterances only.

### PR-033 — Natural segmentation
**MUST:** Segmentation handle natural pauses/boundaries without promoting one historical silence constant into product law.

### PR-034 — Internal tuning
**MUST:** VAD/silence/pre-roll/chunk tuning remain internal.

### PR-035 — Stale-work rejection
**MUST:** Session/generation/utterance identity prevent late old work from producing current output.

### PR-036 — Capture/output coordination
**SHOULD:** Capture continue while a previous finalized utterance is processed when safe. **MUST:** English TTS outputs remain serialized.

### PR-037 — At-most-once delivery
**MUST:** Meeting playback be at-most-once by default; uncertain/partially played output is not blindly replayed from the beginning.

## 6. Translation

### PR-040 — One canonical behavior
**MUST:** Meeting uses one canonical ID ↔ EN translation behavior, not user-selectable model/mode choices.

### PR-041 — Fidelity priority
**MUST:** Preserve intended meaning first, then facts/names/numbers/dates/units/URLs/versions/technical terms, then natural grammar.

### PR-042 — Mixed language
**SHOULD:** Common Indonesian/English code-switching and technical terms remain understandable without a speculative glossary subsystem becoming prerequisite.

### PR-043 — Technical terminology without user bias
**SHOULD:** Preserve established technical terms through the canonical translator. Stored user terminology and Spoken Terms remain inert; they must not enter translation or ASR requests.

### PR-044 — Single translation behavior
**MUST:** Use one natural baseline translation behavior. Do not expose Natural/Formal or other user-selectable style instructions.

### PR-044A — No alternative text generation UI
**MUST NOT:** Expose alternative wording or clipboard-to-caption tools in normal application controls.

### PR-044B — Truthful output and review
**MUST NOT:** Treat EOS/response framing as proof of semantic fidelity. Known prompt echoes, language mismatches and incomplete text must be rejected rather than promoted to spoken audio or a reusable result. A generic warning is not a replacement for quality validation.

### PR-045 — Context asymmetry
**MUST:** Outbound Meeting translation uses only the current finalized Indonesian utterance. Previously committed translations may not become prompt examples.

**MUST:** Incoming Meeting translation remain context-free.

**MUST:** Internal text fixtures remain standalone and not consume Meeting context.

**MUST NOT:** General History/Saved data become automatic model context.

### PR-046 — Complete or explicit failure
**MUST NOT:** Silently truncate source or promote known incomplete generation. Return bounded explicit failure instead.

### PR-047 — Replaceable implementation
**MAY:** Replace the exact translation model/provider when evidence improves quality/latency/memory/package fit, but the replacement stays inside one canonical pipeline.

## 7. Runtime reliability

### PR-050 — No Realtime/Quality split
**MUST NOT:** Expose Realtime/Quality as user modes.

### PR-051 — Latency philosophy
**SHOULD:** Accept bounded post-speech delay when it materially improves complete stable translation.

### PR-052 — Outbound latency metrics and evidence boundary
**MUST:** Keep `outbound_latency_ms` defined precisely as *finalized utterance → first native translated-audio playback callback*. It is a post-finalization diagnostic metric, **not** the complete delay experienced by the speaker or proof of receipt by another participant.

**SHOULD:** Also measure speech onset/end → first translated audio with traceable audio-boundary timestamps. Existing VAD speech-span and trailing-silence estimates must be explicitly labeled **estimated** until sample-accurate capture timing has been proven.

**MUST NOT:** Fabricate zero latency when first playback is missing, double-count scheduler wait included in ASR/translation/TTS stage totals, or treat local playback as Google Meet delivery proof. Compare P50/P95 and quality only on matched, actually executed scenarios.

### PR-053 — Atomic Start
**MUST:** Commit `Live` only when required outbound path, including selected Meeting voice and route, is actually ready. Duplicate Start must not create another session.

### PR-054 — Resource priority
**MUST:** `Meeting outbound > Meeting incoming > internal translation verification > diagnostics/setup`; queues remain bounded. My Voice creation/evaluation/preview is outside this live queue and mutually exclusive with Meeting.

### PR-055 — Bounded recovery
**MUST:** Required outbound recovery remain bounded and owned by the canonical Meeting owner. Newer explicit user action beats stale automatic recovery.

### PR-056 — Stop
**MUST:** Revoke output authority before capture/work cleanup and final ended state.

## 8. Acceleration

### PR-060 — CUDA
**MUST:** Normal AI inference uses the admitted native CUDA device and exact reviewed runtime/model closure; missing or failed CUDA blocks inference.

### PR-061 — GPU scope
**MUST NOT:** NVIDIA GPU be required for app startup merely because Meeting/My Voice may benefit from it.

### PR-062 — CPU truth
**MUST:** Do not claim CPU-only translation support or silently fall back from CUDA. CPU preprocessing, Silero and independent ONNX speaker evaluation remain separate supported roles; Original Microphone and app startup do not depend on AI inference.

### PR-063 — Meeting performance truth
**MUST:** Report impractical CPU/GPU Meeting performance honestly rather than claiming equivalent realtime behavior.

### PR-048 — Built-in voice preview
**SHOULD:** Built-in Meeting voices expose a local preview before selection using their packaged approved reference audio. Preview must not require model inference, Meeting start, or voice replacement.

### PR-049 — Meeting setup disclosure
**SHOULD:** When Meeting is fully ready, the normal screen collapses detailed readiness cards into one concise ready summary. Detailed microphone/voice/route states remain visible when setup needs attention and in Settings/Diagnostics.

## 9. Windows audio

### Canonical Meeting audio topology

```text
SUPPORTED MEETING OUTBOUND (unchanged)
Physical microphone -> Original passthrough or translated English TTS
  -> one Rust-owned CPAL playback -> standard VB-CABLE CABLE Input
  -> paired CABLE Output recording -> meeting application's microphone

NATIVE CAPTURE-ONLY SOURCE CANDIDATE (NOT ROUTED OR INSTALLED)
Same single Rust Meeting output owner
  -> existing worker's 20-ms paced PCM16 mono via authenticated local broker
  -> privileged control session (generation/epoch/sequence)
  -> one Windows recording endpoint: TranslateIT Meeting Microphone
  -> meeting application's microphone
No new render/speaker endpoint and no parallel Meeting engine.

INCOMING (unchanged): physical Meeting Sound -> Windows loopback -> EN/ID captions
```

VB-CABLE remains the only admitted Meeting route and shipped provider. The old paired WaveRT prototype is retained in Git history, not silently selected by friendly-name matching. The new capture-only source is not compiled, signed, installed or accepted on Windows, and no native endpoint discovery or local playback is proof of meeting-app reception.

**Capture-only source contract:** One WaveRT recording endpoint at 48 kHz PCM16 mono; at most eight independent capture readers, each with a separate read cursor; silent underflow and bounded 200 ms ring. A single privileged producer uses versioned METHOD_BUFFERED FILE_WRITE_DATA BEGIN/WRITE/FLUSH/END requests with checked lengths, session generation, source epoch and sequence; all readers observe new producer epochs without draining each other. STOP/Mute/Source Switch revokes queued kernel PCM before acknowledgement, but cannot recall speech already consumed by an external app.

**Security boundary:** Kernel control writes remain SYSTEM/Administrator-only. A source-only privileged Windows service now offers a restricted-rights local named pipe and verifies the caller's user/session, process image and installer-provisioned SHA-256. The non-admin Rust client verifies the SCM service PID before writing, and a 20-ms pacing primitive is available for the existing Meeting output worker. These sources are **not installed, trusted, activated or build-tested**; missing installer-provisioned trust makes the broker reject clients. The broker is never a second voice/Meeting owner. A signed, protected machine installation and native security/WDK/audio acceptance are mandatory before any route switch. No World/Interactive kernel-write ACL or raw-microphone fallback is permitted.

Physical microphone, incoming Meeting Sound and calling-app microphone/speaker remain independent. There is no raw-mic or speaker fallback. Windows endpoint-wide loopback may capture unrelated processes.

### PR-070 — Outbound content
**MUST:** When `TranslateIT Audio` is selected, output only translated English speech from the selected Meeting voice. Raw physical microphone speech must never be an automatic fallback for a failed translation. When `Original Microphone` is explicitly selected, send raw mic PCM directly to the same virtual microphone without AI, ASR, translation, TTS or discretionary processing. The two sources must not be mixed.

### PR-071 — Physical microphone
**MUST:** Physical microphone remain the outbound ASR capture source for the local microphone route. A Meeting explicitly started with Dictate Text receives its outbound source as text under PR-072B.

### PR-072 — Meeting Microphone
**MUST:** Provide a supported Windows microphone endpoint for the calling application. The native product target is one branded capture endpoint; until that target passes native acceptance, the supported VB-CABLE recording endpoint satisfies this capability without being renamed as TranslateIT.

### PR-072A — Simple outbound source selection
**MUST:** One virtual Meeting microphone remain selected in the calling application while users choose between `Original Microphone` and `TranslateIT Audio` inside TranslateIT. Original must be able to Start with only an available physical mic and supported virtual route, without loading translation models. Translation requires its existing AI and selected voice verification. Changing sources during a Live session must reject stale queued speech and release the previous source safely; a failed translation never silently sends Original audio. The selector is not a general audio mixer, device picker, speech effect, or separate Meeting session owner.

### PR-072B — Dictate Text into Meeting

**MUST:** Require the user to select Dictate Text in TranslateIT before Start and to review and submit the Indonesian Dictate transcript in Codex. A local MCP tool may then hand off that transcript as text. TranslateIT performs Indonesian-to-English translation and speech synthesis locally and delivers the result through the active Meeting output. The Dictate Text source does not open TranslateIT's outbound microphone capture and cannot change to or from microphone input while Live.

**MUST:** Admit only a bounded, non-empty transcript from a locally paired sender bound to that Meeting generation and source epoch. Reject duplicate submission identifiers and stale or muted submissions. Stop revokes pairing and interrupts pending work before acknowledging completion. The receiver must not expose a standalone translation, session control, arbitrary execution, or raw-audio operation. Text submitted through Codex follows its existing usage and privacy controls. TranslateIT does not send audio, transcripts, or archives to Codex and requires no API key or billing integration for this source.

### PR-073 — Missing route
**MUST:** Missing route block required outbound Start/delivery with clear Setup Needed recovery; stale queued speech is not dumped after recovery.

### PR-074 — Incoming separation
**MUST:** Incoming use Meeting Sound and remain optional/degradable.

### PR-075 — Own-TTS suppression
**MUST:** TranslateIT's own TTS not become incoming translation. If safe incoming suppression cannot be maintained, degrade/disable incoming rather than required outbound.

### PR-076 — Incoming truth
**MUST NOT:** Invent speaker/participant identity.

### PR-077 — Incoming freshness
**MUST:** Prefer current comprehension over unbounded old subtitle backlog. Automatic mid-session default-device rebind remains outside current scope.

### PR-078 — Audio lane isolation
**MUST:** Meeting Start reject a resolved spoken microphone that is the same Windows recording endpoint carrying the translated virtual Meeting Microphone. Optional incoming capture **MUST NOT** bind to the virtual TTS playback endpoint, including when it is the Windows default speaker. Losing optional incoming must never cancel otherwise healthy outbound translation.

### PR-079 — Display-name collision safety
**MUST:** In the pinned CPAL name-based runtime, audio discovery and stream preparation agree: duplicate endpoint display names cannot be treated as one usable pinned device. Never silently choose the first same-named input, meeting-sound output or virtual playback endpoint. Stable Windows endpoint-ID migration remains a separate native compatibility and dependency decision.

## 10. Internal text verification only

### PR-090 — Application boundary
**MUST NOT:** Expose standalone Text translation in navigation, setup, settings or registered native app commands.

### PR-091 — Developer entry
**MUST:** Exercise current-source-only text through canonical native inference and existing quality/fixture tools, not a hidden application workspace.

### PR-092 — Result safety
**MUST:** Internal translation checks preserve direction and require complete output/EOS; they do not replace speech-flow acceptance.

### PR-093 — Size truth
**MUST NOT:** Silently truncate internal text fixtures. Preserve the native runtime's bounded input/output/failure contracts.

### PR-094 — No application Text state
**MUST NOT:** Retain standalone Text UI caches, editable panes or direction preferences in application settings.

### PR-095 — Quick Translate
**MUST NOT:** Expose clipboard-to-caption Quick Translate, alternative wording or a background clipboard watcher.

## 11. Privacy and storage

### PR-100 — Meeting archive scope
**MUST:** Meeting uses a session-specific local archive for recognized transcript entries, not a general conversation History service or automatic translation context.

**MUST:** Original Microphone and TranslateIT Audio each create a session archive before microphone capture. If archive creation or the writer cannot begin, native Meeting Start must reject Live and perform bounded rollback; Original does not require ASR, translation or TTS.

### PR-101 — Temporary audio and retained recognized text
**DEFAULT:** Microphone/Meeting Sound audio, generated TTS, transient Live/review buffers and unfinished My Voice work remain temporary. Do not treat saved recognized text as a raw-audio recording.

**EXCEPTIONS:** Recognized Meeting turns and their translation/delivery/timing updates are saved automatically in an isolated local archive. Archives persist across Stop, restart and HTML export until explicit saved-session Delete. Explicitly accepted guided My Voice recordings have separate retention under PR-106. No cloud history, background microphone recording or use of saved turns as AI prompt history is authorized.

### PR-102 — Diagnostics privacy
**MUST:** Diagnostics remain minimal/redacted; no full conversation/raw audio logging by default.

### PR-103 — Storage roots
**MUST:** Preserve `CacheData` as temporary workspace, `LogData` as redacted diagnostics, `SavedProject/VoiceLab` as approved personal voice/accepted recording storage, and `SavedProject/Transcripts/Sessions` for recognized Meeting archives. Explicit offline HTML exports use `SavedProject/Transcripts/Exports`. Retain legacy take compatibility; `VoiceLab` remains storage vocabulary only.

### PR-103A — Meeting channel / Project organization
**MUST:** Keep the immutable native Meeting `session_id` and the existing Saved Transcript archive as the only conversation authority. Auto-create a visible channel only after a successful native Start; never create a second session on navigation or duplicate a transcript when a Meeting appears under Recent, Saved Meeting or Project. Saved Meeting includes all retained sessions; Pin is an organizational marker, not the archival write trigger.

**MUST:** Persist user-visible names, pinned state and one-level Project categories independently of transcript bytes with a versioned, bounded local native catalog, stable IDs, serialized writes and stale-revision rejection. Legacy archives without catalog entries remain accessible under generated titles; damaged metadata must not silently erase archive content or authorize mutation. Rename/Move never changes transcript paths. Deleting a Project uncategorizes its sessions without deleting transcripts. Explicit session deletion must disclose incomplete metadata cleanup.

**MUST:** Recent Meetings derive the newest-first archive from disk after restart, independently of Project assignment; show every pinned archive plus at most five unpinned recent archives. View All expands the full Saved Meeting archive within Recent. The most recent stored session remains the native Last Meeting, unaffected by Pin order. Start/Stop/Retry Stop remain Rust-owned and available when browsing any channel, including cleanup-incomplete states. Project category actions are explicit and reversible except confirmed Delete Meeting; previously completed HTML exports remain separately user-owned.

### PR-104 — Saved Meeting archives and bounded review
**MUST:** Each Meeting has one unique archive, including a Meeting without recognized entries. Both output-source choices must fail closed if required archive creation fails. Live and Last Meeting remain bounded in-memory views (up to 240 displayed entries; at most 4,096 turns or 8 MiB in the active store) and do not define archive completeness.

**MUST:** Archive writes use the existing bounded background queue (256 records, 128 MiB estimated pending bytes). This is a producer-memory budget, not a disk quota or unlimited retention guarantee. Source-first recognized entries and subsequent translation/delivery/timing states are retained locally; failure or dropped records must be disclosed where observable. A finish receipt checks the count of saved entries, not whether all speech was recognized or whether stored content is tamper-authentic.

**MUST:** Saved Meeting (selected via Recent or Projects, with View All expanding Recent) explains local retention and explicit deletion. Copy displayed respects the active search, while HTML export remains the complete available archive. Only explicit Delete removes the selected archive and its matching last-session in-memory review; previous completed HTML exports remain separate. New Meeting, Stop, app restart and manual HTML export must not erase earlier saved archives. Raw microphone audio is not retained in these archives.

**MUST:** Saved Read Preview is capped at 240 entries/4 MiB encoded JSON and HTML Preview at 12 entries/512 KiB encoded JSON. Oversized previews must fail clearly, not silently truncate additional records. Full user-triggered HTML export reads all available validated disk entries, only after active session ownership is revoked and that session's writer has finished. Interrupted storage and partial HTML output must be reported truthfully; stale app-created unpublished HTML partials may be cleaned on a subsequent explicit export without deleting source archives or completed HTML files.

**MUST:** Preserve immutable recognized source before translation, independently track translation and delivery, and show failed or stopped translation as unavailable instead of inventing translated text or audio. Reject stale post-Stop completions. Pending turns already evicted from memory may remain pending in raw saved JSON; the stopped reader presents those as unavailable rather than mislabeling their persisted status.

### PR-105 — Legacy translation feedback compatibility
**MUST:** New local translation issue reports are no longer collected. Preserve the existing storage key and any historical report data without automatic migration, rewriting or deletion. Show Past translation issue reports only when data exists or storage cannot be verified.

**MUST:** Keep bounded review and explicit copy/export and confirmed clearing of historical reports. Distinguish unreadable or unverified data from empty storage; do not claim malformed records were verified or silently clear them. Historical reports must never become automatic model context or be uploaded.

### PR-106 — Durable accepted My Voice recordings
**MUST:** Once the user explicitly accepts a guided take, preserve an immutable, verified on-device copy tied to the exact guided line and transcript before replacing an older active take. A new take of the same line must not delete a prior saved version. A failed archive verification must be reported as an unsuccessful save, not hidden or presented as protected.

**MUST:** Legacy recording migration only copies and verifies recognized source files, including interrupted `.wav.previous` recovery backups when present. Never delete, rename or silently reinterpret originals during migration. Unknown, corrupt, unpaired or unverified files remain visible as attention, not claimed protected.

**MUST:** Keep durable user recordings distinct from temporary reference-evaluation work, historical training artifacts, Meeting audio and transcripts. No automatic network upload, automatic garbage collection of accepted takes, or voice-audio diagnostics logging. Backups/export and user-directed deletion require their own explicit, verified interfaces before being described as available.

### PR-107 — Immutable My Voice datasets and voice versions

**MUST:** Before native creation/evaluation, freeze the exact authorized selected guided recordings and transcripts in the existing content-addressed dataset manifest; verify the accepted-take archive identities. Preserve prior approved versions, incomplete stages and historical recovery objects.

**MUST:** Newly approved native versions retain the verified reference and native profile as immutable, hash-verified objects tied to their review and frozen dataset where available. Historical GPT/SoVITS packages retain their original identities and bytes; unknown lineage must not be invented.

**MUST NOT:** Automatically activate, reinterpret, overwrite or delete historical versions/checkpoints. A saved inference version is not a resumable training checkpoint.

### PR-108 — Saved personal voice version selection

**MUST:** List immutable saved versions without claiming full integrity from metadata. Verify the exact native profile, reference and version receipt before explicit selection. Historical/unsupported versions remain protected; never activate legacy training weights as native references.

**MUST:** Use existing resource authority; block selection while Meeting, recording, creation/evaluation or preview owns resources. Preserve previous approved voice, guard atomic replacement and invalidate outbound readiness after successful selection.

**MUST:** Incomplete transactions, invalid hashes and uncertain responses block unsafe changes. Distinguish catalog visibility from verified selection/playback.

### PR-109 — Improve My Voice using earlier accepted recordings

**MUST:** Use a bounded explicit subset of immutable, hash-verified authorized recordings, exact guided IDs/transcripts and existing reference-evaluation rules. Freeze archive identities so a later accepted take cannot replace the evaluated input.

**MUST:** Keep prior recordings and approved voice versions intact. Require native held-out evaluation and explicit review/approval before saving or selecting a new version. Failure, cancellation or rejection must not replace the selected Meeting voice.

**MUST NOT:** Describe reference evaluation as training/resume or claim quality improvement without matched evidence.

## 12. My Voice and built-in voices

### PR-110 — My Voice workflow

**MUST:** authorized recording → replay/accept/retry → verified frozen selection → native reference selection/evaluation → review/approve → save. No personal training or automatic selection.

**MUST:** Preserve the existing recording, creation/evaluation, review, library, version and backup owners. Current presentation follows the [accepted UI design checkpoint](../knowledge/proposals/2026-11-29-ui-ux-design-review.md). Show verified recording eligibility and native-confirmed progress, not estimated compute time or fake quality. Keep eight held-out listening checks and explicit approval. Preserve previous voices, resource locks and source of readiness truth; do not create a second engine or controller.

### PR-111 — Authorization
**MUST:** Require confirmation that native reference creation/evaluation uses the user's voice or an authorized voice.

### PR-112 — Guided source truth
**MUST:** Application-provided English lines supply exact transcripts; do not add ASR merely to label known guided recordings.

### PR-113 — Quality-controlled takes
**MUST:** User can replay/accept/retry and build-time checks reject unusable takes.

### PR-114 — Quality-first native reference evaluation
**MUST:** My Voice uses the pinned ZONOS3 reference route, native held-out evaluation and independent CPU ONNX speaker evaluation. No personal model training on any product path.

### PR-115 — No arbitrary quality constant
**MUST NOT:** Treat recording minutes, wall-clock computation or similarity score alone as proof of a good actor.

### PR-116 — Held-out evaluation
**MUST:** Evaluate unseen English lines and require user listening/approval before promotion.

### PR-117 — Native baseline
**MUST:** Establish accepted native engine quality before optional export/quantization optimization.

### PR-118 — Atomic rebuild promotion
**MUST:** Keep previous approved actor until a new build completes evaluation and explicit approval.

### PR-119 — Selected Meeting voice
**MUST:** Meeting use one selected voice contract through the canonical local runtime: either a packaged built-in voice or an approved My Voice actor. Start must obtain bounded functional selected-voice readiness before `Live`.

**MUST NOT:** Run My Voice creation/evaluation/preview concurrently with active Meeting.

**MUST NOT:** Change the selected Meeting voice during a live/starting/stopping Meeting, including approving a newly evaluated My Voice actor. The native approval transaction must reject the change without replacing the current actor; the UI must show a recoverable Stop Meeting instruction.

### PR-120 — My Voice guided recording choices
**MUST:** Preserve the exact authored English sentence and stable numeric identity of all guided lines 1–600; accepted recordings, migration and dataset snapshots must never silently change or relabel their original transcriptions. Held-out IDs 1001–1008 remain reserved.

**MUST:** Keep the 600 authored English prompts available through the existing three reading levels (Short Conversations, Natural Conversations, Detailed Explanations), search and bounded pagination. The normal recording flow offers a single sentence and Record/Replay/Accept/Retry/Skip. Reading level is a navigation aid, not a model-quality grade or completion target. Retain historical focus and coverage metadata for compatibility; do not require a focus filter, training coverage or completion of the library.

**MUST:** Native creation remains bounded to 128 accepted takes per build, with at least two distinct eligible 3–10 second references, actual native evaluation and explicit human review/approval. Beyond the cap, use an explicitly selected bounded subset from saved recordings. Do not reinstate the retired five-group or one-minute training requirements.

### PR-121 — Retired text-derived phonetic recommendations
The former dictionary-derived sound-pattern recommendation system is retired from the active product. Its source is recoverable at [9611b03](https://github.com/OpenITStudios/M-TranslateIT/tree/9611b03571c58fb3626721e21bd197b71b56a64d). Do not generate or display phonetic coverage as a requirement or quality score. Preserve actual recording quality checks, exact transcripts, reference selection, held-out evaluation and explicit approval. No new ASR/G2P model, dictionary or network service is authorized.

### PR-122 — Explicit portable My Voice backup and additive restore
**MUST:** Offer user-initiated local/offline backup creation to an existing chosen destination directory, in a new unique child folder. Include the durable, immutable Recording Library, DatasetSnapshots, TrainingLineage, and VoiceVersions; first preserve any current or separately saved personal actor and protect recognized legacy accepted takes. Do not include temporary Meeting recordings, Meeting transcripts, diagnostics, personal credentials, cache-only build intermediates, or unrelated files.

**MUST:** Use a portable versioned manifest with safe relative filenames, bounded file sizes/counts, SHA-256 of copied bytes, complete reference checks, and a committed/verified export folder. Unknown, missing, corrupt, unrecognized, symlinked or unfinished archive objects prevent a misleading success notice. Keep failed partial staging for explicit recovery rather than automatically deleting user data.

**MUST:** Support read-only backup verification separately from restore. Restore may only merge immutable archived objects after complete source verification and an explicit authorized-voice confirmation. Existing identical objects remain untouched; conflicting existing objects cause a failure before import writes. Never overwrite the current Meeting voice, select an imported model automatically, silently remove old versions, or erase original recordings.

**MUST:** Label integrity verification accurately: a self-contained SHA-256 manifest does not prove authenticity of an untrusted backup. Explain that a backup on the same disk does not protect against disk failure; restoration and voice usability on another Windows device still require target-Windows validation. The native desktop may initially require copying an absolute destination/folder path while a later native folder picker is evaluated without a second storage authority.

**MUST NOT:** Automatically sync My Voice content to a remote/cloud service. Never claim device-level recovery or backup durability before a real cross-path restore has been executed and verified on the target platform.

### PR-123 — Preserve historical training checkpoint recovery

**MUST:** Preserve recognized historical GPT/SoVITS checkpoint candidates, their frozen dataset and configuration identities before touching old work areas; failed verification must not clear or overwrite originals. Keep TrainingRecovery separate from approved VoiceVersions; existing explicit backup/restore protection remains.

**MUST NOT:** Reactivate training, unsafe tensor loading, automatic resume, or present a historical checkpoint as native inference readiness.

### PR-124 — Strict read-only training-resume admission (retired)
### PR-125 — Strict worker-origin checkpoint load acknowledgment (retired)
### PR-126 — Opt-in spawned SoVITS child-origin resume probe (retired)
### PR-127 — Developer-only GPT Lightning worker restore probe (retired)

The former training/resume execution requirements are retired with the native cutover. Historical requirements are preserved at the [previous exact revision](https://github.com/OpenITStudios/M-TranslateIT/blob/40986ea7d4f1c2f59cd5e7ed17887207ed8788f9/docs/foundation/02-product-requirements.md). No new probe, trainer or fallback is authorized. PR-123 continues to protect user data.

## 13. UI

### PR-160 — Navigation
**MUST:** Meeting | My Voice | Settings.

### PR-160A — One on-demand Quick Access
**MUST:** Quick Access is one small, single-instance popup for in-meeting controls; do not maintain parallel Quick Nav/Quick Actions/Command Palette panels or replicate Sidebar lists. The UI exposes only truthful microphone status, Original/TranslateIT source selection, independent Mute/Unmute, Floating Captions Show/Hide and Start/Stop (with Stop confirmation). Mute is not a third source.

**MUST:** One native Meeting authority owns every source/action, with duplicate transitions blocked. Mute must silence both Original PCM and translated TTS at the native output callback; reject stale TTS across mute/unmute, clear raw PCM buffered while muted, and preserve source selection while muted. The pre-Start selection is one native preference shared by Meeting and Quick Access.

**MUST:** Quick Access Caption status reflects actual native caption window visibility, not only stored preferences. The main-window caption owner handles Show/Hide; requests from Quick Access cannot replace active caption text with empty popup-local data. A failed source switch stays visible with a clear recovery action; the popup does not claim success until native state confirms it. Hiding the popup never stops the microphone.

**SHOULD:** The popup is initially hidden, opens from the header, in-app Ctrl+K or the Windows tray, and dismisses on Esc, loss of focus, or confirmed successful action. Position it within the active monitor work area and away from the default bottom-center floating caption. These are triggers to the same popup, never separate menus.

**MUST:** A missing tray is not an application startup blocker. Exit/Stop logic must not leave the popup running after the main application closes. No global shortcut dependency/toolchain change without its own compatible validation.

### PR-161 — Default workspace
**MUST:** Meeting is default workspace.

### PR-162 — Meeting Ready
**MUST:** Show only one primary Meeting control: Start when the selected outbound source is ready, Stop while active, or an appropriate single recovery action when blocked. The Meeting page may show exactly one two-choice outbound source selector (`Original Microphone` / `TranslateIT Audio`); this is not a device selector or preset. Show finalized chronological conversation when translation is active. Do not expose device pickers or Meeting presets on the main Meeting page.

### PR-163 — Meeting Live
**MUST:** Emphasize the currently selected outbound source, its truthful Live status and a single Stop control. For TranslateIT, show finalized chronological transcript and translation activity. Original passthrough must not be presented as AI translation or incorrectly claim finalized translated text.

**MUST:** Present the conversation as chat bubbles: `You` on the right and `Person 1` on the left, using one shared presentation for Live and Last Meeting review. Show original language/text, translation language/text, and recorded timestamp.

**MUST NOT:** Claim that `Person 1` identifies one actual participant. It labels the combined incoming Windows output audio until speaker diarization exists and is validated. Do not invent `Person 2` or `Person 3` based on mixed audio.

**MUST:** Display the session's date/time rather than an ungrounded global Meeting 1, 2, 3 counter; manual export folders must preserve distinct session identities.

### PR-164 — Settings
**MUST:** Use left navigation for Voice & Audio, Meeting Captions and Help; retain device selection/probe only under Settings. My Voice creation remains on My Voice. Technical diagnostics belong in Help.

### PR-164A — Meeting Presets retired
**MUST NOT:** Offer, suggest, automatically apply or mutate Meeting Presets in the active product.

**MUST:** No legacy preset-apply command may remain registered or callable. Existing local preference data must not be erased automatically.

### PR-165 — Vocabulary
**MUST:** Normal users see product states such as Ready, Live, Setup Needed, Unavailable, Checking, Training, Needs Review rather than internal runtime vocabulary.

### PR-166 — Familiar interaction
**MUST:** Keep direct source/target/action/result relationships and calm healthy states; emphasize warning/recovery only when action is required.

## 14. Lifecycle

### PR-176 — Long-session bounds
**MUST:** Memory, queues, temp artifacts, threads and handles remain bounded.

### PR-177 — Minimize
**MUST:** Minimize/hide does not stop a healthy Meeting.

### PR-178 — Safe close
**MUST:** Closing active Meeting uses canonical Stop before destruction.

### PR-179 — Sleep/hibernate
**MUST:** Power transition invalidates active output authority; no automatic old voice replay after wake.

## 15. Packaging

### PR-140 — Distribution
**MUST:** Controlled Windows users/owned machines are the current distribution boundary.

### PR-141 — One setup experience
**MUST:** One user-facing Setup owns install/repair flow.

### PR-142 — No developer setup for users
**MUST NOT:** Installed users manually operate Python/pip/env vars/repository checkout/core-model placement/GPT-SoVITS tooling.

### PR-143 — Controlled packaged assets
**MUST:** Release inputs provide required helper/runtime, ASR, bidirectional translation, selected-voice inference assets, My Voice build assets and Meeting route support. Built-in LibriSpeech/OpenSLR references retain CC-BY-4.0 source/attribution metadata.

## 16. Evidence / release gate

### PR-180 — Source is not live proof
**MUST:** Static source/config never be reported as target runtime/device/model success when that context did not run.

### PR-181 — Acceptance boundary
Target-capable acceptance remains scenario-specific and includes as applicable: physical microphone capture, final ASR, ID→EN and EN→ID translation, built-in voice Meeting use, My Voice train/evaluate/reuse, Meeting Microphone delivery, optional incoming behavior, Stop/Close, end-to-end latency/stability, internal translation fixtures, install/runtime and clean-machine behavior.

No arbitrary quality/latency threshold is invented without relevant evidence.
