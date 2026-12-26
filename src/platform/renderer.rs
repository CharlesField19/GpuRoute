//! Native identity bridge for the pinned wgpu DX12 backend.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdapterLuid(u32, i32);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Desktop {
    Attached,
    Headless,
    Unknown,
}

pub fn instance_descriptor() -> wgpu::InstanceDescriptor {
    let mut descriptor = eframe::egui_wgpu::WgpuSetupCreateNew::default().instance_descriptor;
    descriptor.backends = wgpu::Backends::DX12;
    descriptor
}

pub fn validate_window<T>(window: &T, selected: &str, hardware_accel: bool) -> Result<(), String>
where
    T: wgpu::rwh::HasDisplayHandle + wgpu::rwh::HasWindowHandle,
{
    let display = window.display_handle().map_err(|e| e.to_string())?;
    let window = window.window_handle().map_err(|e| e.to_string())?;
    let instance = wgpu::Instance::new(&instance_descriptor());
    // SAFETY: Both borrowed handles remain valid for this synchronous query.
    // The temporary surface is neither configured nor retained.
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: display.as_raw(),
            raw_window_handle: window.as_raw(),
        })
    }
    .map_err(|e| e.to_string())?;
    let adapters = instance.enumerate_adapters(wgpu::Backends::DX12);
    // An explicit hardware ID remains a future hardware choice even if Save
    // also turns acceleration off. Validate it rather than hiding a bad ID
    // behind the WARP override.
    if hardware_accel || selected != "auto" {
        select_renderer(&adapters, Some(&surface), false, selected)?;
    }
    if !hardware_accel {
        select_renderer(&adapters, Some(&surface), true, "auto")?;
    }
    Ok(())
}

pub fn select_renderer(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
    software: bool,
    selected: &str,
) -> Result<wgpu::Adapter, String> {
    let surface = surface.ok_or("DX12 window surface unavailable")?;
    let class = adapters
        .iter()
        .filter(|a| (a.get_info().device_type == wgpu::DeviceType::Cpu) == software);
    if software || selected == "auto" {
        return class
            .into_iter()
            .find(|a| a.is_surface_supported(surface))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "No compatible {} adapter",
                    if software { "CPU/WARP" } else { "hardware" },
                )
            });
    }
    if !gpuroute::domain::is_full_adapter_id(selected) {
        return Err(format!("Invalid full renderer identity: {selected}"));
    }
    let mut matches = Vec::new();
    for adapter in class {
        if let Some((luid, desktop)) = dx12_identity(adapter, selected)? {
            matches.push((adapter, luid, desktop));
        }
    }
    // Resolve identity first. Surface support must not quietly select a sibling
    // if the intended exact match no longer supports the window.
    select_exact(matches, |adapter| adapter.is_surface_supported(surface))
        .cloned()
        .map_err(|reason| format!("Rendering GPU {selected} cannot be selected: {reason}"))
}

/// Use the same full PCI identity as native routing discovery, not a name or
/// vendor/device pair. A LUID is only used to deduplicate within this enumeration;
/// it is never persisted (Windows can change it across boots).
fn dx12_identity(
    adapter: &wgpu::Adapter,
    expected_id: &str,
) -> Result<Option<(AdapterLuid, Desktop)>, &'static str> {
    // SAFETY: The callback borrows the HAL adapter only to read its DXGI
    // descriptor. It does not destroy the handle or enter wgpu while locked.
    unsafe {
        adapter.as_hal::<wgpu::hal::api::Dx12, _, _>(|hal| {
            let raw = hal
                .ok_or("DX12 adapter identity unavailable")?
                .raw_adapter();
            let desc = raw
                .GetDesc1()
                .map_err(|_| "DXGI adapter descriptor unavailable")?;
            let id = format!(
                "{:04X}&{:04X}&{:08X}",
                desc.VendorId, desc.DeviceId, desc.SubSysId
            );
            if !id.eq_ignore_ascii_case(expected_id) {
                return Ok(None);
            }
            let mut desktop = Desktop::Unknown;
            let mut descriptor_failed = false;
            for index in 0.. {
                match raw.EnumOutputs(index) {
                    Ok(output) => match output.GetDesc() {
                        Ok(d) if d.AttachedToDesktop.as_bool() => {
                            desktop = Desktop::Attached;
                            break;
                        }
                        Ok(_) => {}
                        Err(_) => descriptor_failed = true,
                    },
                    Err(e) => {
                        if !descriptor_failed
                            && e.code().0 == windows::Win32::Graphics::Dxgi::DXGI_ERROR_NOT_FOUND.0
                        {
                            desktop = Desktop::Headless;
                        }
                        break;
                    }
                }
            }
            Ok(Some((
                AdapterLuid(desc.AdapterLuid.LowPart, desc.AdapterLuid.HighPart),
                desktop,
            )))
        })
    }
}

