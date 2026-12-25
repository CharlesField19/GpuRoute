//! Storage-agnostic preference operations. Models commit only after successful I/O.
#![forbid(unsafe_code)]
use crate::domain::{AppEntry, AppIdentity, AppTarget, PathAccess, Preference, PreferenceMode};
use std::collections::BTreeMap;
use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreError {
    pub operation: &'static str,
    pub message: String,
}
impl StoreError {
    pub fn new(operation: &'static str, message: impl Into<String>) -> Self {
        Self {
            operation,
            message: message.into(),
        }
    }
}
impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.operation, self.message)
    }
}
impl Error for StoreError {}

/// Native implementations must distinguish missing values (`Ok(None)`) from errors,
/// enumerate all records or return an error, and make delete of a missing value succeed.
/// Operations must not report success until committed. No registry adapter is installed here.
pub trait PreferenceStore: Send {
    fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError>;
    fn read(&self, target: &AppTarget) -> Result<Option<String>, StoreError>;
    fn write(&mut self, target: &AppTarget, value: &str) -> Result<(), StoreError>;
    fn delete(&mut self, target: &AppTarget) -> Result<(), StoreError>;
}

#[derive(Default)]
pub struct MemoryStore {
    values: BTreeMap<AppIdentity, (AppTarget, String)>,
}
impl PreferenceStore for MemoryStore {
    fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError> {
        Ok(self.values.values().cloned().collect())
    }
    fn read(&self, target: &AppTarget) -> Result<Option<String>, StoreError> {
        Ok(self.values.get(&target.identity()).map(|(_, v)| v.clone()))
    }
    fn write(&mut self, target: &AppTarget, value: &str) -> Result<(), StoreError> {
        self.values
            .insert(target.identity(), (target.clone(), value.into()));
        Ok(())
    }
    fn delete(&mut self, target: &AppTarget) -> Result<(), StoreError> {
        self.values.remove(&target.identity());
        Ok(())
    }
}

pub struct PreferenceService<S: PreferenceStore> {
    pub store: S,
}
impl<S: PreferenceStore> PreferenceService<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }
    pub fn assign(&mut self, entry: &mut AppEntry, mode: PreferenceMode) -> Result<(), StoreError> {
        // Never use flags cached in AppEntry: external edits/deletions are authoritative.
        let latest = self.store.read(&entry.target)?.unwrap_or_default();
        let flags = Preference::parse(&latest).extra_flags;
        let raw = Preference::build(&mode, &flags).map_err(|e| StoreError::new("validate", e))?;
        if mode == PreferenceMode::Default && flags.is_empty() {
            self.store.delete(&entry.target)?;
            entry.preference = Preference::default();
        } else {
            self.store.write(&entry.target, &raw)?;
            entry.preference = Preference::parse(&raw);
        }
        Ok(())
    }
    pub fn delete_entry(&mut self, entry: &mut AppEntry) -> Result<(), StoreError> {
        self.store.delete(&entry.target)?;
        entry.preference = Preference::default();
        Ok(())
    }
    /// Candidates are reclassified immediately before deletion. Only successful
    /// deletions disappear; denied/offline/changed/failed records remain visible.
    pub fn cleanup_missing(
        &mut self,
        entries: &mut Vec<AppEntry>,
        mut classify: impl FnMut(&AppTarget) -> PathAccess,
    ) -> CleanupReport {
        let mut report = CleanupReport::default();
        entries.retain(|entry| {
            if !matches!(entry.target, AppTarget::FilePath(_))
                || classify(&entry.target) != PathAccess::MissingOnAccessibleVolume
            {
                report.skipped += 1;
                return true;
            }
            match self.store.delete(&entry.target) {
                Ok(()) => {
                    report.deleted.push(entry.target.clone());
                    false
                }
                Err(error) => {
                    report.failed.push((entry.target.clone(), error));
                    true
                }
            }
        });
        report
    }
}

