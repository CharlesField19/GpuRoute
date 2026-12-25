from __future__ import annotations

import json
import logging
import ntpath
import os
import re
import subprocess
import stat
import sys
from pathlib import Path
from typing import Callable, Dict, Iterable, List, Optional, Set, Tuple

from .gpu_manager import GpuPreferenceManager, parse_pref_string
from .models import AppEntry, GpuPrefMode

IS_WINDOWS = sys.platform == "win32"
logger = logging.getLogger(__name__)


class ScanCancelled(Exception):
    """Cooperative cancellation, never a recoverable source error."""


def _check_cancel(cancel_cb: Optional[Callable[[], bool]]) -> None:
    if cancel_cb and cancel_cb():
        raise ScanCancelled()


def _warn(warning_cb: Optional[Callable[[str], None]], message: str) -> None:
    logger.warning(message)
    if warning_cb:
        warning_cb(message)


def _preference_source(exe_path: str) -> str:
    try:
        info = os.stat(exe_path)
        return "显卡设置" if stat.S_ISREG(info.st_mode) else "已失效"
    except FileNotFoundError:
        # An offline volume/share is not evidence of an uninstalled application.
        anchor = ntpath.splitdrive(exe_path)[0]
        if not anchor or not os.path.isdir(anchor + "\\"):
            return "不可访问"
        return "已失效"
    except OSError:
        return "不可访问"

