from __future__ import annotations

import argparse
import os
import sys
import traceback
from pathlib import Path
from tempfile import TemporaryDirectory

def _get_log_path() -> Path:
    """Determine error log path: APPDATA > frozen exe dir > source dir."""
    override = os.environ.get("GPUROUTE_CONFIG_DIR")
    if override:
        base = Path(override)
        try:
            base.mkdir(parents=True, exist_ok=True)
            return base / "gpuroute_error.log"
        except OSError:
            pass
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
    if sys.platform == "win32" and "--smoke-test" not in sys.argv:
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
    parser = argparse.ArgumentParser(description="GpuRoute — Windows EXE Scanner & GPU Preference Manager")
    parser.add_argument("--demo", action="store_true", help="Run with demo dual-GPU dataset without touching registry")
    parser.add_argument("--smoke-test", action="store_true", help="Test demo startup and safe exit with isolated settings")
    args = parser.parse_args()
    # Retain the directory object until QApplication exits; never touch user config during a smoke test.
    smoke_config = TemporaryDirectory(prefix="gpuroute-smoke-") if args.smoke_test else None
    if smoke_config:
        os.environ["GPUROUTE_CONFIG_DIR"] = smoke_config.name
        args.demo = True
        global LOG_PATH
        LOG_PATH = _get_log_path()
    try:
        from core.settings import load_settings, resolve_animation

        settings = load_settings()

        # Apply rendering backend BEFORE QApplication is created
        if not settings.hardware_accel:
            os.environ["QT_OPENGL"] = "software"
            os.environ["QT_QUICK_BACKEND"] = "software"

        from PySide6.QtCore import Qt, QTimer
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

        win = MainWindow(demo_mode=args.demo, settings=settings)
        win.show()
        smoke_success = False
        if args.smoke_test:
            timer = QTimer(win)

            def finish_smoke() -> None:
                nonlocal smoke_success
                if win._worker is None:
                    timer.stop()
                    smoke_success = bool(win.all_apps) and win.table.rowCount() == len(win.all_apps)
                    win.close()

            timer.timeout.connect(finish_smoke)
            timer.start(25)
        result = app.exec()
        return (0 if smoke_success else 1) if args.smoke_test else result
    except Exception:
        _show_fatal_error(traceback.format_exc())
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
