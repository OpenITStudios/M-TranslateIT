use std::borrow::Cow;
use std::path::{Path, PathBuf};

use crate::engine::paths::{packaged_settings_path, ProjectPaths};
pub use crate::engine::settings::RuntimeSettings;
use crate::engine::settings::MeetingEngineAdmission;

fn settings_path() -> Cow<'static, Path> {
    if let Some(path) = packaged_settings_path() {
        return Cow::Borrowed(path);
    }
    let project_paths = ProjectPaths::discover();
    Cow::Owned(PathBuf::from(project_paths.user_cache_dir).join("rust_runtime_settings.json"))
}

pub fn load_settings() -> RuntimeSettings {
    RuntimeSettings::load_or_default(&settings_path())
}

pub(crate) fn load_settings_with_admission() -> (RuntimeSettings, MeetingEngineAdmission) {
    RuntimeSettings::load_with_admission(&settings_path())
}

pub fn meeting_engine_admission() -> MeetingEngineAdmission {
    RuntimeSettings::meeting_engine_admission(&settings_path())
}
