pub fn emit_after<T>(
    app: &tauri::AppHandle,
    reason: &str,
    action: impl FnOnce() -> T,
) -> T {
    let result = action();
    let snapshot = super::current_application_snapshot();
    super::events::emit_application_snapshot(app, reason, &snapshot);
    result
}

#[tauri::command]
pub fn select_product_audio_device(
    app: tauri::AppHandle,
    kind: String,
    device_id: Option<String>,
) -> super::super::settings::AudioDeviceSelectionResult {
    emit_after(&app, "select_audio_device", || {
        super::super::settings::select_audio_device(kind, device_id)
    })
}

#[tauri::command]
pub fn start_product_voice_recording(
    app: tauri::AppHandle,
    line_id: u32,
    authorized_voice_confirmed: bool,
) -> super::super::voice_lab_recording::GuidedRecordingActionResult {
    emit_after(&app, "start_voice_recording", || {
        super::super::voice_lab_recording::start_voice_lab_guided_take(
            line_id,
            authorized_voice_confirmed,
        )
    })
}

#[tauri::command]
pub fn stop_product_voice_recording(
    app: tauri::AppHandle,
    line_id: u32,
) -> super::super::voice_lab_recording::GuidedRecordingActionResult {
    emit_after(&app, "stop_voice_recording", || {
        super::super::voice_lab_recording::stop_voice_lab_guided_take(line_id)
    })
}

#[tauri::command]
pub fn start_product_voice_build(
    app: tauri::AppHandle,
    authorized_voice_confirmed: bool,
) -> super::super::voice_lab_build::VoiceLabBuildActionResult {
    emit_after(&app, "start_voice_build", || {
        super::super::voice_lab_build::start_voice_lab_build(authorized_voice_confirmed)
    })
}


#[tauri::command]
pub fn start_product_voice_improvement(
    app: tauri::AppHandle,
    authorized_voice_confirmed: bool,
    archive_ids: Vec<String>,
) -> super::super::voice_lab_build::VoiceLabBuildActionResult {
    emit_after(&app, "start_voice_improvement", || {
        super::super::voice_lab_build::start_voice_lab_improvement(
            authorized_voice_confirmed, archive_ids,
        )
    })
}

#[tauri::command]
pub fn cancel_product_voice_build(
    app: tauri::AppHandle,
) -> super::super::voice_lab_build::VoiceLabBuildActionResult {
    emit_after(&app, "cancel_voice_build", || {
        super::super::voice_lab_build::cancel_voice_lab_build()
    })
}

#[tauri::command]
pub fn approve_product_voice_candidate(
    app: tauri::AppHandle,
    save_confirmed: bool,
    review_id: String,
    display_name: String,
) -> super::super::voice_lab_build::VoiceLabBuildActionResult {
    emit_after(&app, "approve_voice_candidate", || {
        super::super::voice_lab_build::approve_voice_lab_candidate(save_confirmed, review_id, display_name)
    })
}

#[tauri::command]
pub async fn rename_product_voice_version(app: tauri::AppHandle, version_id: String, display_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_after(&app, "rename_voice_version", || {
            super::super::voice_lab_build::rename_saved_voice_version(version_id, display_name)
        })
    }).await.map_err(|_| "Voice rename worker was interrupted.".to_string())?
}

// Installing a selected built-in voice can copy/checkpoint substantial local
// model assets. Never perform that work on the native WebView event thread.
#[tauri::command]
pub async fn select_product_builtin_voice(
    app: tauri::AppHandle,
    voice_id: String,
    authorized_voice_confirmed: bool,
) -> Result<super::super::voice_lab_build::VoiceLabBuildActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_after(&app, "select_builtin_voice", || {
            super::super::voice_lab_build::select_builtin_voice(
                voice_id,
                authorized_voice_confirmed,
            )
        })
    })
    .await
    .map_err(|_| "Built-in voice selection worker was interrupted.".to_string())
}


#[tauri::command]
pub async fn select_product_saved_personal_voice(
    app: tauri::AppHandle,
) -> Result<super::super::voice_lab_build::VoiceLabBuildActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_after(&app, "select_saved_personal_voice", || {
            super::super::voice_lab_build::select_stored_personal_voice()
        })
    })
    .await
    .map_err(|_| "Saved voice selection worker was interrupted.".to_string())
}


#[tauri::command]
pub async fn select_product_voice_version(
    app: tauri::AppHandle,
    version_id: String,
    replace_confirmed: bool,
) -> Result<super::super::voice_lab_build::VoiceLabBuildActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_after(&app, "select_voice_version", || {
            super::super::voice_lab_build::select_archived_personal_voice_version(
                version_id, replace_confirmed,
            )
        })
    })
    .await
    .map_err(|_| "Voice version selection worker was interrupted.".to_string())
}

#[tauri::command]
pub fn save_product_settings(
    app: tauri::AppHandle,
    settings: crate::engine::settings::RuntimeSettings,
    expected_settings: crate::engine::settings::RuntimeSettings,
) -> crate::engine::state::CommandResult {
    emit_after(&app, "save_settings", || {
        super::super::settings::save_runtime_settings(settings, expected_settings)
    })
}

// Explicit engine selection updates only the native engine preference and
// compares the caller-observed previous engine before persisting current Settings.
#[tauri::command]
pub fn select_translation_engine(
    app: tauri::AppHandle,
    engine: String,
    expected_current_engine: String,
) -> crate::engine::state::CommandResult {
    emit_after(&app, "select_translation_engine", || {
        super::super::settings::select_translation_engine(engine, expected_current_engine)
    })
}

// Dedicated explicit recovery command. The normal full Settings mutation
// cannot repair an Unverified engine by silently saving tolerant UI defaults.
#[tauri::command]
pub fn confirm_unverified_translation_engine(
    app: tauri::AppHandle,
    engine: String,
) -> crate::engine::state::CommandResult {
    emit_after(&app, "confirm_translation_engine", || {
        super::super::settings::confirm_unverified_translation_engine(engine)
    })
}
