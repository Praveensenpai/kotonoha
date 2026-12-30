use tokio::task::JoinHandle;

use crate::ai;

pub(super) enum WaitOutcome {
    Finished(Result<anyhow::Result<ai::BatchAnalysisOutcome>, tokio::task::JoinError>),
}

pub(super) async fn wait_for_ai_task(
    handle: JoinHandle<anyhow::Result<ai::BatchAnalysisOutcome>>,
    _provider_label: &str,
    _prefetched: bool,
) -> WaitOutcome {
    WaitOutcome::Finished(handle.await)
}
