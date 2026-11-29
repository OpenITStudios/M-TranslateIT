use serde::Serialize;
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::engine::paths::ProjectPaths;
use crate::engine::runtime_state::{
    latest_runtime_session_state, runtime_generation_is_authoritative, APPLICATION_MEETING_OWNER_ID,
};

use super::audio::{list_audio_devices, AudioDeviceListReport, AudioDeviceSummary};
use super::helper_bridge_runtime::unix_ms;

#[path = "virtual_mic_route/pair_selection.rs"]
mod pair_selection;
use pair_selection::{matched_pair_identity, reject_ambiguous_pair, select_route_pair, RouteSelection};


#[derive(Debug, Clone, Serialize)]
pub struct VirtualMicRouteContractStatus {
    pub ok: bool,
    pub route_ready: bool,
    pub route_pair_id: Option<String>,
    pub selected_output_device: Option<String>,
    pub selected_input_device: Option<String>,
    pub output_device_found: bool,
    pub input_device_found: bool,
    pub evidence_path: Option<String>,
    pub route_output_contract_json: String,
    pub available_output_devices: Vec<String>,
    pub available_input_devices: Vec<String>,
    pub blocker: String,
    pub next_action: String,
    pub runtime_claim: String,
    pub updated_unix_ms: u128,
}

#[derive(Debug, Clone)]
struct MeetingVirtualMicRouteSelection {
    generation: u64,
    pair_id: String,
    output_device: String,
    input_device: String,
}

static MEETING_VIRTUAL_MIC_ROUTE_SELECTION: OnceLock<
    Mutex<Option<MeetingVirtualMicRouteSelection>>,
> = OnceLock::new();

fn selection_runtime() -> &'static Mutex<Option<MeetingVirtualMicRouteSelection>> {
    MEETING_VIRTUAL_MIC_ROUTE_SELECTION.get_or_init(|| Mutex::new(None))
}

fn normalized_path_label(path: &std::path::Path) -> String {
    path.to_string_lossy().replace(char::from(92), "/")
}

fn route_evidence_path() -> PathBuf {
    let paths = ProjectPaths::discover();
    PathBuf::from(paths.user_log_dir)
        .join("RustAppValidation")
        .join("latest_virtual_mic_route_evidence.json")
}

fn device_names(devices: &[AudioDeviceSummary]) -> Vec<String> {
    devices.iter().map(|device| device.name.clone()).collect()
}

fn named_device_exists(devices: &[AudioDeviceSummary], name: &str) -> bool {
    devices.iter().any(|device| device.name == name)
}

fn active_application_meeting_generation() -> Option<u64> {
    latest_runtime_session_state()
        .snapshot
        .filter(|snapshot| snapshot.owner_id == APPLICATION_MEETING_OWNER_ID)
        .map(|snapshot| snapshot.generation)
}

fn current_meeting_selection() -> Option<MeetingVirtualMicRouteSelection> {
    selection_runtime()
        .lock()
        .ok()
        .and_then(|value| value.clone())
}

fn route_output_contract_json(status: &VirtualMicRouteContractStatus) -> String {
    serde_json::to_string_pretty(&json!({
        "schema": "translateit.virtual_route.output_contract.v3",
        "source_audio_owner": "realtime_local_worker.synthesize",
        "delivery_owner": "rust_windows_audio",
        "route_pair_id": &status.route_pair_id,
        "selected_output_device": &status.selected_output_device,
        "meeting_application_microphone_device": &status.selected_input_device,
        "route_ready": status.route_ready,
        "blocker": &status.blocker,
        "runtime_claim": "matched_virtual_route_pair_source_side_not_audio_delivery_proof"
    }))
    .unwrap_or_else(|_| "{}".to_string())
}

fn write_route_evidence(status: &VirtualMicRouteContractStatus) -> Option<String> {
    let path = route_evidence_path();
    fs::create_dir_all(path.parent()?).ok()?;
    let body = serde_json::to_string_pretty(&json!({
        "schema": "translateit.virtual_route.evidence.v3",
        "status": status,
        "runtime_claim": "matched_virtual_route_evidence_source_side_not_audio_delivery_proof",
        "written_unix_ms": unix_ms()
    }))
    .ok()?;
    fs::write(&path, body).ok()?;
    Some(normalized_path_label(&path))
}

fn next_action_for_blocker(blocker: &str) -> String {
    if blocker.is_empty() {
        "use_prepared_route_for_native_meeting_output".to_string()
    } else if blocker.contains("ambiguous") {
        "resolve_ambiguous_virtual_microphone_endpoints".to_string()
    } else if blocker == "virtual_mic:unaccepted_native_candidate" {
        "install_or_enable_approved_virtual_audio_provider".to_string()
    } else if blocker.contains("selected") || blocker.contains("generation") {
        "restore_prepared_virtual_audio_route_pair".to_string()
    } else {
        "install_or_enable_supported_virtual_microphone".to_string()
    }
}

