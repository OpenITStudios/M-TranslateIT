import { myVoiceBuildApi, type MyVoiceBuildStatus } from "../../app/bridge/myVoiceBuildApi";

export type BuiltinVoice = "MaleVoice" | "FemaleVoice";
export type MeetingVoiceChoice = BuiltinVoice | "personal";
type Surface = "sidebar" | "settings";
export const meetingBuiltins: ReadonlyArray<{ id: BuiltinVoice; label: string }> = [
  { id: "MaleVoice", label: "Built-in Male" },
  { id: "FemaleVoice", label: "Built-in Female" },
];

// One shell-scoped presentation owner for Settings and the quick picker.
// Native commands remain the authority; never infer success from a requested value.
export class MeetingVoiceSelection {
  status = $state<MyVoiceBuildStatus | null>(null);
  loading = $state(false);
  busy = $state(false);
  pending = $state<{ surface: Surface; id: BuiltinVoice } | null>(null);
  previewing = $state<MeetingVoiceChoice | null>(null);
  previewGenerating = $state(false);
  private readPromise: Promise<boolean> | null = null;
  private confirmationRevision: Record<Surface, number> = { sidebar: 0, settings: 0 };
  private previewRevision = 0;
  private player: HTMLAudioElement | null = null;
  private url: string | null = null;
  private disposed = false;

  private readonly locked: () => boolean;
  private readonly onNotice: (message: string) => void;
  private readonly onVoiceChanged: (message?: string) => void | Promise<void>;
  private readonly previewReadOnly: boolean;

  constructor(
    locked: () => boolean,
    onNotice: (message: string) => void,
    onVoiceChanged: (message?: string) => void | Promise<void>,
    previewReadOnly = false,
  ) {
    this.locked = locked;
    this.onNotice = onNotice;
    this.onVoiceChanged = onVoiceChanged;
    this.previewReadOnly = previewReadOnly;
  }

  get verified(): boolean {
    return Boolean(this.status && this.status.phase !== "unavailable"
      && this.status.selected_voice_kind !== "unknown");
  }

  get value(): MeetingVoiceChoice | "" {
    if (!this.verified) return "";
    if (this.status?.selected_voice_kind === "personal") return "personal";
    if (this.status?.selected_voice_kind === "built_in") return this.status.selected_builtin_voice_id ?? "";
    return "";
  }

  get label(): string {
    return !this.verified ? "Voice unverified" : this.value === "personal" ? this.personalLabel
      : meetingBuiltins.find(item => item.id === this.value)?.label ?? "Choose a voice";
  }

  get personalLabel(): string {
    const id = this.status?.selected_personal_version_id;
    return this.verified && this.value === "personal" && id && /^[0-9a-f]{64}$/.test(id)
      ? this.status?.selected_personal_display_name || `My Voice · ${id.slice(0, 10)}` : "My Voice";
  }

  get blocked(): boolean {
    return this.locked() || Boolean(this.status?.active || this.status?.preview_active);
  }

  get canChange(): boolean {
    return !this.previewReadOnly && !this.disposed && this.verified && !this.loading
      && !this.busy && !this.previewing && !this.previewGenerating && !this.blocked;
  }

  get personalPreviewVersion(): string | null {
    const id = this.status?.selected_personal_version_id;
    return this.verified && this.value === "personal" && id && /^[0-9a-f]{64}$/.test(id) ? id : null;
  }

  get canPreview(): boolean {
    return this.canChange && !this.pending && (this.value === "MaleVoice" || this.value === "FemaleVoice" || this.personalPreviewVersion !== null);
  }

  private observe(): Promise<boolean> {
    if (this.previewReadOnly || this.disposed) return Promise.resolve(false);
    if (this.readPromise) return this.readPromise;
    this.loading = true;
    const before = this.value;
    const beforeVersion = this.personalPreviewVersion;
    const request = Promise.resolve().then(async () => {
      try {
        const next = await myVoiceBuildApi.getStatus();
        if (this.disposed) return false;
        this.status = next;
        if (!this.verified || this.value !== before || this.personalPreviewVersion !== beforeVersion || (this.blocked && !this.previewGenerating)) {
          this.cancelConfirmation();
          this.stopPreview();
        }
        return this.verified;
      } catch {
        if (!this.disposed) { this.status = null; this.cancelConfirmation(); this.stopPreview(); }
        return false;
      } finally {
        this.readPromise = null;
        if (!this.disposed) this.loading = false;
      }
    });
    this.readPromise = request;
    return request;
  }

  refresh(): Promise<boolean> {
    return this.busy ? Promise.resolve(false) : this.observe();
  }

