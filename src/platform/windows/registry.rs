//! Registry handles are local RAII objects; stores retain only root/key/capability.
use crate::{
    domain::AppTarget,
    preferences::{PreferenceStore, StoreError},
    scanner::CancelToken,
};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{Foundation::*, System::Registry::*},
};

pub const USER_GPU_PREFERENCES: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}
impl Hive {
    fn handle(self) -> HKEY {
        match self {
            Self::CurrentUser => HKEY_CURRENT_USER,
            Self::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }
}

pub(crate) fn wide(s: &str) -> Result<Vec<u16>, StoreError> {
    if s.contains('\0') {
        return Err(StoreError::new("validate", "embedded NUL"));
    }
    Ok(s.encode_utf16().chain(Some(0)).collect())
}
fn failure(op: &'static str, code: WIN32_ERROR) -> StoreError {
    StoreError::new(op, format!("Win32 {}", code.0))
}
fn check(op: &'static str, code: WIN32_ERROR) -> Result<(), StoreError> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(failure(op, code))
    }
}
fn utf16(units: &[u16]) -> Result<String, StoreError> {
    if units.contains(&0) {
        return Err(StoreError::new("decode", "embedded NUL"));
    }
    String::from_utf16(units).map_err(|e| StoreError::new("decode", e.to_string()))
}

#[derive(Clone, Debug)]
pub struct RegistryValue {
    pub kind: REG_VALUE_TYPE,
    pub bytes: Vec<u8>,
}
impl RegistryValue {
    pub fn string(&self) -> Result<String, StoreError> {
        if self.kind != REG_SZ && self.kind != REG_EXPAND_SZ {
            return Err(StoreError::new("decode", "not a registry string"));
        }
        if self.bytes.len() % 2 != 0 {
            return Err(StoreError::new("decode", "odd UTF-16 byte length"));
        }
        let mut units: Vec<_> = self
            .bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        // A missing terminator is legal for RegQueryValueEx; an interior NUL is not.
        if units.last() == Some(&0) {
            units.pop();
        }
        utf16(&units)
    }
    pub fn integer(&self) -> Result<u64, StoreError> {
        match (self.kind, self.bytes.len()) {
            (REG_DWORD, 4) => Ok(u32::from_le_bytes(self.bytes[..4].try_into().unwrap()) as u64),
            (REG_QWORD, 8) => Ok(u64::from_le_bytes(self.bytes[..8].try_into().unwrap())),
            _ => Err(StoreError::new("decode", "not a DWORD/QWORD")),
        }
    }
}

