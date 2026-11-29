use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use crate::engine::runtime_events::emit_meeting_runtime_event;
use crate::engine::runtime_state::{latest_runtime_session_state, observe_runtime_session, RuntimeSessionSnapshot};

use super::super::helper_bridge_runtime::unix_ms;
use super::transcript_archive;
use super::{
    MeetingCommittedTurn, MeetingCommittedTurnsSnapshot, MeetingLiveTurnsRead, MeetingOutboundTiming,
    APPLICATION_MEETING_OWNER_ID,
};

const MAX_LIVE_COMMITTED_TURNS: usize = 240;
// The active store retains more turns than the UI preview for live authority.
// Both limits are hard bounds; excess is explicitly counted as lost content.
const MAX_SESSION_COMMITTED_TURNS: usize = 4_096;
const MAX_SESSION_TRANSCRIPT_BYTES: usize = 8 * 1024 * 1024;

fn turn_text_bytes(turn: &MeetingCommittedTurn) -> usize {
    turn.source_text.len().saturating_add(turn.translated_text.len())
}

struct MeetingCommittedTurnStore {
    session_id: String,
    dropped_turn_count: u64,
    // Only the authoritative store changes this revision, under its existing lock.
    revision: u64,
    retained_text_bytes: usize,
    // Compact replay fence independent of bounded transcript retention.
    retired_sequence: u64,
    turns: VecDeque<MeetingCommittedTurn>,
}

impl MeetingCommittedTurnStore {
    fn new(session_id: &str) -> Self {
        Self {
            session_id: session_id.to_string(),
            dropped_turn_count: 0,
            revision: 0,
            retained_text_bytes: 0,
            retired_sequence: 0,
            turns: VecDeque::new(),
        }
    }

