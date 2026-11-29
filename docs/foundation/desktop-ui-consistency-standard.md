# TranslateIT Desktop UI Consistency Standard

**Status:** ADOPTED source-design contract for `Local`; browser and Windows validation NOT_EXECUTED.
**Source baseline:** `9b8357c2f02f4e14cdea09b5034589d05e36d28d`.
**Provenance:** engineering principles adapted from M-LazyDesigner Local standards; product hierarchy, palette and icon library remain TranslateIT-specific.

## Principles

**Rapi:** one owner for each layout dimension, separator, icon role, spacing and component state.
**Jelas:** every label, status, action, disabled reason and destination must be truthful.
Do not add dead preview controls, duplicate state, fake native operations, or unnecessary decoration.

## Component owners

- App shell: `src/App.svelte`
- Sidebar: `src/components/layout/Sidebar.svelte`
- Voice Actor selection: one shell-scoped `src/components/layout/meetingVoiceSelection.svelte.ts`, used by `SidebarUserControls.svelte` and `src/components/settings/MeetingVoiceActor.svelte`; mute and device footer remain in SidebarUserControls.
- Recent Meetings and Projects: `src/components/layout/MeetingLibraryNavigation.svelte`
- Header and audio selector: `src/components/layout/AppHeader.svelte`
- Meeting and Start/Stop dock: `src/pages/Meeting.svelte`
- Tokens and styles: `src/styles/tokens.css`, `src/styles/app.css`

All paths above are relative to `EngineData/Frontend/RustApp/`.

## Shared geometry and seam rules

The brand and workspace header share `--ti-header-height: 60px` as their minimum height. Keep the brand from shrinking; allow workspace actions to wrap when a narrow viewport or an updater/recovery message needs additional space. Do not clip the warning or force a fixed height to preserve a seam. At ordinary single-row widths the two header bottom borders must align within 1 CSS pixel; wrapped exceptional states must keep all actions and messages reachable. The sidebar/dock rules below remain unchanged.

1. Sidebar footer and Meeting action dock MUST use `--ti-bottom-dock-height: 70px`, not independently maintained 62px/70px literals.
2. Both top borders use `1px solid var(--ti-border)` and must align in the same bottom shell track; avoid doubled borders or arbitrary offsets.
3. Outer height includes border and padding (`box-sizing: border-box`). Children must not expand the fixed dock height.
4. Sidebar navigation and Meeting body scroll independently; footer and dock stay pinned.
5. Popovers overlay rather than change footer height, anchor to their triggers, and stay within viewport.
6. Live Meeting always has one primary action in the bottom dock (Start, setup, Stop or recovery). Saved/Last Meeting shows it only for an existing session or pending Stop. Settings/My Voice do not get a fake dock merely to continue the divider.
7. Where both docks are visible, the top-border Y positions must differ by no more than **1 CSS pixel** in an actual rendered measurement. Check 100%, 125%, 150%, 200% scaling and high-DPI rasterization separately.

## Visual system

- Keep TranslateIT's dark Discord-like surfaces, blue accent, status colors, radii and current 248px sidebar with 224px responsive override.
- Reuse semantic `--ti-*` variables rather than literal colors. Prefer spacing increments 4/8/12/16/24px.
- Use the existing `@lucide/svelte` icon family, typically 16–18px in controls, with consistent stroke and accessible button labels. Decorative icons use `aria-hidden`.
- Align icon, label, badge and context-action columns consistently. Hover/focus/selected must not shift outer geometry.
- Long names truncate with an accessible full value; no horizontal overflow or unreadable critical labels.
- Settings panels reuse `ti-settings-panel`, `ti-settings-panel-head`, `ti-settings-panel-title`, `ti-settings-panel-body` and the group separator; use semantic surfaces and existing control heights. Heading icons are 18px; control and status icons 16px with 8px gaps. Native selects in `ti-settings-select-wrap` use a noninteractive centered chevron inset 16px, reverting to OS appearance in forced colors. No duplicate styling owner or additional dependency.

## Interaction and status

- `Live` and `Muted` are independent statuses; both may appear simultaneously.
- `Stop Needed` means incomplete cleanup, not every retained or transitional session.
- Header audio source and Meeting action use the same runtime-owned source of truth. Native runtime retains Start/Stop authority.
- The same action in a row, menu, toolbar or shortcut must share eligibility, disabled reason and destination.
- One context menu/editor at a time, even when a Meeting appears in Recent and Project. Escape/Cancel returns focus; deleted triggers need a stable fallback.
- Async operations guard duplicate submission, stale focus, stale menu placement and navigation races.
- `Ready` stays concise; last-check time remains accessible via hover and keyboard.

## State and responsive matrix

For changed controls inspect idle, hover, focus-visible, selected, disabled, busy, empty, stale, error, cancellation and success where applicable. Support keyboard, accessible names, reduced motion, contrast and non-color status cues.

Check widths 1920, 1600, 1440, 1280, 1024 and narrowest supported; include short-height windows and scaling 100/125/150/200%. Verify seam coordinates, footer content fit, menu flip/clipping, long labels and zoom. An unrun measurement stays `NOT_EXECUTED`.

## HTML preview and evidence

`HTML_SOURCE_PREVIEW` must state exact Local SHA, page, viewport, synthetic fixture and approximations. Use actual Svelte/CSS/tokens; simulated controls are not native actions. Preview-only styling does not automatically repair production.

`SOURCE_REVIEWED` = pinned source inspected.
`SOURCE_AUTHORED` = source committed.
`VISUAL_VERIFIED` = real rendered evidence at stated dimensions.
`NATIVE_UNVERIFIED` = Windows/audio behavior not tested.
`PACKAGE_READY` requires separate release gates.

**Open QA:** the shared header minimum and footer/dock geometry are source-aligned but not measured; header wrapping and visibility of updater/recovery actions need visual review; conditional routes' bottom edges need visual review; menu clipping, keyboard, browser, Svelte build and Windows acceptance remain unverified.

## Mandatory review checklist

1. Pin Local HEAD and inspect exact owners.
2. State the invariant and single token/component owner.
3. Inspect adjacent panels, routes and state variants.
4. Preserve product semantics, SVG family and native safety.
5. Review bounded source diff and document exceptions.
6. Report source, HTML preview, browser and native evidence separately.
