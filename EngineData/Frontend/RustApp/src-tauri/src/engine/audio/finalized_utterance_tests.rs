use super::*;

#[test]
fn ingress_rejection_is_separate_from_handoff_loss_and_exports_only_counts() {
    let sync = FinalizedProducerSync {
        ingress: RwLock::new(None),
        transport_loss: AtomicU64::new(0),
        state: Mutex::new(None),
        ready: Condvar::new(),
        callback_lock_observations: AtomicU64::new(0),
        callback_lock_wait_max_ns: AtomicU64::new(0),
    };
    let status_reader = sync.ingress.read().unwrap();
    observe_finalized_mono_samples(&sync, &[0.1; 16], 16_000, None, None);
    assert_eq!(sync.transport_loss.load(Ordering::Acquire), 0,
        "a concurrent status reader must allow callback admission");
    drop(status_reader);
    let ingress = sync.ingress.write().unwrap();
    observe_finalized_mono_samples(&sync, &[0.1; 16], 16_000, None, None);
    drop(ingress);
    let snapshot = serde_json::to_value(pcm_drop_breakdown(&sync)).unwrap();
    assert_eq!(snapshot, serde_json::json!({
        "ingress_rejected_callbacks": 1,
        "handoff": null,
    }));
    let counts = serde_json::to_value(super::super::pcm_handoff::PcmDropCounts::default()).unwrap();
    assert_eq!(counts, serde_json::json!({
        "lock_busy": 0, "buffer_full": 0, "chunk_too_large": 0, "poisoned": 0,
    }));
    reset_producer(&sync, "new-diagnostic-session", None, LANE_INCOMING, 16_000).unwrap();
    assert_eq!(pcm_drop_breakdown(&sync).ingress_rejected_callbacks, 0);
}

#[test]
fn delayed_translated_callback_does_not_advance_new_speech_boundary() {
    use crate::engine::runtime_state::{begin_application_meeting_session, clear_runtime_session_state};
    use crate::engine::audio::original_voice_pcm;
    let _serial = crate::engine::runtime_state::runtime_test_guard();
    let _ = clear_runtime_session_state();
    let session = begin_application_meeting_session().snapshot.expect("Meeting generation");
    let generation = session.generation;
    original_voice_pcm::register_translated(generation).unwrap();
    reset_finalized_meeting_sequence(&session.session_id);
    reset_finalized_outbound_utterance_producer(&session.session_id, generation, 16_000);
    let old_epoch = original_voice_pcm::translated_epoch(generation).unwrap();
    original_voice_pcm::set_output_muted(generation, true).unwrap();
    reset_finalized_outbound_speech_boundary(&session.session_id, generation).unwrap();
    original_voice_pcm::set_output_muted(generation, false).unwrap();
    let new_epoch = original_voice_pcm::translated_epoch(generation).unwrap();
    assert_ne!(old_epoch, new_epoch);

    observe_finalized_outbound_mono_f32_samples(&[0.1; 6_400], 16_000, generation, old_epoch);
    {
        let guard = outbound_sync().state.lock().unwrap();
        let state = guard.as_ref().unwrap();
        assert_eq!(state.input_sample_cursor, 0);
        assert!(!state.in_utterance);
        assert!(state.pending.is_empty());
    }
    observe_finalized_outbound_mono_f32_samples(&[0.1; 6_400], 16_000, generation, new_epoch);
    assert_eq!(outbound_sync().state.lock().unwrap().as_ref().unwrap().input_sample_cursor, 6_400);

    original_voice_pcm::stop(generation);
    clear_finalized_outbound_utterance_producer();
    clear_finalized_meeting_sequence();
    let _ = clear_runtime_session_state();
}