    fn enforce_session_limits(&mut self) {
        while self.turns.len() > MAX_SESSION_COMMITTED_TURNS
            || self.retained_text_bytes > MAX_SESSION_TRANSCRIPT_BYTES
        {
            let Some(oldest) = self.turns.pop_front() else {
                self.retained_text_bytes = 0;
                break;
            };
            self.retained_text_bytes =
                self.retained_text_bytes.saturating_sub(turn_text_bytes(&oldest));
            self.retired_sequence = self.retired_sequence.max(oldest.sequence);
            self.dropped_turn_count = self.dropped_turn_count.saturating_add(1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_at(
        &mut self,
        session_id: &str,
        sequence: u64,
        generation: Option<u64>,
        utterance_id: u64,
        lane: &str,
        source_language: &str,
        target_language: &str,
        source_text: &str,
        translated_text: &str,
        delivery_state: Option<&str>,
        outbound_timing: Option<MeetingOutboundTiming>,
        now_unix_ms: u128,
    ) -> Option<MeetingCommittedTurn> {
        if self.session_id != session_id
            || sequence == 0
            || !matches!(lane, "you" | "incoming")
            || !matches!(source_language, "id" | "en")
            || !matches!(target_language, "id" | "en")
            || source_language == target_language
        {
            return None;
        }
        if source_text.trim().is_empty() {
            return None;
        }
        if lane == "you"
            && (generation.is_none() || delivery_state.is_none() || outbound_timing.is_none())
        {
            return None;
        }
        if lane == "incoming"
            && (generation.is_some() || delivery_state.is_some() || outbound_timing.is_some())
        {
            return None;
        }
        // Only a newly inserted source can start MT/TTS. A duplicate sequence
        // or utterance identity must not reopen inference; evicted history is
        // protected by a compact monotonic sequence fence.
        if sequence <= self.retired_sequence {
            return None;
        }
        // Sequence order survives out-of-order lane completion. Reuse the
        // duplicate-sequence search for the insertion point.
        let insert_at = self.turns.binary_search_by_key(&sequence, |turn| turn.sequence).err()?;
        if self.turns.iter().any(|turn| {
            turn.lane == lane && turn.generation == generation && turn.utterance_id == utterance_id
        }) {
            return None;
        }

        let turn = MeetingCommittedTurn {
            session_id: session_id.to_string(),
            sequence,
            generation,
            utterance_id,
            lane: lane.to_string(),
            source_language: source_language.to_string(),
            target_language: target_language.to_string(),
            source_text: source_text.to_string(),
            translated_text: translated_text.to_string(),
            translation_state: if translated_text.trim().is_empty() {
                "pending".to_string()
            } else {
                "translated".to_string()
            },
            delivery_state: delivery_state.map(str::to_string),
            outbound_timing,
            created_unix_ms: now_unix_ms,
            updated_unix_ms: now_unix_ms,
        };
        self.retained_text_bytes =
            self.retained_text_bytes.saturating_add(turn_text_bytes(&turn));
        // The archive owns an accepted copy before bounded Live memory can
        // evict it, including a single unusually long recognized utterance.
        let archived = turn.clone();
        self.turns.insert(insert_at, turn);
        self.enforce_session_limits();
        self.revision += 1;
        Some(archived)
    }

    fn finish_translation_at(
        &mut self,
        session_id: &str,
        sequence: u64,
        generation: Option<u64>,
        utterance_id: u64,
        lane: &str,
        translated: Option<&str>,
        now_unix_ms: u128,
    ) -> Option<MeetingCommittedTurn> {
        if self.session_id != session_id || sequence == 0 || !matches!(lane, "you" | "incoming") {
            return None;
        }
        let index = self.turns.binary_search_by_key(&sequence, |turn| turn.sequence).ok()?;
        let turn = self.turns.get_mut(index)?;
        if turn.session_id != session_id || turn.generation != generation
            || turn.utterance_id != utterance_id || turn.lane != lane
        {
            return None;
        }
        // Once a turn is complete, failed, or interrupted, stale results cannot
        // rewrite its recognized text, translation or playback state.
        if turn.translation_state != "pending"
            || terminal_delivery_state(turn.delivery_state.as_deref())
        {
            return None;
        }
        let previous_bytes = turn.translated_text.len();
        if let Some(text) = translated.filter(|text| !text.trim().is_empty()) {
            turn.translated_text = text.trim().to_string();
            turn.translation_state = "translated".to_string();
            if lane == "you" {
                turn.delivery_state = Some("preparing_voice".to_string());
            }
        } else {
            turn.translated_text.clear();
            turn.translation_state = "failed".to_string();
            if lane == "you" {
                turn.delivery_state = Some("output_failed".to_string());
            }
        }
        turn.updated_unix_ms = now_unix_ms;
        // Retention may evict this turn when its translation expands the
        // text budget. Return the verified final version to the archive first.
        let archived = turn.clone();
        self.retained_text_bytes = self.retained_text_bytes
            .saturating_sub(previous_bytes)
            .saturating_add(turn.translated_text.len());
        self.enforce_session_limits();
        self.revision += 1;
        Some(archived)
    }

    // The shared sequence already orders the retained conversation. Resolve
    // one exact outbound turn without scanning history or adding a second index.
    fn outbound_turn_mut(
        &mut self,
        session_id: &str,
        generation: u64,
        sequence: u64,
        utterance_id: u64,
    ) -> Option<&mut MeetingCommittedTurn> {
        if self.session_id != session_id || sequence == 0 {
            return None;
        }
        let index = self.turns.binary_search_by_key(&sequence, |turn| turn.sequence).ok()?;
        let turn = self.turns.get_mut(index)?;
        if turn.session_id != session_id || turn.generation != Some(generation)
            || turn.utterance_id != utterance_id || turn.lane != "you"
        {
            return None;
        }
        Some(turn)
    }

    fn update_delivery_state_at(
        &mut self,
        session_id: &str,
        generation: u64,
        sequence: u64,
        utterance_id: u64,
        delivery_state: &str,
        now_unix_ms: u128,
    ) -> Option<MeetingCommittedTurn> {
        if !matches!(
                delivery_state,
                "translating"
                    | "preparing_voice"
                    | "queued"
                    | "speaking"
                    | "output_complete"
                    | "output_failed"
                    | "interrupted"
            )
        {
            return None;
        }
        let turn = self.outbound_turn_mut(session_id, generation, sequence, utterance_id)?;

        if terminal_delivery_state(turn.delivery_state.as_deref()) {
            // Repeated terminal acknowledgement is idempotent, but Stop,
            // failure and completion cannot rewrite one another.
            return (turn.delivery_state.as_deref() == Some(delivery_state)).then(|| turn.clone());
        }
        // Only begin_playback_at owns queued -> speaking, after checking the
        // exact session/generation/sequence, translation and queued state.
        // A generic delivery update must never bypass that at-most-once claim.
        if delivery_state == "speaking" {
            return None;
        }
        // Native output can be marked complete only after its committed turn
        // was claimed for playback. Failures and Stop may still finalize from
        // earlier states without inventing first-audio delivery.
        if delivery_state == "output_complete"
            && (turn.translation_state != "translated"
                || turn.delivery_state.as_deref() != Some("speaking"))
        {
            return None;
        }
        // Once audio is queued or playing, delayed AI-stage results cannot
        // move the same turn backwards while playback/Stop owns its outcome.
        if matches!(turn.delivery_state.as_deref(), Some("queued" | "speaking"))
            && matches!(delivery_state, "translating" | "preparing_voice")
        {
            return None;
        }
        // A stale enqueue cannot send a translated or playing unit backwards.
        if delivery_state == "queued"
            && (turn.translation_state != "translated"
                || turn.delivery_state.as_deref() != Some("preparing_voice"))
        {
            return None;
        }
        // A terminal delivery transition may occur while MT is still
        // pending (mute, source switch, or an unavailable route). Retire
        // that exact translation too; completed text remains untouched.
        if terminal_delivery_state(Some(delivery_state)) && turn.translation_state == "pending" {
            turn.translation_state = "failed".into();
        }
        turn.delivery_state = Some(delivery_state.to_string());
        turn.updated_unix_ms = now_unix_ms;
        let archived = turn.clone();
        self.revision += 1;
        Some(archived)
    }

    fn begin_playback_at(
        &mut self,
        session_id: &str,
        generation: u64,
        sequence: u64,
        utterance_id: u64,
        now_unix_ms: u128,
    ) -> Option<MeetingCommittedTurn> {
        let turn = self.outbound_turn_mut(session_id, generation, sequence, utterance_id)?;
        if turn.translation_state != "translated"
            || turn.delivery_state.as_deref() != Some("queued")
        {
            return None;
        }
        // Claim queued -> speaking exactly once before native audio is attempted.
        turn.delivery_state = Some("speaking".to_string());
        turn.updated_unix_ms = now_unix_ms;
        let archived = turn.clone();
        self.revision += 1;
        Some(archived)
    }

    fn update_outbound_timing_at(
        &mut self,
        session_id: &str,
        generation: u64,
        sequence: u64,
        utterance_id: u64,
        timing: &MeetingOutboundTiming,
        now_unix_ms: u128,
    ) -> Option<MeetingCommittedTurn> {
        let turn = self.outbound_turn_mut(session_id, generation, sequence, utterance_id)?;
        turn.outbound_timing = Some(timing.clone());
        turn.updated_unix_ms = now_unix_ms;
        let archived = turn.clone();
        self.revision += 1;
        Some(archived)
    }

    fn interrupt_generation_at(
        &mut self,
        generation: u64,
        now_unix_ms: u128,
    ) -> Vec<MeetingCommittedTurn> {
        let mut changed = Vec::new();
        for turn in &mut self.turns {
            // Outbound output may have been interrupted before local playback.
            // Incoming audio has no playback generation, but its translation
            // is also terminal when Stop revokes session authority.
            let interrupted_outbound = turn.generation == Some(generation)
                && !terminal_delivery_state(turn.delivery_state.as_deref());
            let unfinished_incoming = turn.lane == "incoming"
                && turn.translation_state == "pending";
            if interrupted_outbound || unfinished_incoming {
                if interrupted_outbound {
                    turn.delivery_state = Some("interrupted".to_string());
                }
                if turn.translation_state == "pending" {
                    turn.translation_state = "failed".to_string();
                }
                turn.updated_unix_ms = now_unix_ms;
                // Only actual changed entries need a durable update.
                changed.push(turn.clone());
            }
        }
        if !changed.is_empty() {
            self.revision += 1;
        }
        changed
    }

    // On-demand aggregate over already bounded committed turns. Only
    // successful outbound playback with a measured first-audio time counts.
    fn outbound_latency_distribution(&self) -> Option<(usize, u64, u64)> {
        let mut samples: Vec<u64> = self.turns.iter()
            .filter(|turn| turn.lane == "you"
                && turn.delivery_state.as_deref() == Some("output_complete"))
            .filter_map(|turn| turn.outbound_timing.as_ref()
                .and_then(|timing| timing.outbound_latency_ms))
            .collect();
        if samples.is_empty() {
            return None;
        }
        samples.sort_unstable();
        let count = samples.len();
        // Nearest-rank P50/P95 over the already capped rolling turn store.
        let p50 = samples[(count * 50).div_ceil(100) - 1];
        let p95 = samples[(count * 95).div_ceil(100) - 1];
        Some((count, p50, p95))
    }

    fn snapshot_for_review(&self) -> MeetingCommittedTurnsSnapshot {
        // Both active and Last Meeting views use the same bounded tail.
        // Manual HTML export reads the complete available disk archive.
        let hidden = self.turns.len().saturating_sub(MAX_LIVE_COMMITTED_TURNS);
        let archive_errors = transcript_archive::active_write_errors(&self.session_id);
        let archive_unverified = archive_errors.is_err();
        MeetingCommittedTurnsSnapshot {
            ok: !archive_unverified,
            has_session: true,
            session_id: Some(self.session_id.clone()),
            turns: self.turns.iter().skip(hidden).cloned().collect(),
            dropped_turn_count: self.dropped_turn_count,
            archive_write_errors: archive_errors.unwrap_or(0),
            truncated: self.dropped_turn_count > 0,
            blocker: if archive_unverified {
                "transcript_archive:writer_state_unavailable".to_string()
            } else { String::new() },
            note: if archive_unverified {
                "Saved transcript writer status is unavailable; refresh after Retry Stop.".to_string()
            } else if self.dropped_turn_count > 0 {
                format!(
                    "The Live-memory buffer released {} earlier turns. The saved disk archive may retain them if each write succeeded.",
                    self.dropped_turn_count,
                )
            } else if hidden > 0 {
                "Showing latest 240 phrases; export manually for the full available saved session.".to_string()
            } else {
                "Currently retained Meeting turns for review.".to_string()
            },
            runtime_claim: "meeting_committed_turn_snapshot_source_contract_not_rendered_runtime_proof".to_string(),
        }
    }

    #[cfg(test)]
    fn snapshot(&self) -> MeetingCommittedTurnsSnapshot {
        self.read_live(None, transcript_archive::active_write_errors(&self.session_id)).snapshot
    }

    fn read_live(
        &self,
        known_revision: Option<&str>,
        archive_errors: Result<u64, String>,
    ) -> MeetingLiveTurnsRead {
        // Archive health can change independently of the turn store. An
        // unknown observation never authorizes an unchanged receipt.
        let revision = archive_errors.as_ref().ok().map(|errors|
            format!("{}:{}:{}", self.session_id, self.revision, errors));
        let unchanged = revision.as_deref().is_some_and(|value| known_revision == Some(value));
        let mut turns = Vec::new();
        if !unchanged {
            // Clone only the visible tail, and only when the observation changed.
            turns.extend(self.turns.iter().rev().take(MAX_LIVE_COMMITTED_TURNS).cloned());
            turns.reverse();
        }
        let archive_unverified = archive_errors.is_err();
        let snapshot = MeetingCommittedTurnsSnapshot {
            ok: !archive_unverified,
            has_session: true,
            session_id: Some(self.session_id.clone()),
            turns,
            dropped_turn_count: self.dropped_turn_count,
            archive_write_errors: archive_errors.unwrap_or(0),
            truncated: self.dropped_turn_count > 0,
            blocker: if archive_unverified {
                "transcript_archive:writer_state_unavailable".to_string()
            } else { String::new() },
            note: if archive_unverified {
                "Saved transcript writer status is unavailable; refresh after Retry Stop.".to_string()
            } else if self.dropped_turn_count > 0 {
                format!("{} earlier phrases left the bounded Live memory buffer; saved disk entries may still be available.", self.dropped_turn_count)
            } else if self.turns.len() > MAX_LIVE_COMMITTED_TURNS {
                "Showing the latest 240 phrases. Earlier phrases remain available for manual export.".to_string()
            } else {
                "Live Meeting transcription reflects the latest retained recognized source and available translations.".to_string()
            },
            runtime_claim: "meeting_committed_turn_snapshot_source_contract_not_rendered_runtime_proof".to_string(),
        };
        MeetingLiveTurnsRead { snapshot, live_revision: revision, unchanged, status: None }
    }
}

static MEETING_COMMITTED_TURNS: OnceLock<Mutex<Option<MeetingCommittedTurnStore>>> =
    OnceLock::new();
static LAST_ENDED_MEETING_TRANSCRIPT: OnceLock<Mutex<Option<MeetingCommittedTurnsSnapshot>>> =
    OnceLock::new();

fn committed_turn_store() -> &'static Mutex<Option<MeetingCommittedTurnStore>> {
    MEETING_COMMITTED_TURNS.get_or_init(|| Mutex::new(None))
}

fn ended_transcript_store() -> &'static Mutex<Option<MeetingCommittedTurnsSnapshot>> {
    LAST_ENDED_MEETING_TRANSCRIPT.get_or_init(|| Mutex::new(None))
}

fn terminal_delivery_state(state: Option<&str>) -> bool {
    matches!(
        state,
        Some("output_complete" | "output_failed" | "interrupted")
    )
}

// Projection only: an ended or interrupted archive must never describe
// unfinished work as active or fabricate successful playback.
pub(super) fn normalize_ended_turn(turn: &mut MeetingCommittedTurn) {
    if turn.translation_state == "pending" {
        turn.translation_state = "failed".to_string();
    }
    if turn.lane == "you" && !terminal_delivery_state(turn.delivery_state.as_deref()) {
        turn.delivery_state = Some("interrupted".to_string());
    }
}

// Finalized worker results must be admitted while the committed-turn mutex
// is held. A pre-lock Live check can become stale after Stop revoked authority
// and finalized already-pending turns, otherwise letting old work arrive late.
// The caller owns the turn mutex; Stop's turn interruption takes that same
// mutex after revoking authority, so one mutation is ordered before the other.
fn live_turn_owner_matches(
    snapshot: Option<&RuntimeSessionSnapshot>,
    session_id: &str,
    generation: Option<u64>,
) -> bool {
    snapshot.is_some_and(|session| {
        session.owner_id == APPLICATION_MEETING_OWNER_ID
            && session.session_id == session_id
            && session.authority_active
            && session.phase == "live"
            && generation.is_none_or(|value| session.generation == value)
    })
}

pub(super) fn reset_committed_turns(session_id: &str) {
    if let Ok(mut ended) = ended_transcript_store().lock() {
        *ended = None;
    }
    if let Ok(mut guard) = committed_turn_store().lock() {
        *guard = Some(MeetingCommittedTurnStore::new(session_id));
    }
}

pub(super) fn clear_committed_turns_for_session(session_id: &str) -> bool {
    // Flush the bounded background disk writer before releasing in-memory
    // transcript ownership; failures stay recoverable through Retry Stop.
    let Some(errors) = transcript_archive::finish_session(session_id) else {
        return false;
    };
    // The review was retained before Stop drained the writer. Merge the
    // final error count before releasing the active in-memory transcript.
    if !record_finished_archive_errors(session_id, errors) {
        return false;
    }
    let Ok(mut guard) = committed_turn_store().lock() else {
        return false;
    };
    if guard
        .as_ref()
        .map(|store| store.session_id == session_id)
        .unwrap_or(false)
    {
        *guard = None;
    }
    true
}

pub(super) fn record_finished_archive_errors(session_id: &str, errors: u64) -> bool {
    let Ok(mut ended) = ended_transcript_store().lock() else { return false };
    if let Some(snapshot) = ended.as_mut().filter(|snapshot|
        snapshot.session_id.as_deref() == Some(session_id))
    {
        // Retry Stop with no remaining writer must not erase a known loss.
        snapshot.archive_write_errors = snapshot.archive_write_errors.max(errors);
    }
    true
}

// No-session Stop may discard orphaned active turns but must preserve the
// last explicitly ended Meeting until the next Start resets it for privacy.
// Explicit archive deletion also removes the private in-memory last-session review.
pub(super) fn forget_ended_saved_session(session_id: &str) {
    if let Ok(mut ended) = ended_transcript_store().lock() {
        if ended.as_ref().and_then(|snapshot| snapshot.session_id.as_deref()) == Some(session_id) {
            *ended = None;
        }
    }
}

pub(super) fn clear_inactive_committed_turns() -> bool {
    let Ok(mut guard) = committed_turn_store().lock() else {
        return false;
    };
    *guard = None;
    true
}

// The no-snapshot Stop path still owns the bounded active transcript.
// Retain it before releasing the matching writer, never invent a session ID.
pub(super) fn retain_inactive_committed_turns_for_review() -> bool {
    let session_id = match committed_turn_store().lock() {
        Ok(guard) => guard.as_ref().map(|store| store.session_id.clone()),
        Err(_) => return false,
    };
    session_id.as_deref().is_none_or(retain_committed_turns_for_review)
}

pub(super) fn retain_committed_turns_for_review(session_id: &str) -> bool {
    let Ok(guard) = committed_turn_store().lock() else {
        return false;
    };
    let Some(store) = guard.as_ref() else {
        return true;
    };
    if store.session_id != session_id {
        return false;
    }
    let mut snapshot = store.snapshot_for_review();
    snapshot.has_session = false;
    // Ending a session also ends all uncompleted incoming/outgoing work. The
    // last-session review must never display "Translating..." forever.
    for turn in &mut snapshot.turns {
        normalize_ended_turn(turn);
    }
    drop(guard);
    let Ok(mut ended) = ended_transcript_store().lock() else {
        return false;
    };
    if let Some(previous) = ended.as_ref().filter(|previous|
        previous.session_id.as_deref() == Some(session_id))
    {
        // A Retry Stop can re-retain after the writer has already exited.
        // Do not replace its final error count with the absent writer's zero.
        snapshot.archive_write_errors = snapshot.archive_write_errors.max(previous.archive_write_errors);
    }
    *ended = if snapshot.turns.is_empty() { None } else { Some(snapshot) };
    true
}

pub(super) fn recent_committed_turn_snapshot() -> Option<MeetingCommittedTurnsSnapshot> {
    // Only the active authoritative Meeting session or the last explicitly
    // stopped session may be reviewed. Never expose a foreign runtime owner.
    if let Some(session) = latest_runtime_session_state().snapshot {
        if session.owner_id == APPLICATION_MEETING_OWNER_ID {
            if let Ok(guard) = committed_turn_store().lock() {
                if let Some(store) = guard.as_ref() {
                    if store.session_id == session.session_id && !store.turns.is_empty() {
                        return Some(store.snapshot_for_review());
                    }
                }
            }
        }
    }
    ended_transcript_store().lock().ok().and_then(|guard| guard.clone())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn commit_meeting_turn(
    session_id: &str,
    sequence: u64,
    generation: Option<u64>,
    utterance_id: u64,
    lane: &str,
    source_language: &str,
    target_language: &str,
    source_text: &str,
    translated_text: &str,
    delivery_state: Option<&str>,
    outbound_timing: Option<MeetingOutboundTiming>,
) -> bool {
    // A native Live generation is not permission to feed an unadmitted
    // translation engine into the canonical outbound transcript store.
    // Incoming Meeting Sound remains independent and unchanged.
    if lane == "you" && !super::local_translated_meeting_route_admitted() {
        return false;
    }
    let Ok(mut guard) = committed_turn_store().lock() else {
        return false;
    };
    // Stop revokes runtime authority first, then obtains this turn mutex.
    // Recheck Live while holding it: a late ASR result cannot insert a
    // pending turn after Stop already finalized the old session.
    if !observe_runtime_session(|snapshot| live_turn_owner_matches(snapshot, session_id, generation))
        .unwrap_or(false) {
        return false;
    }
    let Some(store) = guard.as_mut() else {
        return false;
    };
    let committed = store.commit_at(
        session_id,
        sequence,
        generation,
        utterance_id,
        lane,
        source_language,
        target_language,
        source_text,
        translated_text,
        delivery_state,
        outbound_timing,
        unix_ms(),
    );
    let accepted = committed.is_some();
    if let Some(turn) = committed {
        transcript_archive::queue_turn(turn);
    }
    drop(guard);
    if accepted {
        emit_meeting_runtime_event("turn_committed", Some(session_id), Some(sequence));
    }
    accepted
}

// Both lanes promote terminal native translation receipts through the same
// canonical turn owner. Incoming deferral/expiry is handled before this call.
// A rejected commit never returns text that could reach voice synthesis.
pub(super) fn commit_meeting_translation_response<'a>(
    turn: super::MeetingTurnIdentity<'_>,
    response: &'a super::HelperBridgeWorkerResponse,
    source_language: &str,
    target_language: &str,
) -> Result<Option<&'a str>, String> {
    let outcome = super::classify_meeting_translation_response(response, source_language, target_language);
    let committed = finish_meeting_turn_translation(
        turn.session_id, turn.event_sequence, turn.generation, turn.utterance_id,
        turn.lane(), outcome.as_ref().ok().copied(),
    );
    outcome.map(|text| committed.then_some(text))
}

