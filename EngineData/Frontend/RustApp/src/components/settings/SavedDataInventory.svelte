<script lang="ts">
  import { onMount } from "svelte";
  import { Database, FolderOpen, HardDrive, RefreshCw } from "@lucide/svelte";
  import { runtimeApi, type StorageInventory } from "../../app/bridge/runtimeApi";
  import ManageStoredData from "./ManageStoredData.svelte";

  let { onMeetingDataChanged }: { onMeetingDataChanged?: () => void | Promise<void> } = $props();
  async function reconcileMeetingData(): Promise<void> {
    try { await onMeetingDataChanged?.(); } finally { await refresh(true); }
  }

  let report = $state<StorageInventory | null>(null);
  let loading = $state(false);
  let opening = $state(false);
  let folderMessage = $state("");
  const meetings = $derived(report?.categories.find(category => category.name === "Meetings"));
  const voices = $derived(report?.categories.find(category => category.name === "Voice Models"));
  const other = $derived(report?.categories.find(category => category.name === "Other Saved Data"));

  async function openFolder(): Promise<void> {
    if (opening) return;
    opening = true;
    folderMessage = "";
    try {
      const result = await runtimeApi.openStorageFolder();
      if (mounted) folderMessage = result.message;
    } catch {
      if (mounted) folderMessage = "Local storage folder could not be opened.";
    } finally {
      if (mounted) opening = false;
    }
  }
  let mounted = true;
  let readRevision = 0;

  async function refresh(afterMutation = false): Promise<void> {
    if (!mounted || (loading && !afterMutation)) return;
    const revision = ++readRevision;
    loading = true;
    try {
      const result = await runtimeApi.getStorageInventory();
      if (mounted && revision === readRevision) report = result;
    } catch {
      if (mounted && revision === readRevision) report = { ok: false, categories: [], message: "Storage inventory could not be verified." };
    } finally {
      if (mounted && revision === readRevision) loading = false;
    }
  }

  function sizeLabel(bytes: number | null): string {
    if (bytes === null || !Number.isFinite(bytes) || bytes < 0) return "Unavailable";
    if (bytes < 1024) return `${bytes} B`;
    const units = ["KiB", "MiB", "GiB", "TiB"];
    let value = bytes / 1024;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit++; }
    return `${value.toFixed(value >= 10 ? 1 : 2)} ${units[unit]}`;
  }

  onMount(() => {
    mounted = true;
    void refresh();
    return () => { mounted = false; };
  });
</script>

<section class="ti-panel ti-settings-panel" aria-labelledby="storage-heading" aria-busy={loading}>
  <header class="ti-settings-panel-head">
    <h3 id="storage-heading" class="ti-settings-panel-title"><HardDrive size={18} strokeWidth={1.8} aria-hidden="true"/> Storage</h3>
    <button type="button" class="ti-button ti-button-secondary" disabled={loading} onclick={() => void refresh()}>
      <RefreshCw size={16} strokeWidth={1.8} aria-hidden="true"/> {loading ? "Checking..." : "Refresh"}
    </button>
  </header>
  <div class="ti-settings-panel-body">
    {#each [{ name: "Meetings", description: "Local transcripts and exports.", category: meetings },
      { name: "Voice Models", description: "Personal voices, recordings and creation data.", category: voices }] as row, index (row.name)}
      <div class:ti-settings-group-separator={index > 0} class="flex flex-wrap items-center justify-between gap-3">
        <div class="min-w-0">
          <h4 class="m-0 text-[14px] font-semibold">{row.name}</h4>
          <p class="m-0 mt-1 text-[13px] text-[var(--ti-text-muted)]">{row.description}</p>
        </div>
        <div class="flex flex-wrap items-center gap-3">
          <span class="text-[14px] font-semibold tabular-nums">{loading ? "Checking..." : sizeLabel(row.category?.bytes ?? null)}</span>
          {#if row.name === "Meetings"}
            <ManageStoredData disabled={loading} title="Manage Meetings" noun="meeting" description="Select meetings to delete."
              confirmation="Selected local transcripts and app-owned HTML exports will be permanently deleted. External copies will remain."
              loadPage={runtimeApi.listManagedMeetings} deleteItem={runtimeApi.deleteManagedMeeting}
              onChanged={reconcileMeetingData} {sizeLabel}/>
          {:else}
            <ManageStoredData disabled={loading} title="Manage Voice Models" noun="voice model" description="Select unused models to delete."
              confirmation="Selected saved voice versions will be permanently deleted. Your active voice, recordings, datasets and backups will remain."
              loadPage={runtimeApi.listManagedVoiceModels} deleteItem={runtimeApi.deleteManagedVoiceModel}
              onChanged={() => refresh(true)} {sizeLabel}/>
          {/if}
        </div>
      </div>
    {/each}
    {#if other && (!other.complete || (other.bytes ?? 0) > 0)}
      <div class="ti-settings-group-separator flex flex-wrap items-center justify-between gap-3">
        <div class="min-w-0">
          <h4 class="m-0 text-[14px] font-semibold">Other Saved Data</h4>
          <p class="m-0 mt-1 text-[13px] text-[var(--ti-text-muted)]">Local settings and current voice workspace.</p>
        </div>
        <span class="text-[14px] font-semibold tabular-nums">{loading ? "Checking..." : sizeLabel(other.bytes)}</span>
      </div>
    {/if}
    {#if report && !report.ok && !loading}
      <p class="m-0 text-[13px] text-[var(--ti-warning)]" role="status">{report.message}</p>
    {/if}
  </div>
</section>

<section class="ti-panel ti-settings-panel" aria-labelledby="cache-heading">
  <header class="ti-settings-panel-head">
    <h3 id="cache-heading" class="ti-settings-panel-title"><Database size={18} strokeWidth={1.8} aria-hidden="true"/> Cache</h3>
  </header>
  <div class="ti-settings-panel-body">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="min-w-0">
        <h4 class="m-0 text-[14px] font-semibold">Temporary Files</h4>
        <p id="cache-safety-note" class="m-0 mt-1 text-[13px] text-[var(--ti-text-muted)]">Safe cleanup is unavailable; cached data may be needed for recovery.</p>
      </div>
      <div class="flex flex-wrap items-center gap-3">
        <span class="text-[14px] font-semibold">Unavailable</span>
        <button type="button" class="ti-button ti-button-secondary" disabled aria-describedby="cache-safety-note">Clear</button>
      </div>
    </div>
  </div>
</section>

<section class="ti-panel ti-settings-panel" aria-labelledby="data-location-heading">
  <header class="ti-settings-panel-head">
    <h3 id="data-location-heading" class="ti-settings-panel-title"><FolderOpen size={18} strokeWidth={1.8} aria-hidden="true"/> Data Location</h3>
  </header>
  <div class="ti-settings-panel-body">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <p class="m-0 text-[13px] text-[var(--ti-text-muted)]">Local storage folder.</p>
      <button type="button" class="ti-button ti-button-secondary" disabled={opening} onclick={() => void openFolder()}>{opening ? "Opening..." : "Open Folder"}</button>
    </div>
    {#if folderMessage}<p class="m-0 text-[13px] text-[var(--ti-text-muted)]" role="status">{folderMessage}</p>{/if}
  </div>
</section>
