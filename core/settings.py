from __future__ import annotations

import json
import locale
import os
import sys
import tempfile
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any, Dict

IS_WINDOWS = sys.platform == "win32"

DEFAULT_UI_FONT = "Segoe UI Variable Text"
DEFAULT_MONO_FONT = "Cascadia Mono"


def get_config_path() -> Path:
    override = os.environ.get("GPUROUTE_CONFIG_DIR")
    if override:
        return Path(override) / "settings.json"
    if IS_WINDOWS:
        base = os.environ.get("APPDATA") or str(Path.home() / "AppData" / "Roaming")
        return Path(base) / "GpuRoute" / "settings.json"
    return Path.home() / ".config" / "gpuroute" / "settings.json"


@dataclass
class AppSettings:
    language: str = "system"           # "system" | "zh_CN" | "en_US"
    theme: str = "system"              # "system" | "light" | "dark"
    nav_position: str = "side"         # "side" | "top"
    ui_scale: int = 100                # 80..150 (%)
    font_size: int = 13                # 11..20 (px)
    ui_font: str = DEFAULT_UI_FONT
    mono_font: str = DEFAULT_MONO_FONT
    window_animation: str = "system"   # "system" | "on" | "off"
    ui_animation: str = "system"       # "system" | "on" | "off"
    sparkline_fps: int = 0             # 0 (off / step per sample), 15, 30, 60
    hardware_accel: bool = True
    render_gpu: str = "auto"           # "auto" | adapter_id (e.g. "8086&E20B&12008086")

    def normalized(self) -> "AppSettings":
        def number(value, default: int, low: int, high: int) -> int:
            try:
                return max(low, min(high, int(value))) if not isinstance(value, bool) else default
            except (ValueError, TypeError, OverflowError):
                return default

        self.ui_scale = number(self.ui_scale, 100, 80, 150)
        self.font_size = number(self.font_size, 13, 11, 20)
        if self.language not in ("system", "zh_CN", "en_US"):
            self.language = "system"
        if self.theme not in ("system", "light", "dark"):
            self.theme = "system"
        if self.nav_position not in ("side", "top"):
            self.nav_position = "side"
        if self.window_animation not in ("system", "on", "off"):
            self.window_animation = "system"
        if self.ui_animation not in ("system", "on", "off"):
            self.ui_animation = "system"
        if self.sparkline_fps not in (0, 15, 30, 60):
            self.sparkline_fps = 0
        if not isinstance(self.hardware_accel, bool):
            self.hardware_accel = True
        if not isinstance(self.ui_font, str) or not self.ui_font.strip():
            self.ui_font = DEFAULT_UI_FONT
        if not isinstance(self.mono_font, str) or not self.mono_font.strip():
            self.mono_font = DEFAULT_MONO_FONT
        if not isinstance(self.render_gpu, str) or not self.render_gpu.strip():
            self.render_gpu = "auto"
        return self


def load_settings() -> AppSettings:
    path = get_config_path()
    if not path.is_file():
        return AppSettings()
    try:
        raw: Dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
        valid = {k: v for k, v in raw.items() if k in AppSettings.__dataclass_fields__}
        return AppSettings(**valid).normalized()
    except Exception:
        return AppSettings()


def save_settings(settings: AppSettings) -> None:
    settings.normalized()
    path = get_config_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent,
                                         suffix=".tmp", delete=False) as stream:
            temporary = Path(stream.name)
            json.dump(asdict(settings), stream, ensure_ascii=False, indent=2)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def detect_windows_dark_mode() -> bool:
    if not IS_WINDOWS:
        return True
    try:
        import winreg

        key_path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize"
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key_path, 0, winreg.KEY_READ) as key:
            val, _ = winreg.QueryValueEx(key, "AppsUseLightTheme")
            return int(val) == 0
    except OSError:
        return True


def detect_windows_animations_enabled() -> bool:
    if not IS_WINDOWS:
        return True
    try:
        import ctypes

        enabled = ctypes.c_bool(True)
        SPI_GETCLIENTAREAANIMATION = 0x1042
        ok = ctypes.windll.user32.SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION, 0, ctypes.byref(enabled), 0
        )
        return bool(enabled.value) if ok else True
    except Exception:
        return True


def resolve_language(pref: str) -> str:
    if pref in ("zh_CN", "en_US"):
        return pref
    try:
        loc = (locale.getlocale()[0] or "").lower()
    except Exception:
        loc = ""
    if loc.startswith("zh") or "chinese" in loc:
        return "zh_CN"
    return "en_US" if loc.startswith("en") else "zh_CN"


def resolve_theme(pref: str) -> str:
    if pref in ("light", "dark"):
        return pref
    return "dark" if detect_windows_dark_mode() else "light"


def resolve_animation(pref: str) -> bool:
    if pref == "on":
        return True
    if pref == "off":
        return False
    return detect_windows_animations_enabled()
