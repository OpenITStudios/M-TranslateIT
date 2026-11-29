---
id: document.knowledge.proposal.ui-ux-design-review-2026-11-29
class: DOCUMENT
domain: knowledge
role: GUIDE
authority: REFERENCE
lifecycle: ACTIVE
---

# TranslateIT UI/UX design review — 29 November 2026

**Work: Desktop UI/UX simplification / Settings and My Voice. Unreleased; source implementation and proof checkpoint.** User explicitly requested preservation in Git before the chat ends. This document is not a production implementation, release, new progress ledger or permission to change native behavior. Historical design baseline was [Local baseline f53be8d](https://github.com/OpenITStudios/M-TranslateIT/commit/f53be8d476141b1d53047cfa0bda1c17f58c7458). Existing [Settings contract](../../foundation/settings-discord-inspired-contract.md) and [desktop consistency standard](../../foundation/desktop-ui-consistency-standard.md) describe the source-era constraints; this review records later user decisions. English UI, Indonesian discussion.

## 1. Status and continuity

**Integrated UI/UX source checkpoint:** Accepted Meeting/shell, Settings navigation, General, Voice & Audio, My Voice Record/Create/Review & Save, version name/details and selective Data management are implemented in source. This final scoped pass reconciles UI/bridge/native registrations, protects prior transcript-only deletion roots, keeps Manage receipts visible after partial results, moves bounded voice listing off the UI dispatcher, refreshes native selection after preview and permits explicit Rename to supersede only a valid abandoned name stage. No new engine, schema, polling, dependency, release or native execution. Authored focused regression contracts; build, tests, native playback, visual rendering and Windows validation NOT_EXECUTED. Cache clearing deliberately remains disabled as approved; legacy or unverifiable voice versions and ambiguous recovery data remain protected. This is scoped source completion, not product/package release readiness; existing native/payload/model quality and no-cloud holds remain. Historical increments below are not outstanding tasks unless identified here.

**Implementation increment 7:** Voice & Audio Preview Voice now supports the exact selected approved native personal version. The command verifies its marker, immutable reference and current reviewed model pins, then reuses the existing VoiceLab generation, scheduler, synthesis and cleanup. A bounded WAV is returned directly for local UI playback; no new cache file, approval, selection or inference owner. Built-in preview is unchanged; legacy or unverified personal identities remain unavailable. Navigation discards a stale response; generation remains owned until native completion. Existing Data deletion contract fixtures updated for the explicit owner. Source only; build/tests/native NOT_EXECUTED.

**Implementation increment 6d:** Settings Data and each Voice Library Delete menu use the same Manage dialog and native version deletion owner. Only verified native reference versions with no selected/stored or lineage dependency are eligible; legacy, linked, incomplete and uncertain versions remain protected. Deletion rechecks identity, resource and backup guards, exact owned file set and receipt, and never removes source recordings, datasets, checkpoints or external backups. No new storage schema or dependency. Source only; tests/build/native NOT_EXECUTED. Personal voice preview and integrated review remain open.

**Implementation increment 6b:** Manage Meetings lists bounded groups of owned transcripts and app-generated HTML exports, including export-only groups. Existing catalog provides names. Active, unfinished, linked, unknown or unverifiable groups are protected. Explicit selection and confirmation use one reusable Manage dialog; backend rechecks each exact ID under the saved-session guard and deletes only recognized files and empty owned directories. External copies and old transcript-only Delete semantics are preserved. Partial results remain truthful and storage/sidebar reconcile. Voice model management and saved personal playback remain pending. Source only; tests/build/native NOT_EXECUTED.

**Implementation increment 6a:** Data uses the shared Settings panels for Storage, Cache and Data Location. The existing inventory measures owned Meeting transcripts/exports, saved personal voice data and protected VoiceLab creation data without double-counting the selected voice workspace. Other saved bytes remain visible when present; shipped assets and external backups are excluded. Cache is explicitly unavailable for clearing; no recursive deletion or inferred disposable bytes. Open Folder uses the established app data root, no caller-supplied path. Manage dialogs, safe selective deletion, saved personal preview and integrated acceptance remain pending. Source only; tests/build/native NOT_EXECUTED.

**Implementation increment 5b:** Save Voice and Rename Voice now use one bounded display-name sidecar keyed by the immutable version folder. Receipt and model bytes remain unchanged. Backup includes optional names; restore imports missing names and keeps existing valid local names while preserving strict conflict checks on immutable payloads. Voice Library, Details, and native selected voice presentation share the saved name. A model save that succeeds but cannot persist its name is reported separately; no false name success. New backups containing display-name metadata require the updated reader; old backups remain readable. Delete and Data management remain pending; source only, tests/build/native NOT_EXECUTED.

**Implementation increment 5a:** ActorVersionPage projects receipt payload size (not shared inference runtime/storage total). Native selected-version ID is projected through existing build status and shared MeetingVoiceSelection; legacy exact identity remains unverified absent an explicit fingerprint check. Voice Library has a flat Details dialog and exact native `In use` indicator; fallback labels derive from version IDs. No modification of immutable receipts, package files or backup schema. Rename, name on Save, portable mutable display metadata, and Data deletion remain pending. Build/tests/native NOT_EXECUTED.

**Implementation increment 4b:** Create and Review & Save source authored. The existing native approval command now accepts explicit `saveConfirmed` plus the current `reviewId`; it no longer requires listening receipts or a human quality claim. Rust still verifies the complete eight-line manifest, model pins, completion receipt, authorized frozen dataset, reference/sample digests and resource locks, and preserves a new version without changing the selected Meeting actor. UI offers Line-labelled optional previews and handles `native_saved` by returning to the library. No name input until persistent model metadata is implemented. Existing automatic evaluation rules remain unchanged. Build/tests/native NOT_EXECUTED.

**Implementation increment 4a:** My Voice now opens its saved-version library; the duplicate Choose Voice workspace is removed. Creation uses the existing recording/build owner, permission dialog and Record/Microphone/Progress/Saved Recordings composition. Archived recording rows use fixed columns and selected duration, with consent only when Improve Voice is requested; verified version IDs and existing backup/restore remain. Existing evaluated candidates can be resumed from the library; unfinished/unknown operations stay protected. Library version/backup work blocks incompatible creation actions. Rename, model metadata, exact active-version labels across reloads, optional final playback approval and Data deletion remain pending. Stage 2/3 native semantics are unchanged. Tests/build/native NOT_EXECUTED.

**Implementation increment 3:** Voice Actor panel before Devices and shared selection owner with sidebar. Native status, replacement confirmation, saved personal selection and built-in audio preview reuse existing APIs. Direct saved personal model preview is not exposed because no existing command supports it. No native change or background polling. Remaining: My Voice workflow, optional-playback approval contract, safe Data and metadata, integrated review. Tests/build/native NOT_EXECUTED.

**Implementation increment 2b:** General now contains Display (three choices), Auto-scroll, Floating Captions (meeting visibility, click-through and Show captions), and Quick Access read-only shortcut. Existing persisted presentation/accessibility preferences are preserved; new installs use existing defaults. No implicit reset or persistence schema migration. Voice Actor, Data management and My Voice remain pending.

**Implementation increment 2a:** Settings/Setup navigation and guarded Back to Home authored; Diagnostics is contextual in Voice & Audio, legacy feedback remains in Data. Existing preference editors still present; their simplification and Voice Actor panel are next. No runtime change.

**Implementation increment 1:** shared Settings panel/select styling, Devices with Virtual Microphone and direct Noise Suppression authored; all original device/repair/engine gates retained. Voice Actor, navigation, General, Data and My Voice remain pending. Build, tests and native validation NOT_EXECUTED.

- Accepted design direction: compact Discord-inspired shell, Settings navigation, simplified General, grouped Voice & Audio, Data/selective-delete design, My Voice under Setup, Voice Library landing and dedicated creation workspace.
- Source already contains earlier shell, sidebar, meeting and Settings refinements; the last flat Settings layout was visually rejected. Prior source changes are not native acceptance.
- Not implemented at baseline: final Settings restructure, Voice Actor panel, Setup route, General defaults, new storage partitions and selective management actions, revised My Voice UI. Existing runtime locks, no-cloud, CI and test holds remain.
- Historical baseline: the earlier Polished Preview was superseded by the approved amendments in section 8. Current production rendering has not been verified in Windows.
- Scoped source work ends with the integrated checkpoint above; later grouped local acceptance is separately authorized, not an automatic test request.

## 2. Shared visual and Meeting decisions

Keep TranslateIT's original Discord-inspired dark palette, blue accent, actual Lucide icons, original brand and runtime architecture. Reuse existing tokens and one shared styling owner. Header 60px; sidebar 248px (224px responsive); footer/Meeting dock aligned 70px where both exist; no fake Settings/My Voice dock. Preserve active Meeting/Stop Needed recovery, alerts, keyboard focus and audio resource locks. Live Meeting has one main Start/Stop/recovery action. Saved Meeting retains pinned toolbar, direct Export HTML, More actions, loaded-turn search/copy versus complete disk-backed export; preserve warnings and data ownership. No duplicate actions or false archive completeness.

Adapt LazyTester quality principles, not palette or product-specific functionality: semantic 1px separators, 4/8/12/16/24px spacing, 16–18px icons, 8px icon/text gap, 40–44px controls, 16px dropdown-arrow right inset, 14px labels, 12–13px helpers, consistent panel padding. Optical center alignment through fixed icon boxes and SVG block alignment; no baseline drift. Visible focus, contrast, flexible wrap without overflow, long labels, loading/error/locked states. Keep header icons, original controls and panel styling; no generic dashboard, nested cards or redundant text.

## 3. Settings (accepted direction)

Header **Settings** with **Back to Home** on the right, through existing guarded navigation to Live Meeting without stopping active sessions. Remove duplicate sidebar Back to Meeting. Replace Settings-only ellipsis (currently Quick Access), preserve Meeting menus, global recovery and existing Ctrl+K handler. Sidebar:

```text
SETTINGS
  General
  Voice & Audio
  Data
SETUP
  My Voice
```

No separate Help & About, Appearance or Keybinds pages. Contextual diagnostics/recovery remain reachable; no silent removal of actual functions. My Voice stays within Settings, not primary Meeting navigation. Voice selection in quick footer and Settings uses the same owner, not duplicate state. Preserve recording/navigation guard, focus and cancellation.

### General

| Panel | Visible controls |
| --- | --- |
| Transcript | Display (Original first / Translation first / Translation only), Auto-scroll |
| Floating Captions | Show during meetings, Click-through (Allow clicks through captions.), Show captions |
| Keyboard Shortcuts | Quick Access · Ctrl + K |

One aligned row per setting, header icons, original bordered panel, short English copy. Combine existing textMode/textOrder coherently; preserve original text fallback when translation fails. Auto-scroll retains follow-latest behavior only when already at bottom. Accepted default direction: comfortable/cozy density, timestamps always shown, speaker icons enabled, routine playback automatic with errors always shown; caption size Medium, width Standard, contrast Standard. Remove those controls from primary UI, not user data. Review existing persisted preferences and accessibility semantics before implementation. Click-through help/recovery must allow regaining controls. No reset button in primary UI, no nonfunctional keybind editor or unsupported shortcuts.

### Voice & Audio

- **Voice Actor** before Devices: Meeting Voice, “Voice used for spoken translations.”, Male Voice / Female Voice / approved My Voice if available, Preview Voice. Use actual native selection/version identities and preview owner, resource locks and confirmations. Newly saved model never auto-replaces current meeting voice.
- **Devices**: original approved panel and header icon, Refresh devices; two equally wide columns with labels above selects: Microphone (Test microphone underneath), Meeting Audio (“For incoming captions.”). Narrow widths stack. Keep endpoint eligibility, missing/ambiguous warnings, actual state and busy locks.
- **Virtual Microphone** inside Devices, not another Call Setup or Microphone for Calls panel. Clear inset 1px divider, balanced 16px spacing, actual endpoint (e.g. CABLE Output), truthful Ready in Windows / checking / setup-needed / unavailable. Short instruction to select device as microphone in calling app; do not claim app selection verified. Check device / Repair setup, real native guards and contextual recovery.
- **Noise Suppression** directly visible; no Advanced Audio/Studio. Keep actual setting, engine reconfirmation and error/lock recovery. No invented monitoring volume, PTT or new audio functions.
- Restore original icons. Fix badge icon/text spacing, dropdown chevrons, header and button alignment; avoid redesign of already accepted panel.

### Data

One **Storage** panel with Refresh and two user-data rows, real measured sizes and Manage:
- **Meetings** — “Transcripts, recordings, and exports.” Meeting-related recordings only if actually retained; internal exports grouped by meeting; external exports not removed.
- **Voice Models** — “Personal voice data from My Voice.” Personal models plus required training samples/datasets/backups; never Meeting recordings or shipped built-in voices.
- Separate **Cache** panel: **Temporary Files** — “Temporary application data.” Size Unavailable / Clear disabled until safe measurement/deletion verified. Existing CacheData includes VoiceLab Takes, Build/Dataset and Candidate, not all disposable.
- **Data Location** — “Local storage folder.” Open Folder, verify native owner/API. Preserve conditional legacy translation report access/copy/confirmed clear, never resurrect retired writer.
- No chart, duplicate overview, automatic cleanup, background polling/scanning, extra DB/library, or Delete All. Scan on entry, Refresh, or mutation reconciliation; load bounded per-item data on Manage. Unknown/incomplete ≠ zero; no double counts; any total must match actually measured non-overlapping categories.

**Manage dialogs:** reuse one presentation component; title Manage Meetings / Manage Voice Models; “Select meetings to delete.” / “Select unused models to delete.”; Select all eligible, checkbox per row, name/date/size, count and bytes (e.g. 2 selected · 43 MB); Active · Protected; Cancel / Delete. Group meeting data by meeting, not individual internal files. Model deletion excludes active models and shared sources/datasets/backups needed by other models. Confirmation copy “Delete 2 meetings?” / “Selected transcripts, recordings, and exports will be permanently deleted.”; “Delete 2 voice models?” / “Selected voice models will be permanently deleted. Your active voice will remain unchanged.” Adapt copy to actual eligible scope and explicitly exclude external copies/retained dependencies. Backend revalidates exact IDs, owned roots, no linked/outside paths, active locks and partial/uncertain receipts; refresh after results. No actual destructive action in preview.

Current inventory source has Meetings/Other Saved Data/CacheData, not new partitions. Existing per-transcript deletion, saved-export open, voice version browser and backup/restore are reuse candidates. Bulk, export/model deletion, safe cache clear and new storage ownership require backend review/implementation. Inspect transcript archive/export/catalog and immutable voice versions/dependencies, recording recovery/backup owners before implementing deletion.

## 4. My Voice architecture (accepted direction)

Setup → My Voice opens Voice Library, primary Create Voice action. No permanent Create Voice / Voice Library tabs or separate Choose Voice workspace. Voice Actor selection in Voice & Audio and footer; library Use Voice shares native owner and explicit selection. Dedicated Create Voice workspace; Record → Create → Review & Save (stepper label Review), return to library. Preserve saved progress, pending drafts and in-flight guards; no silent discard/stop or skipped review.

- Permission confirmation before entering recording workspace; own voice or permission. Retain action-specific authorization/reconfirmation. No microphone capture on mount.
- Record: actual input check, Browse lines, accepted samples/duration/minimum and authoritative can_build, not duration alone. Record / Stop Recording / Listen / Re-record / Save Recording according to state; Skip when allowed; recovery and real quality blockers remain available. Preserve pending reviews and accepted takes. No fake waveform or fake native success.
- Create: native preflight/model/GPU eligibility, actual progress, cancellation/finalization/retry. Current meeting voice unchanged. Quick Preview is temporary, not an approved voice; keep capability without overwhelming primary UI.
- Review: listen to all eight samples where backend requires; actual count, feedback, completed listening and explicit quality confirmation. **Approve & Save**, not auto-use. Separate voice selection.
- Voice Library: verified saved personal versions and active identity, Use Voice for eligible other versions, truthful labels/dates from source (no invented metadata). Saved Recordings browse/play/select one per line for bounded improvement. Improve explicitly shares Create flow. Backup & Restore contextual reveal, verified folder/integrity/restore. Delete only through Data Manage Voice Models. Preserve empty/loading/error/lock/recovery. No audio/training/cloud execution in design preview.

## 5. Rejected directions and references

Do not restore flattened Settings, separate Call Setup, missing icons, harsh/nested panels, badge/arrow misalignment, verbose repetitive helper copy, centered empty script panel, duplicated progress, permission checkbox interrupting reading, decorative waveform, overloaded tabs/stepper or scattered actions. User rejected several variants for visual quality; preserve real functionality.

Reference sources reviewed/discussed in this workstream:
- LazyTester: [visual identity](https://github.com/OpenITStudios/M-Minecraft-Emulator/blob/98839e05fcf27365da0c768fab166d3c12b2b1bb/docs/product/visual-identity-and-ui-ux.md), [General Settings](https://github.com/OpenITStudios/M-Minecraft-Emulator/blob/98839e05fcf27365da0c768fab166d3c12b2b1bb/Development/apps/desktop/src/GeneralSettings.svelte), [Data Storage](https://github.com/OpenITStudios/M-Minecraft-Emulator/blob/98839e05fcf27365da0c768fab166d3c12b2b1bb/Development/apps/desktop/src/DataStorage.svelte), [CSS](https://github.com/OpenITStudios/M-Minecraft-Emulator/blob/98839e05fcf27365da0c768fab166d3c12b2b1bb/Development/apps/desktop/src/lazytester.css): align quality standards, not theme.
- [Common Voice recording](https://github.com/common-voice/common-voice/blob/e91f4aa60ec0397f81c7e589384b8ae517d3a7fa/web/src/components/pages/contribution/speak/speak.tsx): state-specific record/review.
- [Voice Platform recording](https://github.com/innotelinc/voice-platform/blob/ddad510c8599a9969f411bc8af81a832ad183ca1/app/src/components/VoiceProfiles/AudioSampleRecording.tsx), [profile](https://github.com/innotelinc/voice-platform/blob/ddad510c8599a9969f411bc8af81a832ad183ca1/app/src/components/VoiceProfiles/ProfileCard.tsx), [samples](https://github.com/innotelinc/voice-platform/blob/ddad510c8599a9969f411bc8af81a832ad183ca1/app/src/components/VoiceProfiles/SampleList.tsx): state-specific controls and profile/sample split; reject auto microphone access on mount.
- [ElevenLabs Professional Voice Cloning](https://elevenlabs.io/docs/eleven-creative/voices/voice-cloning/professional-voice-cloning), [Instant Voice Cloning](https://elevenlabs.io/docs/eleven-creative/voices/voice-cloning/instant-voice-cloning), [Voicebox](https://voicebox.sh/), Apple Personal Voice, Windows Sound Recorder, Fluent 2 and WCAG: workflow/visual inspiration, not installed dependencies or native proof. Verify current original publishers before further code adaptation.

## 6. Historical My Voice refinement — superseded by section 8

Last Polished screenshot rejected for unbalanced left/right areas, detached top-right stepper, cramped support panel, scattered controls and footer. Keep two-column workspace foundation and library-first route. User said continue; save current proposed revision rather than declare acceptance.

**Create Voice:** breadcrumb My Voice; title Create Voice; light left-aligned three-stage stepper directly below title (Record / Create / Review). Main/support proportions approx 65/35, gap 20px, padding 24px, radius 10px, subtle 1px border; stack at narrow widths. Main card heading “Read aloud” and simple Line 02; script left-aligned 24px regular, comfortable line-height; helper “Speak naturally at a comfortable pace.”. Unified action row Record (primary icon+label), Skip (secondary), Browse lines (tertiary). Privacy note outside card: “Recordings stay on this device.” No redundant browse footer. One support card with Microphone (actual device and Check microphone), Recording progress (accepted seconds / backend minimum, bar, “1 recording saved”), Saved recordings (line, duration, playback). Subtle internal separators, no nested cards. Workflow footer status “More recordings needed.” and Continue to Create; display actual blocked reason, never promise one more sample is sufficient unless backend says so. At readiness Continue to Create primary, Record More available. State transitions as section 4. 26px semibold title, 16px semibold headings, 14px controls, 13px helper, 40–44px buttons, 18px icons and 8px icon gap. Avoid wasted whitespace and overly cramped info.

**Voice Library:** title My Voice + “Create and manage your personal voice.”, Create Voice right. Saved Voices header icon/count; compact model rows, date when available, status In use or eligible Use Voice. Secondary Saved Recordings (“Review samples and improve your voice.”), Backup & Restore (“Back up or recover your personal voice.”) as compact contextual rows. No fake names or dates, no permanent extra tabs. Preserve actual backup/improve workflow.

Review 1440×940, 920×740 and narrow as appropriate for HTML; check actual readability, alignment, icon hit areas, spacing, overflow, long text and conditional states. Preview is not Windows or Svelte proof. No automatic production implementation.

## 7. Preserved HTML artifacts

Original 13 distinct currently available named previews, exact bytes, including rejected/superseded versions. Older same-name revisions superseded by latest matching mounted file. Offline synthetic fixtures for visual review only; not runtime pages or native evidence. Latest written revision in section 6 has no matching HTML yet.

| File | Review status |
| --- | --- |
| [TranslateIT-Local-Ready-Preview.html](./2026-11-29-ui-ux-previews/TranslateIT-Local-Ready-Preview.html) | Historical source reconstruction at 2e3a107; not current design. |
| [TranslateIT-UI-Review.html](./2026-11-29-ui-ux-previews/TranslateIT-UI-Review.html) | Earlier whole-app review; source subsequently changed. |
| [TranslateIT-Voice-Audio-Design-Review.html](./2026-11-29-ui-ux-previews/TranslateIT-Voice-Audio-Design-Review.html) | Historical restored-panel proposal. |
| [TranslateIT-Voice-Audio-Refined-Preview.html](./2026-11-29-ui-ux-previews/TranslateIT-Voice-Audio-Refined-Preview.html) | Superseded; call setup naming and spacing feedback. |
| [TranslateIT-Voice-Audio-Preview-v2.html](./2026-11-29-ui-ux-previews/TranslateIT-Voice-Audio-Preview-v2.html) | Rejected; changed visual composition and icons. |
| [TranslateIT-Voice-Audio-Simplified.html](./2026-11-29-ui-ux-previews/TranslateIT-Voice-Audio-Simplified.html) | Superseded by separator refinement. |
| [TranslateIT-Voice-Audio-Final-Review.html](./2026-11-29-ui-ux-previews/TranslateIT-Voice-Audio-Final-Review.html) | Accepted Voice & Audio layout before Voice Actor addition. |
| [TranslateIT-Settings-Complete-Preview.html](./2026-11-29-ui-ux-previews/TranslateIT-Settings-Complete-Preview.html) | Accepted base Settings review; later Voice Actor/Setup navigation amendments apply. |
| [TranslateIT-My-Voice-Design-Review.html](./2026-11-29-ui-ux-previews/TranslateIT-My-Voice-Design-Review.html) | Rejected early My Voice design. |
| [TranslateIT-My-Voice-Refined-Review.html](./2026-11-29-ui-ux-previews/TranslateIT-My-Voice-Refined-Review.html) | Rejected panel-heavy recording layout. |
| [TranslateIT-My-Voice-Focused-Preview.html](./2026-11-29-ui-ux-previews/TranslateIT-My-Voice-Focused-Preview.html) | Rejected centered recording layout. |
| [TranslateIT-My-Voice-Workspace-Preview.html](./2026-11-29-ui-ux-previews/TranslateIT-My-Voice-Workspace-Preview.html) | Accepted workspace direction, not final styling. |
| [TranslateIT-My-Voice-Polished-Preview.html](./2026-11-29-ui-ux-previews/TranslateIT-My-Voice-Polished-Preview.html) | Latest actual HTML; recording composition still requires written revision below. |

Git blob identity checked against mounted originals. Earlier assistant reports of Chromium rendering at specified viewports are historical preview reports, not independently rerun at checkpoint; no Svelte build, unit test, native Windows, actual microphone/training, release or CI executed. No UserData, private records or audio in this checkpoint. Keep existing test and execution holds.


## 8. Final approved design amendments after the checkpoint (29 November)

The user approved the completed My Voice design and explicitly requested continuation into implementation. These amendments supersede conflicting layout/review guidance in sections 1, 4 and 6. They are design requirements, not a claim that the features are already implemented. Prior source and all native/test holds remain.

- **Record:** keep the accepted polished visual treatment. Record/narration panel left, Microphone Check only at right (roughly 75:25 on desktop). Recording Progress uses full width below; Saved Recordings below progress, collapsible with bounded list height. Microphone stacks on narrow windows. Preserve real busy/error/recovery and consent guards.
- **Consent:** Use Your Voice dialog; “Create a personal voice for spoken translations.” Checkbox “I confirm this is my voice or I have permission to use it.” Unchecked initially; Cancel / Continue; Continue enabled only with consent. No fabricated authorization.
- **Create (stage 2):** accepted samples count/duration, actual can_build and system admission; clear authorization, Back to Record / Create Voice; during work actual phase/status, safe Stop Creating, no invented percent or ETA. Keep current Meeting voice unchanged.
- **Review & Save (stage 3):** playback optional, not an all-eight listening requirement. Display Voice name input, one main Voice Preview with actual evaluation line ID and English sentence, additional samples available through one optional disclosure. Source evaluation IDs 1001–1008, not invented line numbering. Save Voice and Record More. Explicit Save action is approval intent; do not infer completed listening or human quality measurements. Current selected meeting voice remains unchanged. Backend currently requires all eight reviewed IDs and quality confirmation; implementation must revise the UI/bridge/native approval contract coherently, retain candidate/review-ID integrity, authorization, automatic evaluation and native resource guards, and never fake reviewed IDs or bypass verification. Review and approve exact acceptance semantics before altering the native gate.
- **Voice Library:** library landing plus Create Voice; row-specific context menu (Rename, View details, Delete), aligned 16px icons, 8px gaps, compact menu with no clipped edge. Rename is display metadata only, no immutable identity mutation. Delete must share the Data owner, protect active and dependent data, require confirmation. Hide unsupported actions in production until implemented. No invented saved date/name/status.
- **Voice Details:** single dialog with name, active/saved status, voice type, model size, engine and version ID directly visible. No File verification row or nested Technical details disclosure. Backend receipt contains file byte counts; expose bounded metadata from existing owner, not a second scan. Show meaningful failure only when observed.
- **Saved Recordings:** one aligned list/table; line and sentence left, duration and playback aligned, selection with actual count/total duration. Paginated existing library, one take per sentence; improve flow uses explicit permission and current admission checks. No duplicate or eager audio loading.
- **Backup & Restore:** real backend create/verify/restore existing folders; preserve integrity and consent, do not replace selected voice. Reuse existing owner. Verification part of restore flow.
- Final approved layout is recorded in the last chat preview “TranslateIT-My-Voice-Final-Review.html”; model names, quantities and audio states are synthetic. This document records the decisions independently of preview availability.

Implementation order: shared panel styling and device layout (increment 1), navigation/General/Voice Actor, My Voice presentation and coherent Review & Save contract, safe Data management and model metadata, then affected-consumer integration. No additional database, dependency, engine, automatic scan, background task, release or native/cloud tests.

**6c — bounded Data integration review:** The storage scan now runs through the existing blocking worker pattern. Confirm Delete passes explicit intent through the bridge and native command boundary; the archive owner still validates actual ownership and writer state. Selection membership and eligibility checks do not rescan every row. No native/build/test execution. Voice-version deletion and saved personal preview remain open; legacy lineage, recovery and selected-voice dependencies must be preserved. No release.