pub(super) fn finish_meeting_turn_translation(
    session_id: &str,
    sequence: u64,
    generation: Option<u64>,
    utterance_id: u64,
    lane: &str,
    translated: Option<&str>,
) -> bool {
    if lane == "you" && !super::local_translated_meeting_route_admitted() {
        return false;
    }
    let Ok(mut guard) = committed_turn_store().lock() else {
        return false;
    };
    // Translation may return after Stop, even when its pre-request check was
    // Live. Keep the final eligibility read inside this store lock, so it is
    // serialized with the Stop interruption of pending translations.
    if !observe_runtime_session(|snapshot| live_turn_owner_matches(snapshot, session_id, generation))
        .unwrap_or(false) {
        return false;
    }
    let Some(store) = guard.as_mut() else {
        return false;
    };
    let updated = store.finish_translation_at(
        session_id, sequence, generation, utterance_id, lane, translated, unix_ms(),
    );
    let accepted = updated.is_some();
    if let Some(turn) = updated {
        transcript_archive::queue_turn(turn);
    }
    drop(guard);
    if accepted {
        emit_meeting_runtime_event("translation_state_changed", Some(session_id), Some(sequence));
    }
    accepted
}

// Sequence + source identity and queued state must all agree before audio.
pub(super) fn begin_committed_playback(
    session_id: &str,
    generation: u64,
    sequence: u64,
    utterance_id: u64,
) -> bool {
    // The single committed-turn owner reserves output for LOCAL translation
    // only. An unverified Codex candidate cannot borrow an existing source
    // identity or enqueue GPT-SoVITS playback.
    if !super::local_translated_meeting_route_admitted() {
        return false;
    }
    let Ok(mut guard) = committed_turn_store().lock() else {
        return false;
    };
    if !observe_runtime_session(|snapshot| live_turn_owner_matches(snapshot, session_id, Some(generation)))
        .unwrap_or(false) {
        return false;
    }
    let Some(store) = guard.as_mut() else {
        return false;
    };
    let receipt = store.begin_playback_at(session_id, generation, sequence, utterance_id, unix_ms());
    let claimed = receipt.is_some();
    if let Some(turn) = receipt {
        transcript_archive::queue_turn(turn);
    }
    drop(guard);
    if claimed {
        emit_meeting_runtime_event("delivery_state_changed", Some(session_id), Some(sequence));
    }
    claimed
}

