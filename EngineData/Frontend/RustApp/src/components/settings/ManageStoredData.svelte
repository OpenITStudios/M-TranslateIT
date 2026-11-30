<script lang="ts">
  import { onDestroy } from "svelte";
  import type { ManagedStorageItem, ManagedStoragePage, SavedMeetingActionResult } from "../../app/bridge/runtimeApi";

  let { title, noun, description, confirmation, loadPage, deleteItem, onChanged, sizeLabel, showTrigger = true, disabled = false, onClose }: {
    title: string; noun: string; description: string; confirmation: string;
    loadPage: (after: string | null, versionId?: string | null) => Promise<ManagedStoragePage>;
    showTrigger?: boolean;
    disabled?: boolean;
    onClose?: () => void | Promise<void>;
    deleteItem: (id: string, deleteConfirmed: boolean) => Promise<SavedMeetingActionResult>;
    onChanged: () => void | Promise<void>;
    sizeLabel: (bytes: number | null) => string;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let trigger = $state<HTMLButtonElement>();
  let items = $state<ManagedStorageItem[]>([]);
  let selected = $state<string[]>([]);
  let next = $state<string | null>(null);
  let loading = $state(false);
  let deleting = $state(false);
  let confirming = $state(false);
  let message = $state("");
  let readError = $state("");
  let readRevision = 0;
  let disposed = false;
  onDestroy(() => { disposed = true; readRevision++; });
  let targetId: string | null = null;
  const headingId = $props.id();
  function isEligible(item: ManagedStorageItem): boolean {
    return item.protected_reason === null && item.bytes !== null && Number.isSafeInteger(item.bytes) && item.bytes >= 0;
  }
  const eligible = $derived(items.filter(isEligible));
  const selectedIds = $derived(new Set(selected));
  const chosen = $derived(eligible.filter(item => selectedIds.has(item.id)));
  const total = $derived(chosen.reduce((sum, item) => sum + (item.bytes ?? 0), 0));
  const allShown = $derived(eligible.length > 0 && chosen.length === eligible.length);

  function dateLabel(ms: number | null): string {
    if (ms === null || !Number.isSafeInteger(ms) || ms < 0 || !Number.isFinite(new Date(ms).getTime())) return "Date unavailable";
    return new Date(ms).toLocaleDateString();
  }

  async function load(more = false, preselect = false): Promise<void> {
    if (disposed || loading || (more && (!next || readError))) return;
    const revision = ++readRevision;
    loading = true;
    readError = "";
    if (!more) { items = []; next = null; selected = []; }
    try {
      const page = await loadPage(more ? next : null, targetId);
      if (revision !== readRevision) return;
      if (!page.ok) {
        selected = [];
        readError = page.message || "Storage could not be listed.";
        return;
      }
      const known = new Set(items.map(item => item.id));
      items = [...items, ...page.items.filter(item => !known.has(item.id))];
      next = page.next_cursor;
      if (preselect && !more && targetId && items.some(item => item.id === targetId && isEligible(item))) selected = [targetId];
      if (page.message) message = [message, page.message].filter(Boolean).join(" ");
    } catch {
      if (revision === readRevision) {
        selected = [];
        readError = "Storage could not be listed.";
      }
    } finally {
      if (revision === readRevision) loading = false;
    }
  }

  export function open(versionId: string | null = null): void {
    if (disabled || deleting || !dialog || dialog.open) return;
    targetId = versionId;
    message = "";
    confirming = false;
    dialog?.showModal();
    void load(false, true);
  }

  function close(): void {
    readRevision++;
    loading = false;
    confirming = false;
    items = [];
    selected = [];
    next = null;
    targetId = null;
    readError = "";
    if (showTrigger) trigger?.focus();
    else void onClose?.();
  }

  function toggle(id: string, checked: boolean): void {
    selected = checked ? [...selected.filter(value => value !== id), id] : selected.filter(value => value !== id);
  }

  async function deleteChosen(): Promise<void> {
    if (disposed || disabled || deleting || loading || readError || !confirming || chosen.length === 0) return;
    const ids = chosen.map(item => item.id);
    deleting = true;
    let deleted = 0;
    let failure = "";
    try {
      for (const id of ids) {
        // A closed/unmounted dialog must not start another destructive item.
        if (disposed || !dialog?.open) {
          failure = "Remaining items were not requested.";
          break;
        }
        const result = await deleteItem(id, true);
        if (!result.ok) {
          failure = result.message || "Deletion could not be confirmed.";
          break;
        }
        deleted++;
      }
    } catch {
      failure = "Deletion could not be confirmed. Check the remaining data.";
    } finally {
      confirming = false;
      message = [`${deleted} of ${ids.length} deleted.`, failure].filter(Boolean).join(" ");
      try { await onChanged(); } catch { message += " Refresh storage to verify the remaining data."; }
      if (!disposed) await load();
      deleting = false;
    }
  }
</script>

{#if showTrigger}<button bind:this={trigger} type="button" class="ti-button ti-button-secondary" {disabled} onclick={() => open()}>Manage</button>{/if}

<dialog bind:this={dialog} aria-labelledby={headingId}
  class="ti-panel fixed inset-0 m-auto max-h-[calc(100%_-_32px)] w-[calc(100%_-_32px)] max-w-[620px] overflow-auto p-0 text-[var(--ti-text)] backdrop:bg-[var(--ti-overlay)]"
  oncancel={(event) => { if (deleting) event.preventDefault(); }} onclose={close}>
  <header class="ti-settings-panel-head">
    <h3 id={headingId} class="ti-settings-panel-title">{title}</h3>
  </header>
  <div class="ti-settings-panel-body">
    {#if confirming}
      <strong class="text-[16px]">Delete {chosen.length} {noun}{chosen.length === 1 ? "" : "s"}?</strong>
      <p class="m-0 text-[13px] text-[var(--ti-text-muted)]">{confirmation}</p>
    {:else}
      <p class="m-0 text-[13px] text-[var(--ti-text-muted)]">{description}</p>
      <label class="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={allShown} disabled={loading || deleting || Boolean(readError) || eligible.length === 0}
          onchange={(event) => { selected = event.currentTarget.checked ? eligible.map(item => item.id) : []; }}/>
        Select all eligible shown
      </label>
      <div class="max-h-[320px] overflow-y-auto divide-y divide-[var(--ti-border)] border-y border-[var(--ti-border)]" aria-busy={loading}>
        {#each items as item (item.id)}
          <label class="grid grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-3 py-3">
            <input class="mt-1" type="checkbox" checked={selectedIds.has(item.id)} disabled={loading || deleting || Boolean(readError) || !isEligible(item)}
              onchange={(event) => toggle(item.id, event.currentTarget.checked)}/>
            <span class="min-w-0">
              <span class="block break-words text-[14px] font-medium">{item.name}</span>
              <span class="block break-words text-[12px] text-[var(--ti-text-muted)]">{dateLabel(item.created_unix_ms)}</span>
              {#if item.protected_reason}<span class="block break-words text-[12px] text-[var(--ti-warning)]">{item.protected_reason}</span>{/if}
            </span>
            <span class="text-[13px] tabular-nums">{sizeLabel(item.bytes)}</span>
          </label>
        {:else}
          <p class="m-0 py-3 text-[13px] text-[var(--ti-text-muted)]">{loading ? "Checking storage..." : readError ? "Storage unavailable." : "No saved items available."}</p>
        {/each}
      </div>
      {#if readError}
        <p class="m-0 break-words text-[13px] text-[var(--ti-warning)]" role="alert">{readError}</p>
        <button type="button" class="ti-button ti-button-secondary justify-self-start" disabled={loading || deleting}
          onclick={() => void load()}>Retry storage</button>
      {:else if next}
        <button type="button" class="ti-button ti-button-secondary justify-self-start" disabled={loading || deleting} onclick={() => void load(true)}>{loading ? "Checking..." : "Load more"}</button>
      {/if}
    {/if}
    <p class="m-0 text-[13px] font-medium" role="status">{chosen.length} selected · {sizeLabel(Number.isSafeInteger(total) ? total : null)}</p>
    {#if message}<p class="m-0 break-words text-[13px]" role="status">{message}</p>{/if}
  </div>
  <footer class="flex flex-wrap justify-end gap-2 border-t border-[var(--ti-border)] p-4">
    <button type="button" class="ti-button ti-button-secondary" disabled={deleting} onclick={() => { if (confirming) confirming = false; else dialog?.close(); }}>Cancel</button>
    <button type="button" class="ti-button ti-button-danger" disabled={disabled || deleting || loading || Boolean(readError) || chosen.length === 0}
      onclick={() => { if (confirming) void deleteChosen(); else confirming = true; }}>{deleting ? "Deleting..." : confirming ? "Confirm Delete" : "Delete"}</button>
  </footer>
</dialog>
