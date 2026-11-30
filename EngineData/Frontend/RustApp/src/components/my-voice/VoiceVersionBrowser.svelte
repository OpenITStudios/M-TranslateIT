<script lang="ts">
  import { AudioLines, Check, ChevronDown, History, Info, MoreHorizontal, Pencil, RotateCcw, Trash2 } from "@lucide/svelte";
  import { onMount, tick, untrack } from "svelte";
  import ManageStoredData from "../settings/ManageStoredData.svelte";
  import { runtimeApi } from "../../app/bridge/runtimeApi";
  import { myVoiceBuildApi, validVoiceDisplayName, type ActorVersionPage, type ActorVersionItem } from "../../app/bridge/myVoiceBuildApi";

  let {
    voiceChangesLocked,
    onNotice,
    onVoiceActivated,
    onRecheck,
    openRevision = 0,
    inline = false, visible = true, previewReadOnly = false, previewVersions = null,
    onOperationChange,
    selectedVersionId = null, selectionIdentityKnown = false,
    onMetadataChanged,
  }: {
    voiceChangesLocked: boolean;
    onNotice: (message: string) => void;
    onVoiceActivated: (versionId: string, message?: string) => void | Promise<void>;
    onRecheck: (versionId: string) => Promise<boolean | null>;
    openRevision?: number;
    inline?: boolean;
    visible?: boolean;
    previewReadOnly?: boolean;
    previewVersions?: ActorVersionPage | null;
    onOperationChange?: (blocked: boolean) => void;
    selectedVersionId?: string | null;
    selectionIdentityKnown?: boolean;
    onMetadataChanged?: (message: string) => void | Promise<void>;
  } = $props();

  let opened = $state(false);
  // Parent may reveal saved versions, but selection/activation still requires
  // the existing explicit confirmation and native version verification.
  let lastOpenRevision = 0;
  let busy = $state(false);
  let error = $state(false);
  let selectionUnknown = $state(false);
  let uncertainVersionId = $state<string | null>(null);
  let versions = $state<ActorVersionPage | null>(previewReadOnly ? previewVersions : null);
  let pendingId = $state<string | null>(null);
  let disposed = false;
  let disclosureButton: HTMLButtonElement | undefined;
  let confirmationPanel = $state<HTMLDivElement>();
  let detailsDialog = $state<HTMLDialogElement>();
  let deleteDialog = $state<{ open: (versionId?: string | null) => void }>();
  let detailsId = $state<string | null>(null);
  let menuId = $state<string | null>(null);
  let renameDialog = $state<HTMLDialogElement>();
  let renameId = $state<string | null>(null);
  let nameDraft = $state("");
  let returnFocusId: string | null = null;
  const details = $derived(versions?.items.find(item => item.version_id === detailsId) ?? null);

  function displayName(item: ActorVersionItem): string {
    return item.display_name || `My Voice · ${item.version_id.slice(0, 10)}`;
  }

  function modelSize(bytes: number | null): string {
    if (bytes === null || !Number.isSafeInteger(bytes) || bytes < 0) return "Unavailable";
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} GiB`;
    if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(1)} MiB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
    return `${bytes} bytes`;
  }

  function selectionLabel(id: string): string {
    if (selectionUnknown || !selectionIdentityKnown) return "Selection unverified";
    return selectedVersionId === id ? "In use" : "Saved";
  }

  function openDetails(id: string): void {
    returnFocusId = id;
    menuId = null;
    if (!versions?.items.some(item => item.version_id === id)) return;
    detailsId = id;
    detailsDialog?.showModal();
  }

  function openDelete(item: ActorVersionItem): void {
    if (previewReadOnly || busy || voiceChangesLocked || selectionUnknown || error) return;
    returnFocusId = item.version_id;
    menuId = null;
    deleteDialog?.open(item.version_id);
  }

  function openRename(item: ActorVersionItem): void {
    if (previewReadOnly || busy || voiceChangesLocked || selectionUnknown || error || item.display_name_unverified) return;
    returnFocusId = item.version_id;
    menuId = null;
    renameId = item.version_id;
    nameDraft = displayName(item);
    renameDialog?.showModal();
  }

  async function restoreMenuFocus(): Promise<void> {
    const id = returnFocusId;
    returnFocusId = null;
    await tick();
    if (id && !disposed) (document.getElementById("voice-options-" + id) ?? disclosureButton)?.focus();
  }

  function dismissMenu(event: PointerEvent): void {
    if (event.target instanceof Element && !event.target.closest("[data-voice-row-menu]")) menuId = null;
  }

  function escapeMenu(event: KeyboardEvent): void {
    if (event.key !== "Escape" || !menuId) return;
    returnFocusId = menuId;
    menuId = null;
    void restoreMenuFocus();
  }

  async function renameVersion(): Promise<void> {
    const id = renameId;
    if (!id || previewReadOnly || busy || voiceChangesLocked || selectionUnknown || error || !validVoiceDisplayName(nameDraft)) return;
    const expected = nameDraft.trim();
    busy = true;
    let observed: string | null = null;
    try {
      observed = await myVoiceBuildApi.renameActorVersion(id, expected);
    } catch {
      // A missing receipt is not proof that the mutation failed.
    } finally {
      busy = false;
    }
    if (disposed) return;
    renameDialog?.close();
    // The native command returns the name only after checking persisted bytes.
    // Keep the loaded page (including rows beyond page one) on verified success.
    if (observed === expected && versions) {
      versions = { ...versions, items: versions.items.map(item => item.version_id === id
        ? { ...item, display_name: observed, display_name_unverified: false } : item) };
      onNotice("Voice renamed.");
      try { await onMetadataChanged?.("Voice renamed."); } catch { onNotice("Voice renamed. Refresh to check the current voice label."); }
      return;
    }
    // If the response was lost, re-read the library and never repeat a write.
    await load();
    if (disposed) return;
    const item = versions?.items.find(entry => entry.version_id === id);
    const verified = !error && item?.display_name === expected && !item.display_name_unverified;
    onNotice(verified ? "Voice renamed." : "Rename could not be verified. Check the library before retrying.");
    try { await onMetadataChanged?.(verified ? "Voice renamed." : "Check Voice Library for the saved name."); } catch { onNotice("Refresh to check the current voice name."); }
  }

  $effect(() => {
    const blocked = busy || selectionUnknown || pendingId !== null;
    untrack(() => onOperationChange?.(blocked));
  });

  async function load(more = false): Promise<void> {
    if (previewReadOnly || busy || (more && !versions?.next_cursor)) return;
    busy = true;
    try {
      const next = await myVoiceBuildApi.listActorVersions(
        more ? versions?.next_cursor ?? null : null,
      );
      if (disposed) return;
      if (!next) {
        error = true;
        pendingId = null;
        return;
      }
      const known = new Set(more ? versions?.items.map(item => item.version_id) ?? [] : []);
      versions = more && versions
        ? { ...next, items: [...versions.items, ...next.items.filter(item => !known.has(item.version_id))] }
        : next;
      error = false;
      if (pendingId && !versions.items.some((item) => item.version_id === pendingId)) {
        pendingId = null;
      }
    } catch {
      if (!disposed) {
        error = true;
        pendingId = null;
      }
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    const revision = openRevision;
    const readingOrMutating = busy;
    if (inline) {
      if (!visible) { opened = false; return; }
      // A refresh requested while a read/mutation is busy must remain pending.
      // Consume only when load can start; no new timer or queue.
      if (readingOrMutating || (opened && revision === lastOpenRevision)) return;
      opened = true;
      lastOpenRevision = revision;
      if (!previewReadOnly) untrack(() => { void load(); });
      return;
    }
    if (readingOrMutating || revision <= lastOpenRevision) return;
    lastOpenRevision = revision;
    opened = true;
    untrack(() => { void load(); });
  });

  function toggle(): void {
    // An unfinished read/mutation must settle before hiding its result.
    if (busy) return;
    opened = !opened;
    if (opened) void load();
    else pendingId = null;
  }

  async function retryVersions(): Promise<void> {
    if (busy) return;
    await load();
    if (!disposed && !error && document.hasFocus()) {
      await tick();
      if (document.activeElement === document.body) disclosureButton?.focus();
    }
  }

  async function cancelVersionSelection(): Promise<void> {
    pendingId = null;
    await tick();
    if (!disposed && document.hasFocus()) disclosureButton?.focus();
  }

  async function retrySelectionStatus(): Promise<void> {
    if (previewReadOnly || busy) return;
    const versionId = uncertainVersionId;
    if (!versionId) return;
    busy = true;
    try {
      const matched = await onRecheck(versionId);
      if (disposed) return;
      // true: requested actor active; false: verified different actor active;
      // null: cannot establish identity, keep selection locked.
      selectionUnknown = matched === null;
      if (matched !== null) uncertainVersionId = null;
      if (matched === false) {
        onNotice("That saved version is not selected. The current Meeting voice remains available.");
      } else if (matched === null) {
        onNotice("Couldn't verify the requested saved version. Voice selection remains unavailable.");
      }
    } catch {
      if (!disposed) selectionUnknown = true;
    } finally {
      busy = false;
      // On a verified outcome, Retry disappears. Restore focus only if it was lost.
      if (!disposed && !selectionUnknown && document.hasFocus()) {
        await tick();
        if (document.activeElement === document.body) disclosureButton?.focus();
      }
    }
  }

  async function reconcileUncertainSelection(versionId: string, message: string): Promise<void> {
    if (disposed) return;
    pendingId = null;
    uncertainVersionId = versionId;
    selectionUnknown = true;
    // Refresh current Meeting voice without replaying a potentially
    // completed restore. Its identity cannot be inferred from kind alone.
    try {
      await onRecheck(versionId);
    } catch {
      // Keep the unknown lock for an explicit exact-version retry.
    }
    if (!disposed) onNotice(message);
  }

  async function selectVersion(versionId: string, confirmed: boolean): Promise<void> {
    if (busy || error || selectionUnknown || voiceChangesLocked || !opened || previewReadOnly || (selectionIdentityKnown && selectedVersionId === versionId)) return;
    if (!versions?.items.some((entry) => entry.version_id === versionId)) return;
    busy = true;
    try {
      const result = await myVoiceBuildApi.selectActorVersion(versionId, confirmed);
      if (disposed) return;
      if (result.state === "frontend_bridge_error" || result.build.phase === "unavailable") {
        await reconcileUncertainSelection(
          versionId,
          "Couldn't verify the selected voice. Check the voice shown above before changing it again.",
        );
        return;
      }
      if (result.state === "approval_required") {
        if (opened) {
          pendingId = versionId;
          await tick();
          if (!disposed && opened && document.hasFocus()) {
            const active = document.activeElement;
            if (active === document.body || active?.getAttribute("aria-label")?.startsWith("Review saved voice version ")) {
              confirmationPanel?.focus();
            }
          }
        }
        return;
      }
      if (!result.ok) {
        pendingId = null;
        onNotice(result.message);
        return;
      }
      pendingId = null;
      uncertainVersionId = null;
      await onVoiceActivated(versionId, result.message);
      if (disposed) return;
      busy = false;
      await load();
    } catch {
      await reconcileUncertainSelection(
        versionId,
        "Couldn't confirm whether the voice changed. Check the current Meeting voice.",
      );
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    disposed = false;
    return () => { disposed = true; onOperationChange?.(false); };
  });
</script>

<svelte:window onpointerdown={dismissMenu} onkeydown={escapeMenu}/>
<section class="mt-4" aria-label="Saved voice versions">
  {#if !inline}<button type="button"
    class="inline-flex min-h-10 items-center gap-2 rounded-[var(--ti-radius-sm)] px-2 text-left text-sm font-semibold text-[var(--ti-text-muted)] hover:bg-[var(--ti-surface-soft)] hover:text-[var(--ti-text)]"
    bind:this={disclosureButton} aria-expanded={opened} disabled={busy} onclick={toggle}>
    <History size={15} aria-hidden="true" /><span>Voice versions</span><ChevronDown size={14} aria-hidden="true" class={opened ? "rotate-180" : ""} />
  </button>{/if}

  {#if opened}
    <div class="ti-panel min-w-0 p-4 sm:p-5">
      {#if inline}<div class="mb-3 flex items-center justify-between gap-3"><span class="text-[13px] text-[var(--ti-text-muted)]">{versions ? `${versions.items.length}${versions.next_cursor ? "+" : ""} saved models` : "Saved models"}</span><button bind:this={disclosureButton} type="button" class="ti-button ti-button-secondary" disabled={busy || previewReadOnly} onclick={() => void retryVersions()}>Refresh</button></div>{/if}

      {#if busy}
        <p role="status" class="mb-3 text-sm text-[var(--ti-text-muted)]">
          Checking saved voices...
        </p>
      {/if}
      {#if selectionUnknown}
        <p role="alert" class="text-sm text-[var(--ti-warning)]">
          Selection status is unknown. Retry voice status before trying another change.
        </p>
        <button type="button" class="ti-button ti-button-secondary mb-3"
          disabled={busy} onclick={() => void retrySelectionStatus()}>Retry voice status</button>
      {/if}

      {#if error}
        <p role="alert" class="text-sm text-[var(--ti-warning)]">
          Couldn't read the version library. No voice files were changed.
        </p>
        <button type="button" class="ti-button ti-button-secondary"
          disabled={busy} onclick={() => void retryVersions()}>Retry versions</button>
      {:else if busy && !versions}
        <p role="status" class="text-sm text-[var(--ti-text-muted)]">Checking saved versions...</p>
      {:else if versions}
        {#if versions.attention_entries > 0}
          <p role="alert" class="mb-3 text-sm text-[var(--ti-warning)]">
            {versions.attention_entries} version entries need attention and were not listed as available.
          </p>
        {/if}
        {#if versions.items.length === 0}
          <p class="text-sm text-[var(--ti-text-muted)]">No saved personal voice versions found yet.</p>
        {:else}
          {#if !selectionIdentityKnown || selectionUnknown}<p class="m-0 mb-3 text-[13px] text-[var(--ti-text-muted)]">The exact selected version is not verified.</p>{/if}
          <div class="divide-y divide-[var(--ti-border)] rounded-[var(--ti-radius-md)] border border-[var(--ti-border)]">
            {#each versions.items as voice (voice.version_id)}
              <div class="flex min-w-0 flex-wrap items-center gap-3 p-4">
                <span class="grid size-10 shrink-0 place-items-center rounded-[var(--ti-radius-md)] bg-[var(--ti-surface-soft)]"><AudioLines size={18} aria-hidden="true"/></span>
                <div class="min-w-0 flex-1">
                  <p class="m-0 break-words text-[14px] font-semibold">{displayName(voice)}</p>
                  {#if voice.display_name_unverified}<p class="m-0 text-[12px] text-[var(--ti-warning)]">Name unavailable</p>{/if}
                  <p class="m-0 mt-1 text-[13px] text-[var(--ti-text-muted)]">{voice.engine_revision === "zonos3-mini-reference-v1" ? "Reference Voice" : "Personal voice model"}</p>
                </div>
                {#if selectionIdentityKnown && !selectionUnknown && selectedVersionId === voice.version_id}
                  <span class="flex items-center gap-1.5 text-[13px] font-semibold text-[var(--ti-success)]"><Check size={16} aria-hidden="true"/> In use</span>
                {:else}
                  <button type="button" class="ti-button ti-button-secondary"
                    aria-label={`Review saved voice version ${voice.version_id.slice(0, 10)} for Meeting`}
                    disabled={busy || error || voiceChangesLocked || selectionUnknown || previewReadOnly}
                    onclick={() => void selectVersion(voice.version_id, false)}>
                    <RotateCcw size={16} aria-hidden="true"/> Use Voice
                  </button>
                {/if}
                <div class="relative" data-voice-row-menu>
                  <button id={"voice-options-" + voice.version_id} type="button" class="ti-button ti-button-secondary" aria-label={`Options for ${displayName(voice)}`} aria-expanded={menuId === voice.version_id}
                    onclick={() => { menuId = menuId === voice.version_id ? null : voice.version_id; }}><MoreHorizontal size={18} aria-hidden="true"/></button>
                  {#if menuId === voice.version_id}
                    <div class="absolute right-0 top-full z-20 mt-1 w-[200px] rounded-[var(--ti-radius-md)] border border-[var(--ti-border-strong)] bg-[var(--ti-surface-raised)] p-1.5 shadow-lg" role="group" aria-label="Voice options">
                      <button type="button" class="flex min-h-9 w-full items-center gap-2 rounded px-2 text-left text-sm hover:bg-[var(--ti-surface-hover)]" disabled={previewReadOnly || busy || voiceChangesLocked || selectionUnknown || error || voice.display_name_unverified} onclick={() => openRename(voice)}><Pencil size={16} aria-hidden="true"/> Rename</button>
                      <button type="button" class="flex min-h-9 w-full items-center gap-2 rounded px-2 text-left text-sm hover:bg-[var(--ti-surface-hover)]" onclick={() => openDetails(voice.version_id)}><Info size={16} aria-hidden="true"/> View details</button>
                      <button type="button" class="flex min-h-9 w-full items-center gap-2 rounded px-2 text-left text-sm text-[var(--ti-danger)] hover:bg-[var(--ti-surface-hover)]" disabled={previewReadOnly || busy || voiceChangesLocked || selectionUnknown || error || selectedVersionId === voice.version_id} onclick={() => openDelete(voice)}><Trash2 size={16} aria-hidden="true"/> Delete</button>
                    </div>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}
        {#if versions.next_cursor}
          <button type="button" class="ti-button ti-button-secondary mt-3"
            disabled={busy} onclick={() => void load(true)}>
            {busy ? "Loading..." : "Show more versions"}
          </button>
        {/if}
      {/if}

      {#if pendingId}
        <div bind:this={confirmationPanel} class="mt-4 rounded-[var(--ti-radius-md)] border border-[var(--ti-warning-border)] p-4"
          role="group" aria-label="Confirm saved voice version selection" tabindex="-1">
          <strong class="text-sm font-semibold">Use this saved voice for meetings?</strong>
          <p class="mb-0 mt-1 break-words text-[13px] leading-5 text-[var(--ti-text-muted)]">Version: <code>{pendingId?.slice(0, 10)}</code></p>
          <p class="mb-0 mt-1 text-sm leading-5 text-[var(--ti-text-muted)]">
            Full model integrity will be verified before use. Your saved versions will remain available.
          </p>
          <div class="mt-3 flex flex-wrap gap-2">
            <button type="button" class="ti-button ti-button-secondary" disabled={busy}
              onclick={() => void cancelVersionSelection()}>Cancel</button>
            <button type="button" class="ti-button"
              disabled={busy || error || voiceChangesLocked || selectionUnknown}
              onclick={() => { if (pendingId) void selectVersion(pendingId, true); }}>
              <Check size={14} /> Confirm and use
            </button>
          </div>
        </div>
      {/if}
    </div>
  {/if}
</section>

<ManageStoredData bind:this={deleteDialog} showTrigger={false} title="Manage Voice Models" noun="voice model"
  description="Select unused models to delete."
  confirmation="Selected saved voice versions will be permanently deleted. Your active voice, recordings, datasets and backups will remain."
  loadPage={runtimeApi.listManagedVoiceModels} deleteItem={runtimeApi.deleteManagedVoiceModel}
  onChanged={() => load()} onClose={restoreMenuFocus} sizeLabel={modelSize}/>

<dialog bind:this={detailsDialog} aria-labelledby="voice-details-heading"
  class="ti-panel fixed inset-0 m-auto w-[calc(100%_-_32px)] max-w-[520px] p-0 text-[var(--ti-text)] backdrop:bg-[var(--ti-overlay)]"
  onclose={() => { detailsId = null; void restoreMenuFocus(); }}>
  <header class="ti-settings-panel-head">
    <h3 id="voice-details-heading" class="ti-settings-panel-title">Voice Details</h3>
    <button type="button" class="ti-button ti-button-secondary" aria-label="Close Voice Details" onclick={() => detailsDialog?.close()}>×</button>
  </header>
  {#if details}
    <div class="ti-settings-panel-body">
      <div class="flex items-center gap-3">
        <span class="grid size-11 shrink-0 place-items-center rounded-[var(--ti-radius-md)] bg-[var(--ti-surface-soft)]"><AudioLines size={20} aria-hidden="true"/></span>
        <div class="min-w-0 flex-1">
          <strong class="block break-words text-[16px]">{displayName(details)}</strong>
          <span class="text-[13px] text-[var(--ti-text-muted)]">Personal voice model</span>
        </div>
        <span class={selectionLabel(details.version_id) === "In use" ? "text-[13px] text-[var(--ti-success)]" : "text-[13px] text-[var(--ti-text-muted)]"}>{selectionLabel(details.version_id)}</span>
      </div>
      <dl class="m-0 divide-y divide-[var(--ti-border)] border-y border-[var(--ti-border)] text-[13px]">
        <div class="flex justify-between gap-4 py-3"><dt class="text-[var(--ti-text-muted)]">Voice type</dt><dd class="m-0 text-right">{details.engine_revision === "zonos3-mini-reference-v1" ? "Reference Voice" : "Personal Voice"}</dd></div>
        <div class="flex justify-between gap-4 py-3"><dt class="text-[var(--ti-text-muted)]">Model size</dt><dd class="m-0 text-right tabular-nums" title="Payload size recorded in the saved version receipt">{modelSize(details.model_bytes)}</dd></div>
        <div class="flex justify-between gap-4 py-3"><dt class="shrink-0 text-[var(--ti-text-muted)]">Voice engine</dt><dd class="m-0 min-w-0 break-all text-right">{details.engine_revision}</dd></div>
        <div class="flex justify-between gap-4 py-3"><dt class="shrink-0 text-[var(--ti-text-muted)]">Version ID</dt><dd class="m-0 min-w-0 break-all text-right"><code>{details.version_id}</code></dd></div>
      </dl>
    </div>
  {:else}
    <p class="m-0 p-4 text-sm" role="status">Version details are unavailable. Refresh Voice Library.</p>
  {/if}
  <footer class="flex justify-end border-t border-[var(--ti-border)] p-4">
    <button type="button" class="ti-button ti-button-secondary" onclick={() => detailsDialog?.close()}>Close</button>
  </footer>
</dialog>

<dialog bind:this={renameDialog} aria-labelledby="rename-voice-heading"
  class="ti-panel fixed inset-0 m-auto w-[calc(100%_-_32px)] max-w-[420px] p-0 text-[var(--ti-text)] backdrop:bg-[var(--ti-overlay)]"
  oncancel={(event) => { if (busy) event.preventDefault(); }}
  onclose={() => { renameId = null; void restoreMenuFocus(); }}>
  <header class="ti-settings-panel-head"><h3 id="rename-voice-heading" class="ti-settings-panel-title">Rename Voice</h3></header>
  <div class="ti-settings-panel-body">
    <label class="grid gap-2 text-sm font-medium">Voice name<input class="ti-field" type="text" bind:value={nameDraft} maxlength={160} disabled={busy}/></label>
    {#if !validVoiceDisplayName(nameDraft)}<p class="m-0 text-[13px] text-[var(--ti-warning)]">Enter a name of 1–80 characters without control characters.</p>{/if}
  </div>
  <footer class="flex flex-wrap justify-end gap-2 border-t border-[var(--ti-border)] p-4">
    <button type="button" class="ti-button ti-button-secondary" disabled={busy} onclick={() => renameDialog?.close()}>Cancel</button>
    <button type="button" class="ti-button" disabled={busy || voiceChangesLocked || !validVoiceDisplayName(nameDraft)} onclick={() => void renameVersion()}>{busy ? "Saving..." : "Save"}</button>
  </footer>
</dialog>
