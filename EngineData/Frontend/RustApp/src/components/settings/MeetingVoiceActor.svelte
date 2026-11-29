<script lang="ts">
  import { onMount, onDestroy, untrack } from "svelte";
  import { AudioLines, ChevronDown, Play, Square, RefreshCw } from "@lucide/svelte";
  import { meetingBuiltins, type MeetingVoiceChoice, type MeetingVoiceSelection } from "../layout/meetingVoiceSelection.svelte.ts";

  let { voice }: { voice: MeetingVoiceSelection } = $props();

  onMount(() => { void voice.refresh(); });
  onDestroy(() => { voice.cancelConfirmation("settings"); voice.stopPreview(); });

  $effect(() => {
    if (voice.blocked && !voice.previewGenerating) untrack(() => { voice.cancelConfirmation("settings"); voice.stopPreview(); });
  });

  function choose(event: Event): void {
    const select = event.currentTarget as HTMLSelectElement;
    const id = select.value as MeetingVoiceChoice;
    // Display remains on the observed selection until the native receipt is verified.
    select.value = voice.value;
    void voice.choose(id, "settings");
  }
</script>

<section class="ti-panel ti-settings-panel" aria-labelledby="voice-actor-heading">
  <header class="ti-settings-panel-head">
    <h3 id="voice-actor-heading" class="ti-settings-panel-title"><AudioLines size={18} strokeWidth={1.8} aria-hidden="true"/> Voice Actor</h3>
  </header>
  <div class="ti-settings-panel-body">
    <div class="flex min-w-0 flex-wrap items-center justify-between gap-3">
      <div class="min-w-0">
        <label for="settings-meeting-voice" class="text-sm font-semibold">Meeting Voice</label>
        <p class="m-0 mt-1 text-[13px] text-[var(--ti-text-muted)]">Voice used for spoken translations.</p>
      </div>
      <div class="ti-settings-select-wrap w-full sm:w-[220px]">
        <select id="settings-meeting-voice" class="ti-field ti-settings-select" value={voice.value}
          disabled={!voice.canChange || voice.pending !== null} onchange={choose}>
          {#if !voice.value}
            <option value="" disabled>{voice.loading ? "Checking..." : voice.verified ? "Choose a voice" : "Voice unverified"}</option>
          {/if}
          {#each meetingBuiltins as item (item.id)}
            <option value={item.id}>{item.label}</option>
          {/each}
          {#if voice.status?.saved_personal_voice_available || voice.value === "personal"}
            <option value="personal">{voice.personalLabel}</option>
          {/if}
        </select>
        <ChevronDown size={16} strokeWidth={1.8} class="ti-settings-select-chevron" aria-hidden="true"/>
      </div>
    </div>
    {#if !voice.verified && !voice.loading}
      <div class="flex flex-wrap items-center justify-between gap-3">
        <p class="m-0 text-[13px] text-[var(--ti-warning)]" role="status">Voice status is unavailable.</p>
        <button type="button" class="ti-button ti-button-secondary" disabled={voice.busy} onclick={() => void voice.refresh()}><RefreshCw size={16} aria-hidden="true"/> Retry status</button>
      </div>
    {:else if voice.blocked && !voice.previewGenerating}
      <p class="m-0 text-[13px] text-[var(--ti-warning)]" role="status">Finish Meeting, recording or voice creation before changing voices.</p>
    {/if}
    {#if voice.pending?.surface === "settings"}
      <div class="ti-settings-group-separator grid gap-3" role="group" aria-label="Confirm voice replacement">
        <p class="m-0 text-sm">Replace the current Meeting voice?</p>
        <p class="m-0 text-[13px] text-[var(--ti-text-muted)]">{voice.pending.id === "MaleVoice" ? "Built-in Male" : "Built-in Female"} will be used for future translated speech.</p>
        <div class="ti-action-row justify-end">
          <button type="button" class="ti-button ti-button-secondary" disabled={voice.busy} onclick={() => voice.cancelConfirmation("settings")}>Cancel</button>
          <button type="button" class="ti-button" disabled={!voice.canChange} onclick={() => void voice.confirm("settings")}>Confirm</button>
        </div>
      </div>
    {:else if voice.value === "MaleVoice" || voice.value === "FemaleVoice" || voice.personalPreviewVersion}
      <div class="flex justify-end">
        <button type="button" class="ti-button ti-button-secondary" aria-busy={voice.previewGenerating}
          disabled={voice.previewGenerating || (!voice.previewing && !voice.canPreview)}
          onclick={() => voice.previewing ? voice.stopPreview() : void voice.preview()}>
          {#if voice.previewGenerating}Generating Preview...
          {:else if voice.previewing}<Square size={16} aria-hidden="true"/> Stop Preview
          {:else}<Play size={16} aria-hidden="true"/> Preview Voice{/if}
        </button>
      </div>
    {:else if voice.value === "personal"}
      <p class="m-0 text-right text-[13px] text-[var(--ti-text-muted)]">Preview requires a verified native saved voice.</p>
    {/if}
  </div>
</section>
