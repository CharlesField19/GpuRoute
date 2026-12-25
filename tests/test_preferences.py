import unittest
from unittest.mock import patch

from core.gpu_manager import GpuPreferenceManager
from core.models import AppEntry, GpuPrefMode


class PreferenceTests(unittest.TestCase):
    def setUp(self):
        self.manager = GpuPreferenceManager(demo_mode=True)
        self.entry = AppEntry("App", r"C:\Apps\App.exe", gpu_mode=GpuPrefMode.HIGH_PERF,
                              raw_pref_string="GpuPreference=2;")

    def test_failed_delete_keeps_state(self):
        with patch.object(self.manager, "delete_preference", side_effect=RuntimeError("denied")):
            with self.assertRaises(RuntimeError):
                self.manager.set_preference(self.entry, GpuPrefMode.DEFAULT)
        self.assertEqual(self.entry.gpu_mode, GpuPrefMode.HIGH_PERF)
        self.assertEqual(self.entry.raw_pref_string, "GpuPreference=2;")

    def test_failed_write_keeps_state(self):
        with patch.object(self.manager, "demo_mode", False), patch("winreg.CreateKeyEx", side_effect=OSError("denied")):
            with self.assertRaises(RuntimeError):
                self.manager.set_preference(self.entry, GpuPrefMode.SPECIFIC, "8086&1234&00000000")
        self.assertEqual(self.entry.gpu_mode, GpuPrefMode.HIGH_PERF)
        self.assertEqual(self.entry.specific_adapter_id, "")

    def test_delete_record_clears_extra_flags(self):
        self.entry.extra_flags = {"AutoHDREnable": "1"}
        self.manager.delete_entry(self.entry)
        self.manager.set_preference(self.entry, GpuPrefMode.POWER_SAVING)
        self.assertNotIn("AutoHDR", self.entry.raw_pref_string)

    def test_reset_gpu_preserves_extra_flags(self):
        self.entry.extra_flags = {"AutoHDREnable": "1"}
        self.manager.set_preference(self.entry, GpuPrefMode.DEFAULT)
        self.assertIn("AutoHDREnable=1;", self.entry.raw_pref_string)

    def test_failed_record_delete_keeps_flags(self):
        self.entry.extra_flags = {"AutoHDREnable": "1"}
        with patch.object(self.manager, "delete_preference", side_effect=RuntimeError("denied")):
            with self.assertRaises(RuntimeError):
                self.manager.delete_entry(self.entry)
        self.assertEqual(self.entry.extra_flags, {"AutoHDREnable": "1"})


if __name__ == "__main__":
    unittest.main()
