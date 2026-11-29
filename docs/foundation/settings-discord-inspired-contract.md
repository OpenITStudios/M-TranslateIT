# TranslateIT Settings — Discord-inspired contract (design specification)

Status: SOURCE_AUTHORED / NATIVE_QA_NOT_EXECUTED
Branch: Local
Scope: Settings IA, interaction safety, feature preservation. This is not a claim of runtime capability.

**Later design review (not implemented):** [29 November UI/UX checkpoint](../knowledge/proposals/2026-11-29-ui-ux-design-review.md) records the user-approved simplified Settings/Setup direction and pending My Voice refinement. Source-era descriptions below remain current-source/historical context until authorized implementation; the older target IA is not the latest accepted design.

## Non-negotiable preservation
- Preserve existing Voice & Audio device selection, device validation, virtual microphone route check/repair, microphone test, translation engine and noise suppression controls.
- Preserve transcript appearance, floating caption preferences, diagnostics, voice selection, and existing audio resource locks.
- Do not delete, silently rename, or replace a working action with a mock.
- Do not present simulated hardware, volume control, Push-to-Talk, keybinds, or data management as native functionality.
- Keep Discord-inspired navigation, density, familiar icons and discoverability without copying branding.

## Information architecture

Production source exposes Settings (General, Voice & Audio, Data) and Setup (My Voice) in one sidebar. Back to Home uses guarded Live Meeting navigation; Meeting controls and Ctrl+K are retained. General uses existing transcript/caption preference owners with Display, Auto-scroll, Show during meetings, Click-through, Show captions, and read-only Quick Access. Legacy stored readability and accessibility preferences are preserved; the removed controls are no longer presented. New installs use existing defaults; no automatic migration/reset. Diagnostics remains available on setup/readiness problems in Voice & Audio, and legacy saved feedback review remains in Data. Voice Actor uses the same shell-scoped selection owner as the footer, with confirmed native status and guarded built-in previews. Saved personal voice selection and explicit preview of the verified selected native personal version use the existing native owner; legacy/unverified personal preview remains unavailable. Data provides bounded selective Meeting and native voice version management. Source only; native behavior is not verified.

## Voice & Audio: one page, grouped sections
A. Microphone Input — native input device selection, Windows Default, missing/ambiguous endpoint warnings, microphone test.
B. Incoming Meeting Sound — separate native capture source for meeting audio, not necessarily the user's monitoring speaker.
C. Virtual Microphone / Call Routing — verify selected virtual endpoint, check route and repair setup; do not claim that Discord/Zoom selected it.
D. Monitoring Output — proposed; requires separate native capability validation.
E. Input profile, input/output volume, level meter, Push to Talk — proposed only; require backend audit and native tests.

Current source groups device selection and Virtual Microphone in a single Devices panel, with an inset separator. Microphone and Meeting Audio use equal columns when space permits, and stack in narrow containers. Test microphone stays below its input; Meeting Audio retains its incoming-captions hint. The direct Noise Suppression panel has no Advanced disclosure. Shared semantic panel and select styling defines consistent heading/control alignment. Windows readiness does not prove calling-app selection. Required engine reconfirmation and resource-lock/recovery paths remain unchanged. Device status, selection, refresh, test, check and repair retain existing native authority. Voice Actor and Settings navigation are now source-authored; Data and My Voice workflow remain pending. Source changes do not establish rendered/native acceptance.

## Keybinds (proposed)
- Actions: mute, deafen (if native), Push to Talk (if native), show/hide app, floating captions, optional meeting start/stop.
- Each shortcut has scope (local/global), Record, Clear, Reset, conflict checks, and accessible keyboard feedback.
- Do not bind Start/Stop Meeting by default. Global shortcut registration and conflict handling require explicit native support.
- Never intercept OS-reserved combinations.

## Saved Data (partially source-authored)

Data now shows measured Meetings and Voice Models, remaining saved bytes when present, a separate unavailable Cache cleanup control and an explicit Open Folder action for the verified app data root. VoiceLab creation/recovery data is not treated as disposable; selected voice workspace is separated from personal model sizes. Manage Meetings is now source-authored through the existing archive/catalog owner: explicit selection and confirmation, owned transcript and export groups, active/incomplete/unrecognized data protected, and no external-copy deletion. Manage Voice Models and the Voice Library Delete menu now use the same explicit selection/confirmation owner. Only verified unreferenced native versions are eligible; active, stored, legacy, linked and recovery-dependent versions remain protected. Source recordings, datasets and backups are retained. Native verification remains NOT_EXECUTED.