#[test]
fn orphan_owner_read_is_exact_and_fails_closed_on_contended_ingress() {
    // Exercise the production identity reader without loading Silero or
    // changing the global Meeting owner.
    let sync = FinalizedProducerSync {
        ingress: RwLock::new(None),
        transport_loss: AtomicU64::new(0),
        state: Mutex::new(None),
        ready: Condvar::new(),
        callback_lock_observations: AtomicU64::new(0),
        callback_lock_wait_max_ns: AtomicU64::new(0),
    };
    assert_eq!(producer_owner_identity(&sync, LANE_YOU), Ok(None));
    reset_producer(&sync, "meeting-owner-a", Some(41), LANE_YOU, 16_000).unwrap();
    assert_eq!(
        producer_owner_identity(&sync, LANE_YOU),
        Ok(Some(("meeting-owner-a".to_string(), Some(41)))),
    );
    assert_eq!(
        producer_owner_identity(&sync, LANE_INCOMING),
        Err("silero:producer_owner_invalid".to_string()),
        "a different lane must never own this producer",
    );
    let held = sync.ingress.write().expect("hold the existing CPU owner lock");
    assert_eq!(
        producer_owner_identity(&sync, LANE_YOU),
        Err("silero:ingress_owner_busy".to_string()),
        "Close/status must not block or invent a clean owner",
    );
    drop(held);
    assert!(clear_producer(&sync));
    assert_eq!(producer_owner_identity(&sync, LANE_YOU), Ok(None));
}

#[test]
fn silero_start_argument_gate_preserves_existing_cpu_owner() {
    assert_eq!(
        validated_silero_start_session("  normalized-session  ", None, 16_000),
        Ok("normalized-session"),
        "producer and CPU worker must use the same trimmed session identity",
    );
    for rate in [8_000, 16_000, 192_000] {
        assert_eq!(
            validated_silero_start_session("accepted-rate", None, rate),
            Ok("accepted-rate"),
            "a supported Silero sample rate must pass source preflight",
        );
    }

    // Private static producer without model loading or a capture thread.
    // Invalid starts must return before clear_producer or ingress.write.
    static ISOLATED_SYNC: OnceLock<FinalizedProducerSync> = OnceLock::new();
    let sync = ISOLATED_SYNC.get_or_init(|| FinalizedProducerSync {
        ingress: RwLock::new(None),
        transport_loss: AtomicU64::new(0),
        state: Mutex::new(None),
        ready: Condvar::new(),
        callback_lock_observations: AtomicU64::new(0),
        callback_lock_wait_max_ns: AtomicU64::new(0),
    });
    reset_producer(sync, "active-meeting", None, LANE_INCOMING, 16_000).unwrap();
    for (session, generation, rate) in [
        ("", None, 16_000),
        (" \t ", None, 16_000),
        ("new-meeting", None, 0),
        ("new-meeting", None, 7_999),
        ("new-meeting", None, 192_001),
        ("new-meeting", None, u32::MAX),
        ("new-meeting", Some(0), 16_000),
    ] {
        assert_eq!(
            start_silero(sync, session, generation, LANE_INCOMING, rate),
            Err("silero:invalid_session_generation_or_rate".to_string()),
        );
        let guard = sync.state.lock().expect("existing producer state");
        let state = guard.as_ref().expect("invalid start cannot clear active producer");
        assert_eq!(state.session_id, "active-meeting");
        assert_eq!(state.capture_epoch, 1);
    }
    assert!(clear_producer(sync));
}

// These scenarios run inside one test fn because the producer state lives in
// process-wide statics; parallel unit tests would race on those mutexes.

