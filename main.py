from __future__ import annotations

import argparse
import os
import sys
import traceback
from pathlib import Path

def _get_log_path() -> Path:
    """Determine error log path: APPDATA > frozen exe dir > source dir."""
    if sys.platform == "win32":
        appdata = os.environ.get("APPDATA")
        if appdata:
            base = Path(appdata) / "GpuRoute"
            try:
                base.mkdir(parents=True, exist_ok=True)
                return base / "gpuroute_error.log"
            except OSError:
                pass
    if getattr(sys, "frozen", False):
        return Path(sys.executable).resolve().parent / "gpuroute_error.log"
    return Path(__file__).resolve().parent / "gpuroute_error.log"


LOG_PATH = _get_log_path()


def _show_fatal_error(exc_text: str) -> None:
    try:
        LOG_PATH.write_text(exc_text, encoding="utf-8")
    except OSError:
        pass
    print(exc_text, file=sys.stderr)
    if sys.platform == "win32":
        try:
            import ctypes

            ctypes.windll.user32.MessageBoxW(
                None,
                f"GpuRoute 启动失败，详细日志已写入：\n{LOG_PATH}\n\n{exc_text[-700:]}",
                "GpuRoute 启动错误",
                0x10,
            )
        except Exception:
            pass


def main() -> int:
    try:
        from core.settings import load_settings, resolve_animation

        settings = load_settings()

        # Apply rendering backend BEFORE QApplication is created
        if not settings.hardware_accel:
            os.environ["QT_OPENGL"] = "software"
            os.environ["QT_QUICK_BACKEND"] = "software"

        from PySide6.QtCore import Qt
        from PySide6.QtGui import QIcon
        from PySide6.QtWidgets import QApplication

        from ui.main_window import MainWindow
    except Exception:
        _show_fatal_error(traceback.format_exc())
        return 1

    def _excepthook(exc_type, exc_value, exc_tb) -> None:
        text = "".join(traceback.format_exception(exc_type, exc_value, exc_tb))
        _show_fatal_error(text)

    sys.excepthook = _excepthook

    parser = argparse.ArgumentParser(description="GpuRoute — Windows EXE Scanner & GPU Preference Manager")
    parser.add_argument("--demo", action="store_true", help="Run with demo dual-GPU dataset without touching registry")
    args = parser.parse_args()

    try:
        app = QApplication(sys.argv)
        app.setApplicationName("GpuRoute")
        res_root = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent))
        icon_path = res_root / "assets" / "icon.ico"
        if icon_path.is_file():
            app.setWindowIcon(QIcon(str(icon_path)))
        if not resolve_animation(settings.ui_animation):
            app.setEffectEnabled(Qt.UIEffect.UI_AnimateMenu, False)
            app.setEffectEnabled(Qt.UIEffect.UI_AnimateCombo, False)
            app.setEffectEnabled(Qt.UIEffect.UI_AnimateTooltip, False)

        if not args.demo:
            from core.gpu_manager import GpuPreferenceManager
            GpuPreferenceManager(demo_mode=False).apply_self_render_gpu(settings.render_gpu)
        win = MainWindow(demo_mode=args.demo, settings=settings)
        win.show()
        return app.exec()
    except Exception:
        _show_fatal_error(traceback.format_exc())
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