pub(super) fn update_committed_turn_delivery_state(
    session_id: &str,
    generation: u64,
    sequence: u64,
    utterance_id: u64,
    delivery_state: &str,
) -> bool {
    // Stop's interrupted mutation is permitted after authority revocation.
    // All other translated-output states require the admitted Local route.
    if delivery_state != "interrupted" && !super::local_translated_meeting_route_admitted() {
        return false;
    }
    let Ok(mut guard) = committed_turn_store().lock() else {
        return false;
    };
    // Explicit interruption is also used to retire old work after authority
    // revocation. Every other state transition (including output_complete)
    // must still belong to the current Live generation, or a late native
    // completion could falsely survive Stop as successfully delivered.
    if delivery_state != "interrupted" {
        if !observe_runtime_session(|snapshot| live_turn_owner_matches(snapshot, session_id, Some(generation)))
            .unwrap_or(false) {
            return false;
        }
    }
    let Some(store) = guard.as_mut() else {
        return false;
    };
    let receipt = store.update_delivery_state_at(
        session_id,
        generation,
        sequence,
        utterance_id,
        delivery_state,
        unix_ms(),
    );
    let updated = receipt.is_some();
    if let Some(turn) = receipt {
        // Idempotent terminal acknowledgements still replace the exact
        // archived entry; never append or change the accepted outcome.
        transcript_archive::queue_turn(turn);
    }
    drop(guard);
    if updated {
        emit_meeting_runtime_event("delivery_state_changed", Some(session_id), None);
    }
    updated
}

pub(super) fn update_committed_turn_outbound_timing(
    session_id: &str,
    generation: u64,
    sequence: u64,
    utterance_id: u64,
    timing: &MeetingOutboundTiming,
) -> bool {
    let Ok(mut guard) = committed_turn_store().lock() else {
        return false;
    };
    if !observe_runtime_session(|snapshot| live_turn_owner_matches(snapshot, session_id, Some(generation)))
        .unwrap_or(false) {
        return false;
    }
    let Some(store) = guard.as_mut() else {
        return false;
    };
    let receipt = store.update_outbound_timing_at(session_id, generation, sequence, utterance_id, timing, unix_ms());
    let updated = receipt.is_some();
    if let Some(turn) = receipt {
        transcript_archive::queue_turn(turn);
    }
    updated
}

pub(super) fn interrupt_committed_turns_for_generation(session_id: &str, generation: u64) {
    let Ok(mut guard) = committed_turn_store().lock() else {
        return;
    };
    let Some(store) = guard.as_mut() else {
        return;
    };
    if store.session_id != session_id {
        return;
    }
    // Stop's interruption state must reach the disk queue before the Finish
    // record. The writer preserves exactly the enqueue order of mutations.
    for turn in store.interrupt_generation_at(generation, unix_ms()) {
        transcript_archive::queue_turn(turn);
    }
}

fn empty_committed_turn_snapshot(
    has_session: bool,
    session_id: Option<String>,
    blocker: &str,
    note: &str,
) -> MeetingCommittedTurnsSnapshot {
    MeetingCommittedTurnsSnapshot {
        ok: blocker.is_empty(),
        has_session,
        session_id,
        turns: Vec::new(),
        dropped_turn_count: 0,
        archive_write_errors: 0,
        truncated: false,
        blocker: blocker.to_string(),
        note: note.to_string(),
        runtime_claim: "meeting_committed_turn_snapshot_source_contract_not_rendered_runtime_proof"
            .to_string(),
    }
}

pub(super) fn committed_turn_health_counts() -> (usize, u64, bool) {
    committed_turn_store()
        .lock()
        .ok()
        .and_then(|guard| {
            guard.as_ref().map(|store| {
                (
                    store.turns.len().min(MAX_LIVE_COMMITTED_TURNS),
                    store.dropped_turn_count,
                    store.dropped_turn_count > 0,
                )
            })
        })
        .unwrap_or((0, 0, false))
}

// Diagnostics use only the current application Meeting authority; never
// return private turns, identities, or wall-clock speech timestamps.
pub(super) fn current_outbound_latency_distribution() -> Option<(usize, u64, u64)> {
    let session = latest_runtime_session_state().snapshot?;
    if session.owner_id != APPLICATION_MEETING_OWNER_ID {
        return None;
    }
    let guard = committed_turn_store().lock().ok()?;
    let store = guard.as_ref()?;
    if store.session_id != session.session_id {
        return None;
    }
    store.outbound_latency_distribution()
}

pub(super) fn current_committed_turn_snapshot(
    known_revision: Option<&str>,
    expected_status: Option<&super::MeetingSessionStatus>,
) -> MeetingLiveTurnsRead {
    let session = latest_runtime_session_state().snapshot;
    let Some(session) = session else {
        return MeetingLiveTurnsRead::full(empty_committed_turn_snapshot(
            false,
            None,
            "",
            "No application Meeting session currently owns committed transcript turns.",
        ));
    };
    if session.owner_id != APPLICATION_MEETING_OWNER_ID {
        return MeetingLiveTurnsRead::full(empty_committed_turn_snapshot(
            true,
            Some(session.session_id),
            "meeting_committed_turns:owner_conflict",
            "Committed Meeting turns are unavailable because another runtime owner holds the active session.",
        ));
    }

    let session_id = session.session_id;
    if expected_status.is_some_and(|status| !status.has_session
        || status.owner_id.as_deref() != Some(APPLICATION_MEETING_OWNER_ID)
        || status.session_id.as_deref() != Some(session_id.as_str())
        || status.generation != Some(session.generation))
    {
        return MeetingLiveTurnsRead::full(empty_committed_turn_snapshot(
            true, Some(session_id), "meeting_committed_turns:session_mismatch",
            "Meeting identity changed during reconciliation; refresh the current session.",
        ));
    }
    let Ok(guard) = committed_turn_store().lock() else {
        return MeetingLiveTurnsRead::full(empty_committed_turn_snapshot(
            true,
            Some(session_id),
            "meeting_committed_turns:state_lock_failed",
            "Committed Meeting turn state is temporarily unavailable.",
        ));
    };
    let Some(store) = guard.as_ref() else {
        return MeetingLiveTurnsRead::full(empty_committed_turn_snapshot(
            true,
            Some(session_id),
            "",
            "The active Meeting session has not committed any translated turns yet.",
        ));
    };
    if store.session_id != session_id {
        return MeetingLiveTurnsRead::full(empty_committed_turn_snapshot(
            true,
            Some(session_id),
            "meeting_committed_turns:session_mismatch",
            "Committed Meeting turn state does not belong to the current application Meeting session.",
        ));
    }

    store.read_live(known_revision, transcript_archive::observe_active_write_errors(&store.session_id))
}