#[test]
fn incoming_lane_segmentation_eviction_and_overflow_are_observable() {
    let _serial = crate::engine::runtime_state::runtime_test_guard();
    // Scenario 1: three finalized utterances against the bounded pending
    // queue. The oldest must be evicted (observable counter) instead of
    // growing an unbounded realtime backlog.
    clear_finalized_meeting_sequence();
    clear_finalized_incoming_utterance_producer();
    reset_finalized_meeting_sequence("sess-evict");
    reset_finalized_incoming_utterance_producer("sess-evict", 16_000);

    let evicted_before = evicted_pending_utterance_count();
    let overflow_before = overflow_dropped_utterance_count();

    let mut speech = Vec::new();
    for i in 0..(16_000 * 300 / 1000) {
        speech.push(0.3 * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / 16_000.0).sin());
    }
    let silence = vec![0.0f32; 16_000 * 400 / 1000];

    for _ in 0..3 {
        observe_finalized_incoming_f32_samples(&speech, 16_000, 1);
        observe_finalized_incoming_f32_samples(&silence, 16_000, 1);
    }

    assert_eq!(evicted_pending_utterance_count() - evicted_before, 1, "oldest finalized utterance must be evicted once the third one arrives");
    assert_eq!(overflow_dropped_utterance_count() - overflow_before, 0);

    clear_finalized_incoming_utterance_producer();
    clear_finalized_meeting_sequence();

    // Scenario 2: continuous speech longer than the 60 s in-progress safety
    // bound is discarded and reported through the overflow counter rather
    // than forced into a fake boundary.
    clear_finalized_meeting_sequence();
    clear_finalized_incoming_utterance_producer();
    reset_finalized_meeting_sequence("sess-overflow");
    reset_finalized_incoming_utterance_producer("sess-overflow", 8_000);

    let evicted_before = evicted_pending_utterance_count();
    let overflow_before = overflow_dropped_utterance_count();

    let chunk: Vec<f32> = (0..(8_000 * 600 / 1000))
        .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / 8_000.0).sin())
        .collect();
    // 101 chunks x 600 ms = 60.6 s of unbroken speech > 60 s ceiling.
    for _ in 0..101 {
        observe_finalized_incoming_f32_samples(&chunk, 8_000, 1);
    }
    assert_eq!(overflow_dropped_utterance_count() - overflow_before, 1, "irreversible loss must be visible before silence or Stop");
    observe_finalized_incoming_f32_samples(&chunk, 8_000, 1);
    assert_eq!(overflow_dropped_utterance_count() - overflow_before, 1, "continued speech must not count the same loss twice");
    observe_finalized_incoming_f32_samples(&silence_of(8_000, 400), 8_000, 1);

    assert_eq!(overflow_dropped_utterance_count() - overflow_before, 1, "overlong speech must land in the overflow counter");
    assert_eq!(evicted_pending_utterance_count() - evicted_before, 0);

    clear_finalized_incoming_utterance_producer();
    clear_finalized_meeting_sequence();

    // Scenario 3: a legitimate 59.75 s utterance followed by one quiet
    // 600 ms callback must remain intact. Its buffer is 60.35 s, but the
    // extra trailing silence (not the spoken prefix) may be shortened to
    // satisfy the 60 s WAV writer limit.
    reset_finalized_meeting_sequence("sess-quiet-tail");
    reset_finalized_incoming_utterance_producer("sess-quiet-tail", 8_000);
    let overflow_before = overflow_dropped_utterance_count();
    let evicted_before = evicted_pending_utterance_count();
    let short_speech: Vec<f32> = (0..(8_000 * 250 / 1_000))
        .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / 8_000.0).sin())
        .collect();
    for _ in 0..239 {
        observe_finalized_incoming_f32_samples(&short_speech, 8_000, 1);
    }
    observe_finalized_incoming_f32_samples(&silence_of(8_000, 600), 8_000, 1);
    let preserved = try_take_finalized_incoming_utterance("sess-quiet-tail")
        .expect("a near-limit finalized phrase must survive trailing silence");
    assert_eq!(preserved.speech_duration_ms, 59_750);
    assert_eq!(preserved.frame.samples.len(), 16_000 * 60);
    let capture = preserved.capture_provenance.expect("sample-accurate provenance");
    assert_eq!(capture.input_start_sample, 0);
    assert_eq!(capture.input_end_sample, 8_000 * 60);
    assert_eq!(capture.asr_sample_count, 16_000 * 60);
    assert_eq!(overflow_dropped_utterance_count() - overflow_before, 0);
    assert_eq!(evicted_pending_utterance_count() - evicted_before, 0);
    assert!(try_take_finalized_incoming_utterance("sess-quiet-tail").is_none());
    clear_finalized_incoming_utterance_producer();
    clear_finalized_meeting_sequence();
}

