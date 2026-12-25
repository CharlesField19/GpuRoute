import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from core.settings import AppSettings, DEFAULT_UI_FONT, load_settings, save_settings


class SettingsTests(unittest.TestCase):
    def setUp(self):
        self.temp = TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name) / "settings.json"
        self.patcher = patch("core.settings.get_config_path", return_value=self.path)
        self.patcher.start()
        self.addCleanup(self.patcher.stop)

    def test_invalid_fields_do_not_discard_valid_fields(self):
        self.path.write_text(json.dumps({"theme": "light", "ui_scale": "oops", "ui_font": [1],
                                         "hardware_accel": "false", "render_gpu": 42}), encoding="utf-8")
        settings = load_settings()
        self.assertEqual(settings.theme, "light")
        self.assertEqual(settings.ui_scale, 100)
        self.assertEqual(settings.ui_font, DEFAULT_UI_FONT)
        self.assertIs(settings.hardware_accel, True)
        self.assertEqual(settings.render_gpu, "auto")

    def test_save_round_trip(self):
        save_settings(AppSettings(theme="light", font_size=15))
        self.assertEqual(load_settings().font_size, 15)
        self.assertEqual(load_settings().theme, "light")

    def test_failed_replace_preserves_old_file_and_reports_failure(self):
        self.path.write_text('{"theme":"light"}', encoding="utf-8")
        with patch("core.settings.os.replace", side_effect=OSError("denied")):
            with self.assertRaises(OSError):
                save_settings(AppSettings(theme="dark"))
        self.assertEqual(load_settings().theme, "light")
        self.assertEqual(list(self.path.parent.glob("*.tmp")), [])

    def test_corrupt_file_uses_defaults(self):
        self.path.write_text("{bad", encoding="utf-8")
        self.assertEqual(load_settings(), AppSettings())


if __name__ == "__main__":
    unittest.main()
