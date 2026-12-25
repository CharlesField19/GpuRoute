from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from datetime import datetime
from pathlib import Path
from typing import Dict, List, Optional, Tuple

from .models import AppEntry, GpuAdapter, GpuPrefMode

IS_WINDOWS = sys.platform == "win32"
USER_GPU_PREFS_KEY = r"Software\Microsoft\DirectX\UserGpuPreferences"
BACKUP_DIR = Path(__file__).resolve().parent.parent / "backups"

_PNP_ID_RE = re.compile(
    r"VEN_([0-9A-Fa-f]{4})&DEV_([0-9A-Fa-f]{4})(?:&SUBSYS_([0-9A-Fa-f]{8}))?",
    re.IGNORECASE,
)



_FULL_ADAPTER_ID_RE = re.compile(r"^[0-9A-F]{4}&[0-9A-F]{4}&[0-9A-F]{8}$")


def is_full_adapter_id(adapter_id: str) -> bool:
    return bool(_FULL_ADAPTER_ID_RE.match((adapter_id or "").strip().upper()))


def parse_specific_adapter_id(pnp_device_id: str) -> str:
    m = _PNP_ID_RE.search(pnp_device_id or "")
    if not m:
        return ""
    ven, dev, subsys = m.group(1).upper(), m.group(2).upper(), (m.group(3) or "").upper()
    if subsys:
        return f"{ven.zfill(4)}&{dev.zfill(4)}&{subsys.zfill(8)}"
    return f"{ven.zfill(4)}&{dev.zfill(4)}"


def parse_pref_string(raw: str) -> Tuple[GpuPrefMode, str, Dict[str, str]]:
    parts = [p.strip() for p in (raw or "").split(";") if p.strip()]
    kv: Dict[str, str] = {}
    for part in parts:
        if "=" in part:
            k, v = part.split("=", 1)
            kv[k.strip()] = v.strip()

    pref_val = kv.pop("GpuPreference", "0")
    specific_id = kv.pop("SpecificAdapter", "")

    if specific_id and pref_val == "1073741824":
        return GpuPrefMode.SPECIFIC, specific_id, kv
    if pref_val == "1":
        return GpuPrefMode.POWER_SAVING, "", kv
    if pref_val == "2":
        return GpuPrefMode.HIGH_PERF, "", kv
    if specific_id:
        return GpuPrefMode.SPECIFIC, specific_id, kv
    return GpuPrefMode.DEFAULT, "", kv


def build_pref_string(
    mode: GpuPrefMode,
    specific_adapter_id: str = "",
    extra_flags: Optional[Dict[str, str]] = None,
) -> str:
    flags = dict(extra_flags or {})
    tokens: List[str] = [f"{k}={v}" for k, v in flags.items() if k not in ("GpuPreference", "SpecificAdapter")]
    if mode == GpuPrefMode.POWER_SAVING:
        tokens.append("GpuPreference=1")
    elif mode == GpuPrefMode.HIGH_PERF:
        tokens.append("GpuPreference=2")
    elif mode == GpuPrefMode.SPECIFIC and specific_adapter_id:
        tokens.append(f"SpecificAdapter={specific_adapter_id}")
        tokens.append("GpuPreference=1073741824")
    else:
        tokens.append("GpuPreference=0")
    return ";".join(tokens) + ";"


def _classify_vendor(name: str, vendor_id: int = 0, pnp_id: str = "") -> str:
    if vendor_id == 0x8086:
        return "Intel"
    if vendor_id == 0x1002:
        return "AMD"
    if vendor_id == 0x10DE:
        return "NVIDIA"
    s = f"{name} {pnp_id}".lower()
    if "intel" in s or "ven_8086" in s:
        return "Intel"
    if "amd" in s or "radeon" in s or "ven_1002" in s:
        return "AMD"
    if "nvidia" in s or "geforce" in s or "rtx" in s or "ven_10de" in s:
        return "NVIDIA"
    return "Other"


def _role_guess(name: str, vendor: str, vram_mb: int) -> str:
    lower = name.lower()
    if vendor == "AMD" and (
        "radeon(tm) graphics" in lower or "radeon graphics" in lower or vram_mb <= 1024
    ):
        return "integrated"
    if vendor == "Intel" and any(k in lower for k in ("uhd", "iris", "hd graphics")):
        return "integrated"
    return "discrete"


def _vendor_color(role: str, vendor: str) -> str:
    if role == "integrated":
        return "#6EC09E"
    if vendor == "Intel":
        return "#6FB8C9"
    if vendor == "NVIDIA":
        return "#9B86C9"
    if vendor == "AMD":
        return "#CFA46A"
    return "#8A94A6"


