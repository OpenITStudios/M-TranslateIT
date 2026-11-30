<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { Check, Copy, Search } from "@lucide/svelte";
  import { runtimeApi, type MeetingCommittedTurnsSnapshot } from "../../app/bridge/runtimeApi";
  import MeetingTurnBubble from "./MeetingTurnBubble.svelte";
  import {
    DEFAULT_TRANSCRIPT_PREFERENCES, readTranscriptPreferences, subscribeTranscriptPreferences,
    type TranscriptPreferences,
  } from "./transcriptPreferences";
  import { meetingFirstRecordedTime, meetingSessionTitle, filterMeetingTurns, formatMeetingTranscript } from "../../app/runtime/meetingTranscriptPresentation";

  let {
    sessionActive,
    openByDefault = false,
  }: {
    sessionActive: boolean;
    openByDefault?: boolean;
  } = $props();

  let snapshot = $state<MeetingCommittedTurnsSnapshot | null>(null);
  let appearance = $state<TranscriptPreferences>({ ...DEFAULT_TRANSCRIPT_PREFERENCES });
  onMount(() => {
    appearance = readTranscriptPreferences();
    return subscribeTranscriptPreferences((next) => { appearance = next; });
  });
  let query = $state("");
  let copied = $state(false);
  let feedback = $state("");
  let loading = $state(false);
  let readFailed = $state(false);
  let loadedForInactive = false;
  let readRevision = 0;

  const sessionLabel = $derived(meetingSessionTitle(meetingFirstRecordedTime(snapshot?.turns ?? [])));
  const visibleTurns = $derived(filterMeetingTurns(snapshot?.turns ?? [], query));
  onDestroy(() => { readRevision++; });

  async function loadReview(): Promise<void> {
    const revision = ++readRevision;
    loading = true;
    readFailed = false;
    try {
      const result = await runtimeApi.getRecentMeetingTranscript();
      if (revision !== readRevision || sessionActive) return;
      readFailed = !result.ok;
      snapshot = result.ok && result.turns.length > 0 ? result : null;
    } catch {
      if (revision === readRevision && !sessionActive) { snapshot = null; readFailed = true; }
    } finally {
      if (revision === readRevision) loading = false;
    }
  }

  async function copyAll(): Promise<void> {
    if (!snapshot?.turns.length) return;
    const revision = readRevision;
    const value = formatMeetingTranscript(snapshot.turns);
    try {
      await navigator.clipboard.writeText(value);
      if (revision !== readRevision || sessionActive) return;
      copied = true;
      feedback = "Session review copied.";
      window.setTimeout(() => { if (revision === readRevision) copied = false; }, 1400);
    } catch {
      if (revision === readRevision && !sessionActive) feedback = "Couldn't copy the session review.";
    }
  }

  $effect(() => {
    if (sessionActive) {
      readRevision++;
      loadedForInactive = false;
      query = "";
      copied = false;
      feedback = "";
      loading = false;
      readFailed = false;
      snapshot = null;
    } else if (!loadedForInactive) {
      loadedForInactive = true;
      void loadReview();
    }
  });

</script>

{#if !sessionActive && snapshot?.turns.length}
  <section class="min-h-0" aria-label="Last Meeting channel">
    <header class="mb-4 border-b border-[var(--ti-border)] pb-4">
      <strong class="block text-[18px] font-semibold">{sessionLabel}</strong>
      <span class="mt-1 block text-[13px] text-[var(--ti-text-muted)]">Last Meeting · {snapshot.turns.length} phrase{snapshot.turns.length === 1 ? "" : "s"} · Read-only conversation</span>
    </header>
    {#if snapshot.archive_write_errors > 0}
      <p class="mb-4 rounded-[var(--ti-radius-sm)] border border-[var(--ti-warning-border)] bg-[var(--ti-warning-surface)] px-4 py-3 text-[13px] leading-5 text-[var(--ti-warning)]" role="alert">
        Saved transcript may be incomplete. This review contains available in-memory phrases; copy them before starting another Meeting.
      </p>
    {/if}
    <div>
      <div class="mb-4 flex flex-wrap items-center justify-end gap-2 border-b border-[var(--ti-border)] pb-4" role="group" aria-label="Last Meeting conversation tools">
        <label class="relative min-w-0 flex-1 sm:min-w-[190px] sm:max-w-[320px]">
          <Search size={16} class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--ti-text-soft)]" aria-hidden="true" />
          <input class="ti-field min-h-9 w-full pl-10 pr-3 text-[13px]" bind:value={query} placeholder="Search conversation..." aria-label="Search last Meeting" />
        </label>
        <button type="button" class="ti-button ti-button-secondary min-h-9" onclick={() => void copyAll()}>
          {#if copied}<Check size={14} aria-hidden="true" />{:else}<Copy size={14} aria-hidden="true" />{/if}{copied ? "Copied" : "Copy all"}
        </button>
      </div>
      {#if feedback}<p class="mb-3 text-[13px] leading-5" role="status">{feedback}</p>{/if}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need focus to scroll this named region.) -->
      <div class="max-h-[min(68vh,720px)] overflow-y-auto" role="region" aria-label="Last Meeting conversation" tabindex="0">
        {#each visibleTurns as turn (turn.sequence)}
          <div class="px-1 py-2">
            <MeetingTurnBubble {turn} preferences={appearance} />
          </div>
        {/each}
        {#if visibleTurns.length === 0}
          <p class="m-0 px-5 py-6 text-sm text-[var(--ti-text-muted)]">No phrase matches this search.</p>
        {/if}
      </div>
    </div>
  </section>
{:else if openByDefault && !sessionActive}
  <p class="m-0 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] p-4 text-[13px] text-[var(--ti-text-muted)]" role="status">
    {loading ? "Checking last Meeting..." : readFailed ? "Last Meeting could not be checked." : "No last Meeting transcript is available here. Earlier sessions may be in Saved Meeting."}
  </p>
  {#if readFailed && !loading}
    <button type="button" class="ti-button ti-button-secondary mt-3" onclick={() => void loadReview()}>Retry transcript</button>
  {/if}
{/if}