#[derive(Default, Debug)]
pub struct CleanupReport {
    pub deleted: Vec<AppTarget>,
    pub failed: Vec<(AppTarget, StoreError)>,
    pub skipped: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct FaultStore {
        memory: MemoryStore,
        fail: Option<&'static str>,
    }
    impl FaultStore {
        fn check(&self, op: &'static str) -> Result<(), StoreError> {
            if self.fail == Some(op) {
                Err(StoreError::new(op, "injected denial"))
            } else {
                Ok(())
            }
        }
    }
    impl PreferenceStore for FaultStore {
        fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError> {
            self.check("enumerate")?;
            self.memory.enumerate()
        }
        fn read(&self, target: &AppTarget) -> Result<Option<String>, StoreError> {
            self.check("read")?;
            self.memory.read(target)
        }
        fn write(&mut self, target: &AppTarget, value: &str) -> Result<(), StoreError> {
            self.check("write")?;
            self.memory.write(target, value)
        }
        fn delete(&mut self, target: &AppTarget) -> Result<(), StoreError> {
            self.check("delete")?;
            self.memory.delete(target)
        }
    }
    fn entry() -> AppEntry {
        let mut app = AppEntry::new("App", AppTarget::FilePath(r"C:\Apps\app.exe".into()));
        app.preference = Preference::parse("AutoHDR=stale;GpuPreference=2;");
        app
    }
    #[test]
    fn failure_rollback_for_read_write_reset_and_full_delete() {
        for op in ["read", "write", "delete"] {
            let mut app = entry();
            let before = app.clone();
            let mut service = PreferenceService::new(FaultStore {
                fail: Some(op),
                ..Default::default()
            });
            let mode = if op == "delete" {
                PreferenceMode::Default
            } else {
                PreferenceMode::PowerSaving
            };
            assert!(service.assign(&mut app, mode).is_err());
            assert_eq!(app, before);
            if op == "delete" {
                assert!(service.delete_entry(&mut app).is_err());
                assert_eq!(app, before);
            }
        }
    }
    #[test]
    fn latest_flags_reset_full_delete_and_no_resurrection() {
        let mut app = entry();
        let mut service = PreferenceService::new(MemoryStore::default());
        service
            .store
            .write(
                &app.target,
                "AutoHDR=current;Future=x;SpecificAdapter=stale;GpuPreference=2;",
            )
            .unwrap();
        service.assign(&mut app, PreferenceMode::Default).unwrap();
        assert_eq!(app.preference.extra_flags["AutoHDR"], "current");
        assert!(!app.preference.raw.contains("SpecificAdapter"));
        assert!(app.preference.raw.contains("GpuPreference=0"));
        service.delete_entry(&mut app).unwrap();
        assert_eq!(app.preference, Preference::default());
        service
            .assign(&mut app, PreferenceMode::PowerSaving)
            .unwrap();
        assert!(app.preference.extra_flags.is_empty());
        // Also do not resurrect stale flags after an external deletion.
        app.preference
            .extra_flags
            .insert("stale".into(), "1".into());
        service.store.delete(&app.target).unwrap();
        service.assign(&mut app, PreferenceMode::Default).unwrap();
        assert_eq!(app.preference, Preference::default());
        assert_eq!(service.store.read(&app.target).unwrap(), None);
    }
    #[test]
    fn memory_aliases_and_enumeration_error() {
        let mut store = MemoryStore::default();
        store
            .write(&AppTarget::FilePath("C:/A.exe".into()), "GpuPreference=1;")
            .unwrap();
        assert!(store
            .read(&AppTarget::FilePath(r"c:\a.exe".into()))
            .unwrap()
            .is_some());
        assert!(store
            .read(&AppTarget::ApplicationId("C:/A.exe".into()))
            .unwrap()
            .is_none());
        assert!(FaultStore {
            fail: Some("enumerate"),
            ..Default::default()
        }
        .enumerate()
        .is_err());
    }