#[test]
fn finalization_reuses_only_ordinary_resampling_input_and_moves_native_rate_pcm() {
    let _serial = crate::engine::runtime_state::runtime_test_guard();
    let sync = FinalizedProducerSync {
        ingress: RwLock::new(None), transport_loss: AtomicU64::new(0),
        state: Mutex::new(None), ready: Condvar::new(),
        callback_lock_observations: AtomicU64::new(0),
        callback_lock_wait_max_ns: AtomicU64::new(0),
    };
    let session = "finalizer-buffer-ownership";
    reset_finalized_meeting_sequence(session);
    for rate in [48_000, TARGET_SAMPLE_RATE_HZ] {
        reset_producer(&sync, session, None, LANE_INCOMING, rate).unwrap();
        let mut guard = sync.state.lock().unwrap();
        let state = guard.as_mut().unwrap();
        let speech = rate as usize / 5;
        let quiet = rate as usize / 10;
        for oversized in [false, true] {
            let cap = if oversized {
                samples_for_duration(rate, state.profile.maximum_segment_duration_ms
                    .saturating_add(state.profile.pre_roll_audio_ms)) + 1
            } else { speech + quiet };
            // Oversized allocation with a short clip tests release policy,
            // not a different speech boundary or quality condition.
            state.current_samples = Vec::with_capacity(cap);
            state.current_samples.extend((0..speech).map(|i| if i % 2 == 0 { 0.2 } else { -0.2 }));
            state.current_samples.resize(speech + quiet, 0.0);
            state.in_utterance = true;
            state.speech_samples = speech;
            state.trailing_silence_samples = quiet;
            state.current_input_start = Some(0);
            state.input_sample_cursor = (speech + quiet) as u64;
            let ptr = state.current_samples.as_ptr();
            let capacity = state.current_samples.capacity();
            let expected = if rate == TARGET_SAMPLE_RATE_HZ {
                state.current_samples.clone()
            } else {
                finalized_resampler(rate).unwrap().unwrap().process(&state.current_samples).unwrap()
            };
            assert!(finalize_current_utterance(state).unwrap());
            let completed = state.pending.pop_front().unwrap();
            assert_eq!(completed.frame.samples, expected);
            assert_eq!(completed.capture_provenance.unwrap().input_end_sample, (speech + quiet) as u64);
            assert!(state.current_samples.is_empty());
            if rate == TARGET_SAMPLE_RATE_HZ {
                assert_eq!(completed.frame.samples.as_ptr(), ptr);
                assert_eq!(state.current_samples.capacity(), 0);
            } else if oversized {
                assert_eq!(state.current_samples.capacity(), 0);
            } else {
                assert_eq!(state.current_samples.capacity(), capacity);
                assert_eq!(state.current_samples.as_ptr(), ptr);
                assert_ne!(completed.frame.samples.as_ptr(), ptr);
            }
        }
        drop(guard);
        assert!(clear_producer(&sync));
    }
    clear_finalized_meeting_sequence();
}

#[test]
fn preroll_bound_resample_and_safe_retention_are_deterministic() {
    let profile = runtime_vad_profile();
    let mut state = FinalizedProducerState {
        session_id: "pure-contract".to_string(),
        generation: None,
        lane: LANE_INCOMING,
        sample_rate_hz: 16_000,
        resampler: None,
        capture_epoch: 1,
        input_sample_cursor: 0,
        current_input_start: None,
        capture_error_signal: None,
        observed_error_epoch: 0,
        profile,
        pre_roll: VecDeque::new(),
        in_utterance: false,
        current_samples: Vec::new(),
        speech_samples: 0,
        trailing_silence_samples: 0,
        overflowed: false,
        next_utterance_id: 1,
        pending: VecDeque::new(),
    };
    let max_pre_roll = samples_for_duration(
        state.sample_rate_hz,
        state.profile.pre_roll_audio_ms,
    );
    append_pre_roll(&mut state, &vec![0.0; max_pre_roll.saturating_add(16_000)]);
    assert_eq!(state.pre_roll.len(), max_pre_roll);
    // A preallocated pre-roll must not grow in capacity after repeated calls.
    state.pre_roll = VecDeque::with_capacity(max_pre_roll);
    let capacity = state.pre_roll.capacity();
    for cycle in 0..64 {
        let samples: Vec<f32> = (0..(max_pre_roll + 17))
            .map(|i| (i + cycle) as f32 / 100_000.0)
            .collect();
        append_pre_roll(&mut state, &samples);
        assert_eq!(state.pre_roll.len(), max_pre_roll);
        assert_eq!(state.pre_roll.capacity(), capacity);
        assert_eq!(
            state.pre_roll.back().copied(),
            samples.last().copied(),
        );
    }
    state.pre_roll.clear();
    append_pre_roll(&mut state, &[f32::NAN, 2.0, -2.0, 0.25]);
    let sanitized = state.pre_roll.iter().copied().collect::<Vec<_>>();
    assert_eq!(sanitized, vec![0.0, 1.0, -1.0, 0.25]);
    // A zero-length configured pre-roll never reallocates or retains audio.
    state.profile.pre_roll_audio_ms = 0;
    append_pre_roll(&mut state, &[0.2, 0.3]);
    assert!(state.pre_roll.is_empty());

    assert!(finalized_resampler(16_000).unwrap().is_none());
    let resampled = finalized_resampler(8_000).unwrap().unwrap()
        .process(&[0.0, 0.25, -0.25, 0.0]).unwrap();
    assert_eq!(resampled.len(), 8);
    assert!(resampled.iter().all(|sample| (-1.0..=1.0).contains(sample)));
    assert_eq!(safe_sample(f32::NAN), 0.0);
    assert_eq!(safe_sample(f32::INFINITY), 0.0);
    assert_eq!(safe_sample(2.0), 1.0);

    let mut retained = Vec::new();
    extend_safe_samples(&mut retained, &[f32::NAN, 2.0, -2.0, 0.25]);
    assert_eq!(retained, vec![0.0, 1.0, -1.0, 0.25]);

    let mut scratch = Vec::with_capacity(3);
    let capacity = scratch.capacity();
    let convert = |sample: i16| (sample as f32 / i16::MAX as f32).clamp(-1.0, 1.0);
    for _ in 0..64 {
        convert_and_downmix(&[i16::MAX, 0, i16::MIN], 1, &mut scratch, convert);
        assert_eq!(scratch, vec![1.0, 0.0, -1.0]);
        convert_and_downmix(&[i16::MAX, 0, 0, i16::MIN], 2, &mut scratch, convert);
        assert_eq!(scratch.len(), 2);
        assert!((scratch[0] - 0.5).abs() < 0.0001);
        assert!((scratch[1] + 0.5).abs() < 0.0001);
        assert_eq!(scratch.capacity(), capacity);
    }
    convert_and_downmix(&[], 2, &mut scratch, convert);
    assert!(scratch.is_empty());
}

