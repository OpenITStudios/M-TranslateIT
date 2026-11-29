<script lang="ts">
  import { onMount } from "svelte";
  import { MessagesSquare, ChevronDown } from "@lucide/svelte";
  import {
    DEFAULT_TRANSCRIPT_PREFERENCES,
    readTranscriptPreferences,
    subscribeTranscriptPreferences,
    updateTranscriptPreferences,
    type TranscriptPreferences,
  } from "./transcriptPreferences";

  let { onNotice }: { onNotice: (message: string) => void } = $props();

  let preferences = $state<TranscriptPreferences>({ ...DEFAULT_TRANSCRIPT_PREFERENCES });
  let feedback = $state("");

  onMount(() => {
    preferences = readTranscriptPreferences();
    return subscribeTranscriptPreferences((current) => { preferences = current; });
  });

  function update(patch: Partial<TranscriptPreferences>): void {
    const result = updateTranscriptPreferences(patch);
    preferences = result.preferences;
    feedback = result.ok
      ? "Transcript appearance saved on this device."
      : "The preference could not be saved. Your previous settings were kept.";
    onNotice(feedback);
  }

  function changeDisplay(value: string): void {
    if (value === "translation-only") update({ textMode: "translation-only" });
    else if (value === "original-first" || value === "translation-first") {
      update({ textMode: "both", textOrder: value });
    }
  }
</script>

<section class="ti-panel ti-settings-panel" aria-labelledby="transcript-heading">
  <header class="ti-settings-panel-head">
    <h3 id="transcript-heading" class="ti-settings-panel-title"><MessagesSquare size={18} strokeWidth={1.8} aria-hidden="true"/> Transcript</h3>
  </header>
  <div class="ti-settings-panel-body ti-settings-rows">
    <div class="ti-settings-row">
      <label for="settings-transcript-display" class="text-sm font-medium">Display</label>
      <div class="ti-settings-select-wrap w-full sm:w-[220px]">
        <select id="settings-transcript-display" class="ti-field ti-settings-select"
          value={preferences.textMode === "translation-only" ? "translation-only" : preferences.textOrder}
          onchange={(event) => changeDisplay(event.currentTarget.value)}>
          <option value="original-first">Original first</option>
          <option value="translation-first">Translation first</option>
          <option value="translation-only">Translation only</option>
        </select>
        <ChevronDown size={16} strokeWidth={1.8} class="ti-settings-select-chevron" aria-hidden="true"/>
      </div>
    </div>
    <label class="ti-settings-row">
      <span class="text-sm font-medium">Auto-scroll</span>
      <input type="checkbox" class="ti-settings-switch" role="switch" checked={preferences.followLatest}
        onchange={(event) => update({ followLatest: event.currentTarget.checked })}/>
    </label>
    {#if feedback && feedback !== "Transcript appearance saved on this device."}
      <p class="m-0 pb-3 text-[13px] text-[var(--ti-warning)]" role="status">{feedback}</p>
    {/if}
  </div>
</section>