- Show real on-disk sizes only when backend supplies verified data.
- Distinguish transcripts, export files, cache, diagnostics and settings.
- Per-channel HTML export and delete stay in channel Menu; bulk actions are separate.
- Destructive bulk deletion requires explicit confirmation, exclusion of active resources, and clear result/error.
- Clearing cache must not delete transcripts. No fictional cloud sync or retention guarantees.

## Translation / Transcript
- Translation controls change processing configuration and must respect active meeting locks.
- Transcript controls affect presentation: translated text primary, original secondary, speaker labels You/Other or Person 1 when unidentified, complete timestamp, density and visibility.
- Keep a single source of truth for transcript preferences across Live, Last and saved channels.
- Header Search stays visible; channel Menu is for Export as HTML, Rename, Move, Pin/Unpin and Delete. Do not remove settings access; place presentation preferences in Transcript settings.

## UI and accessibility
- Target desktop sidebar 240–260px; content max 900px; header 56–60px; controls 40–44px.
- Distinguish headings, descriptions, values and warnings. Consistent icon size and text baselines.
- Responsive scroll, no clipped flyouts; keyboard Escape, outside-click, focus restoration, visible focus, meaningful disabled descriptions.
- Device lists show both name and role, selection indicators, Windows Default and unavailable state.

## Acceptance / QA gates
1. Inventory and compare all existing actions before/after (zero unintended removals).
2. Validate each native control with real runtime API, errors and resource-lock scenarios.
3. Test keyboard, focus, popup bounds and long device names.
4. Check viewport widths 800, 1024, 1280, 1440, 1920 and Windows scaling.
5. Verify persistence across restart; failures must not be reported as saved.
6. No visual PASS without screenshots; no native PASS without native test.

## Keybind registration transaction (native implementation gate)

Current state: `src/app/runtime/keybindPolicy.ts` is a non-executing validation policy only. `src-tauri/Cargo.toml`, `src-tauri/src/main.rs`, and `src-tauri/capabilities/default.json` do not yet configure a global shortcut plugin. Do not label a Keybinds editor functional until native hooks and persistence are implemented and verified.

1. **Load:** read a versioned, bounded shortcut configuration from a dedicated native owner. Unknown actions/scopes/chords fail closed; defaults remain unassigned. Do not silently write defaults over corrupt saved configuration.
2. **Prepare:** validate the entire candidate set, check duplicate actions and chord collisions, reject OS-reserved chords, and check action availability. A global shortcut is a capability requiring explicit native registration; a local shortcut must never be misrepresented as global.
3. **Acquire:** attempt to register new global chords before releasing old ones where the OS permits. If acquisition fails, unregister any newly acquired chords and keep the previous working set and persisted configuration intact. For a replacement of the same chord/action, avoid double registration and define idempotent ownership.
4. **Commit:** only persist the candidate configuration after registration succeeds; if persistence fails, roll back newly acquired registrations and restore the old set. If rollback cannot be verified, expose a degraded/unknown state rather than claiming success.
5. **Release:** unregister old chords after the new set is committed, with explicit recovery if release fails; never execute an old and new action for one keypress.
6. **Dispatch:** route shortcut events through the same meeting/audio resource locks as ordinary UI actions. No shortcut may bypass mute/meeting safety. Push to Talk requires key-down/key-up handling and forced release on focus loss, disconnect, or unregister.
7. **Lifecycle:** startup registration, window recreation, app exit, sleep/wake, and OS registration loss must have deterministic cleanup/reconciliation.
8. **Security:** no keyboard event logging, no private transcript content in shortcut diagnostics, no implicit plugin installation or permission expansion.

Acceptance cases: conflicting chord, duplicate action, malformed chord, unsupported action, OS-reserved chord, registration denial, partial acquisition, persistence failure, rollback failure, active meeting lock, repeated keydown, PTT release, app restart and shutdown. Native Windows behavior remains NOT_EXECUTED until the integrated acceptance phase.
