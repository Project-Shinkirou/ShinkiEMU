use super::*;
use shinki_emu_translation::{ConnectionTestResult, TranslationError, TranslationResult};
use std::sync::{Arc, mpsc};

/// Why a connection or sample translation test produced no answer.
pub(super) enum TestFailure {
    Provider(TranslationError),
    /// The worker ended without an answer.
    Stopped,
}

pub(super) enum TestOutcome {
    Models(ConnectionTestResult),
    Sample(TranslationResult),
}

#[derive(Clone, Copy)]
pub(super) enum TestKind {
    Models,
    Sample,
}

pub(super) struct ConnectionTest {
    kind: TestKind,
    receiver: mpsc::Receiver<Result<TestOutcome, TranslationError>>,
    task: tokio::task::JoinHandle<()>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl ConnectionTest {
    pub(super) fn kind(&self) -> TestKind {
        self.kind
    }

    pub(super) fn start(
        profile: TranslationProfile,
        secrets: Arc<dyn SecretResolver>,
        wake: HostWake,
    ) -> Result<Self, String> {
        Self::spawn(TestKind::Models, profile, secrets, wake, |client| async move {
            client.test_connection().await.map(TestOutcome::Models)
        })
    }

    pub(super) fn start_sample(
        profile: TranslationProfile,
        secrets: Arc<dyn SecretResolver>,
        wake: HostWake,
    ) -> Result<Self, String> {
        Self::spawn(TestKind::Sample, profile, secrets, wake, |client| async move {
            client.test_translation("").await.map(TestOutcome::Sample)
        })
    }

    fn spawn<F, Fut>(
        kind: TestKind,
        profile: TranslationProfile,
        secrets: Arc<dyn SecretResolver>,
        wake: HostWake,
        run: F,
    ) -> Result<Self, String>
    where
        F: FnOnce(shinki_emu_translation::TranslationClient<dyn SecretResolver>) -> Fut
            + Send
            + 'static,
        Fut: std::future::Future<Output = Result<TestOutcome, TranslationError>> + Send + 'static,
    {
        let client = shinki_emu_translation::TranslationClient::new(profile, secrets)
            .map_err(|e| e.to_string())?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|_| "SHINKI_EMU_TRANSLATION_TEST_RUNTIME")?;
        let (sender, receiver) = mpsc::sync_channel(1);
        let task = runtime.spawn(async move {
            let result = run(client).await;
            if sender.send(result).is_ok() {
                wake();
            }
        });
        Ok(Self {
            kind,
            receiver,
            task,
            runtime: Some(runtime),
        })
    }

    pub(super) fn poll(&self) -> Option<Result<TestOutcome, TestFailure>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result.map_err(TestFailure::Provider)),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(TestFailure::Stopped)),
        }
    }
}

impl Drop for ConnectionTest {
    fn drop(&mut self) {
        self.task.abort();
        drop(self.runtime.take());
    }
}
