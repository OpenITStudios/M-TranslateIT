---
id: document.foundation.product-overview
class: DOCUMENT
domain: foundation
role: DOMAIN
authority: CANONICAL
lifecycle: ACTIVE
---

# TranslateIT — Product Overview

**Status:** Active Policy  
**Updated:** 2026-11-29

## Purpose

TranslateIT is a Windows desktop application for simple, reliable Indonesian ↔ English translation, primarily for online meetings. Translation completion and safe delivery matter more than feature breadth.

## Core product

### Meeting — required outbound

```text
Indonesian speech
→ finalized Indonesian utterance
→ Indonesian → English translation
→ selected Meeting voice
   ├─ Built-in Male/Female by default
   └─ approved My Voice when selected
→ TranslateIT Meeting Microphone
→ meeting application
```

Two built-in English voices allow day-one use without training. My Voice is an optional high-fidelity upgrade created from the user's authorized recordings.

Alternate **Original Microphone** mode passes physical microphone audio to the same selected virtual microphone without AI. A single Meeting session may switch Original ↔ TranslateIT; native Mute gates both outputs. Source changes never grant permission to reuse stale translated audio. Quick Access provides the same Meeting controls and existing caption window without creating an independent runtime owner.

### Meeting — optional incoming

```text
English Meeting Sound
→ finalized English utterance
→ English → Indonesian translation
→ local translated text
```

Incoming is optional/degradable and must never block otherwise healthy outbound translation.

### Internal translation verification

Direct ID ↔ EN text requests are developer fixtures for isolating model errors
from ASR/audio errors. They are not a standalone application feature.

### My Voice

```text
authorized user voice
→ guided English recordings
→ accept/retry takes
→ verified frozen selection
→ native reference selection and held-out evaluation
→ user preview/approval
→ reusable My Voice reference version
```

No personal model training. Creation/evaluation is exclusive of active Meeting inference. Preserve historic recordings, versions and recovery checkpoints; they are not ZONOS3-compatible models by default.

## Retired direct Codex gateway

The direct Codex Voice translation route is retired. Existing legacy preferences require explicit Local recovery, never silent engine switching or cloud audio. The separately planned Dictate Text/MCP handoff is not a second inference engine or authorization for direct cloud audio. Historical research remains in [Codex Gateway research](../knowledge/proposals/2026-11-01-codex-gateway.md).

## Product locks

```text
Platform        → Windows
Languages       → Indonesian + English only
Translation     → one canonical local native inference runtime; no direct Codex route
Meeting capture → Session Listening
Meeting voice   → Built-in Male/Female or approved My Voice
Incoming        → optional EN speech → ID text
Text input      → internal inference verification only
UI language     → English
Runtime         → local-first after required assets are installed
Distribution    → personal/owned machines
```

Removed/deferred from current product:

- Push to Talk;
- Pause/Resume;
- user-facing Realtime/Quality translation modes;
- user-selectable translation styles including Natural/Formal;
- Meeting Presets, custom Spoken Terms/Preferred Words and ASR/translation bias;
- standalone Text workspace, alternative wording and clipboard-to-caption Quick Translate;
- Document/file translation;
- general History/Saved workspace;
- Audio Studio/broadcast workflows;
- additional language pairs;
- imported-audio/quick-clone My Voice modes;
- multiple normal custom-voice engines/providers;
- partial translated subtitles;
- incoming Indonesian TTS;
- automatic cloud fallback;
- signing/auto-update as current blockers.

## Translation context

The admitted Local route uses one canonical ID ↔ EN native inference pipeline.

```text
Meeting outbound
→ current finalized Indonesian utterance only (no previous translated examples)

Meeting incoming
→ current finalized English utterance only

Internal text verification
→ current input only
```

History/Saved data and incoming participant turns never become automatic translation context; incoming remains context-free.

**Current capability boundary:** Transcript retention is for review/export only, not Meeting Context Memory. Current Meeting has no speaker identification and no Gemini-style continuous speech-to-speech streaming. A native `Live` session means the local session is active; it does not establish that another participant received translated audio. Keep normal Meeting UI minimal and avoid user-facing feature claims without matching source and target-Windows evidence.

Translation priorities:

```text
1. intended meaning
2. names/numbers/dates/units/URLs/versions/technical facts
3. understandable natural target-language grammar
4. no silent incomplete output
```

## Voice principle

Built-in voices and My Voice feed one selected-Meeting-voice contract. There is no normal user-facing voice-engine/provider selector and no silent fallback to another voice when the selected path cannot synthesize safely.

My Voice uses an authorized and evaluated reference with explicit approval. Both built-in and personal references use the same pinned ZONOS3-Mini synthesis engine.

## Current application architecture

```text
Tauri 2 desktop application
├─ Svelte 5 + Vite + TypeScript frontend
└─ Rust desktop/runtime backend
   ├─ one native CUDA inference owner (Qwen3-ASR, Hy-MT2, ZONOS3-Mini)
   └─ independent CPU ONNX speaker evaluation for My Voice
```

Svelte 5 is current architecture, not a future migration target.

## Meeting runtime

Normal lifecycle:

```text
Ready → Starting → Live → Stopping → Ended
```

Only finalized stable utterances become normal translation/TTS/transcript output. Capture may continue while a previous utterance is translated/spoken when safe; translated TTS output remains serialized.

Priority:

```text
Meeting outbound
> Meeting incoming
> internal translation verification
> diagnostics/setup
```

My Voice creation/evaluation/preview is mutually exclusive with an active Meeting rather than entering the live scheduler.

## Stop / close

`Stop Translation` revokes current output authority before capture/work cleanup. Normal minimize does not stop a healthy Meeting. Window close while active uses the canonical Stop path first.

## Privacy / storage

```text
UserData/CacheData             temporary runtime/build data
UserData/LogData               minimal/redacted diagnostics
UserData/SavedProject/VoiceLab approved persistent My Voice actor
```

Raw mic/Meeting Sound/generated Meeting TTS remain temporary by default. Recognized Meeting transcript entries are retained locally in an explicit per-session saved archive until the user deletes that saved transcript; HTML export does not delete its source archive. Archival is not raw audio recording, and retention does not guarantee all spoken audio was recognized. Accepted My Voice takes are retained in the durable immutable recording library; unaccepted recordings and temporary build intermediates remain separate. Creation/Improve must not destroy the previous approved voice.

## UI direction

Normal top-level navigation:

```text
Meeting
My Voice
Settings
```

Meeting uses one state-dependent Start/Stop action, an Original/TranslateIT microphone source selector and contextual setup recovery; finalized dialogue appears when Live. One Quick Access popup exposes contextual Meeting controls and caption visibility without adding a second audio owner. Settings uses categorized Voice & Audio, Meeting Captions and Help sections. All technical internals stay in Help/Diagnostics.

## Proof standard

Source presence is not runtime proof. Product claims require matching evidence:

```text
source/routing → repository/source checks
compile/build  → actual toolchain/build
model/GPU      → matching runtime/hardware
mic/device     → target Windows
installer      → actual install/runtime
clean machine  → clean target evidence
```

See `02-product-requirements.md` and `03-acceptance-scenarios.md`.
