<script lang="ts">
  import { AudioLines, Mic, Settings, HardDrive, Hash } from "@lucide/svelte";
  import type { AppRoute } from "../../app/shared/types";
  import type { RuntimeSettings } from "../../app/shared/types";
  import SidebarUserControls from "./SidebarUserControls.svelte";
  import type { MeetingVoiceSelection } from "./meetingVoiceSelection.svelte.ts";
  import MeetingLibraryNavigation from "./MeetingLibraryNavigation.svelte";
  import type { MeetingLibrary, MeetingLibraryChange } from "../../app/bridge/runtimeApi";
  import TranslateITMark from "../brand/TranslateITMark.svelte";

  type MeetingSection = "live" | "last" | "session";
  type SettingsTab = "meeting" | "translation" | "saved-data";

  let {
    active, presence, meetingSection, settingsTab, meetingLive = false,
    meetingMuted = false, muteBusy = false, voiceSelectionRevision = 0, voice, settings, resourcesLocked = false,
    voiceSelectionLocked = false, previewReadOnly = false, onNavigate,
    onMeetingSection, onSettingsTab, onToggleMute, onSettingsChange,
    onRefresh, onNotice,
    library = null, selectedSessionId = null, liveSessionId = null, selectedSurface = "recent",
    onOpenSession, onLibraryChange, onDeleteSession, onRefreshLibrary,
  }: {
    active: AppRoute;
    presence: string;
    meetingSection: MeetingSection;
    settingsTab: SettingsTab;
    meetingLive?: boolean;
    meetingMuted?: boolean;
    muteBusy?: boolean;
    voiceSelectionRevision?: number;
    voice: MeetingVoiceSelection;
    settings: RuntimeSettings;
    resourcesLocked?: boolean;
    voiceSelectionLocked?: boolean;
    previewReadOnly?: boolean;
    onNavigate: (route: AppRoute) => void;
    onMeetingSection: (section: MeetingSection) => void;
    onSettingsTab: (tab: SettingsTab) => void;
    onToggleMute: () => void | Promise<void>;
    onSettingsChange: (next: RuntimeSettings) => void | Promise<void>;
    onRefresh: (message?: string) => void | Promise<void>;
    onNotice: (message: string) => void;
    library?: MeetingLibrary | null;
    selectedSessionId?: string | null;
    liveSessionId?: string | null;
    selectedSurface?: "recent" | "project";
    onOpenSession?: (id: string, surface: "recent" | "project") => void;
    onLibraryChange?: (change: Omit<MeetingLibraryChange, "expectedRevision">) => Promise<boolean>;
    onDeleteSession?: (id: string) => Promise<boolean>;
    onRefreshLibrary?: () => Promise<void>;
  } = $props();

  const settingItems = [
    { id: "translation" as const, label: "General", icon: Settings },
    { id: "meeting" as const, label: "Voice & Audio", icon: Mic },
    { id: "saved-data" as const, label: "Data", icon: HardDrive },
  ];

  const startSelected = $derived(active === "meeting" && meetingSection === "live"
    && !(meetingLive && selectedSessionId
      && library?.sessions.some(session => session.session_id === selectedSessionId)));
  const navigationSessionId = $derived(active === "meeting" &&
    (meetingSection === "session" || (meetingSection === "live" && meetingLive))
      ? selectedSessionId : null);

</script>

<aside class="ti-sidebar flex h-screen min-h-0 w-[var(--ti-sidebar-width)] shrink-0 flex-col bg-[var(--ti-sidebar)]" aria-label="TranslateIT navigation">
  <button
    type="button"
    class="ti-sidebar-brand flex min-h-[var(--ti-header-height)] w-full shrink-0 items-center gap-3 border-b border-[var(--ti-border)] px-4 text-left hover:bg-[var(--ti-surface-hover)]"
    title="Open Live Meeting"
    onclick={() => onMeetingSection("live")}
  >
    <TranslateITMark size={38} />
    <span class="min-w-0 truncate text-[15px] font-bold tracking-[-0.02em]">TranslateIT</span>
  </button>

  <nav class="ti-primary-navigation min-h-0 flex-1 overflow-y-auto px-2.5 py-4" aria-label="Workspace navigation">
    {#if active === "settings" || active === "my-voice"}
      <p class="ti-channel-heading mb-2 px-2 text-[11px] font-semibold uppercase tracking-[0.09em]">SETTINGS</p>
      {#each settingItems as item}
        {@const Icon = item.icon}
        <button type="button" class={"ti-channel-item mb-0.5 min-h-10 w-full rounded-[var(--ti-radius-md)] transition-colors " + (active === "settings" && settingsTab === item.id ? "is-active" : "")}
          aria-current={active === "settings" && settingsTab === item.id ? "page" : undefined}
          aria-label={item.label} aria-controls={active === "settings" ? "settings-category-panel" : undefined} onclick={() => onSettingsTab(item.id)}>
          <Icon size={18} strokeWidth={1.8} aria-hidden="true" />
          <span class="truncate">{item.label}</span>
        </button>
      {/each}
      <div class="mx-2 my-4 border-t border-[var(--ti-border)]"></div>
      <p class="ti-channel-heading mb-2 px-2 text-[11px] font-semibold uppercase tracking-[0.09em]">SETUP</p>
      <button type="button" class={"ti-channel-item w-full " + (active === "my-voice" ? "is-active" : "")}
        aria-current={active === "my-voice" ? "page" : undefined}
        onclick={() => onNavigate("my-voice")}>
        <AudioLines size={18} strokeWidth={1.8} aria-hidden="true"/>
        <span>My Voice</span>
      </button>
    {:else}
      <p class="ti-channel-heading">HOME</p>
      <button type="button" class={"ti-channel-item w-full " + (startSelected ? "is-active" : "")}
        aria-current={startSelected ? "page" : undefined}
        aria-label="Live Meeting workspace" onclick={() => onMeetingSection("live")}>
        <Hash size={18} strokeWidth={1.8} aria-hidden="true"/>
        <span>Live Meeting</span>
      </button>


      {#if onOpenSession && onLibraryChange && onDeleteSession}
        <MeetingLibraryNavigation {library} selectedSessionId={navigationSessionId}
          {liveSessionId} {selectedSurface}
          {onOpenSession}
          onChange={onLibraryChange} {onDeleteSession} {onRefreshLibrary}/>
      {/if}

    {/if}
  </nav>

  <SidebarUserControls {active} {presence} {meetingLive} {meetingMuted}
    {muteBusy} {voiceSelectionRevision} {voice} {settings} {resourcesLocked} {voiceSelectionLocked}
    {previewReadOnly} {onNavigate} {onToggleMute} {onSettingsChange}
    {onRefresh}
    onOpenAudioSettings={() => onSettingsTab("meeting")}
    {onNotice} />
</aside>
