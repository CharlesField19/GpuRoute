//! DXGI, apartment-scoped Shell access and explicit user actions.
use super::registry::{wide, Hive, RegistryKey};
use crate::{
    domain::*,
    scanner::{ScanContext, ScanError},
};
#[cfg(test)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::{collections::BTreeSet, marker::PhantomData, rc::Rc};
#[cfg(test)]
use windows::Win32::System::{Diagnostics::ToolHelp::*, Threading::*};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Dxgi::*,
        System::{Com::*, Registry::REG_SAM_FLAGS},
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

pub(crate) struct ComApartment(PhantomData<Rc<()>>);
impl ComApartment {
    pub(crate) fn new() -> windows::core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self(PhantomData))
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
#[cfg(test)]
fn owned(handle: HANDLE) -> OwnedHandle {
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}
#[cfg(test)]
fn handle(owned: &OwnedHandle) -> HANDLE {
    HANDLE(owned.as_raw_handle())
}
#[cfg(test)]
pub(crate) fn running_processes(ctx: &mut ScanContext) -> Result<BTreeSet<AppIdentity>, ScanError> {
    ctx.check()?;
    let snapshot = owned(
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
            .map_err(|e| ScanError::Source(e.to_string()))?,
    );
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut next = unsafe { Process32FirstW(handle(&snapshot), &mut entry) };
    let mut result = BTreeSet::new();
    let mut inaccessible = 0;
    loop {
        ctx.check()?;
        match next {
            Ok(()) => {}
            Err(e) if e.code() == windows::core::HRESULT::from_win32(ERROR_NO_MORE_FILES.0) => {
                break
            }
            Err(e) => return Err(ScanError::Source(e.to_string())),
        }
        if entry.th32ProcessID != 0 {
            match unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    entry.th32ProcessID,
                )
            } {
                Ok(process) => {
                    let process = owned(process);
                    let mut buffer = vec![0u16; 512];
                    loop {
                        ctx.check()?;
                        let mut len = buffer.len() as u32;
                        match unsafe {
                            QueryFullProcessImageNameW(
                                handle(&process),
                                PROCESS_NAME_WIN32,
                                PWSTR(buffer.as_mut_ptr()),
                                &mut len,
                            )
                        } {
                            Ok(()) => {
                                match String::from_utf16(&buffer[..len as usize]) {
                                    Ok(path) => {
                                        result.insert(AppTarget::FilePath(path).identity());
                                    }
                                    Err(_) => inaccessible += 1,
                                }
                                break;
                            }
                            Err(e)
                                if e.code()
                                    == windows::core::HRESULT::from_win32(
                                        ERROR_INSUFFICIENT_BUFFER.0,
                                    )
                                    && buffer.len() < 32768 =>
                            {
                                buffer.resize((buffer.len() * 2).min(32768), 0)
                            }
                            Err(_) => {
                                inaccessible += 1;
                                break;
                            }
                        }
                    }
                }
                Err(_) => inaccessible += 1,
            }
        }
        next = unsafe { Process32NextW(handle(&snapshot), &mut entry) };
    }
    if inaccessible > 0 {
        ctx.warn(
            "Processes",
            format!("{inaccessible} protected/exited processes could not be queried"),
        );
    }
    Ok(result)
}
pub fn classify_gpu(name: &str, vendor: u32) -> (String, String) {
    let lower = name.to_lowercase();
    let vendor = match vendor {
        0x8086 => "Intel",
        0x1002 => "AMD",
        0x10de => "NVIDIA",
        _ if lower.contains("intel") => "Intel",
        _ if lower.contains("radeon") || lower.contains("amd") => "AMD",
        _ if lower.contains("nvidia") || lower.contains("geforce") => "NVIDIA",
        _ => "Other",
    };
    let role = if (vendor == "AMD"
        && [
            "radeon(tm) graphics",
            "radeon graphics",
            "radeon 780m",
            "radeon 760m",
            "radeon 680m",
            "radeon 660m",
            "radeon 890m",
            "radeon 880m",
        ]
        .iter()
        .any(|s| lower.contains(s)))
        || (vendor == "Intel"
            && ["uhd", "iris", "hd graphics"]
                .iter()
                .any(|s| lower.contains(s)))
    {
        "integrated"
    } else if vendor == "Other" {
        "unknown"
    } else {
        "discrete"
    };
    (vendor.into(), role.into())
}
fn physical(name: &str) -> bool {
    let lower = name.to_lowercase();
    ![
        "basic display",
        "basic render",
        "indirect",
        "virtual",
        "software",
        "remote display",
    ]
    .iter()
    .any(|s| lower.contains(s))
}
fn pci_id(text: &str) -> Option<String> {
    let upper = text.to_uppercase();
    let part = |label: &str, n: usize| {
        let i = upper.find(label)? + label.len();
        let value = upper.get(i..i + n)?;
        (value.bytes().all(|c| c.is_ascii_hexdigit())).then_some(value)
    };
    let ven = part("VEN_", 4)?;
    let dev = part("DEV_", 4)?;
    Some(match part("SUBSYS_", 8) {
        Some(sub) => format!("{ven}&{dev}&{sub}"),
        None => format!("{ven}&{dev}"),
    })
}
fn display_class(ctx: &mut ScanContext) -> Result<Vec<GpuAdapter>, ScanError> {
    let root = RegistryKey::open(
        Hive::LocalMachine,
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
        REG_SAM_FLAGS(0),
    )
    .map_err(|e| ScanError::Source(e.to_string()))?;
    let Some(root) = root else {
        return Ok(Vec::new());
    };
    let mut adapters = Vec::new();
    let names = root.subkeys_checked(|| {
        ctx.check()
            .map_err(|e| crate::preferences::StoreError::new("cancel", e.to_string()))
    });
    ctx.check()?;
    for name in names.map_err(|e| ScanError::Source(e.to_string()))? {
        ctx.check()?;
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let adapter = (|| {
            let Some(key) = root.child(&name)? else {
                return Ok(None);
            };
            let read = |field| {
                key.read(field)
                    .and_then(|v| v.map(|v| v.string()).transpose())
                    .map(|v| v.unwrap_or_default())
            };
            let name = read("DriverDesc")?;
            let pnp = read("MatchingDeviceId")?;
            if name.is_empty() || !physical(&name) {
                return Ok(None);
            }
            let Some(id) = pci_id(&pnp) else {
                return Ok(None);
            };
            let vendor_id = u32::from_str_radix(&id[..4], 16).unwrap_or(0);
            if vendor_id == 0x1414 {
                return Ok(None);
            }
            let (vendor, role) = classify_gpu(&name, vendor_id);
            let vram = key
                .read("HardwareInformation.qwMemorySize")?
                .or(key.read("HardwareInformation.MemorySize")?)
                .and_then(|v| v.integer().ok())
                .unwrap_or(0)
                / 1048576;
            Ok::<_, crate::preferences::StoreError>(Some(GpuAdapter {
                name,
                adapter_id: id,
                vendor,
                role,
                vram_mb: vram,
                driver_version: read("DriverVersion")?,
                pnp_device_id: pnp,
            }))
        })();
        match adapter {
            Ok(Some(a)) => adapters.push(a),
            Ok(None) => {}
            Err(e) => ctx.warn("Display class", e.to_string()),
        }
    }
    Ok(adapters)
}
pub fn enumerate_gpus(ctx: &mut ScanContext) -> Result<Vec<GpuAdapter>, ScanError> {
    ctx.check()?;
    let mut adapters = Vec::new();
    match unsafe { CreateDXGIFactory1::<IDXGIFactory1>() } {
        Ok(factory) => {
            let mut index = 0;
            loop {
                ctx.check()?;
                match unsafe { factory.EnumAdapters1(index) } {
                    Ok(adapter) => match unsafe { adapter.GetDesc1() } {
                        Ok(desc) => {
                            let len = desc
                                .Description
                                .iter()
                                .position(|c| *c == 0)
                                .unwrap_or(desc.Description.len());
                            let name = String::from_utf16_lossy(&desc.Description[..len]);
                            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0
                                || desc.VendorId == 0x1414
                                || !physical(&name)
                            {
                                index += 1;
                                continue;
                            }
                            let (vendor, role) = classify_gpu(&name, desc.VendorId);
                            adapters.push(GpuAdapter {
                                name,
                                adapter_id: format!(
                                    "{:04X}&{:04X}&{:08X}",
                                    desc.VendorId, desc.DeviceId, desc.SubSysId
                                ),
                                vendor,
                                role,
                                vram_mb: (desc.DedicatedVideoMemory / 1048576) as u64,
                                driver_version: String::new(),
                                pnp_device_id: String::new(),
                            });
                        }
                        Err(e) => ctx.warn("DXGI descriptor", e.to_string()),
                    },
                    Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                    Err(e) => {
                        ctx.warn("DXGI", e.to_string());
                        break;
                    }
                }
                index += 1;
            }
        }
        Err(e) => ctx.warn("DXGI", e.to_string()),
    }
    let fallback = match display_class(ctx) {
        Ok(a) => a,
        Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
        Err(e) => {
            ctx.warn("Display class", e.to_string());
            Vec::new()
        }
    };
    if adapters.is_empty() {
        adapters = fallback;
    } else {
        for a in &mut adapters {
            if let Some(meta) = fallback.iter().find(|f| f.adapter_id == a.adapter_id) {
                a.driver_version = meta.driver_version.clone();
                a.pnp_device_id = meta.pnp_device_id.clone();
            }
        }
    }
    let mut seen = BTreeSet::new();
    adapters.retain(|a| seen.insert(a.adapter_id.clone()));
    Ok(adapters)
}

