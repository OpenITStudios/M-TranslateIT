<script lang="ts">
  import { Check, ChevronDown, History, RotateCcw } from "@lucide/svelte";
  import { onMount, tick, untrack } from "svelte";
  import { myVoiceBuildApi, type ActorVersionPage } from "../../app/bridge/myVoiceBuildApi";

  let {
    voiceChangesLocked,
    onNotice,
    onVoiceActivated,
    onRecheck,
    openRevision = 0,
    inline = false, visible = true, previewReadOnly = false, previewVersions = null,
    onOperationChange,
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
      versions = more && versions
        ? { ...next, items: [...versions.items, ...next.items] }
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
    if (inline) {
      const show = visible;
      untrack(() => {
        opened = show;
        if (show && !previewReadOnly) void load();
      });
      return;
    }
    if (revision <= lastOpenRevision) return;
    lastOpenRevision = revision;
    if (!opened) {
      opened = true;
      void load();
    }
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
    if (busy || error || selectionUnknown || voiceChangesLocked || !opened || previewReadOnly) return;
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
          <div class="divide-y divide-[var(--ti-border)] rounded-[var(--ti-radius-md)] border border-[var(--ti-border)]">
            {#each versions.items as voice (voice.version_id)}
              <div class="flex min-w-0 flex-wrap items-center gap-3 p-4">
                <span class="grid size-10 shrink-0 place-items-center rounded-[var(--ti-radius-md)] bg-[var(--ti-surface-soft)]"><History size={18} aria-hidden="true"/></span>
                <div class="min-w-0 flex-1">
                  <p class="m-0 break-words text-[14px] font-semibold">Saved version · {voice.version_id.slice(0, 10)}</p>
                  <p class="mb-0 mt-1 text-[13px] leading-5 text-[var(--ti-text-muted)]">
                    {voice.engine_revision === "zonos3-mini-reference-v1" ? "Native reference voice · requires matching native runtime." : "Full model integrity will be verified before use."}
                  </p>
                  <details class="mt-2 text-xs text-[var(--ti-text-muted)]">
                    <summary class="min-h-9 cursor-pointer py-2 text-[13px] font-medium hover:text-[var(--ti-text)]">View version ID</summary>
                    <code class="mt-1 block break-all text-[13px] leading-5" title={voice.version_id}>{voice.version_id}</code>
                  </details>
                </div>
                <button type="button" class="ti-button ti-button-secondary w-full sm:w-auto"
                  aria-label={`Review saved voice version ${voice.version_id.slice(0, 10)} for Meeting`}
                  disabled={busy || error || voiceChangesLocked || selectionUnknown}
                  onclick={() => void selectVersion(voice.version_id, false)}>
                  <RotateCcw size={14} /> Use Voice
                </button>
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
            The current Meeting voice will change only after this version passes integrity checks. Your saved versions will remain available.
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