fn status_from_selection(
    available_output_devices: Vec<String>,
    available_input_devices: Vec<String>,
    selection: RouteSelection,
    runtime_claim: &str,
) -> VirtualMicRouteContractStatus {
    let route_ready = selection.blocker.is_empty()
        && selection.route_pair_id.is_some()
        && selection.output_device_found
        && selection.input_device_found;
    let blocker = selection.blocker;
    let mut status = VirtualMicRouteContractStatus {
        ok: route_ready,
        route_ready,
        route_pair_id: selection.route_pair_id,
        selected_output_device: selection.selected_output_device,
        selected_input_device: selection.selected_input_device,
        output_device_found: selection.output_device_found,
        input_device_found: selection.input_device_found,
        evidence_path: None,
        route_output_contract_json: "{}".to_string(),
        available_output_devices,
        available_input_devices,
        next_action: next_action_for_blocker(&blocker),
        blocker,
        runtime_claim: runtime_claim.to_string(),
        updated_unix_ms: unix_ms(),
    };
    status.route_output_contract_json = route_output_contract_json(&status);
    status
}

fn with_route_evidence(mut status: VirtualMicRouteContractStatus) -> VirtualMicRouteContractStatus {
    status.evidence_path = write_route_evidence(&status);
    status
}

fn build_dynamic_status(devices: &AudioDeviceListReport) -> VirtualMicRouteContractStatus {
    let selection = reject_ambiguous_pair(
        select_route_pair(&devices.output_devices, &devices.input_devices),
        devices,
    );
    status_from_selection(
        device_names(&devices.output_devices),
        device_names(&devices.input_devices),
        selection,
        "virtual_mic_matched_route_pair_selection_source_side_not_audio_delivery_proof",
    )
}

fn build_fixed_status(
    fixed: &MeetingVirtualMicRouteSelection,
    runtime_claim: &str,
    devices: &AudioDeviceListReport,
) -> VirtualMicRouteContractStatus {
    let output_device_found = named_device_exists(&devices.output_devices, &fixed.output_device);
    let input_device_found = named_device_exists(&devices.input_devices, &fixed.input_device);
    let pair_still_matches = matched_pair_identity(&fixed.output_device, &fixed.input_device)
        .as_deref()
        == Some(fixed.pair_id.as_str());
    let blocker = if !output_device_found {
        "virtual_mic:selected_output_device_missing".to_string()
    } else if !input_device_found {
        "virtual_mic:selected_input_device_missing".to_string()
    } else if devices.ambiguous_output_names.contains(&fixed.output_device)
        || devices.ambiguous_input_names.contains(&fixed.input_device)
    {
        "virtual_mic:selected_route_pair_ambiguous".to_string()
    } else if !pair_still_matches {
        "virtual_mic:selected_route_pair_mismatch".to_string()
    } else {
        String::new()
    };
    status_from_selection(
        device_names(&devices.output_devices),
        device_names(&devices.input_devices),
        RouteSelection {
            route_pair_id: Some(fixed.pair_id.clone()),
            selected_output_device: Some(fixed.output_device.clone()),
            selected_input_device: Some(fixed.input_device.clone()),
            output_device_found,
            input_device_found,
            blocker,
        },
        runtime_claim,
    )
}

fn unbound_active_meeting_status(
    generation: u64,
    devices: &AudioDeviceListReport,
) -> VirtualMicRouteContractStatus {
    status_from_selection(
        device_names(&devices.output_devices),
        device_names(&devices.input_devices),
        RouteSelection {
            route_pair_id: None,
            selected_output_device: None,
            selected_input_device: None,
            output_device_found: false,
            input_device_found: false,
            blocker: format!("virtual_mic:meeting_route_generation_not_bound:{generation}"),
        },
        "virtual_mic_active_meeting_route_not_bound_fail_closed",
    )
}

// These mutation helpers are called by the canonical Meeting lifecycle
// transaction. No prepared or unbound global route exists before a claim.
pub(super) fn bind_observed_virtual_mic_route_to_generation(
    generation: u64, route: &VirtualMicRouteContractStatus,
) -> Result<(), String> {
    if !runtime_generation_is_authoritative(generation)
        || active_application_meeting_generation() != Some(generation) {
        return Err("virtual_mic:meeting_route_bind_generation_not_active".into());
    }
    let fixed = selection_from_observation(generation, route)?;
    let mut selection = selection_runtime().lock()
        .map_err(|_| "virtual_mic:meeting_route_selection_lock_failed".to_string())?;
    if selection.is_some() {
        return Err("virtual_mic:previous_route_selection_not_released".into());
    }
    *selection = Some(fixed);
    Ok(())
}

