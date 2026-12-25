import os
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from pathlib import Path
from tempfile import TemporaryDirectory
import threading
import time
import unittest
from unittest.mock import Mock, patch

from PySide6.QtCore import Qt
from PySide6.QtGui import QIcon
from PySide6.QtWidgets import QApplication

from core.models import AppEntry, GpuPrefMode
from core.scanner import ScanCancelled
from core.settings import AppSettings
from ui.main_window import MainWindow, ScanWorker


class UiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.qt = QApplication.instance() or QApplication([])
        cls.qt.setQuitOnLastWindowClosed(False)

    def until(self, predicate, timeout=5):
        deadline = time.monotonic() + timeout
        while not predicate() and time.monotonic() < deadline:
            self.qt.processEvents()
            time.sleep(0.002)
        self.qt.processEvents()
        self.assertTrue(predicate(), "UI operation timed out")

    def setUp(self):
        self.temp = TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        config = patch("core.settings.get_config_path", return_value=Path(self.temp.name) / "settings.json")
        config.start()
        self.addCleanup(config.stop)
        warning = patch("ui.main_window.QMessageBox.warning")
        self.warning = warning.start()
        self.addCleanup(warning.stop)
        self.win = MainWindow(demo_mode=True, settings=AppSettings())
        self.until(lambda: self.win._worker is None)
        self.addCleanup(self.close_window)

    def close_window(self):
        self.win.close()
        self.until(lambda: self.win._worker is None)
        self.win.deleteLater()
        self.qt.processEvents()

    def set_apps(self, apps):
        self.win.all_apps = apps
        self.win._populate_table()

    def test_write_failure_restores_combo_and_model(self):
        entry = AppEntry("Example", r"C:\example.exe", gpu_mode=GpuPrefMode.HIGH_PERF)
        self.set_apps([entry])
        combo = self.win.table.cellWidget(0, 1)
        with patch.object(self.win.gpu_mgr, "set_preference", side_effect=RuntimeError("denied")):
            combo.setCurrentIndex(0)
        self.assertEqual(combo.currentData()[0], GpuPrefMode.HIGH_PERF)
        self.assertEqual(entry.gpu_mode, GpuPrefMode.HIGH_PERF)
        self.warning.assert_called_once()

    def test_partial_cleanup_keeps_failed_records(self):
        first = AppEntry("A", "a.exe", source="已失效")
        second = AppEntry("B", "b.exe", source="已失效")
        self.set_apps([first, second])
        with patch.object(self.win.gpu_mgr, "delete_entry", side_effect=[None, RuntimeError("denied")]):
            self.win._clean_invalid_entries()
        self.assertEqual(self.win.all_apps, [second])
        self.warning.assert_called_once()

    def test_delete_then_assign_does_not_restore_extra_flags(self):
        entry = AppEntry("Example", "example.exe", gpu_mode=GpuPrefMode.HIGH_PERF,
                         extra_flags={"AutoHDREnable": "1"}, source="注册表")
        self.set_apps([entry])
        self.win._delete_entry(entry)
        self.assertEqual(self.win.table.cellWidget(0, 1).currentData()[0], GpuPrefMode.DEFAULT)
        self.win._apply_quick_mode(entry, GpuPrefMode.HIGH_PERF)
        self.assertEqual(entry.extra_flags, {})
        self.assertEqual(entry.raw_pref_string, "GpuPreference=2;")

    def test_unknown_adapter_is_not_displayed_as_default(self):
        entry = AppEntry("Example", "example.exe", gpu_mode=GpuPrefMode.SPECIFIC,
                         specific_adapter_id="10DE&1234&00000000")
        self.set_apps([entry])
        self.assertEqual(self.win.table.cellWidget(0, 1).currentData()[1], entry.specific_adapter_id)

    def test_scan_failure_reenables_ui_and_keeps_existing_apps(self):
        previous = self.win.all_apps
        with patch("ui.main_window.scan_all_apps", side_effect=RuntimeError("unreadable")):
            self.win._start_scan()
            self.until(lambda: self.win._worker is None)
        self.assertIs(self.win.all_apps, previous)
        self.assertTrue(self.win.table.isEnabled())
        self.assertEqual(self.win.progress_bar.value(), 0)
        self.warning.assert_called_once()

    def test_close_waits_for_cooperative_cancel_and_ignores_results(self):
        entered = threading.Event()
        previous = self.win.all_apps

        def slow_scan(manager, **kwargs):
            entered.set()
            while not kwargs["cancel_cb"]():
                entered.wait(0.01)
            raise ScanCancelled()

        with patch("ui.main_window.scan_all_apps", side_effect=slow_scan):
            self.win._start_scan()
            self.until(entered.is_set)
            self.assertFalse(self.win.table.isEnabled())
            self.win.close()
            self.assertTrue(self.win._closing)
            self.until(lambda: self.win._worker is None)
        self.assertIs(self.win.all_apps, previous)

    def test_search_is_debounced(self):
        with patch.object(self.win, "_populate_table_rows") as populate:
            self.win._on_search_changed("a")
            self.win._on_search_changed("app")
            populate.assert_not_called()
            self.until(lambda: populate.call_count == 1)

    def test_icons_are_cached_until_refresh(self):
        path = Path(self.temp.name) / "app.exe"
        path.touch()
        self.win._icon_provider = Mock()
        self.win._icon_provider.icon.return_value = QIcon()
        self.set_apps([AppEntry("Example", str(path))])
        self.win._populate_table()
        self.win._icon_provider.icon.assert_called_once()

    def test_filter_reuses_existing_rows(self):
        self.set_apps([AppEntry("First", "a.exe"), AppEntry("Second", "b.exe")])
        combo = self.win.table.cellWidget(0, 1)
        self.win.search_text = "second"
        self.win._populate_table()
        self.assertTrue(self.win.table.isRowHidden(0))
        self.assertFalse(self.win.table.isRowHidden(1))
        self.assertIs(self.win.table.cellWidget(0, 1), combo)
        self.win.search_text = ""
        self.win._populate_table()
        self.assertFalse(self.win.table.isRowHidden(0))

    def test_assignment_updates_active_filter_without_rebuilding(self):
        entry = AppEntry("First", "a.exe")
        self.set_apps([entry])
        self.win._set_filter("default")
        self.win._apply_quick_mode(entry, GpuPrefMode.HIGH_PERF)
        self.assertTrue(self.win.table.isRowHidden(0))
        self.win._set_filter("assigned")
        self.assertFalse(self.win.table.isRowHidden(0))
        self.assertEqual(self.win.table.cellWidget(0, 1).currentData()[0], GpuPrefMode.HIGH_PERF)

    def test_quick_assignment_does_not_rebuild_unrelated_rows(self):
        self.set_apps([AppEntry("A", "a.exe"), AppEntry("B", "b.exe")])
        untouched = self.win.table.cellWidget(1, 1)
        self.win._apply_quick_mode(self.win.all_apps[0], GpuPrefMode.HIGH_PERF)
        self.assertIs(self.win.table.cellWidget(1, 1), untouched)

    def test_save_failure_rolls_back_settings(self):
        previous = self.win.settings.theme
        self.win.settings.theme = "light"
        with patch("ui.main_window.save_settings", side_effect=OSError("denied")):
            self.win._on_settings_changed()
        self.assertEqual(self.win.settings.theme, previous)
        self.warning.assert_called_once()

    def test_animation_change_applies_without_rebuilding_table(self):
        self.win.settings.ui_animation = "off"
        with patch.object(self.win, "_populate_table") as populate, \
             patch("ui.main_window.QApplication.setEffectEnabled") as effect:
            self.win._on_settings_changed()
        self.assertEqual(effect.call_count, 3)
        effect.assert_any_call(Qt.UIEffect.UI_AnimateMenu, False)
        populate.assert_not_called()

    def test_refresh_reuses_loaded_gpu_manager(self):
        with patch.object(self.win.gpu_mgr, "refresh_adapters") as refresh:
            self.win._start_scan()
            self.until(lambda: self.win._worker is None)
        refresh.assert_not_called()

    def test_worker_catches_failure(self):
        worker = ScanWorker(self.win.gpu_mgr, [], False)
        errors = []
        worker.failed.connect(errors.append)
        with patch("ui.main_window.scan_all_apps", side_effect=RuntimeError("broken")):
            worker.run()
        self.assertEqual(errors, ["broken"])


if __name__ == "__main__":
    unittest.main()