#[test]
fn silero_window_classification_preserves_hysteresis_and_clipping_priority() {
    for in_utterance in [false, true] {
        for probability in [0.0, 0.349999, 0.35, 0.499999, 0.5, 1.0, f32::NAN] {
            for clipping in [false, true] {
                let accepted = probability >= if in_utterance { 0.35 } else { 0.5 };
                let expected = if clipping { SpeechWindow::Uncertain }
                    else if accepted { SpeechWindow::Speech }
                    else { SpeechWindow::Silence };
                assert_eq!(SpeechWindow::from_silero(probability, in_utterance, clipping), expected);
            }
        }
    }
}

#[test]
fn clipped_burst_during_active_speech_does_not_become_a_silence_boundary() {
    // Pure producer state: no global Meeting generation or audio device needed.
    let mut state = FinalizedProducerState {
        session_id: "clipping-boundary".to_string(),
        generation: None,
        lane: LANE_INCOMING,
        sample_rate_hz: 16_000,
        resampler: None,
        capture_epoch: 1,
        input_sample_cursor: 0,
        current_input_start: None,
        capture_error_signal: None,
        observed_error_epoch: 0,
        profile: runtime_vad_profile(),
        pre_roll: VecDeque::new(),
        in_utterance: false,
        current_samples: Vec::new(),
        speech_samples: 0,
        trailing_silence_samples: 0,
        overflowed: false,
        next_utterance_id: 1,
        pending: VecDeque::new(),
    };
    let clear_speech = vec![0.12_f32; 16_000 / 4];
    let mut clipped_burst = clear_speech.clone();
    for sample in clipped_burst.iter_mut().step_by(20) {
        *sample = 1.0;
    }
    let clear_evidence = AudioEvidenceReport::from_samples(&clear_speech);
    let clear_gate = evaluate_vad_gate(clear_evidence.clone(), &state.profile.gate);
    assert!(clear_gate.accepted);
    assert!(!ingest_observation(
        &mut state,
        &clear_speech,
        &clear_evidence,
        &clear_gate,
    ).unwrap());
    assert!(state.in_utterance);

    let clipped_evidence = AudioEvidenceReport::from_samples(&clipped_burst);
    let clipped_gate = evaluate_vad_gate(clipped_evidence.clone(), &state.profile.gate);
    assert_eq!(clipped_gate.reason, "rejected_clipping");
    // 250 ms exceeds the current adaptive silence interval, but it is
    // distorted speech-like energy, not a natural end-of-speech pause.
    assert!(!ingest_observation(
        &mut state,
        &clipped_burst,
        &clipped_evidence,
        &clipped_gate,
    ).unwrap());
    assert!(state.in_utterance);
    assert_eq!(state.trailing_silence_samples, 0);
    assert_eq!(state.speech_samples, clear_speech.len());

    assert!(!ingest_observation(
        &mut state,
        &clear_speech,
        &clear_evidence,
        &clear_gate,
    ).unwrap());
    assert_eq!(state.speech_samples, clear_speech.len() * 2);
    assert_eq!(
        state.current_samples.len(),
        clear_speech.len() * 2 + clipped_burst.len()
    );
    assert!(state.pending.is_empty());

    // At the retention ceiling, a further speech frame must not grow the
    // buffer merely to discard it. The natural boundary policy is unchanged.
    let limit = samples_for_duration(state.sample_rate_hz, MAX_IN_PROGRESS_UTTERANCE_MS);
    state.current_samples = vec![0.12; limit];
    state.speech_samples = limit;
    let capacity = state.current_samples.capacity();
    assert!(!ingest_observation(
        &mut state,
        &clear_speech,
        &clear_evidence,
        &clear_gate,
    ).unwrap());
    assert!(state.overflowed && state.in_utterance);
    assert!(state.current_samples.is_empty());
    assert_eq!(state.current_samples.capacity(), capacity);
    assert!(state.pending.is_empty());
}

