//! Owns Task2 ScanJob until it is joined. UI sees completion only after that join.
use super::controller::{demo_rows, Mode};
use gpuroute::{domain::*, preferences::*, scanner::*};
use std::{collections::BTreeSet, path::PathBuf, sync::mpsc, thread, time::Duration};

pub struct DemoSources(pub Vec<AppEntry>);
impl DiscoverySources for DemoSources {
    fn discover(
        &mut self,
        source: Source,
        ctx: &mut ScanContext,
    ) -> Result<Vec<AppEntry>, ScanError> {
        ctx.check()?;
        if source == Source::Registry {
            Ok(std::mem::take(&mut self.0))
        } else {
            Ok(vec![])
        }
    }
    fn running(&mut self, ctx: &mut ScanContext) -> Result<BTreeSet<AppIdentity>, ScanError> {
        ctx.check()?;
        Ok(BTreeSet::new())
    }
    fn classify(&self, _: &AppTarget) -> PathAccess {
        PathAccess::Unknown
    }
}
pub struct JobCompletion {
    pub result: Tagged<Result<ScanResult, ScanError>>,
    pub gpus: Vec<GpuAdapter>,
}
pub struct ScanRequest {
    pub id: u64,
    pub mode: Mode,
    pub folders: Vec<PathBuf>,
    pub count: usize,
    pub malformed: bool,
    pub snapshot: Vec<(AppTarget, String)>,
    pub load_gpus: bool,
}
pub struct UiJob {
    pub cancel: CancelToken,
    pub progress: mpsc::Receiver<Tagged<Progress>>,
    pub completion: mpsc::Receiver<JobCompletion>,
    handle: Option<thread::JoinHandle<()>>,
}
impl UiJob {
    pub fn spawn(request: ScanRequest, wake: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let ScanRequest {
            id,
            mode,
            folders,
            count,
            malformed,
            snapshot,
            load_gpus,
        } = request;
        let preview_seed = if mode == Mode::Preview && id == 1 {
            Some(demo_rows(count, malformed))
        } else {
            None
        };
        let cancel = CancelToken::default();
        let token = cancel.clone();
        let (ptx, progress) = mpsc::sync_channel(32);
        let (tx, completion) = mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name("gpuroute-scan-owner".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut gpus = Vec::new();
                    let mut gpu_warnings = Vec::new();
                    let job = if mode == Mode::Preview {
                        if load_gpus {
                            gpus = demo_gpus();
                        }
                        let mut store = MemoryStore::default();
                        if let Some(rows) = preview_seed {
                            for a in &rows {
                                if !a.preference.raw.is_empty() {
                                    store
                                        .write(&a.target, &a.preference.raw)
                                        .map_err(ScanError::Authoritative)?;
                                }
                            }
                        }
                        let mut rows = demo_rows(count, malformed);
                        for (t, v) in snapshot {
                            store.write(&t, &v).map_err(ScanError::Authoritative)?;
                        }
                        for row in &mut rows {
                            row.preference = Preference::default();
                        }
                        ScanJob::spawn_with_cancel(
                            id,
                            token.clone(),
                            Box::new(DemoSources(rows)),
                            Box::new(store),
                        )
                    } else {
                        if load_gpus {
                            let mut context = ScanContext::new(token.clone());
                            gpus = gpuroute::windows::system::enumerate_gpus(&mut context)?;
                            gpu_warnings = context.warnings().to_vec();
                            for warning in &gpu_warnings {
                                let _ = ptx.try_send(Tagged {
                                    job_id: id,
                                    value: Progress::Warning(warning.clone()),
                                });
                            }
                            wake();
                        }
                        ScanJob::spawn_with_cancel(
                            id,
                            token.clone(),
                            Box::new(gpuroute::windows::discovery::NativeSources::new(folders)),
                            Box::new(
                                gpuroute::windows::registry::NativePreferenceStore::read_only()
                                    .with_cancel(token.clone()),
                            ),
                        )
                    }
                    .map_err(|e| ScanError::Source(e.to_string()))?;
                    let mut terminal = loop {
                        let mut changed = false;
                        for event in job.progress.try_iter() {
                            let _ = ptx.try_send(event);
                            changed = true;
                        }
                        if changed {
                            wake()
                        }
                        match job.completion.recv_timeout(Duration::from_millis(16)) {
                            Ok(event) => break event,
                            Err(mpsc::RecvTimeoutError::Disconnected) => {
                                break Tagged {
                                    job_id: id,
                                    value: Err(ScanError::Panic),
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                        }
                    };
                    job.join().map_err(|_| ScanError::Panic)?;
                    if let Ok(result) = &mut terminal.value {
                        for warning in gpu_warnings {
                            if result.warnings.len() < 256 {
                                result.warnings.push(warning)
                            } else {
                                result.omitted_warnings += 1
                            }
                        }
                    }
                    Ok((terminal, gpus))
                }));
                let completion = match result {
                    Ok(Ok((result, gpus))) => JobCompletion { result, gpus },
                    Ok(Err(e)) => JobCompletion {
                        result: Tagged {
                            job_id: id,
                            value: Err(e),
                        },
                        gpus: vec![],
                    },
                    Err(_) => JobCompletion {
                        result: Tagged {
                            job_id: id,
                            value: Err(ScanError::Panic),
                        },
                        gpus: vec![],
                    },
                };
                let _ = tx.send(completion);
                wake();
            })?;
        Ok(Self {
            cancel,
            progress,
            completion,
            handle: Some(handle),
        })
    }
    pub fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(|h| h.is_finished())
    }
    pub fn join_if_finished(&mut self) -> bool {
        if !self.finished() {
            return false;
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        true
    }
}

fn demo_gpus() -> Vec<GpuAdapter> {
    [
        ("DEMO · Integrated GPU", "8086&0001&00000001", "integrated"),
        ("DEMO · Discrete GPU", "10DE&0002&00000002", "discrete"),
    ]
    .into_iter()
    .map(|(name, id, role)| GpuAdapter {
        name: name.into(),
        adapter_id: id.into(),
        vendor: "MOCK".into(),
        role: role.into(),
        vram_mb: 4096,
        driver_version: "mock".into(),
        pnp_device_id: String::new(),
    })
    .collect()
}
impl Drop for UiJob {
    fn drop(&mut self) {
        self.cancel.cancel();
        debug_assert!(
            self.handle.is_none(),
            "UiJob must be joined before destruction"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn close_cancels_and_joins_real_task2_job() {
        let mut job = UiJob::spawn(
            ScanRequest {
                id: 9,
                mode: Mode::Preview,
                folders: vec![],
                count: 10000,
                malformed: true,
                snapshot: vec![],
                load_gpus: true,
            },
            || {},
        )
        .unwrap();
        job.cancel.cancel();
        let event = job.completion.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(event.result.job_id, 9);
        if let Some(h) = job.handle.take() {
            h.join().unwrap();
        }
        assert!(job.finished());
    }
}
