from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
import ntpath
from typing import Dict, List


class GpuPrefMode(str, Enum):
    DEFAULT = "default"          # GpuPreference=0;
    POWER_SAVING = "power"       # GpuPreference=1;
    HIGH_PERF = "high"           # GpuPreference=2;
    SPECIFIC = "specific"        # SpecificAdapter=<ID>;GpuPreference=1073741824;


@dataclass
class GpuAdapter:
    name: str
    adapter_id: str              # e.g. "1002&164E&00000000" (VEN&DEV&SUBSYS)
    vendor: str                  # "Intel", "AMD", "NVIDIA", "Other"
    role: str                    # "discrete" | "integrated"
    vram_mb: int = 0
    driver_version: str = ""
    pnp_device_id: str = ""
    color_hex: str = "#6FB8C9"   # low-saturation semantic accent


@dataclass
class AppEntry:
    name: str
    exe_path: str
    publisher: str = ""
    version: str = ""
    category: str = "桌面应用"    # "游戏与启动器" | "桌面应用" | "帧生成与工具" | "便携扫描"
    source: str = "Registry"     # "Registry" | "Steam" | "Epic" | "Folder" | "GraphicsPref"
    size_mb: float = 0.0
    gpu_mode: GpuPrefMode = GpuPrefMode.DEFAULT
    specific_adapter_id: str = ""
    raw_pref_string: str = ""
    extra_flags: Dict[str, str] = field(default_factory=dict)  # e.g. AutoHDREnable=1
    icon_source: str = ""
    is_running: bool = False
    cpu_hint: float = 0.0        # optional live/demo metric for heatmap

    @property
    def normalized_path(self) -> str:
        return ntpath.normcase(ntpath.normpath(self.exe_path.strip()))

    @property
    def is_assigned(self) -> bool:
        return self.gpu_mode != GpuPrefMode.DEFAULT

    def display_pref(self, adapters: List[GpuAdapter] | None = None) -> str:
        if self.gpu_mode == GpuPrefMode.POWER_SAVING:
            return "节能 GPU"
        if self.gpu_mode == GpuPrefMode.HIGH_PERF:
            return "高性能 GPU"
        if self.gpu_mode == GpuPrefMode.SPECIFIC:
            if adapters:
                for gpu in adapters:
                    if gpu.adapter_id and gpu.adapter_id.upper() == self.specific_adapter_id.upper():
                        return gpu.name
            return f"指定 ({self.specific_adapter_id or 'Adapter'})"
        return "Windows 决定"