pub struct RegistryKey(HKEY);
impl Drop for RegistryKey {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
impl RegistryKey {
    /// Opens without creating. Missing keys alone map to None; denied/other errors propagate.
    pub fn open(hive: Hive, path: &str, view: REG_SAM_FLAGS) -> Result<Option<Self>, StoreError> {
        Self::open_handle(hive.handle(), path, KEY_READ | view)
    }
    fn open_handle(
        root: HKEY,
        path: &str,
        access: REG_SAM_FLAGS,
    ) -> Result<Option<Self>, StoreError> {
        let path = wide(path)?;
        let mut key = HKEY::default();
        let status = unsafe { RegOpenKeyExW(root, PCWSTR(path.as_ptr()), 0, access, &mut key) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        check("open registry", status)?;
        Ok(Some(Self(key)))
    }
    pub fn child(&self, name: &str) -> Result<Option<Self>, StoreError> {
        Self::open_handle(self.0, name, KEY_READ)
    }
    pub fn read(&self, name: &str) -> Result<Option<RegistryValue>, StoreError> {
        let name = wide(name)?;
        let mut bytes = vec![0; 256];
        for _ in 0..12 {
            let mut size = bytes.len() as u32;
            let mut kind = REG_VALUE_TYPE::default();
            let status = unsafe {
                RegQueryValueExW(
                    self.0,
                    PCWSTR(name.as_ptr()),
                    None,
                    Some(&mut kind),
                    Some(bytes.as_mut_ptr()),
                    Some(&mut size),
                )
            };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            if status == ERROR_MORE_DATA {
                grow(&mut bytes, size as usize)?;
                continue;
            }
            check("read registry", status)?;
            bytes.truncate(size as usize);
            return Ok(Some(RegistryValue { kind, bytes }));
        }
        Err(StoreError::new("read registry", "value changed repeatedly"))
    }
    // Detect ordinary concurrent insertion/deletion/reordering. This is diagnostic,
    // not a cross-process snapshot/transaction guarantee.
    fn stamp(&self) -> Result<(u32, u32, u64), StoreError> {
        let (mut children, mut values, mut time) = (0, 0, FILETIME::default());
        check("registry metadata", unsafe {
            RegQueryInfoKeyW(
                self.0,
                PWSTR::null(),
                None,
                None,
                Some(&mut children),
                None,
                None,
                Some(&mut values),
                None,
                None,
                None,
                Some(&mut time),
            )
        })?;
        Ok((
            children,
            values,
            ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64,
        ))
    }
    pub fn subkeys(&self) -> Result<Vec<String>, StoreError> {
        self.subkeys_checked(|| Ok(()))
    }
    pub(crate) fn subkeys_checked(
        &self,
        mut cancel: impl FnMut() -> Result<(), StoreError>,
    ) -> Result<Vec<String>, StoreError> {
        let before = self.stamp()?;
        let mut result = Vec::new();
        loop {
            cancel()?;
            let mut buffer = vec![0u16; 256];
            loop {
                cancel()?;
                let mut len = buffer.len() as u32;
                let status = unsafe {
                    RegEnumKeyExW(
                        self.0,
                        result.len() as u32,
                        PWSTR(buffer.as_mut_ptr()),
                        &mut len,
                        None,
                        PWSTR::null(),
                        None,
                        None,
                    )
                };
                if status == ERROR_NO_MORE_ITEMS {
                    if before != self.stamp()? || before.0 as usize != result.len() {
                        return Err(StoreError::new(
                            "enumerate registry",
                            "key changed during enumeration",
                        ));
                    }
                    return Ok(result);
                }
                if status == ERROR_MORE_DATA {
                    grow(&mut buffer, len as usize + 1)?;
                    continue;
                }
                check("enumerate subkeys", status)?;
                result.push(utf16(&buffer[..len as usize])?);
                break;
            }
        }
    }
    pub fn values(&self) -> Result<Vec<(String, RegistryValue)>, StoreError> {
        self.values_checked(|| Ok(()))
    }
    fn values_checked(
        &self,
        mut cancel: impl FnMut() -> Result<(), StoreError>,
    ) -> Result<Vec<(String, RegistryValue)>, StoreError> {
        let before = self.stamp()?;
        let mut result = Vec::new();
        loop {
            cancel()?;
            let mut name = vec![0u16; 256];
            let mut bytes = vec![0; 256];
            loop {
                cancel()?;
                let (mut len, mut size, mut kind) = (name.len() as u32, bytes.len() as u32, 0);
                let status = unsafe {
                    RegEnumValueW(
                        self.0,
                        result.len() as u32,
                        PWSTR(name.as_mut_ptr()),
                        &mut len,
                        None,
                        Some(&mut kind),
                        Some(bytes.as_mut_ptr()),
                        Some(&mut size),
                    )
                };
                if status == ERROR_NO_MORE_ITEMS {
                    if before != self.stamp()? || before.1 as usize != result.len() {
                        return Err(StoreError::new(
                            "enumerate registry",
                            "values changed during enumeration",
                        ));
                    }
                    return Ok(result);
                }
                if status == ERROR_MORE_DATA {
                    grow(&mut name, len as usize + 1)?;
                    grow(&mut bytes, size as usize)?;
                    continue;
                }
                check("enumerate values", status)?;
                bytes.truncate(size as usize);
                result.push((
                    utf16(&name[..len as usize])?,
                    RegistryValue {
                        kind: REG_VALUE_TYPE(kind),
                        bytes,
                    },
                ));
                break;
            }
        }
    }
    fn set(&self, name: &str, value: &str) -> Result<(), StoreError> {
        let name = wide(name)?;
        let value = wide(value)?;
        let bytes: Vec<_> = value.iter().flat_map(|x| x.to_le_bytes()).collect();
        check("write registry", unsafe {
            RegSetValueExW(self.0, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(&bytes))
        })
    }
    fn delete(&self, name: &str) -> Result<(), StoreError> {
        let name = wide(name)?;
        let status = unsafe { RegDeleteValueW(self.0, PCWSTR(name.as_ptr())) };
        if status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            check("delete registry", status)
        }
    }
}
fn grow<T: Default + Clone>(buffer: &mut Vec<T>, needed: usize) -> Result<(), StoreError> {
    let size = needed.max(buffer.len().saturating_mul(2));
    if size > MAX_BYTES / std::mem::size_of::<T>() {
        return Err(StoreError::new(
            "registry buffer",
            "resource limit exceeded",
        ));
    }
    buffer.resize(size, T::default());
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryCapability {
    ReadOnly,
    LiveWritable,
}
pub struct NativePreferenceStore {
    hive: Hive,
    path: String,
    capability: RegistryCapability,
    cancel: CancelToken,
}
impl NativePreferenceStore {
    pub fn read_only() -> Self {
        Self::at(
            Hive::CurrentUser,
            USER_GPU_PREFERENCES,
            RegistryCapability::ReadOnly,
        )
    }
    /// Call only after explicit live-mode/user authorization. Construction does no I/O.
    pub fn live_writable() -> Self {
        Self::at(
            Hive::CurrentUser,
            USER_GPU_PREFERENCES,
            RegistryCapability::LiveWritable,
        )
    }
    pub fn at(hive: Hive, path: impl Into<String>, capability: RegistryCapability) -> Self {
        Self {
            hive,
            path: path.into(),
            capability,
            cancel: CancelToken::default(),
        }
    }
    /// Share the scanner job's token to interrupt native enumeration loops.
    pub fn with_cancel(mut self, cancel: CancelToken) -> Self {
        self.cancel = cancel;
        self
    }
    fn key(&self) -> Result<Option<RegistryKey>, StoreError> {
        RegistryKey::open(self.hive, &self.path, REG_SAM_FLAGS(0))
    }
    fn writable(&self, create: bool) -> Result<Option<RegistryKey>, StoreError> {
        if self.capability != RegistryCapability::LiveWritable {
            return Err(StoreError::new("write registry", "read-only capability"));
        }
        if !create {
            return RegistryKey::open_handle(
                self.hive.handle(),
                &self.path,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
            );
        }
        let path = wide(&self.path)?;
        let mut key = HKEY::default();
        check("create preferences key", unsafe {
            RegCreateKeyExW(
                self.hive.handle(),
                PCWSTR(path.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
        })?;
        Ok(Some(RegistryKey(key)))
    }
}
fn target(name: String) -> AppTarget {
    if name.contains('!') && !name.contains(['\\', '/']) {
        AppTarget::ApplicationId(name)
    } else {
        AppTarget::FilePath(name)
    }
}
fn preference(value: RegistryValue) -> Result<String, StoreError> {
    if value.kind != REG_SZ {
        return Err(StoreError::new(
            "read preferences",
            "unsupported registry value type",
        ));
    }
    value.string()
}
impl PreferenceStore for NativePreferenceStore {
    fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError> {
        let Some(key) = self.key()? else {
            return Ok(Vec::new());
        };
        key.values_checked(|| {
            self.cancel
                .check()
                .map_err(|e| StoreError::new("cancel", e.to_string()))
        })?
        .into_iter()
        .map(|(name, value)| Ok((target(name), preference(value)?)))
        .collect()
    }
    fn read(&self, target: &AppTarget) -> Result<Option<String>, StoreError> {
        wide(target.storage_name())?;
        let Some(key) = self.key()? else {
            return Ok(None);
        };
        key.read(target.storage_name())?.map(preference).transpose()
    }
    fn write(&mut self, target: &AppTarget, value: &str) -> Result<(), StoreError> {
        wide(target.storage_name())?;
        wide(value)?;
        // Refuse to overwrite non-string/malformed records even with a direct store caller.
        self.read(target)?;
        self.writable(true)?
            .unwrap()
            .set(target.storage_name(), value)
    }
    fn delete(&mut self, target: &AppTarget) -> Result<(), StoreError> {
        wide(target.storage_name())?;
        if let Some(key) = self.writable(false)? {
            key.delete(target.storage_name())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Sandbox {
        path: String,
        nonce: String,
    }
    impl Sandbox {
        fn new() -> Self {
            let nonce = format!(
                "{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = format!(r"Software\GpuRoute-tests\{nonce}");
            let native_path = wide(&path).unwrap();
            let mut raw = HKEY::default();
            let mut disposition = REG_CREATE_KEY_DISPOSITION::default();
            check("create unique sandbox", unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(native_path.as_ptr()),
                    0,
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_ALL_ACCESS,
                    None,
                    &mut raw,
                    Some(&mut disposition),
                )
            })
            .unwrap();
            let key = RegistryKey(raw);
            assert_eq!(
                disposition, REG_CREATED_NEW_KEY,
                "refuse to adopt an existing registry sandbox"
            );
            key.set("ownership", &nonce).unwrap();
            Self { path, nonce }
        }
        fn store(&self, capability: RegistryCapability) -> NativePreferenceStore {
            NativePreferenceStore::at(Hive::CurrentUser, &self.path, capability)
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            assert!(self.path.starts_with(r"Software\GpuRoute-tests\"));
            let key = RegistryKey::open(Hive::CurrentUser, &self.path, REG_SAM_FLAGS(0))
                .unwrap()
                .unwrap();
            assert_eq!(
                key.read("ownership").unwrap().unwrap().string().unwrap(),
                self.nonce
            );
            assert!(key.subkeys().unwrap().is_empty());
            drop(key);
            let path = wide(&self.path).unwrap();
            check("remove owned sandbox", unsafe {
                RegDeleteKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), 0, 0)
            })
            .unwrap();
        }
    }
    #[test]
    fn native_sandbox_roundtrip_capability_and_missing() {
        let box_ = Sandbox::new();
        let mut live = box_.store(RegistryCapability::LiveWritable);
        let name = AppTarget::FilePath(format!("C:\\游戏\\{}\\app.exe", "long".repeat(150)));
        live.write(&name, "AutoHDR=1;Unknown=保留;GpuPreference=2;")
            .unwrap();
        assert_eq!(
            live.read(&name).unwrap().unwrap(),
            "AutoHDR=1;Unknown=保留;GpuPreference=2;"
        );
        assert!(live.enumerate().unwrap().iter().any(|(t, _)| t == &name));
        let mut readonly = box_.store(RegistryCapability::ReadOnly);
        assert!(readonly.write(&name, "x").is_err());
        assert!(readonly.delete(&name).is_err());
        live.delete(&name).unwrap();
        live.delete(&name).unwrap();
        assert_eq!(live.read(&name).unwrap(), None);
        let missing = NativePreferenceStore::at(
            Hive::CurrentUser,
            format!(r"{}\missing", box_.path),
            RegistryCapability::ReadOnly,
        );
        assert!(missing.enumerate().unwrap().is_empty());
        assert!(NativePreferenceStore::at(
            Hive::CurrentUser,
            "bad\0path",
            RegistryCapability::ReadOnly
        )
        .enumerate()
        .is_err());
        assert!(live
            .write(&AppTarget::FilePath("bad\0name".into()), "x")
            .is_err());
    }
    #[test]
    fn native_sandbox_rejects_unsupported_and_malformed() {
        let box_ = Sandbox::new();
        let mut live = box_.store(RegistryCapability::LiveWritable);
        let key = live.writable(false).unwrap().unwrap();
        let name = wide("bad").unwrap();
        for (kind, bytes) in [
            (REG_DWORD, vec![1, 0, 0, 0]),
            (REG_SZ, vec![1]),
            (REG_SZ, vec![65, 0, 0, 0, 66, 0]),
            (REG_SZ, vec![0, 216]),
        ] {
            check("test value", unsafe {
                RegSetValueExW(key.0, PCWSTR(name.as_ptr()), 0, kind, Some(&bytes))
            })
            .unwrap();
            let target = AppTarget::FilePath("bad".into());
            assert!(live.read(&target).is_err());
            assert!(live.enumerate().is_err());
            assert!(live.write(&target, "replacement").is_err());
        }
    }
    #[test]
    fn native_sandbox_denied_is_not_missing() {
        let sandbox = Sandbox::new();
        let key = RegistryKey::open_handle(HKEY_CURRENT_USER, &sandbox.path, KEY_SET_VALUE)
            .unwrap()
            .unwrap();
        assert!(key.read("ownership").is_err());
        assert!(key.values().is_err());
        // An open key with no query rights is an error, never a fake empty list.
    }
    #[test]
    fn native_sandbox_large_value_original_spelling_and_store_id() {
        let sandbox = Sandbox::new();
        let mut live = sandbox.store(RegistryCapability::LiveWritable);
        let target = AppTarget::FilePath("C:/应用/Original.EXE".into());
        let raw = format!("Unknown={};GpuPreference=1;", "保留".repeat(8000));
        live.write(&target, &raw).unwrap();
        assert_eq!(live.read(&target).unwrap(), Some(raw.clone()));
        let id = AppTarget::ApplicationId("Family_包!App".into());
        live.write(&id, "Unknown=keep;GpuPreference=2;").unwrap();
        let values = live.enumerate().unwrap();
        assert!(values.contains(&(target, raw)));
        assert!(values.iter().any(|(target, _)| target == &id));
    }
    #[test]
    fn native_sandbox_service_preserves_latest_unknown_flags_and_cancel() {
        use crate::{
            domain::{AppEntry, PreferenceMode},
            preferences::PreferenceService,
        };
        let sandbox = Sandbox::new();
        let target = AppTarget::FilePath("C:/应用/app.exe".into());
        let mut service = PreferenceService::new(sandbox.store(RegistryCapability::LiveWritable));
        let mut external = sandbox.store(RegistryCapability::LiveWritable);
        external
            .write(&target, "Unknown=latest;GpuPreference=2;")
            .unwrap();
        let mut app = AppEntry::new("App", target.clone());
        service
            .assign(&mut app, PreferenceMode::PowerSaving)
            .unwrap();
        assert_eq!(
            external.read(&target).unwrap().unwrap(),
            "Unknown=latest;GpuPreference=1;"
        );
        let cancel = CancelToken::default();
        cancel.cancel();
        let store = sandbox
            .store(RegistryCapability::ReadOnly)
            .with_cancel(cancel);
        assert!(store.enumerate().is_err());
        let key = sandbox
            .store(RegistryCapability::ReadOnly)
            .key()
            .unwrap()
            .unwrap();
        let mut checks = 0;
        assert!(key
            .values_checked(|| {
                checks += 1;
                if checks == 3 {
                    Err(StoreError::new("cancel", "fixture"))
                } else {
                    Ok(())
                }
            })
            .is_err());
        assert_eq!(checks, 3);
    }
}