  cancelConfirmation(surface?: Surface): void {
    // Also invalidate a confirmation response which has not returned yet.
    if (!surface || surface === "sidebar") this.confirmationRevision.sidebar++;
    if (!surface || surface === "settings") this.confirmationRevision.settings++;
    if (!surface || this.pending?.surface === surface) this.pending = null;
  }

  async choose(id: MeetingVoiceChoice, surface: Surface): Promise<boolean> {
    if (this.pending) return false;
    return this.select(id, surface, false);
  }

  async confirm(surface: Surface): Promise<boolean> {
    const pending = this.pending;
    if (!pending || pending.surface !== surface) return false;
    return this.select(pending.id, surface, true);
  }

  private async select(id: MeetingVoiceChoice, surface: Surface, confirmed: boolean): Promise<boolean> {
    if (!this.canChange || this.value === id || (id === "personal" && !this.status?.saved_personal_voice_available)) return false;
    if (id !== "personal" && id !== "MaleVoice" && id !== "FemaleVoice") return false;
    this.busy = true;
    const revision = this.confirmationRevision[surface];
    let accepted = false;
    try {
      const result = id === "personal"
        ? await myVoiceBuildApi.selectSavedPersonalVoice()
        : await myVoiceBuildApi.selectBuiltin(id, confirmed);
      if (this.disposed) return false;
      if (result.state === "approval_required" && id !== "personal" && !confirmed) {
        if (revision === this.confirmationRevision[surface] && !this.blocked) this.pending = { surface, id };
        return false;
      }
      this.pending = null;
      if (result.state === "frontend_bridge_error" || result.build.phase === "unavailable") {
        this.status = null;
        this.onNotice("Voice selection could not be verified. Check status before retrying.");
        return false;
      }
      if (!result.ok) {
        this.onNotice(result.message);
        await this.observe();
        return false;
      }
      accepted = true;
      const verified = await this.observe();
      if (this.disposed) return false;
      const selected = verified && this.value === id;
      await this.onVoiceChanged(selected ? result.message : "Voice selection was accepted, but the selected voice could not be verified.");
      return selected;
    } catch {
      if (!this.disposed) {
        this.status = null;
        this.pending = null;
        this.onNotice(accepted ? "The voice changed, but its status could not be refreshed." : "Voice selection could not be verified. Check status before retrying.");
      }
      return false;
    } finally {
      if (!this.disposed) this.busy = false;
    }
  }

  stopPreview(): void {
    this.previewRevision++;
    const player = this.player;
    this.player = null;
    if (player) {
      player.onended = null;
      player.onerror = null;
      player.pause();
      player.removeAttribute("src");
    }
    if (this.url) URL.revokeObjectURL(this.url);
    this.url = null;
    this.previewing = null;
  }

  async preview(): Promise<void> {
    const id = this.value;
    if (!this.canPreview || !id) return;
    const personalVersion = id === "personal" ? this.personalPreviewVersion : null;
    if (id === "personal" && !personalVersion) return;
    const revision = ++this.previewRevision;
    this.previewing = id;
    this.previewGenerating = Boolean(personalVersion);
    try {
      let bytes: ArrayBuffer | null;
      if (id === "personal" && personalVersion) {
        // This request owns the native preview gate while generating. Do not
        // mistake that same busy state for an unrelated playback conflict.
        try { bytes = await myVoiceBuildApi.getSavedPersonalPreviewAudio(personalVersion); }
        finally {
          if (!this.disposed) {
            try { await this.onVoiceChanged("Voice preview request finished."); }
            finally {
              // An observation started during synthesis may still report the
              // old generation. Finish it, then read current native state.
              if (this.readPromise) await this.readPromise;
              try { await this.observe(); }
              finally { this.previewGenerating = false; }
            }
          }
        }
      } else if (id === "MaleVoice" || id === "FemaleVoice") {
        bytes = await myVoiceBuildApi.getBuiltinPreviewAudio(id);
      } else { this.stopPreview(); return; }
      if (this.disposed || revision !== this.previewRevision) return;
      if (this.blocked || !this.verified || this.value !== id
        || (personalVersion && this.personalPreviewVersion !== personalVersion)) { this.stopPreview(); return; }
      if (!bytes) { this.stopPreview(); this.onNotice("Voice preview is unavailable."); return; }
      this.url = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
      const player = new Audio(this.url);
      this.player = player;
      player.onended = () => { if (this.player === player) this.stopPreview(); };
      player.onerror = () => {
        if (this.player === player) { this.stopPreview(); this.onNotice("Voice preview couldn't be played."); }
      };
      await player.play();
    } catch {
      if (!this.disposed && revision === this.previewRevision) {
        this.stopPreview();
        this.onNotice("Voice preview couldn't be played.");
      }
    }
  }

  dispose(): void {
    this.disposed = true;
    this.cancelConfirmation();
    this.stopPreview();
  }
}