fn selection_from_observation(
    generation: u64, route: &VirtualMicRouteContractStatus,
) -> Result<MeetingVirtualMicRouteSelection, String> {
    if generation == 0 || !route.route_ready || !route.output_device_found
        || !route.input_device_found || !route.blocker.is_empty() {
        return Err("virtual_mic:matched_route_pair_not_ready".into());
    }
    let pair_id = route.route_pair_id.as_deref()
        .ok_or_else(|| "virtual_mic:matched_route_pair_identity_missing".to_string())?;
    let output_device = route.selected_output_device.as_deref()
        .ok_or_else(|| "virtual_mic:matched_route_output_missing".to_string())?;
    let input_device = route.selected_input_device.as_deref()
        .ok_or_else(|| "virtual_mic:matched_route_input_missing".to_string())?;
    if matched_pair_identity(output_device, input_device).as_deref() != Some(pair_id) {
        return Err("virtual_mic:selected_route_pair_mismatch".into());
    }
    Ok(MeetingVirtualMicRouteSelection {
        generation, pair_id: pair_id.to_owned(),
        output_device: output_device.to_owned(), input_device: input_device.to_owned(),
    })
}

fn clear_matching_selection(
    selection: &mut Option<MeetingVirtualMicRouteSelection>, generation: u64,
) -> bool {
    if selection.as_ref().is_some_and(|fixed| fixed.generation != generation) {
        return false;
    }
    *selection = None;
    true
}

pub(super) fn clear_bound_virtual_mic_route(generation: u64) -> bool {
    selection_runtime().lock().ok()
        .is_some_and(|mut selection| clear_matching_selection(&mut selection, generation))
}

pub(super) fn inactive_virtual_mic_route_may_need_stop() -> bool {
    selection_runtime().try_lock().map_or(true, |selection| selection.is_some())
}

// No-snapshot Retry Stop is the sole caller, under the same lifecycle gate.
// The route is only metadata; native stream teardown remains with its owners.
pub(super) fn clear_idle_virtual_mic_route() -> bool {
    if let Ok(mut selection) = selection_runtime().lock() {
        *selection = None;
        true
    } else {
        false
    }
}

pub fn get_bound_virtual_mic_output_device(generation: u64) -> Result<String, String> {
    if active_application_meeting_generation() != Some(generation) {
        return Err("virtual_mic:meeting_route_generation_not_active".into());
    }
    let selection = selection_runtime().lock()
        .map_err(|_| "virtual_mic:meeting_route_selection_lock_failed".to_string())?;
    let fixed = selection.as_ref()
        .ok_or_else(|| "virtual_mic:prepared_route_pair_missing".to_string())?;
    if fixed.generation != generation {
        return Err("virtual_mic:prepared_route_pair_bound_to_other_generation".into());
    }
    Ok(fixed.output_device.clone())
}

pub fn get_virtual_mic_route_selection() -> VirtualMicRouteContractStatus {
    get_virtual_mic_route_selection_with_devices(&list_audio_devices())
}

// Reuse the caller's current enumeration, but keep route generation and
// selection authority here. The report is never retained across observations.
pub(super) fn get_virtual_mic_route_selection_with_devices(
    devices: &AudioDeviceListReport,
) -> VirtualMicRouteContractStatus {
    if let Some(generation) = active_application_meeting_generation() {
        if let Some(fixed) = current_meeting_selection().filter(|fixed| fixed.generation == generation) {
            return build_fixed_status(
                &fixed,
                "virtual_mic_generation_bound_route_pair_source_side_not_audio_delivery_proof",
                devices,
            );
        }
        return unbound_active_meeting_status(generation, devices);
    }
    build_dynamic_status(devices)
}

#[tauri::command]
pub fn get_virtual_mic_route_contract_status() -> VirtualMicRouteContractStatus {
    with_route_evidence(get_virtual_mic_route_selection())
}

#[cfg(test)]
mod route_status_tests {
    use super::{status_from_selection, RouteSelection, clear_matching_selection,
        MeetingVirtualMicRouteSelection, selection_from_observation};

    #[test]
    fn route_release_is_generation_scoped_and_idempotent() {
        let mut selection = Some(MeetingVirtualMicRouteSelection {
            generation: 42, pair_id: "pair".into(),
            input_device: "input".into(), output_device: "output".into(),
        });
        assert!(!clear_matching_selection(&mut selection, 41));
        assert_eq!(selection.as_ref().unwrap().generation, 42);
        assert!(clear_matching_selection(&mut selection, 42));
        assert!(selection.is_none());
        assert!(clear_matching_selection(&mut selection, 42));
    }

    #[test]
    fn unverified_route_observation_cannot_bind() {
        let status = status_from_selection(
            Vec::new(), Vec::new(),
            RouteSelection {
                route_pair_id: None, selected_output_device: None, selected_input_device: None,
                output_device_found: false, input_device_found: false,
                blocker: "virtual_mic:matched_route_pair_missing".into(),
            },
            "fixture",
        );
        assert!(selection_from_observation(42, &status).is_err());
    }

    #[test]
    fn internal_route_status_does_not_write_evidence() {
        let status = status_from_selection(
            Vec::new(),
            Vec::new(),
            RouteSelection {
                route_pair_id: None,
                selected_output_device: None,
                selected_input_device: None,
                output_device_found: false,
                input_device_found: false,
                blocker: "virtual_mic:matched_route_pair_missing".to_string(),
            },
            "internal_route_status",
        );
        assert!(status.evidence_path.is_none());
        assert!(!status.route_ready);
    }
}