#[cfg(test)]
mod tests {
    use super::{
        normalize_ended_turn, MeetingCommittedTurnStore, MeetingCommittedTurnsSnapshot,
        MAX_LIVE_COMMITTED_TURNS, MAX_SESSION_COMMITTED_TURNS, MAX_SESSION_TRANSCRIPT_BYTES,
    };
    use crate::commands::meeting_session::MeetingOutboundTiming;
    use crate::engine::runtime_state::runtime_test_guard;

    fn timing(finalized_unix_ms: u128) -> MeetingOutboundTiming {
        MeetingOutboundTiming {
            finalized_unix_ms,
            first_playback_unix_ms: None,
            speech_boundary_ms: 10,
            finalization_ms: 2,
            queue_ms: 3,
            audio_prepare_ms: 4,
            asr_ms: Some(5),
            translation_ms: Some(6),
            translation_tokenization_ms: Some(1.0),
            translation_inference_ms: Some(4.0),
            translation_decode_ms: Some(1.0),
            translation_tokens_per_second: Some(50.0),
            tts_ms: Some(7),
            playback_queue_ms: None,
            delivery_ms: None,
            outbound_latency_ms: None,
            captured_speech_span_ms: 1_000,
            estimated_onset_to_first_audio_ms: None,
            estimated_end_to_first_audio_ms: None,
            asr_scheduler_wait_ms: None,
            translation_scheduler_wait_ms: None,
            tts_scheduler_wait_ms: None,
            asr_worker_attempt_timing: None,
            translation_worker_attempt_timing: None,
            tts_worker_attempt_timing: None,
            output_stream_build_ms: None,
            output_stream_start_to_first_audio_ms: None,
        }
    }