#[test]
fn quiet_speech_inside_an_utterance_is_retained_until_actual_silence() {
    let _serial = crate::engine::runtime_state::runtime_test_guard();
    let session = "quiet-speech-boundary";
    clear_finalized_incoming_utterance_producer();
    reset_finalized_meeting_sequence(session);
    reset_finalized_incoming_utterance_producer(session, 16_000);
    let tone = |amplitude: f32| -> Vec<f32> {
        (0..3_200).map(|i| amplitude * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / 16_000.0).sin()).collect()
    };
    let strong = tone(0.3);
    let quiet = tone(0.008);
    let evidence = AudioEvidenceReport::from_samples(&quiet);
    assert!(evidence.reason.is_empty(), "quiet acoustic evidence is not silence");
    assert!(!evaluate_vad_gate(evidence, &runtime_vad_profile().gate).accepted);
    observe_finalized_incoming_mono_f32_samples(&strong, 16_000);
    observe_finalized_incoming_mono_f32_samples(&quiet, 16_000);
    let premature = try_take_finalized_incoming_utterance(session);
    observe_finalized_incoming_mono_f32_samples(&strong, 16_000);
    observe_finalized_incoming_mono_f32_samples(&silence_of(16_000, 400), 16_000);
    let completed = try_take_finalized_incoming_utterance(session);
    let extra = try_take_finalized_incoming_utterance(session);
    clear_finalized_incoming_utterance_producer();
    clear_finalized_meeting_sequence();
    assert!(premature.is_none(), "quality rejection must not invent an end of speech");
    let completed = completed.expect("real silence must finalize the complete utterance");
    assert_eq!(completed.speech_duration_ms, 600);
    assert_eq!(completed.frame.samples.len(), 16_000);
    assert_eq!(&completed.frame.samples[3_200..6_400], quiet.as_slice());
    assert!(extra.is_none());
}