/// Explicit user-action wrappers. Never called by discovery or automated tests.
fn shell_open(file: &str) -> Result<(), String> {
    let _apartment = ComApartment::new().map_err(|e| e.to_string())?;
    let file = wide(file).map_err(|e| e.to_string())?;
    let operation = wide("open").unwrap();
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(format!("ShellExecute failure {}", result.0 as isize))
    } else {
        Ok(())
    }
}
pub fn launch(target: &AppTarget) -> Result<(), String> {
    match target {
        AppTarget::FilePath(path) => {
            let path = validated_absolute(path)?;
            if !path.is_file() || !crate::scanner::is_exe(&path.to_string_lossy()) {
                return Err("target is not an executable file".into());
            }
            std::process::Command::new(&path)
                .current_dir(path.parent().ok_or("target has no parent")?)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        AppTarget::ApplicationId(id) => {
            if !id.contains('!')
                || id
                    .chars()
                    .any(|c| c.is_control() || "\\/:\"<>|?*".contains(c))
            {
                return Err("invalid application ID".into());
            }
            shell_open(&format!("shell:AppsFolder\\{id}"))
        }
    }
}
fn validated_absolute(path: &str) -> Result<std::path::PathBuf, String> {
    wide(path).map_err(|e| e.to_string())?;
    let path = std::path::Path::new(path);
    if !path.is_absolute() {
        return Err("absolute filesystem path required".into());
    }
    path.canonicalize().map_err(|e| e.to_string())
}
pub fn open_location(target: &AppTarget) -> Result<(), String> {
    let AppTarget::FilePath(path) = target else {
        return Err("store ID has no filesystem location".into());
    };
    let path = validated_absolute(path)?;
    let _apartment = ComApartment::new().map_err(|e| e.to_string())?;
    let path = wide(&path.to_string_lossy()).map_err(|e| e.to_string())?;
    let mut pidl = ItemIdList(std::ptr::null_mut());
    unsafe {
        SHParseDisplayName(PCWSTR(path.as_ptr()), None, &mut pidl.0, 0, None)
            .map_err(|e| e.to_string())?;
        // A zero-length selection array means the absolute PIDL is the item,
        // not a folder to open. No Explorer command-line quoting is involved.
        SHOpenFolderAndSelectItems(pidl.0, None, 0).map_err(|e| e.to_string())
    }
}
struct ItemIdList(*mut windows::Win32::UI::Shell::Common::ITEMIDLIST);
impl Drop for ItemIdList {
    fn drop(&mut self) {
        unsafe {
            CoTaskMemFree(Some(self.0.cast()));
        }
    }
}
pub fn open_graphics_settings() -> Result<(), String> {
    shell_open("ms-settings:display-advancedgraphics")
}
struct TaskString(PWSTR);
impl Drop for TaskString {
    fn drop(&mut self) {
        unsafe {
            CoTaskMemFree(Some(self.0 .0.cast()));
        }
    }
}
pub fn pick_folder() -> Result<Option<std::path::PathBuf>, String> {
    let _apartment = ComApartment::new().map_err(|e| e.to_string())?;
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.to_string())?;
        dialog
            .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR)
            .map_err(|e| e.to_string())?;
        if let Err(e) = dialog.Show(None) {
            if e.code() == windows::core::HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e.to_string());
        }
        let item = dialog.GetResult().map_err(|e| e.to_string())?;
        let path = TaskString(
            item.GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|e| e.to_string())?,
        );
        let text = path.0.to_string().map_err(|e| e.to_string())?;
        Ok(Some(text.into()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gpu_roles_and_full_ids() {
        assert_eq!(classify_gpu("AMD Radeon RX 7900", 0x1002).1, "discrete");
        assert_eq!(classify_gpu("AMD Radeon Graphics", 0x1002).1, "integrated");
        assert_eq!(classify_gpu("Intel Arc B580", 0x8086).1, "discrete");
        assert_eq!(
            pci_id(r"PCI\VEN_8086&DEV_E20B&SUBSYS_12008086"),
            Some("8086&E20B&12008086".into())
        );
        assert!(!physical("Virtual Indirect Display"));
    }
}