    #[test]
    fn live_read_reuses_only_exact_session_revision_and_known_archive_health() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        let first = store.read_live(None, Ok(0));
        let token = first.live_revision.as_deref().unwrap();
        assert!(!first.unchanged);
        assert!(store.read_live(Some(token), Ok(0)).unchanged);
        assert!(!store.read_live(Some(token), Ok(1)).unchanged);
        assert!(!store.read_live(Some(token), Err("unknown".into())).unchanged);
        assert!(!MeetingCommittedTurnStore::new("session-b").read_live(Some(token), Ok(0)).unchanged);
        assert!(store.commit_at("session-a", 1, None, 11, "incoming", "en", "id",
            "Hello", "", None, None, 1).is_some());
        let changed = store.read_live(Some(token), Ok(0));
        assert!(!changed.unchanged);
        assert_eq!(changed.snapshot.turns.len(), 1);
        let changed_token = changed.live_revision.as_deref().unwrap();
        let unchanged = store.read_live(Some(changed_token), Ok(0));
        assert!(unchanged.unchanged);
        assert!(unchanged.snapshot.turns.is_empty());
        // Same-millisecond translation is a change, independent of timestamps.
        assert!(store.finish_translation_at("session-a", 1, None, 11, "incoming", Some("Halo"), 1).is_some());
        let translated = store.read_live(Some(changed_token), Ok(0));
        assert!(!translated.unchanged);
        assert_eq!(translated.snapshot.turns[0].translated_text, "Halo");
    }

    #[test]
    fn live_revision_tracks_delivery_timing_and_interruption_not_rejected_updates() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        assert!(store.commit_at("s1", 1, Some(7), 51, "you", "id", "en",
            "Halo", "Hello", Some("preparing_voice"), Some(timing(1)), 1).is_some());
        let token = |store: &MeetingCommittedTurnStore| store.read_live(None, Ok(0)).live_revision.unwrap();
        let before = token(&store);
        assert!(store.begin_playback_at("s1", 7, 1, 51, 1).is_none());
        assert_eq!(token(&store), before);
        assert!(store.update_delivery_state_at("s1", 7, 1, 51, "queued", 1).is_some());
        let queued = token(&store);
        assert_ne!(queued, before);
        assert!(store.begin_playback_at("s1", 7, 1, 51, 1).is_some());
        let speaking = token(&store);
        assert_ne!(speaking, queued);
        let mut measured = timing(1);
        measured.first_playback_unix_ms = Some(2);
        assert!(store.update_outbound_timing_at("s1", 7, 1, 51, &measured, 1).is_some());
        let measured_token = token(&store);
        assert_ne!(measured_token, speaking);
        assert_eq!(store.interrupt_generation_at(7, 1).len(), 1);
        let interrupted = token(&store);
        assert_ne!(interrupted, measured_token);
        assert!(store.update_delivery_state_at("s1", 7, 1, 51, "interrupted", 1).is_some());
        assert_eq!(token(&store), interrupted);
    }

    #[test]
    fn source_first_turn_keeps_original_when_translation_fails() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        assert!(store.commit_at(
            "s1", 1, Some(7), 51, "you", "id", "en",
            "Saya tidak setuju", "", Some("translating"), Some(timing(1)), 1_000,
        ).is_some());
        assert_eq!(store.turns.front().unwrap().translation_state, "pending");
        assert!(store.finish_translation_at("s1", 1, Some(7), 51, "you", None, 1_050).is_some());
        let turn = store.turns.front().unwrap();
        assert_eq!(turn.source_text, "Saya tidak setuju");
        assert_eq!(turn.translated_text, "");
        assert_eq!(turn.translation_state, "failed");
        assert_eq!(turn.delivery_state.as_deref(), Some("output_failed"));
        assert!(store.finish_translation_at(
            "s1", 1, Some(7), 51, "you", Some("I agree"), 1_100,
        ).is_none());
        assert_eq!(store.turns.front().unwrap().source_text, "Saya tidak setuju");
    }

    #[test]
    fn late_worker_completion_requires_the_exact_authoritative_live_session() {
        use super::live_turn_owner_matches;
        use crate::engine::runtime_state::{
            RuntimeSessionSnapshot, APPLICATION_MEETING_OWNER_ID, MIC_TEST_OWNER_ID,
        };
        let mut session = RuntimeSessionSnapshot {
            started_unix_ms: 0,
            owner_id: APPLICATION_MEETING_OWNER_ID.to_string(),
            session_id: "meeting-current".to_string(),
            generation: 42,
            authority_active: true,
            phase: "live".to_string(),
            live_capture_stream_active: true,
            safe_to_stop: true,
            note: String::new(),
        };
        assert!(live_turn_owner_matches(Some(&session), "meeting-current", None));
        assert!(live_turn_owner_matches(Some(&session), "meeting-current", Some(42)));
        assert!(!live_turn_owner_matches(None, "meeting-current", None));
        assert!(!live_turn_owner_matches(Some(&session), "meeting-old", None));
        assert!(!live_turn_owner_matches(Some(&session), "meeting-current", Some(41)));
        session.authority_active = false;
        assert!(!live_turn_owner_matches(Some(&session), "meeting-current", None));
        session.authority_active = true;
        session.phase = "stopping".to_string();
        assert!(!live_turn_owner_matches(Some(&session), "meeting-current", None));
        session.phase = "live".to_string();
        session.owner_id = MIC_TEST_OWNER_ID.to_string();
        assert!(!live_turn_owner_matches(Some(&session), "meeting-current", Some(42)));
    }

    #[test]
    fn delayed_incoming_translation_is_bound_to_source_and_session() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        assert!(store.commit_at(
            "s1", 5, None, 31, "incoming", "en", "id", "Please confirm", "",
            None, None, 5_000,
        ).is_some());
        assert!(store.finish_translation_at(
            "s2", 5, None, 31, "incoming", Some("Mohon konfirmasi"), 5_001,
        ).is_none());
        assert!(store.finish_translation_at(
            "s1", 5, None, 32, "incoming", Some("Mohon konfirmasi"), 5_002,
        ).is_none());
        assert!(store.finish_translation_at(
            "s1", 5, None, 31, "incoming", Some("Mohon konfirmasi"), 5_003,
        ).is_some());
        let turn = store.turns.front().unwrap();
        assert_eq!(turn.translation_state, "translated");
        assert_eq!(turn.translated_text, "Mohon konfirmasi");
        assert_eq!(turn.source_text, "Please confirm");
        assert!(store.finish_translation_at("s1", 5, None, 31, "incoming", None, 5_004).is_none());
    }

    #[test]
    fn terminal_outbound_delivery_retires_pending_translation_without_losing_source() {
        for terminal in ["interrupted", "output_failed"] {
            let mut store = MeetingCommittedTurnStore::new("s1");
            assert!(store.commit_at(
                "s1", 1, Some(7), 51, "you", "id", "en",
                "Tunggu sebentar", "", Some("translating"), Some(timing(1)), 1_000,
            ).is_some());
            let archived = store.update_delivery_state_at("s1", 7, 1, 51, terminal, 1_010).unwrap();
            assert_eq!(archived.translation_state, "failed");
            assert_eq!(archived.source_text, "Tunggu sebentar");
            assert!(archived.translated_text.is_empty());
            assert_eq!(archived.delivery_state.as_deref(), Some(terminal));
            assert!(store.finish_translation_at(
                "s1", 1, Some(7), 51, "you", Some("Wait a moment"), 1_020,
            ).is_none());
            assert_eq!(store.turns.front().unwrap().translation_state, "failed");
        }
    }

    #[test]
    fn interrupted_source_first_turn_cannot_receive_late_voice() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        assert!(store.commit_at(
            "s1", 1, Some(7), 51, "you", "id", "en",
            "Tunggu sebentar", "", Some("translating"), Some(timing(1)), 1_000,
        ).is_some());
        store.interrupt_generation_at(7, 1_010);
        assert_eq!(store.turns.front().unwrap().translation_state, "failed");
        assert_eq!(store.turns.front().unwrap().delivery_state.as_deref(), Some("interrupted"));
        assert!(store.finish_translation_at(
            "s1", 1, Some(7), 51, "you", Some("Wait a moment"), 1_020,
        ).is_none());
    }

    #[test]
    fn latency_distribution_excludes_incoming_failed_and_unmeasured_turns() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert_eq!(store.outbound_latency_distribution(), None);
        for (sequence, state, latency) in [
            (1_u64, "output_complete", Some(10_u64)),
            (2, "output_failed", Some(900)),
            (3, "output_complete", Some(20)),
            (4, "output_complete", None),
            (5, "output_complete", Some(30)),
            (6, "interrupted", Some(1000)),
        ] {
            let mut observed = timing(u128::from(sequence));
            observed.outbound_latency_ms = latency;
            assert!(store.commit_at(
                "session-a", sequence, Some(9), sequence, "you", "id", "en",
                "source", "translation", Some(state), Some(observed),
                u128::from(sequence),
            ).is_some());
        }
        assert!(store.commit_at(
            "session-a", 7, None, 7, "incoming", "en", "id",
            "message", "pesan", None, None, 7,
        ).is_some());
        assert_eq!(store.outbound_latency_distribution(), Some((3, 20, 30)));
    }

    #[test]
    fn committed_turns_remain_in_shared_event_order() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert!(store.commit_at(
            "session-a",
            3,
            Some(9),
            30,
            "you",
            "id",
            "en",
            "tiga",
            "three",
            Some("preparing_voice"),
            Some(timing(3)),
            1_003,
        ).is_some());
        assert!(store.commit_at(
            "session-a",
            1,
            None,
            10,
            "incoming",
            "en",
            "id",
            "one",
            "satu",
            None,
            None,
            1_001,
        ).is_some());
        assert!(store.commit_at(
            "session-a",
            2,
            Some(9),
            20,
            "you",
            "id",
            "en",
            "dua",
            "two",
            Some("preparing_voice"),
            Some(timing(2)),
            1_002,
        ).is_some());

        let sequences = store.turns.iter().map(|turn| turn.sequence).collect::<Vec<_>>();
        assert_eq!(sequences, vec![1, 2, 3]);
    }

    #[test]
    fn repeated_no_session_cleanup_preserves_bounded_last_ended_review() {
        // Reuse the repository's single global-runtime fixture guard. Restore
        // both stores even if an assertion panics, so parallel tests cannot
        // inherit an unrelated transcript or a poisoned fixture state.
        let _serial = runtime_test_guard();
        struct RestoreStores {
            active: Option<MeetingCommittedTurnStore>,
            ended: Option<MeetingCommittedTurnsSnapshot>,
        }
        impl Drop for RestoreStores {
            fn drop(&mut self) {
                *super::committed_turn_store()
                    .lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = self.active.take();
                *super::ended_transcript_store()
                    .lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = self.ended.take();
            }
        }
        let mut active_store = super::committed_turn_store().lock().unwrap();
        let mut ended_store = super::ended_transcript_store().lock().unwrap();
        let _restore = RestoreStores {
            active: active_store.take(),
            ended: ended_store.take(),
        };
        drop(ended_store);
        drop(active_store);

        let session_id = "idempotent-stop-transcript-fixture";
        let mut active = MeetingCommittedTurnStore::new(session_id);
        assert!(active.commit_at(
            session_id, 1, None, 11, "incoming", "en", "id",
            "Hello", "Halo", None, None, 1,
        ).is_some());
        for sequence in 2..=(MAX_LIVE_COMMITTED_TURNS as u64 + 1) {
            assert!(active.commit_at(
                session_id, sequence, None, sequence + 20, "incoming", "en", "id",
                "Hello", "Halo", None, None, u128::from(sequence),
            ).is_some());
        }
        *super::committed_turn_store().lock().unwrap() = Some(active);

        assert!(super::retain_committed_turns_for_review(session_id));
        assert!(super::record_finished_archive_errors("foreign-session", 9));
        assert_eq!(super::ended_transcript_store().lock().unwrap().as_ref().unwrap().archive_write_errors, 0);
        assert!(super::record_finished_archive_errors(session_id, 3));
        assert!(super::retain_inactive_committed_turns_for_review());
        assert_eq!(super::ended_transcript_store().lock().unwrap().as_ref().unwrap().archive_write_errors, 3);
        assert!(super::clear_committed_turns_for_session(session_id));
        assert!(super::clear_inactive_committed_turns());
        assert!(super::clear_inactive_committed_turns());

        let archived = super::ended_transcript_store().lock().unwrap().clone()
            .expect("second Stop must preserve the last-ended transcript");
        assert_eq!(archived.session_id.as_deref(), Some(session_id));
        assert_eq!(archived.turns.len(), MAX_LIVE_COMMITTED_TURNS);
        assert_eq!(archived.turns[0].sequence, 2);
        assert_eq!(archived.turns.last().map(|turn| turn.sequence), Some(MAX_LIVE_COMMITTED_TURNS as u64 + 1));
        assert!(!archived.truncated);
        assert_eq!(archived.archive_write_errors, 3);
        assert_eq!(archived.turns[0].source_text, "Hello");
        assert_eq!(archived.turns[0].translated_text, "Halo");

        // RAII restoration runs before the global-runtime fixture guard
        // releases, including on a failing assertion.
    }

    #[test]
    fn committed_turn_retention_drops_only_oldest_events() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        for sequence in 1..=(MAX_SESSION_COMMITTED_TURNS as u64 + 2) {
            assert!(store.commit_at(
                "session-a",
                sequence,
                None,
                sequence,
                "incoming",
                "en",
                "id",
                "english",
                "indonesia",
                None,
                None,
                u128::from(sequence),
            ).is_some());
        }

        assert_eq!(store.turns.len(), MAX_SESSION_COMMITTED_TURNS);
        assert_eq!(store.dropped_turn_count, 2);
        assert_eq!(store.turns.front().map(|turn| turn.sequence), Some(3));
        assert_eq!(
            store.turns.back().map(|turn| turn.sequence),
            Some(MAX_SESSION_COMMITTED_TURNS as u64 + 2)
        );
        assert_eq!(store.snapshot().turns.len(), MAX_LIVE_COMMITTED_TURNS);
        assert_eq!(store.snapshot_for_review().turns.len(), MAX_LIVE_COMMITTED_TURNS);
        assert!(store.snapshot_for_review().truncated);
    }

    #[test]
    fn recent_preview_clones_only_tail_without_eviction() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        for seq in 1..=(MAX_LIVE_COMMITTED_TURNS as u64 + 3) {
            assert!(store.commit_at(
                "s1", seq, None, seq, "incoming", "en", "id",
                "Can you confirm?", "Bisa konfirmasi?", None, None, seq as u128,
            ).is_some());
        }
        let preview = store.snapshot();
        let review = store.snapshot_for_review();
        assert_eq!(preview.turns.len(), MAX_LIVE_COMMITTED_TURNS);
        assert_eq!(preview.turns.first().map(|turn| turn.sequence), Some(4));
        assert!(!preview.truncated);
        assert_eq!(review.turns.len(), MAX_LIVE_COMMITTED_TURNS);
        assert_eq!(review.turns.first().map(|turn| turn.sequence), Some(4));
        assert_eq!(review.turns.last().map(|turn| turn.sequence), Some(MAX_LIVE_COMMITTED_TURNS as u64 + 3));
        assert!(!review.truncated);
        assert_eq!(store.turns.len(), MAX_LIVE_COMMITTED_TURNS + 3);
        assert_eq!(store.dropped_turn_count, 0);
    }

    #[test]
    fn memory_budget_is_enforced_even_with_fewer_than_turn_count_limit() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        let oversized = "x".repeat(MAX_SESSION_TRANSCRIPT_BYTES + 1);
        assert!(store.commit_at(
            "s1", 1, None, 1, "incoming", "en", "id",
            &oversized, "", None, None, 1,
        ).is_some());
        assert!(store.turns.is_empty());
        assert_eq!(store.retained_text_bytes, 0);
        assert_eq!(store.dropped_turn_count, 1);
        assert!(store.snapshot_for_review().truncated);
    }

    #[test]
    fn archive_receives_new_source_even_when_memory_evicts_it_immediately() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        let oversized = "x".repeat(MAX_SESSION_TRANSCRIPT_BYTES + 1);
        let accepted = store.commit_at(
            "s1", 1, None, 1, "incoming", "en", "id",
            &oversized, "", None, None, 1,
        ).expect("validated source must be handed to archive");
        assert_eq!(accepted.sequence, 1);
        assert_eq!(accepted.source_text, oversized);
        assert!(store.turns.is_empty(), "Live memory remains bounded");
        assert_eq!(store.dropped_turn_count, 1);
    }

    #[test]
    fn archive_receives_completed_translation_even_if_updated_turn_is_evicted() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        assert!(store.commit_at(
            "s1", 1, None, 1, "incoming", "en", "id",
            "Source phrase", "", None, None, 1,
        ).is_some());
        let oversized_translation = "y".repeat(MAX_SESSION_TRANSCRIPT_BYTES + 1);
        let accepted = store.finish_translation_at(
            "s1", 1, None, 1, "incoming", Some(&oversized_translation), 2,
        ).expect("completed translation must be handed to archive");
        assert_eq!(accepted.sequence, 1);
        assert_eq!(accepted.translation_state, "translated");
        assert_eq!(accepted.translated_text, oversized_translation);
        assert!(store.turns.is_empty(), "Live memory remains bounded");
        assert_eq!(store.dropped_turn_count, 1);
    }

    #[test]
    fn ended_projection_preserves_translated_text_and_terminal_delivery() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        let mut turn = store.commit_at(
            "session-a", 1, Some(7), 11, "you", "id", "en",
            "Halo", "Hello", Some("queued"), Some(timing(100)), 100,
        ).unwrap();
        for state in ["translating", "preparing_voice", "queued", "speaking"] {
            turn.delivery_state = Some(state.into());
            normalize_ended_turn(&mut turn);
            assert_eq!(turn.delivery_state.as_deref(), Some("interrupted"));
            assert_eq!(turn.translation_state, "translated");
            assert_eq!(turn.translated_text, "Hello");
        }
        for state in ["output_complete", "output_failed", "interrupted"] {
            turn.delivery_state = Some(state.into());
            normalize_ended_turn(&mut turn);
            assert_eq!(turn.delivery_state.as_deref(), Some(state));
        }
        let mut incoming = store.commit_at(
            "session-a", 2, None, 12, "incoming", "en", "id",
            "Hello", "", None, None, 101,
        ).unwrap();
        normalize_ended_turn(&mut incoming);
        assert_eq!(incoming.translation_state, "failed");
        assert!(incoming.delivery_state.is_none());
    }

    #[test]
    fn stop_returns_only_newly_interrupted_turns_for_disk_update() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert!(store.commit_at(
            "session-a", 1, Some(7), 11, "you", "id", "en",
            "Halo", "", Some("translating"), Some(timing(100)), 100,
        ).is_some());
        assert!(store.commit_at(
            "session-a", 2, Some(7), 12, "you", "id", "en",
            "Terima kasih", "Thank you", Some("output_complete"), Some(timing(101)), 101,
        ).is_some());

        let changed = store.interrupt_generation_at(7, 200);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].sequence, 1);
        assert_eq!(changed[0].delivery_state.as_deref(), Some("interrupted"));
        assert_eq!(changed[0].translation_state, "failed");
        assert_eq!(changed[0].updated_unix_ms, 200);
        assert!(store.interrupt_generation_at(7, 300).is_empty(),
            "Retry Stop must not enqueue a duplicate interruption");
        let completed = store.turns.iter().find(|turn| turn.sequence == 2).unwrap();
        assert_eq!(completed.delivery_state.as_deref(), Some("output_complete"));
    }

    #[test]
    fn stop_finalizes_pending_incoming_without_rewriting_translated_incoming() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert!(store.commit_at(
            "session-a", 1, None, 101, "incoming", "en", "id",
            "Please review", "", None, None, 100,
        ).is_some());
        assert!(store.commit_at(
            "session-a", 2, None, 102, "incoming", "en", "id",
            "Approved", "Disetujui", None, None, 101,
        ).is_some());
        let changed = store.interrupt_generation_at(7, 200);
        assert_eq!(changed.len(), 1, "only the unfinished incoming turn is updated");
        assert_eq!(changed[0].sequence, 1);
        assert_eq!(changed[0].lane, "incoming");
        assert_eq!(changed[0].translation_state, "failed");
        assert!(changed[0].delivery_state.is_none(),
            "incoming captions must never invent outbound playback state");
        assert!(store.interrupt_generation_at(7, 300).is_empty(),
            "Retry Stop must not produce a second pending-incoming update");
        let completed = store.turns.iter().find(|turn| turn.sequence == 2).unwrap();
        assert_eq!(completed.translation_state, "translated");
        assert_eq!(completed.translated_text, "Disetujui");
        assert_eq!(completed.updated_unix_ms, 101);
    }

    #[test]
    fn final_playback_state_and_timing_remain_attached_to_one_turn() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert!(store.commit_at(
            "session-a", 5, Some(7), 51, "you", "id", "en",
            "Penting", "Important", Some("preparing_voice"), Some(timing(1_000)), 1_000,
        ).is_some());
        assert!(store.update_delivery_state_at("session-a", 7, 5, 51, "queued", 1_010).is_some());
        assert!(store.begin_playback_at("session-a", 7, 5, 51, 1_020).is_some());
        assert!(store.update_delivery_state_at("session-a", 7, 5, 51, "output_complete", 1_030).is_some());
        let mut measured = timing(1_000);
        measured.first_playback_unix_ms = Some(1_025);
        measured.outbound_latency_ms = Some(25);
        assert!(store.update_outbound_timing_at("session-a", 7, 5, 51, &measured, 1_040).is_some());
        let turn = store.turns.front().unwrap();
        assert_eq!(turn.sequence, 5);
        assert_eq!(turn.delivery_state.as_deref(), Some("output_complete"));
        assert_eq!(turn.outbound_timing.as_ref().and_then(|t| t.outbound_latency_ms), Some(25));
        assert_eq!(turn.updated_unix_ms, 1_040);
    }

    #[test]
    fn terminal_delivery_state_cannot_be_rewritten() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert!(store.commit_at(
            "session-a",
            1,
            Some(7),
            11,
            "you",
            "id",
            "en",
            "halo",
            "hello",
            Some("preparing_voice"),
            Some(timing(1)),
            1_000,
        ).is_some());
        assert!(store.update_delivery_state_at("session-a", 7, 1, 11, "queued", 1_005).is_some());
        assert!(store.begin_playback_at("session-a", 7, 1, 11, 1_010).is_some());
        assert!(store.update_delivery_state_at(
            "session-a",
            7,
            1, 11,
            "output_complete",
            1_020,
        ).is_some());
        assert!(store.update_delivery_state_at(
            "session-a",
            7,
            1, 11,
            "output_failed",
            1_030,
        ).is_none());
        assert!(store.update_delivery_state_at(
            "session-a",
            7,
            1, 11,
            "output_complete",
            1_040,
        ).is_some());

        assert_eq!(
            store.turns.front().and_then(|turn| turn.delivery_state.as_deref()),
            Some("output_complete")
        );
        assert_eq!(store.turns.front().map(|turn| turn.updated_unix_ms), Some(1_020));
    }

    #[test]
    fn duplicate_source_and_evicted_sequence_never_restart_inference() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        assert!(store.commit_at(
            "s1", 1, Some(7), 10, "you", "id", "en",
            "Halo", "", Some("translating"), Some(timing(1)), 1,
        ).is_some());
        assert!(store.commit_at(
            "s1", 1, Some(7), 10, "you", "id", "en",
            "Halo", "", Some("translating"), Some(timing(1)), 2,
        ).is_none());
        assert!(store.commit_at(
            "s1", 1, Some(7), 11, "you", "id", "en",
            "Sumber lain", "", Some("translating"), Some(timing(1)), 3,
        ).is_none());
        assert!(store.commit_at(
            "s1", 2, Some(7), 10, "you", "id", "en",
            "Halo", "", Some("translating"), Some(timing(2)), 4,
        ).is_none());
        for sequence in 2..=(MAX_SESSION_COMMITTED_TURNS as u64 + 2) {
            assert!(store.commit_at(
                "s1", sequence, None, sequence, "incoming", "en", "id",
                "input", "", None, None, u128::from(sequence),
            ).is_some());
        }
        assert!(store.retired_sequence >= 1);
        assert!(store.commit_at(
            "s1", 1, Some(7), 10, "you", "id", "en",
            "Halo", "", Some("translating"), Some(timing(1)), 10_000,
        ).is_none());
    }


    #[test]
    fn completion_requires_translated_queued_then_claimed_speaking() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert!(store.commit_at(
            "session-a", 5, Some(7), 51, "you", "id", "en",
            "Penting", "Important", Some("preparing_voice"), Some(timing(1_000)), 1_000,
        ).is_some());

        // Native delivery was not claimed. A callback result alone must not
        // convert a prepared WAV or a queued WAV into claimed output.
        assert!(store.update_delivery_state_at(
            "session-a", 7, 5, 51, "output_complete", 1_005,
        ).is_none());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 5, 51, "speaking", 1_006,
        ).is_none());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 5, 51, "queued", 1_010,
        ).is_some());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 5, 51, "output_complete", 1_015,
        ).is_none());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 5, 51, "speaking", 1_016,
        ).is_none());
        assert!(store.begin_playback_at("session-a", 7, 5, 51, 1_020).is_some());
        assert!(store.begin_playback_at("session-a", 7, 5, 51, 1_021).is_none());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 5, 51, "output_complete", 1_030,
        ).is_some());
        assert_eq!(
            store.turns.front().unwrap().delivery_state.as_deref(),
            Some("output_complete"),
        );
    }

    #[test]
    fn interrupted_speaking_cannot_become_complete_after_stop() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert!(store.commit_at(
            "session-a", 6, Some(7), 61, "you", "id", "en",
            "Halo", "Hello", Some("preparing_voice"), Some(timing(1)), 1,
        ).is_some());
        assert!(store.update_delivery_state_at("session-a", 7, 6, 61, "queued", 2).is_some());
        assert!(store.begin_playback_at("session-a", 7, 6, 61, 3).is_some());
        assert_eq!(store.interrupt_generation_at(7, 4).len(), 1);
        assert!(store.update_delivery_state_at(
            "session-a", 7, 6, 61, "output_complete", 5,
        ).is_none());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 6, 61, "output_failed", 6,
        ).is_none());
        assert_eq!(
            store.turns.front().unwrap().delivery_state.as_deref(),
            Some("interrupted"),
        );
        assert_eq!(store.turns.front().unwrap().updated_unix_ms, 4);
    }

    #[test]
    fn failure_before_playback_and_failure_while_speaking_remain_terminal() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        for (seq, utterance_id) in [(1_u64, 11_u64), (2, 22)] {
            assert!(store.commit_at(
                "session-a", seq, Some(7), utterance_id, "you", "id", "en",
                "Halo", "Hello", Some("preparing_voice"), Some(timing(seq as u128)), 1,
            ).is_some());
        }
        assert!(store.update_delivery_state_at(
            "session-a", 7, 1, 11, "output_failed", 2,
        ).is_some());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 2, 22, "queued", 3,
        ).is_some());
        assert!(store.begin_playback_at("session-a", 7, 2, 22, 4).is_some());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 2, 22, "output_failed", 5,
        ).is_some());
        assert!(store.turns.iter().all(|turn|
            turn.delivery_state.as_deref() == Some("output_failed")));
        assert!(store.update_delivery_state_at(
            "session-a", 7, 2, 22, "output_complete", 6,
        ).is_none());
    }

    #[test]
    fn late_worker_stage_cannot_rewind_queued_or_speaking_output() {
        let mut store = MeetingCommittedTurnStore::new("session-a");
        assert!(store.commit_at(
            "session-a", 3, Some(7), 33, "you", "id", "en",
            "Halo", "Hello", Some("preparing_voice"), Some(timing(1)), 1,
        ).is_some());
        assert!(store.update_delivery_state_at(
            "session-a", 7, 3, 33, "queued", 2,
        ).is_some());
        for stale in ["translating", "preparing_voice"] {
            assert!(store.update_delivery_state_at("session-a", 7, 3, 33, stale, 3).is_none());
        }
        assert!(store.begin_playback_at("session-a", 7, 3, 33, 4).is_some());
        for stale in ["translating", "preparing_voice", "queued", "speaking"] {
            assert!(store.update_delivery_state_at("session-a", 7, 3, 33, stale, 5).is_none());
        }
        assert_eq!(
            store.turns.front().unwrap().delivery_state.as_deref(),
            Some("speaking"),
        );
    }

    #[test]
    fn archive_receipts_use_the_mutated_turn_in_interleaved_sequence_order() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        assert!(store.commit_at("s1", 8, None, 10, "incoming", "en", "id",
            "Hello", "", None, None, 1).is_some());
        assert!(store.commit_at("s1", 3, Some(7), 10, "you", "id", "en",
            "Halo", "", Some("translating"), Some(timing(3)), 2).is_some());
        assert!(store.commit_at("s1", 5, None, 11, "incoming", "en", "id",
            "Good", "", None, None, 3).is_some());
        assert_eq!(store.turns.iter().map(|turn| turn.sequence).collect::<Vec<_>>(), vec![3, 5, 8]);
        assert!(store.commit_at("s1", 5, Some(7), 12, "you", "id", "en",
            "Duplikat", "", Some("translating"), Some(timing(5)), 4).is_none());
        assert!(store.finish_translation_at("s1", 3, Some(7), 11, "you", Some("Wrong"), 4).is_none());
        assert!(store.finish_translation_at("s1", 3, Some(7), 10, "you", Some("Hello"), 5).is_some());
        // A matching utterance ID in the incoming lane or a wrong sequence
        // must never mutate another turn, even when generation/session match.
        let before = store.revision;
        assert!(store.update_delivery_state_at("s1", 7, 8, 10, "queued", 5).is_none());
        assert!(store.update_delivery_state_at("s1", 7, 3, 11, "queued", 5).is_none());
        assert!(store.update_delivery_state_at("s1", 8, 3, 10, "queued", 5).is_none());
        assert!(store.update_outbound_timing_at("s1", 7, 8, 10, &timing(3), 5).is_none());
        assert!(store.update_outbound_timing_at("s1", 7, 4, 10, &timing(3), 5).is_none());
        assert!(store.update_outbound_timing_at("foreign", 7, 3, 10, &timing(3), 5).is_none());
        assert_eq!(store.revision, before);
        let queued = store.update_delivery_state_at("s1", 7, 3, 10, "queued", 6).unwrap();
        assert_eq!((queued.sequence, queued.delivery_state.as_deref()), (3, Some("queued")));
        assert!(store.begin_playback_at("s1", 7, 8, 10, 7).is_none());
        let speaking = store.begin_playback_at("s1", 7, 3, 10, 8).unwrap();
        assert_eq!((speaking.sequence, speaking.delivery_state.as_deref()), (3, Some("speaking")));
        let measured = store.update_outbound_timing_at("s1", 7, 3, 10, &timing(3), 9).unwrap();
        assert_eq!((measured.sequence, measured.updated_unix_ms), (3, 9));
        let completed = store.update_delivery_state_at("s1", 7, 3, 10, "output_complete", 10).unwrap();
        let revision = store.revision;
        let repeated = store.update_delivery_state_at("s1", 7, 3, 10, "output_complete", 11).unwrap();
        assert_eq!((repeated.sequence, repeated.updated_unix_ms), (completed.sequence, 10));
        assert_eq!(store.revision, revision);
        assert!(store.update_delivery_state_at("s1", 7, 3, 10, "interrupted", 12).is_none());
        assert_eq!(store.turns[2].translation_state, "pending");
    }

    #[test]
    fn playback_requires_locked_queued_source_with_exact_sequence() {
        let mut store = MeetingCommittedTurnStore::new("s1");
        assert!(store.commit_at(
            "s1", 3, Some(7), 10, "you", "id", "en",
            "Lanjutkan", "", Some("translating"), Some(timing(3)), 1,
        ).is_some());
        assert!(store.update_delivery_state_at("s1", 7, 3, 10, "queued", 2).is_none());
        assert!(store.begin_playback_at("s1", 7, 3, 10, 3).is_none());
        assert!(store.finish_translation_at("s1", 3, Some(7), 10, "you", Some("Continue"), 4).is_some());
        assert!(store.begin_playback_at("s1", 7, 4, 10, 5).is_none());
        assert!(store.begin_playback_at("s1", 8, 3, 10, 5).is_none());
        assert!(store.update_delivery_state_at("s1", 7, 3, 10, "queued", 6).is_some());
        assert!(store.begin_playback_at("s1", 7, 3, 10, 7).is_some());
        assert!(store.begin_playback_at("s1", 7, 3, 10, 8).is_none());
        assert!(store.update_delivery_state_at("s1", 7, 3, 10, "queued", 9).is_none());
    }

}