#[test]
fn incoming_wait_distinguishes_deferred_release_expiry_audio_and_stop() {
    let sync = FinalizedProducerSync {
        ingress: RwLock::new(None),
        transport_loss: AtomicU64::new(0),
        state: Mutex::new(Some(FinalizedProducerState {
            session_id: "retry-session".to_string(),
            generation: None,
            lane: LANE_INCOMING,
            sample_rate_hz: 16_000,
            resampler: None,
            capture_epoch: 1,
            input_sample_cursor: 0,
            current_input_start: None,
            capture_error_signal: None,
            observed_error_epoch: 0,
            profile: runtime_vad_profile(),
            pre_roll: VecDeque::new(),
            in_utterance: false,
            current_samples: Vec::new(),
            speech_samples: 0,
            trailing_silence_samples: 0,
            overflowed: false,
            next_utterance_id: 1,
            pending: VecDeque::new(),
        })),
        ready: Condvar::new(),
        callback_lock_observations: AtomicU64::new(0),
        callback_lock_wait_max_ns: AtomicU64::new(0),
    };
    assert!(matches!(
        wait_for_incoming_work_sync(
            &sync, "retry-session", Some(Duration::from_millis(1)), || false
        ),
        IncomingWork::DeferredReady
    ));
    assert!(matches!(
        wait_for_incoming_work_sync(
            &sync, "another-session", Some(Duration::from_millis(1)), || false
        ),
        IncomingWork::Stopped
    ));

    // Completion before waiting must be observed without another wake.
    assert!(matches!(
        wait_for_incoming_work_sync(&sync, "retry-session", Some(Duration::from_secs(2)), || true),
        IncomingWork::DeferredReady
    ));
    // Completion during wait wakes the existing Condvar without new audio.
    let ready = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (checked_tx, checked_rx) = std::sync::mpsc::channel();
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let producer = &sync;
        let flag = &ready;
        scope.spawn(move || {
            let result = wait_for_incoming_work_sync(producer, "retry-session",
                Some(Duration::from_secs(3)), || {
                    let _ = checked_tx.send(());
                    flag.load(Ordering::Acquire)
                });
            let _ = result_tx.send(result);
        });
        checked_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        {
            let _guard = sync.state.lock().unwrap();
            ready.store(true, Ordering::Release);
            sync.ready.notify_all();
        }
        assert!(matches!(result_rx.recv_timeout(Duration::from_secs(1)).unwrap(), IncomingWork::DeferredReady));
    });

    sync.state.lock().unwrap().as_mut().unwrap().pending.push_back(
        FinalizedMeetingUtterance {
            session_id: "retry-session".to_string(),
            sequence: 1,
            lane: LANE_INCOMING.to_string(),
            generation: None,
            utterance_id: 1,
            finalized_at: Instant::now(),
            enqueued_at: Instant::now(),
            finalized_unix_ms: 0,
            speech_boundary_ms: 100,
            speech_duration_ms: 300,
            finalization_ms: 0,
            capture_provenance: None,
            frame: AudioFrame {
                sample_rate_hz: TARGET_SAMPLE_RATE_HZ,
                channels: TARGET_CHANNELS,
                samples: vec![0.1; 4_800],
            },
        },
    );
    assert!(matches!(
        wait_for_incoming_work_sync(
            &sync, "retry-session", None, || false
        ),
        IncomingWork::Utterance(utterance) if utterance.sequence == 1
    ));
    *sync.state.lock().unwrap() = None;
    sync.ready.notify_all();
    assert!(matches!(
        wait_for_incoming_work_sync(
            &sync, "retry-session", Some(Duration::from_millis(1)), || false
        ),
        IncomingWork::Stopped
    ));
}

fn silence_of(rate: u32, ms: u32) -> Vec<f32> {
    vec![0.0f32; rate as usize * ms as usize / 1000]
}


#[test]
fn scoped_producer_stop_rejects_stale_generation_or_session_atomically() {
    // Local instance rather than the global VAD producer: no test fixture
    // can interrupt production-like session state or parallel test cases.
    let sync = FinalizedProducerSync {
        ingress: RwLock::new(None),
        transport_loss: AtomicU64::new(0),
        state: Mutex::new(Some(FinalizedProducerState {
            session_id: "new-meeting".to_string(),
            generation: Some(42),
            lane: LANE_YOU,
            sample_rate_hz: 16_000,
            resampler: None,
            capture_epoch: 1,
            input_sample_cursor: 0,
            current_input_start: None,
            capture_error_signal: None,
            observed_error_epoch: 0,
            profile: runtime_vad_profile(),
            pre_roll: VecDeque::new(),
            in_utterance: false,
            current_samples: Vec::new(),
            speech_samples: 0,
            trailing_silence_samples: 0,
            overflowed: false,
            next_utterance_id: 1,
            pending: VecDeque::new(),
        })),
        ready: Condvar::new(),
        callback_lock_observations: AtomicU64::new(0),
        callback_lock_wait_max_ns: AtomicU64::new(0),
    };
    assert!(clear_producer_if(&sync, |_, generation, _| generation == Some(41)));
    assert_eq!(sync.state.lock().unwrap().as_ref().unwrap().generation, Some(42));
    assert!(clear_producer_if(&sync, |_, generation, _| generation == Some(42)));
    assert!(sync.state.lock().unwrap().is_none());
    assert!(clear_producer_if(&sync, |_, generation, _| generation == Some(42)));

    reset_producer(&sync, "new-incoming", None, LANE_INCOMING, 16_000).unwrap();
    assert!(clear_producer_if(&sync, |session, _, _| session == "old-incoming"));
    assert_eq!(
        sync.state.lock().unwrap().as_ref().unwrap().session_id,
        "new-incoming",
    );
    assert!(clear_producer_if(&sync, |session, _, _| session == "new-incoming"));
    assert!(sync.state.lock().unwrap().is_none());
}