def _enumerate_dxgi_adapters() -> List[GpuAdapter]:
    """Query native Windows DXGI_ADAPTER_DESC1 via dxgi.dll for exact SpecificAdapter IDs."""
    if not IS_WINDOWS:
        return []
    import ctypes
    from ctypes import wintypes

    class GUID(ctypes.Structure):
        _fields_ = [
            ("Data1", wintypes.DWORD),
            ("Data2", wintypes.WORD),
            ("Data3", wintypes.WORD),
            ("Data4", ctypes.c_ubyte * 8),
        ]

    class LUID(ctypes.Structure):
        _fields_ = [("LowPart", wintypes.DWORD), ("HighPart", wintypes.LONG)]

    class DXGI_ADAPTER_DESC1(ctypes.Structure):
        _fields_ = [
            ("Description", ctypes.c_wchar * 128),
            ("VendorId", wintypes.UINT),
            ("DeviceId", wintypes.UINT),
            ("SubSysId", wintypes.UINT),
            ("Revision", wintypes.UINT),
            ("DedicatedVideoMemory", ctypes.c_size_t),
            ("DedicatedSystemMemory", ctypes.c_size_t),
            ("SharedSystemMemory", ctypes.c_size_t),
            ("AdapterLuid", LUID),
            ("Flags", wintypes.UINT),
        ]

    # IID_IDXGIFactory1: {770aae78-f26f-4dba-a829-253c83d1b387}
    iid_factory1 = GUID(
        0x770AAE78, 0xF26F, 0x4DBA,
        (ctypes.c_ubyte * 8)(0xA8, 0x29, 0x25, 0x3C, 0x83, 0xD1, 0xB3, 0x87),
    )

    dxgi = ctypes.WinDLL("dxgi.dll")
    create_factory = dxgi.CreateDXGIFactory1
    create_factory.argtypes = [ctypes.POINTER(GUID), ctypes.POINTER(ctypes.c_void_p)]
    create_factory.restype = ctypes.c_long

    factory_ptr = ctypes.c_void_p()
    hr = create_factory(ctypes.byref(iid_factory1), ctypes.byref(factory_ptr))
    if hr != 0 or not factory_ptr.value:
        return []

    adapters: List[GpuAdapter] = []
    seen_ids = set()

    def _vtable_fn(obj_ptr: ctypes.c_void_p, index: int, restype, argtypes):
        vtbl = ctypes.cast(obj_ptr, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
        return ctypes.WINFUNCTYPE(restype, ctypes.c_void_p, *argtypes)(vtbl[index])

    release_factory = _vtable_fn(factory_ptr, 2, wintypes.ULONG, [])
    enum_adapters1 = _vtable_fn(factory_ptr, 12, ctypes.c_long, [wintypes.UINT, ctypes.POINTER(ctypes.c_void_p)])

    try:
        idx = 0
        while True:
            adapter_ptr = ctypes.c_void_p()
            hr = enum_adapters1(factory_ptr, idx, ctypes.byref(adapter_ptr))
            idx += 1
            if hr != 0 or not adapter_ptr.value:
                break
            release_adapter = _vtable_fn(adapter_ptr, 2, wintypes.ULONG, [])
            get_desc1 = _vtable_fn(adapter_ptr, 10, ctypes.c_long, [ctypes.POINTER(DXGI_ADAPTER_DESC1)])
            try:
                desc = DXGI_ADAPTER_DESC1()
                if get_desc1(adapter_ptr, ctypes.byref(desc)) == 0:
                    # Skip Microsoft Basic Render Driver / software adapters (DXGI_ADAPTER_FLAG_SOFTWARE = 2)
                    if (desc.Flags & 2) or desc.VendorId == 0x1414:
                        continue
                    adapter_id = f"{desc.VendorId:04X}&{desc.DeviceId:04X}&{desc.SubSysId:08X}"
                    if adapter_id in seen_ids:
                        continue
                    seen_ids.add(adapter_id)
                    name = (desc.Description or "GPU").strip()
                    vram_mb = int(desc.DedicatedVideoMemory // (1024 * 1024))
                    vendor = _classify_vendor(name, desc.VendorId)
                    role = _role_guess(name, vendor, vram_mb)
                    adapters.append(
                        GpuAdapter(
                            name=name,
                            adapter_id=adapter_id,
                            vendor=vendor,
                            role=role,
                            vram_mb=vram_mb,
                            color_hex=_vendor_color(role, vendor),
                        )
                    )
            finally:
                release_adapter(adapter_ptr)
    finally:
        release_factory(factory_ptr)
    return adapters


def _enumerate_wmi_adapters() -> List[GpuAdapter]:
    if not IS_WINDOWS:
        return []
    adapters: List[GpuAdapter] = []
    try:
        ps_cmd = (
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; "
            "Get-CimInstance Win32_VideoController | "
            "Select-Object Name,PNPDeviceID,AdapterRAM,DriverVersion | "
            "ConvertTo-Json -Compress"
        )
        creation_flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        proc = subprocess.run(
            ["powershell", "-NoProfile", "-Command", ps_cmd],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="ignore",
            timeout=8,
            creationflags=creation_flags,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            raw = json.loads(proc.stdout.strip())
            items = raw if isinstance(raw, list) else [raw]
            for item in items:
                name = (item.get("Name") or "GPU").strip()
                pnp_id = (item.get("PNPDeviceID") or "").strip()
                if "basic display" in name.lower() or "indirect" in name.lower():
                    continue
                vram_bytes = item.get("AdapterRAM") or 0
                vram_mb = int(vram_bytes // (1024 * 1024)) if vram_bytes else 0
                vendor = _classify_vendor(name, pnp_id=pnp_id)
                role = _role_guess(name, vendor, vram_mb)
                adapters.append(
                    GpuAdapter(
                        name=name,
                        adapter_id=parse_specific_adapter_id(pnp_id),
                        vendor=vendor,
                        role=role,
                        vram_mb=vram_mb,
                        driver_version=(item.get("DriverVersion") or "").strip(),
                        pnp_device_id=pnp_id,
                        color_hex=_vendor_color(role, vendor),
                    )
                )
    except Exception:
        pass
    return adapters



def _enumerate_display_class_adapters() -> List[GpuAdapter]:
    """Read HKLM Display adapter class registry directly (fast, zero PowerShell)."""
    if not IS_WINDOWS:
        return []
    import winreg

    class_path = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"
    adapters: List[GpuAdapter] = []
    seen = set()
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, class_path, 0, winreg.KEY_READ) as root:
            idx = 0
            while True:
                try:
                    sub = winreg.EnumKey(root, idx)
                    idx += 1
                    if not sub.isdigit():
                        continue
                    with winreg.OpenKey(root, sub, 0, winreg.KEY_READ) as k:
                        def _rv(field: str, default: str = "") -> str:
                            try:
                                v, _ = winreg.QueryValueEx(k, field)
                                return str(v) if v is not None else default
                            except OSError:
                                return default

                        name = _rv("DriverDesc").strip()
                        match_id = _rv("MatchingDeviceId").strip()
                        if not name or not match_id:
                            continue
                        low = name.lower()
                        if "basic display" in low or "indirect" in low or "virtual" in low:
                            continue
                        adapter_id = parse_specific_adapter_id(match_id)
                        if not adapter_id or adapter_id in seen:
                            continue
                        seen.add(adapter_id)
                        vendor = _classify_vendor(name, pnp_id=match_id)
                        role = _role_guess(name, vendor, 0)
                        adapters.append(
                            GpuAdapter(
                                name=name,
                                adapter_id=adapter_id,
                                vendor=vendor,
                                role=role,
                                vram_mb=0,
                                driver_version=_rv("DriverVersion").strip(),
                                pnp_device_id=match_id,
                                color_hex=_vendor_color(role, vendor),
                            )
                        )
                except OSError:
                    break
    except OSError:
        pass
    return adapters


def get_demo_adapters() -> List[GpuAdapter]:
    return [
        GpuAdapter(
            name="Intel Arc B580",
            adapter_id="8086&E20B&12008086",
            vendor="Intel",
            role="discrete",
            vram_mb=12288,
            color_hex="#6FB8C9",
        ),
        GpuAdapter(
            name="AMD Radeon Graphics",
            adapter_id="1002&164E&7E261462",
            vendor="AMD",
            role="integrated",
            vram_mb=512,
            color_hex="#6EC09E",
        ),
    ]


class GpuPreferenceManager:
    def __init__(self, demo_mode: bool = False) -> None:
        self.demo_mode = demo_mode or (not IS_WINDOWS)
        self.adapters: List[GpuAdapter] = []
        self._demo_store: Dict[str, str] = {}
        self.refresh_adapters()

    def refresh_adapters(self) -> List[GpuAdapter]:
        if self.demo_mode:
            self.adapters = get_demo_adapters()
            return self.adapters

        adapters: List[GpuAdapter] = []
        try:
            adapters = _enumerate_dxgi_adapters()
        except Exception:
            adapters = []
        if not adapters:
            adapters = _enumerate_wmi_adapters()
        if not adapters:
            adapters = _enumerate_display_class_adapters()

        adapters.sort(key=lambda g: (0 if g.role == "discrete" else 1, -g.vram_mb, g.name))
        self.adapters = adapters
        if IS_WINDOWS and adapters:
            try:
                BACKUP_DIR.mkdir(parents=True, exist_ok=True)
                lines = [f"{a.name} | id={a.adapter_id} | full={is_full_adapter_id(a.adapter_id)} | role={a.role}" for a in adapters]
                (BACKUP_DIR / "adapters_debug.txt").write_text("\n".join(lines), encoding="utf-8")
            except OSError:
                pass
        return self.adapters

    def read_all_preferences(self) -> Dict[str, str]:
        if self.demo_mode:
            return dict(self._demo_store)

        import winreg

        prefs: Dict[str, str] = {}
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, USER_GPU_PREFS_KEY, 0, winreg.KEY_READ) as key:
                idx = 0
                while True:
                    try:
                        name, val, _ = winreg.EnumValue(key, idx)
                        if isinstance(val, str) and name:
                            prefs[name] = val
                        idx += 1
                    except OSError:
                        break
        except FileNotFoundError:
            pass
        return prefs

    def backup_registry(self) -> Optional[Path]:
        if self.demo_mode:
            return None
        BACKUP_DIR.mkdir(parents=True, exist_ok=True)
        ts = datetime.now().strftime("%Y%m%d_%H%M%S")
        out_path = BACKUP_DIR / f"UserGpuPreferences_{ts}.reg"
        try:
            creation_flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
            subprocess.run(
                ["reg", "export", rf"HKCU\{USER_GPU_PREFS_KEY}", str(out_path), "/y"],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="ignore",
                timeout=8,
                creationflags=creation_flags,
            )
            if out_path.exists() and out_path.stat().st_size > 0:
                return out_path
        except Exception:
            pass
        return None

    def delete_preference(self, exe_path: str, create_backup: bool = False) -> None:
        if create_backup:
            self.backup_registry()
        if self.demo_mode:
            self._demo_store.pop(exe_path, None)
            return
        import winreg

        try:
            with winreg.CreateKeyEx(
                winreg.HKEY_CURRENT_USER, USER_GPU_PREFS_KEY, 0, winreg.KEY_SET_VALUE
            ) as key:
                try:
                    winreg.DeleteValue(key, exe_path)
                except FileNotFoundError:
                    pass
        except OSError as exc:
            raise RuntimeError(f"无法删除注册表项：{exc}") from exc

    def set_preference(
        self,
        entry: AppEntry,
        mode: GpuPrefMode,
        specific_adapter_id: str = "",
        create_backup: bool = False,
    ) -> str:
        if create_backup:
            self.backup_registry()

        entry.gpu_mode = mode
        entry.specific_adapter_id = specific_adapter_id if mode == GpuPrefMode.SPECIFIC else ""

        if mode == GpuPrefMode.DEFAULT and not entry.extra_flags:
            self.delete_preference(entry.exe_path, create_backup=False)
            entry.raw_pref_string = ""
            return ""

        new_val = build_pref_string(mode, entry.specific_adapter_id, entry.extra_flags)
        if self.demo_mode:
            self._demo_store[entry.exe_path] = new_val
        else:
            import winreg

            try:
                with winreg.CreateKeyEx(
                    winreg.HKEY_CURRENT_USER, USER_GPU_PREFS_KEY, 0, winreg.KEY_SET_VALUE
                ) as key:
                    winreg.SetValueEx(key, entry.exe_path, 0, winreg.REG_SZ, new_val)
            except OSError as exc:
                raise RuntimeError(f"无法写入注册表：{exc}") from exc

        entry.raw_pref_string = new_val
        return new_val


    def apply_self_render_gpu(self, target_adapter_id: str) -> None:
        if self.demo_mode or not IS_WINDOWS:
            return
        exe = sys.executable
        if not exe:
            return
        tid = (target_adapter_id or "auto").strip().upper()
        if tid == "AUTO" or not is_full_adapter_id(tid):
            self.delete_preference(exe, create_backup=False)
            return
        available = {a.adapter_id.upper() for a in self.adapters if is_full_adapter_id(a.adapter_id)}
        if tid not in available:
            self.delete_preference(exe, create_backup=False)
            return
        dummy = AppEntry(name="GpuRoute", exe_path=exe)
        self.set_preference(dummy, GpuPrefMode.SPECIFIC, tid, create_backup=False)

    @staticmethod
    def open_windows_graphics_settings() -> None:
        if IS_WINDOWS:
            os.startfile("ms-settings:display-advancedgraphics")

    @staticmethod
    def open_file_location(exe_path: str) -> None:
        if IS_WINDOWS and exe_path and Path(exe_path).exists():
            subprocess.Popen(["explorer", "/select,", os.path.normpath(exe_path)])

    @staticmethod
    def launch_app(exe_path: str) -> None:
        if IS_WINDOWS and exe_path and Path(exe_path).exists():
            subprocess.Popen([exe_path], cwd=str(Path(exe_path).parent))