UNINSTALL_KEYS = [
    ("HKLM", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ("HKLM", r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    ("HKCU", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ("HKCU", r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
]

APP_PATHS_KEYS = [
    ("HKLM", r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths"),
    ("HKCU", r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths"),
]

_KB_KEY_RE = re.compile(r"^KB\d{6,}$", re.IGNORECASE)
_EXCLUDED_RELEASE_TYPES = {"security update", "update rollup", "hotfix"}

_RUNTIME_NAME_RE = re.compile(
    r"(microsoft visual c\+\+|\.net\s+(runtime|sdk|desktop|core|framework|targeting)|"
    r"asp\.net|windows sdk|webview2 runtime|directx|vulkan runtime|"
    r"opengl|redistributable|update for windows|hotfix|service pack|"
    r"physx system software|microsoft edge webview2|windows desktop runtime|asp\.net core|windows app runtime|microsoft gameinput)",
    re.IGNORECASE,
)

_SHORTCUT_SKIP_RE = re.compile(
    r"(uninstall|卸载|unins|readme|说明|帮助|help|manual|文档|faq|website|官网|"
    r"homepage|license|许可|release notes|更新日志|检查更新|check for updates|"
    r"repair|修复|reset|重置|troubleshoot|诊断)",
    re.IGNORECASE,
)

_JUNK_EXE_RE = re.compile(
    r"(unins\d*|uninstall|uninst|setup|install|installer|vcredist|vc_redist|"
    r"dxsetup|crashhandler|crashpad|crashreporter|env_detect|glcheck|"
    r"finderlive|obs-ffmpeg|subprocess|elevate|notification_helper|updater)",
    re.IGNORECASE,
)

_SKIP_DIR_NAMES = {
    "windows", "system32", "syswow64", "$recycle.bin", "node_modules", ".git",
    "cache", "temp", "tmp", "logs", "log", "plugins", "plugin", "extensions",
    "helpers", "helper", "cef", "webview", "webview2", "runtime", "runtimes",
    "redist", "vc_redist", "dx", "directx", "locales", "swiftshader",
    "crashreports", "crashpad", "diagnostics", "update", "updates", "installer",
}


def _exe_stem(exe_path: str) -> str:
    base = exe_path.replace("\\", "/").rsplit("/", 1)[-1]
    return base.rsplit(".", 1)[0].lower() if "." in base else base.lower()


def _slug(text: str) -> str:
    return re.sub(r"[^a-z0-9\u4e00-\u9fff]+", "", (text or "").lower())


def is_junk_exe(exe_path: str) -> bool:
    stem = _exe_stem(exe_path)
    return bool(_JUNK_EXE_RE.search(stem))


def is_runtime_package(display_name: str) -> bool:
    return bool(_RUNTIME_NAME_RE.search(display_name or ""))


def _clean_icon_path(raw: str) -> str:
    if not raw:
        return ""
    s = raw.strip()
    if s.startswith('"'):
        parts = s.split('"')
        s = parts[1] if len(parts) > 1 else s.strip('"')
    else:
        s = s.split(",", 1)[0].strip()
    s = os.path.expandvars(s)
    if s.lower().endswith(".exe") and Path(s).is_file():
        return os.path.normpath(s)
    return ""


def _read_start_menu_shortcuts() -> Tuple[Dict[str, str], List[Tuple[str, str]]]:
    """Read Start Menu .lnk targets via PowerShell WScript.Shell (whitelist of user-facing apps)."""
    if not IS_WINDOWS:
        return {}, []

    ps_script = (
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; "
        "$sh = New-Object -ComObject WScript.Shell; "
        "$dirs = @("
        "  (Join-Path $env:ProgramData 'Microsoft\\Windows\\Start Menu\\Programs'),"
        "  (Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs')"
        "); "
        "$out = @(); "
        "foreach ($d in $dirs) { "
        "  if (Test-Path $d) { "
        "    Get-ChildItem -Path $d -Filter '*.lnk' -Recurse -ErrorAction SilentlyContinue | ForEach-Object { "
        "      try { "
        "        $s = $sh.CreateShortcut($_.FullName); "
        "        $t = $s.TargetPath; "
        "        if ($t -and $t.ToLower().EndsWith('.exe') -and (Test-Path $t)) { "
        "          $out += [PSCustomObject]@{ Name = $_.BaseName; Target = $t } "
        "        } "
        "      } catch {} "
        "    } "
        "  } "
        "}; "
        "$out | ConvertTo-Json -Compress"
    )
    by_slug: Dict[str, str] = {}
    entries: List[Tuple[str, str]] = []
    try:
        creation_flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        proc = subprocess.run(
            ["powershell", "-NoProfile", "-Command", ps_script],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="ignore",
            timeout=12,
            creationflags=creation_flags,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            raw = json.loads(proc.stdout.strip())
            items = raw if isinstance(raw, list) else [raw]
            for item in items:
                name = (item.get("Name") or "").strip()
                target = os.path.normpath((item.get("Target") or "").strip())
                if not name or not target:
                    continue
                if _SHORTCUT_SKIP_RE.search(name) or is_junk_exe(target):
                    continue
                key = _slug(name)
                if key and key not in by_slug:
                    by_slug[key] = target
                entries.append((name, target))
    except Exception as exc:
        raise RuntimeError(f"Start Menu: {exc}") from exc
    if proc.returncode != 0:
        raise RuntimeError(f"Start Menu PowerShell exited with {proc.returncode}")
    return by_slug, entries


def _read_app_paths() -> Dict[str, str]:
    """Read HKLM/HKCU App Paths registry entries."""
    if not IS_WINDOWS:
        return {}
    import winreg

    mapping: Dict[str, str] = {}
    for hive_name, subkey in APP_PATHS_KEYS:
        hive = winreg.HKEY_LOCAL_MACHINE if hive_name == "HKLM" else winreg.HKEY_CURRENT_USER
        try:
            root = winreg.OpenKey(hive, subkey, 0, winreg.KEY_READ)
        except OSError:
            continue
        with root:
            count = winreg.QueryInfoKey(root)[0]
            for i in range(count):
                try:
                    exe_key_name = winreg.EnumKey(root, i)
                    with winreg.OpenKey(root, exe_key_name) as k:
                        val, _ = winreg.QueryValueEx(k, "")
                        cleaned = _clean_icon_path(str(val))
                        if cleaned and not is_junk_exe(cleaned):
                            mapping[_slug(exe_key_name.rsplit(".", 1)[0])] = cleaned
                except OSError:
                    continue
    return mapping


def _match_shortcut_target(
    display_name: str,
    install_loc: str,
    shortcuts_by_slug: Dict[str, str],
    shortcut_entries: List[Tuple[str, str]],
) -> str:
    s = _slug(display_name)
    if s and s in shortcuts_by_slug:
        return shortcuts_by_slug[s]

    if install_loc:
        norm_loc = ntpath.normcase(ntpath.normpath(os.path.expandvars(install_loc).strip('"')))
        for sc_name, target in shortcut_entries:
            norm_target = ntpath.normcase(ntpath.normpath(target))
            try:
                if ntpath.commonpath([norm_loc, norm_target]) == norm_loc:
                    return target
            except ValueError:
                continue

    if s and len(s) >= 4:
        for sc_name, target in shortcut_entries:
            sc_s = _slug(sc_name)
            if sc_s and (s in sc_s or sc_s in s):
                return target
    return ""


def _scan_registry_apps(
    shortcuts_by_slug: Dict[str, str],
    shortcut_entries: List[Tuple[str, str]],
    app_paths: Dict[str, str],
    progress_cb: Optional[Callable[[str, int], None]] = None,
    cancel_cb: Optional[Callable[[], bool]] = None,
) -> List[AppEntry]:
    if not IS_WINDOWS:
        return []
    import winreg

    apps: List[AppEntry] = []
    seen_paths: Set[str] = set()

    for idx, (hive_name, subkey) in enumerate(UNINSTALL_KEYS):
        hive = winreg.HKEY_LOCAL_MACHINE if hive_name == "HKLM" else winreg.HKEY_CURRENT_USER
        try:
            root = winreg.OpenKey(hive, subkey, 0, winreg.KEY_READ)
        except OSError:
            continue

        with root:
            count = winreg.QueryInfoKey(root)[0]
            for i in range(count):
                _check_cancel(cancel_cb)
                if progress_cb and i % 25 == 0:
                    pct = 25 + int(((idx * count + i) / max(count * len(UNINSTALL_KEYS), 1)) * 45)
                    progress_cb(f"正在读取已安装软件清单 ({hive_name})…", pct)
                try:
                    name_key = winreg.EnumKey(root, i)
                    # Rule: exclude KBxxxxxx Windows updates
                    if _KB_KEY_RE.match(name_key):
                        continue
                    with winreg.OpenKey(root, name_key) as app_key:
                        def _val(field: str, default: str = "") -> str:
                            try:
                                v, _ = winreg.QueryValueEx(app_key, field)
                                return str(v) if v is not None else default
                            except OSError:
                                return default

                        # Rule 1: Non-empty DisplayName AND UninstallString
                        display_name = _val("DisplayName").strip()
                        uninstall_str = _val("UninstallString").strip()
                        if not display_name or not uninstall_str:
                            continue

                        # Rule 2: SystemComponent != 1
                        if _val("SystemComponent") == "1":
                            continue

                        # Rule 3: No ParentKeyName (patches/subcomponents)
                        if _val("ParentKeyName").strip():
                            continue

                        # Rule 4: ReleaseType not Update/Hotfix
                        if _val("ReleaseType").strip().lower() in _EXCLUDED_RELEASE_TYPES:
                            continue

                        # Rule 5: Skip pure runtimes / redistributables / SDKs
                        if is_runtime_package(display_name):
                            continue

                        publisher = _val("Publisher").strip()
                        version = _val("DisplayVersion").strip()
                        install_loc = _val("InstallLocation").strip()
                        display_icon = _val("DisplayIcon").strip()
                        raw_size = _val("EstimatedSize", "0")
                        try:
                            size_mb = round(int(raw_size) / 1024.0, 1)
                        except ValueError:
                            size_mb = 0.0

                        # Whitelist priority: Start Menu .lnk -> DisplayIcon -> App Paths
                        exe_path = _match_shortcut_target(
                            display_name, install_loc, shortcuts_by_slug, shortcut_entries
                        )
                        if not exe_path:
                            icon_exe = _clean_icon_path(display_icon)
                            if icon_exe and not is_junk_exe(icon_exe):
                                exe_path = icon_exe
                        if not exe_path:
                            exe_path = app_paths.get(_slug(display_name), "")

                        if not exe_path or not Path(exe_path).is_file() or is_junk_exe(exe_path):
                            continue

                        norm = os.path.normpath(exe_path).lower()
                        if norm in seen_paths:
                            continue
                        seen_paths.add(norm)

                        apps.append(
                            AppEntry(
                                name=display_name,
                                exe_path=os.path.normpath(exe_path),
                                publisher=publisher,
                                version=version,
                                category="应用",
                                source="注册表",
                                size_mb=size_mb,
                                icon_source=exe_path,
                            )
                        )
                except OSError:
                    continue
    return apps


def _scan_steam_games(
    existing_paths: Set[str],
    cancel_cb: Optional[Callable[[], bool]] = None,
    warning_cb: Optional[Callable[[str], None]] = None,
) -> List[AppEntry]:
    if not IS_WINDOWS:
        return []
    import winreg

    steam_path = ""
    for sub in (r"SOFTWARE\WOW6432Node\Valve\Steam", r"SOFTWARE\Valve\Steam"):
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, sub) as k:
                steam_path, _ = winreg.QueryValueEx(k, "InstallPath")
                if steam_path:
                    break
        except OSError:
            continue
    if not steam_path:
        return []

    libraries: List[Path] = [Path(steam_path)]
    vdf = Path(steam_path) / "steamapps" / "libraryfolders.vdf"
    if vdf.is_file():
        try:
            text = vdf.read_text(encoding="utf-8", errors="ignore")
        except OSError as exc:
            text = ""
            _warn(warning_cb, f"Steam libraries: {exc}")
        for match in re.findall(r'"path"\s+"([^"]+)"', text):
            p = Path(match.replace("\\\\", "\\"))
            if p.is_dir() and p not in libraries:
                libraries.append(p)

    results: List[AppEntry] = []
    for lib in libraries:
        _check_cancel(cancel_cb)
        steamapps = lib / "steamapps"
        if not steamapps.is_dir():
            continue
        for acf in steamapps.glob("appmanifest_*.acf"):
            _check_cancel(cancel_cb)
            try:
                content = acf.read_text(encoding="utf-8", errors="ignore")
            except OSError as exc:
                _warn(warning_cb, f"Steam manifest {acf.name}: {exc}")
                continue
            name_m = re.search(r'"name"\s+"([^"]+)"', content)
            dir_m = re.search(r'"installdir"\s+"([^"]+)"', content)
            size_m = re.search(r'"SizeOnDisk"\s+"(\d+)"', content)
            if not name_m or not dir_m:
                continue
            name = name_m.group(1)
            if any(k in name.lower() for k in ("steamworks", "proton", "redistributable")):
                continue
            install_dir = steamapps / "common" / dir_m.group(1)
            if not install_dir.is_dir():
                continue
            # Pick only top/shipping binary inside the game dir
            exe_path = _pick_steam_game_exe(install_dir, name, cancel_cb)
            if not exe_path:
                continue
            norm = os.path.normpath(exe_path).lower()
            if norm in existing_paths:
                continue
            existing_paths.add(norm)
            size_mb = round(int(size_m.group(1)) / (1024 * 1024), 1) if size_m else 0.0
            results.append(
                AppEntry(
                    name=name,
                    exe_path=exe_path,
                    publisher="Steam",
                    category="应用",
                    source="Steam",
                    size_mb=size_mb,
                    icon_source=exe_path,
                )
            )
    return results


def _pick_steam_game_exe(game_dir: Path, game_name: str, cancel_cb=None) -> str:
    slug = _slug(game_name)
    candidates: List[Tuple[int, str]] = []
    try:
        for depth_glob in ("*.exe", "*/*.exe", "*/*/*.exe", "*/*/*/*.exe"):
            for p in game_dir.glob(depth_glob):
                _check_cancel(cancel_cb)
                if not p.is_file() or is_junk_exe(str(p)):
                    continue
                if any(part.lower() in _SKIP_DIR_NAMES for part in p.relative_to(game_dir).parts[:-1]):
                    continue
                score = 0
                st = _slug(p.stem)
                if "shipping" in st:
                    score += 60
                if slug and (slug in st or st in slug):
                    score += 70
                try:
                    score += min(int(p.stat().st_size // (1024 * 1024)), 40)
                except OSError:
                    pass
                candidates.append((score, os.path.normpath(str(p))))
            if len(candidates) >= 8:
                break
    except OSError:
        return ""
    if not candidates:
        return ""
    candidates.sort(key=lambda item: item[0], reverse=True)
    return candidates[0][1]


def _scan_user_folders(
    folders: Iterable[str],
    existing_paths: Set[str],
    existing_stems: Set[str],  # Kept for callers; filenames are not identities.
    max_depth: int = 2,
    cancel_cb: Optional[Callable[[], bool]] = None,
    warning_cb: Optional[Callable[[str], None]] = None,
) -> List[AppEntry]:
    """Only runs when the user explicitly adds a portable app directory."""
    by_path: Dict[str, AppEntry] = {}
    for folder in folders:
        root = Path(os.path.expandvars(folder))
        if not root.is_dir():
            continue
        root_depth = len(root.parts)
        for dirpath, dirnames, filenames in os.walk(
            root, onerror=lambda exc: _warn(warning_cb, f"Folder scan: {exc}")
        ):
            _check_cancel(cancel_cb)
            cur = Path(dirpath)
            depth = len(cur.parts) - root_depth
            if depth >= max_depth:
                dirnames[:] = []
            dirnames[:] = [
                d for d in dirnames
                if d.lower() not in _SKIP_DIR_NAMES and not d.lower().startswith("crash")
            ]
            for fn in filenames:
                _check_cancel(cancel_cb)
                if not fn.lower().endswith(".exe"):
                    continue
                p = cur / fn
                if is_junk_exe(str(p)):
                    continue
                norm = os.path.normpath(str(p)).lower()
                if norm in existing_paths:
                    continue
                try:
                    size_mb = round(p.stat().st_size / (1024 * 1024), 1)
                except OSError:
                    size_mb = 0.0
                entry = AppEntry(
                    name=p.stem,
                    exe_path=os.path.normpath(str(p)),
                    publisher=p.parent.name,
                    category="应用",
                    source="目录",
                    size_mb=size_mb,
                    icon_source=str(p),
                )
                by_path[entry.normalized_path] = entry
    return list(by_path.values())


def _get_running_exe_paths() -> Set[str]:
    running: Set[str] = set()
    try:
        import psutil

        for proc in psutil.process_iter(["exe"]):
            exe = proc.info.get("exe")
            if exe:
                running.add(os.path.normpath(exe).lower())
    except Exception:
        pass
    return running


def deduplicate_apps(apps: List[AppEntry]) -> Tuple[List[AppEntry], int]:
    priority = {"已失效": 3, "商店应用": 3, "显卡设置": 3, "注册表": 2, "Steam": 2, "快捷方式": 1, "目录": 0}
    best_by_path: Dict[str, AppEntry] = {}
    removed = 0
    for app in apps:
        key = app.normalized_path
        prev = best_by_path.get(key)
        if prev is None:
            best_by_path[key] = app
            continue
        removed += 1
        prev_score = (1 if prev.is_assigned else 0, priority.get(prev.source, 1), prev.size_mb)
        cur_score = (1 if app.is_assigned else 0, priority.get(app.source, 1), app.size_mb)
        if cur_score > prev_score:
            best_by_path[key] = app

    final_apps = list(best_by_path.values())
    final_apps.sort(key=lambda a: (0 if a.is_assigned else 1, a.name.lower()))
    return final_apps, removed


def get_demo_apps() -> List[AppEntry]:
    b580 = "8086&E20B&12008086"
    igpu = "1002&164E&7E261462"
    return [
        AppEntry("Cyberpunk 2077", r"D:\SteamLibrary\steamapps\common\Cyberpunk 2077\bin\x64\Cyberpunk2077.exe", "CD PROJEKT RED", "2.21", "应用", "Steam", 68420.0, GpuPrefMode.SPECIFIC, b580, f"AutoHDREnable=1;SpecificAdapter={b580};GpuPreference=1073741824;", {"AutoHDREnable": "1"}),
        AppEntry("Black Myth: Wukong", r"D:\SteamLibrary\steamapps\common\BlackMythWukong\b1\Binaries\Win64\b1-Win64-Shipping.exe", "Game Science", "1.0.12", "应用", "Steam", 131580.0, GpuPrefMode.SPECIFIC, b580, f"AutoHDREnable=1;SpecificAdapter={b580};GpuPreference=1073741824;", {"AutoHDREnable": "1"}),
        AppEntry("Delta Force", r"D:\Games\DeltaForce\DeltaForce\Binaries\Win64\DeltaForceClient-Win64-Shipping.exe", "Team Jade", "1.12", "应用", "Registry", 78940.0, GpuPrefMode.HIGH_PERF, "", "GpuPreference=2;", is_running=True),
        AppEntry("Counter-Strike 2", r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe", "Valve", "1.40.5", "应用", "Steam", 41250.0, GpuPrefMode.HIGH_PERF, "", "GpuPreference=2;"),
        AppEntry("Lossless Scaling", r"C:\Program Files (x86)\Steam\steamapps\common\Lossless Scaling\LosslessScaling.exe", "THS", "3.1.0", "应用", "Steam", 148.5, GpuPrefMode.SPECIFIC, igpu, f"SpecificAdapter={igpu};GpuPreference=1073741824;", is_running=True),
        AppEntry("OBS Studio", r"C:\Program Files\obs-studio\bin\64bit\obs64.exe", "OBS Project", "31.0.1", "应用", "Registry", 612.4, GpuPrefMode.POWER_SAVING, "", "GpuPreference=1;", is_running=True),
        AppEntry("Blender 4.3", r"C:\Program Files\Blender Foundation\Blender 4.3\blender.exe", "Blender Foundation", "4.3.2", "应用", "Registry", 1185.0, GpuPrefMode.SPECIFIC, b580, f"SpecificAdapter={b580};GpuPreference=1073741824;"),
        AppEntry("DaVinci Resolve", r"C:\Program Files\Blackmagic Design\DaVinci Resolve\Resolve.exe", "Blackmagic Design", "19.1", "应用", "Registry", 4820.0, GpuPrefMode.HIGH_PERF, "", "GpuPreference=2;"),
        AppEntry("Google Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe", "Google LLC", "131.0", "应用", "Registry", 528.0, GpuPrefMode.POWER_SAVING, "", "GpuPreference=1;", is_running=True),
        AppEntry("Visual Studio Code", r"C:\Users\User\AppData\Local\Programs\Microsoft VS Code\Code.exe", "Microsoft", "1.96.2", "应用", "Registry", 412.8, GpuPrefMode.DEFAULT, "", "", is_running=True),
        AppEntry("Discord", r"C:\Users\User\AppData\Local\Discord\Update.exe", "Discord Inc.", "1.0.9175", "应用", "Registry", 285.4, GpuPrefMode.POWER_SAVING, "", "GpuPreference=1;", is_running=True),
        AppEntry("QQ", r"C:\Program Files\Tencent\QQNT\QQ.exe", "Tencent", "9.9.16", "应用", "Registry", 690.0, GpuPrefMode.DEFAULT, "", "", is_running=True),
        AppEntry("WeChat", r"C:\Program Files\Tencent\WeChat\WeChat.exe", "Tencent", "3.9.12", "应用", "Registry", 720.0, GpuPrefMode.DEFAULT, "", "", is_running=True),
    ]


def scan_all_apps(
    gpu_mgr: GpuPreferenceManager,
    extra_folders: Optional[List[str]] = None,
    include_deep_folders: bool = False,
    progress_cb: Optional[Callable[[str, int], None]] = None,
    cancel_cb: Optional[Callable[[], bool]] = None,
    warning_cb: Optional[Callable[[str], None]] = None,
) -> List[AppEntry]:
    """Whitelist scanner: Start Menu .lnk + strict Uninstall Registry + App Paths + Steam + UserGpuPreferences."""
    _check_cancel(cancel_cb)

    def source(label, read, fallback):
        _check_cancel(cancel_cb)
        try:
            return read()
        except ScanCancelled:
            raise
        except Exception as exc:
            _warn(warning_cb, f"{label}: {exc}")
            return fallback

    if gpu_mgr.demo_mode:
        if progress_cb:
            progress_cb("演示模式：已加载白名单应用清单", 100)
        demo_apps = get_demo_apps()
        for app in demo_apps:
            if app.raw_pref_string:
                gpu_mgr._demo_store[app.exe_path] = app.raw_pref_string
        return demo_apps

    if progress_cb:
        progress_cb("扫描开始菜单", 10)
    shortcuts_by_slug, shortcut_entries = source("Start Menu", _read_start_menu_shortcuts, ({}, []))
    app_paths = source("App Paths", _read_app_paths, {})

    if progress_cb:
        progress_cb("扫描注册表", 30)
    apps = source("Registry", lambda: _scan_registry_apps(
        shortcuts_by_slug, shortcut_entries, app_paths, progress_cb, cancel_cb), [])
    seen_paths = {a.normalized_path for a in apps}
    seen_stems = {_exe_stem(a.exe_path) for a in apps}

    # Include clean user-facing Start Menu shortcuts not yet represented in Registry
    for sc_name, target in shortcut_entries:
        _check_cancel(cancel_cb)
        norm = os.path.normpath(target).lower()
        stem = _exe_stem(target)
        if norm in seen_paths:
            continue
        if is_runtime_package(sc_name) or is_junk_exe(target):
            continue
        seen_paths.add(norm)
        seen_stems.add(stem)
        apps.append(
            AppEntry(
                name=sc_name,
                exe_path=target,
                publisher="",
                category="应用",
                source="快捷方式",
                icon_source=target,
            )
        )

    if progress_cb:
        progress_cb("扫描 Steam", 68)
    steam_apps = source("Steam", lambda: _scan_steam_games(seen_paths, cancel_cb, warning_cb), [])
    apps.extend(steam_apps)
    seen_stems.update(_exe_stem(a.exe_path) for a in steam_apps)

    # Only scan custom folders if the user explicitly added them
    if extra_folders:
        if progress_cb:
            progress_cb("扫描指定目录", 82)
        apps.extend(source("Folders", lambda: _scan_user_folders(
            extra_folders, seen_paths, seen_stems, max_depth=2,
            cancel_cb=cancel_cb, warning_cb=warning_cb), []))

    if progress_cb:
        progress_cb("同步显卡设置", 92)
    _check_cancel(cancel_cb)
    # Preferences are authoritative: do not present false unassigned state on read failure.
    prefs = gpu_mgr.read_all_preferences()
    by_norm = {a.normalized_path: a for a in apps}

    for exe_path, raw_val in prefs.items():
        _check_cancel(cancel_cb)
        norm = os.path.normpath(exe_path).lower()
        mode, specific_id, extra = parse_pref_string(raw_val)
        if norm in by_norm:
            target = by_norm[norm]
            target.gpu_mode = mode
            target.specific_adapter_id = specific_id
            target.raw_pref_string = raw_val
            target.extra_flags = extra
        else:
            is_uwp = ("!" in exe_path and "\\" not in exe_path and "/" not in exe_path)
            if is_uwp:
                display_name = exe_path.split("_", 1)[0].split("!", 1)[0]
                src_label = "商店应用"
                icon_src = ""
            else:
                p = Path(exe_path)
                display_name = p.stem or exe_path
                src_label = _preference_source(exe_path)
                icon_src = exe_path if src_label == "显卡设置" else ""
            apps.append(
                AppEntry(
                    name=display_name,
                    exe_path=exe_path if is_uwp else os.path.normpath(exe_path),
                    publisher="",
                    category="应用",
                    source=src_label,
                    gpu_mode=mode,
                    specific_adapter_id=specific_id,
                    raw_pref_string=raw_val,
                    extra_flags=extra,
                    icon_source=icon_src,
                )
            )

    apps, _removed = deduplicate_apps(apps)
    _check_cancel(cancel_cb)
    running = _get_running_exe_paths()
    for a in apps:
        a.is_running = a.normalized_path in running

    if progress_cb:
        progress_cb(f"共 {len(apps)} 项", 100)
    return apps
