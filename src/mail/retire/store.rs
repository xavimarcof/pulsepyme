//! Lo que guarda una retirada: los borrados que quedan por terminar.
use super::*;

const JOBS: &str = "retiradas";
pub(super) fn jobs() -> Vec<Job> {
    store()
        .meta(JOBS)
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
pub(super) fn save_jobs(j: &[Job]) -> Res<()> {
    store().set_meta(JOBS, &serde_json::to_string(j).map_err(err)?)
}