fn select_exact<T>(
    matches: impl IntoIterator<Item = (T, AdapterLuid, Desktop)>,
    supports_surface: impl FnOnce(&T) -> bool,
) -> Result<T, &'static str> {
    let match_ = unique_adapter(matches)?;
    if !supports_surface(&match_) {
        return Err("exact match does not support this window surface");
    }
    Ok(match_)
}

fn unique_adapter<T>(
    matches: impl IntoIterator<Item = (T, AdapterLuid, Desktop)>,
) -> Result<T, &'static str> {
    let mut distinct: Vec<(T, AdapterLuid, Desktop)> = Vec::new();
    for (adapter, luid, desktop) in matches {
        if let Some((_, _, existing)) = distinct
            .iter_mut()
            .find(|(_, existing, _)| *existing == luid)
        {
            if *existing != desktop {
                *existing = Desktop::Unknown;
            }
        } else {
            distinct.push((adapter, luid, desktop));
        }
    }
    if distinct.len() == 1 {
        return Ok(distinct.pop().unwrap().0);
    }
    if distinct.is_empty() {
        return Err("no compatible DX12 adapter");
    }
    // Some hosts expose multiple LUIDs for the same full PCI identity. The
    // settings selection represents that exact ID, not a particular boot LUID.
    // Prefer its sole desktop-attached adapter; never guess between headless or
    // multiple desktop adapters, and never switch to a different PCI identity.
    if distinct
        .iter()
        .any(|(_, _, state)| *state == Desktop::Unknown)
    {
        return Err("duplicate full PCI identity with unknown DXGI output status");
    }
    let mut desktop = distinct
        .into_iter()
        .filter(|(_, _, state)| *state == Desktop::Attached);
    match (desktop.next(), desktop.next()) {
        (Some((adapter, _, _)), None) => Ok(adapter),
        _ => Err("duplicate full PCI identity without a unique desktop-attached DX12 adapter"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_full_id_requires_one_desktop_adapter_if_luids_differ() {
        let a = AdapterLuid(1, 0);
        let b = AdapterLuid(2, 0);
        use Desktop::*;
        assert_eq!(unique_adapter([(0, a, Headless), (1, a, Headless)]), Ok(0));
        assert_eq!(unique_adapter([(0, a, Headless), (1, b, Attached)]), Ok(1));
        assert!(unique_adapter([(0, a, Headless), (1, b, Headless)]).is_err());
        assert!(unique_adapter([(0, a, Attached), (1, b, Attached)]).is_err());
        assert!(unique_adapter([(0, a, Unknown), (1, b, Attached)]).is_err());
        assert!(unique_adapter::<usize>([]).is_err());
    }
    #[test]
    fn surface_support_cannot_redirect_an_exact_selection() {
        use Desktop::*;
        let matches = [
            (0, AdapterLuid(1, 0), Attached),
            (1, AdapterLuid(2, 0), Headless),
        ];
        assert!(select_exact(matches, |id| *id == 1).is_err());
        assert_eq!(select_exact(matches, |id| *id == 0), Ok(0));
    }
}