    #[test]
    fn invalid_specific_does_not_change_storage_or_model() {
        let mut app = entry();
        let before = app.clone();
        let mut service = PreferenceService::new(MemoryStore::default());
        service
            .store
            .write(&app.target, &app.preference.raw)
            .unwrap();
        let stored = service.store.enumerate().unwrap();
        assert!(service
            .assign(&mut app, PreferenceMode::Specific("8086&1234".into()))
            .is_err());
        assert_eq!(app, before);
        assert_eq!(service.store.enumerate().unwrap(), stored);
    }
    #[test]
    fn cleanup_preserves_failed_and_nonmissing_records_rechecks_now() {
        let mut service = PreferenceService::new(FaultStore::default());
        let mut apps: Vec<_> = (0..7)
            .map(|i| AppEntry::new(i.to_string(), AppTarget::FilePath(format!("C:/{i}.exe"))))
            .collect();
        apps.push(AppEntry::new(
            "store",
            AppTarget::ApplicationId("aumid".into()),
        ));
        for app in &apps {
            service
                .store
                .write(&app.target, "GpuPreference=2;")
                .unwrap();
        }
        let statuses = [
            PathAccess::MissingOnAccessibleVolume,
            PathAccess::Present,
            PathAccess::PermissionDenied,
            PathAccess::Offline,
            PathAccess::Unknown,
            PathAccess::ApplicationId,
            PathAccess::Present,
        ];
        let mut calls = 0;
        let report = service.cleanup_missing(&mut apps, |_| {
            let result = statuses[calls];
            calls += 1;
            result
        });
        assert_eq!(calls, 7);
        assert_eq!(report.deleted.len(), 1);
        assert_eq!(apps.len(), 7);
        let before = apps.clone();
        service.store.fail = Some("delete");
        let report = service.cleanup_missing(&mut apps, |_| PathAccess::MissingOnAccessibleVolume);
        assert_eq!(report.failed.len(), 6);
        assert_eq!(apps, before);
    }

    #[test]
    fn cleanup_mixed_success_and_failure_keeps_failed_record_and_continues() {
        struct SelectiveDeleteStore {
            memory: MemoryStore,
            denied: AppTarget,
        }
        impl PreferenceStore for SelectiveDeleteStore {
            fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError> {
                self.memory.enumerate()
            }
            fn read(&self, target: &AppTarget) -> Result<Option<String>, StoreError> {
                self.memory.read(target)
            }
            fn write(&mut self, target: &AppTarget, value: &str) -> Result<(), StoreError> {
                self.memory.write(target, value)
            }
            fn delete(&mut self, target: &AppTarget) -> Result<(), StoreError> {
                if target == &self.denied {
                    Err(StoreError::new("delete", "injected record-specific denial"))
                } else {
                    self.memory.delete(target)
                }
            }
        }
        let mut apps: Vec<_> = (0..3)
            .map(|i| {
                let mut app =
                    AppEntry::new(i.to_string(), AppTarget::FilePath(format!("C:/{i}.exe")));
                app.preference = Preference::parse("AutoHDR=1;GpuPreference=2;");
                app
            })
            .collect();
        let denied = apps[1].clone();
        let mut service = PreferenceService::new(SelectiveDeleteStore {
            memory: MemoryStore::default(),
            denied: denied.target.clone(),
        });
        for app in &apps {
            service
                .store
                .write(&app.target, &app.preference.raw)
                .unwrap();
        }
        let expected_deleted = vec![apps[0].target.clone(), apps[2].target.clone()];
        let mut classified = Vec::new();
        let report = service.cleanup_missing(&mut apps, |target| {
            classified.push(target.clone());
            PathAccess::MissingOnAccessibleVolume
        });
        assert_eq!(classified.len(), 3);
        assert_eq!(report.deleted, expected_deleted);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, denied.target);
        assert_eq!(report.skipped, 0);
        assert_eq!(apps, vec![denied.clone()]);
        assert_eq!(
            service.store.enumerate().unwrap(),
            vec![(denied.target, denied.preference.raw)]
        );
    }
}
