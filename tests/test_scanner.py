from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from core.gpu_manager import GpuPreferenceManager
from core.models import AppEntry
from core import scanner


class ScannerTests(unittest.TestCase):
    def test_similar_prefix_does_not_match(self):
        result = scanner._match_shortcut_target("Alpha", r"C:\Apps\Alpha", {},
                                                [("Beta", r"C:\Apps\AlphaBeta\Beta.exe")])
        self.assertEqual(result, "")

    def test_child_directory_matches(self):
        self.assertEqual(scanner._match_shortcut_target("Alpha", "C:\\Apps\\Alpha\\", {},
                         [("Launcher", r"C:\Apps\Alpha\bin\app.exe")]), r"C:\Apps\Alpha\bin\app.exe")

    def test_different_paths_with_same_stem_survive(self):
        apps = [AppEntry("First", r"C:\First\app.exe", source="目录"),
                AppEntry("Second", r"C:\Second\app.exe", source="快捷方式")]
        self.assertEqual(len(scanner.deduplicate_apps(apps)[0]), 2)

    def test_path_aliases_deduplicate(self):
        apps = [AppEntry("A", r"C:\First\bin\..\app.exe"),
                AppEntry("B", "c:/first/app.exe")]
        self.assertEqual(len(scanner.deduplicate_apps(apps)[0]), 1)

    def test_user_folders_keep_same_named_executables(self):
        with TemporaryDirectory() as temp:
            for directory in ("First", "Second"):
                folder = Path(temp) / directory
                folder.mkdir()
                (folder / "app.exe").touch()
            apps = scanner._scan_user_folders([temp], set(), {"app"})
            self.assertEqual(len(apps), 2)

    def test_source_failure_preserves_other_results(self):
        manager = GpuPreferenceManager(demo_mode=True)
        manager.demo_mode = False
        warnings = []
        with patch.object(scanner, "_read_start_menu_shortcuts", side_effect=OSError("denied")), \
             patch.object(scanner, "_read_app_paths", return_value={}), \
             patch.object(scanner, "_scan_registry_apps", return_value=[]), \
             patch.object(scanner, "_scan_steam_games", return_value=[AppEntry("Game", r"C:\game.exe")]), \
             patch.object(scanner, "_get_running_exe_paths", return_value=set()), \
             patch.object(manager, "read_all_preferences", return_value={}):
            apps = scanner.scan_all_apps(manager, warning_cb=warnings.append)
        self.assertEqual([app.name for app in apps], ["Game"])
        self.assertTrue(warnings)

    def test_cancellation_stops_before_scanning(self):
        manager = GpuPreferenceManager(demo_mode=True)
        with self.assertRaises(scanner.ScanCancelled):
            scanner.scan_all_apps(manager, cancel_cb=lambda: True)

    def test_permission_error_is_not_invalid(self):
        with patch.object(scanner.os, "stat", side_effect=PermissionError("denied")):
            self.assertEqual(scanner._preference_source(r"C:\blocked\app.exe"), "不可访问")

    def test_offline_volume_is_not_invalid(self):
        with patch.object(scanner.os, "stat", side_effect=FileNotFoundError()), \
             patch.object(scanner.os.path, "isdir", return_value=False):
            self.assertEqual(scanner._preference_source(r"Z:\app.exe"), "不可访问")

    def test_missing_file_on_online_volume_is_invalid(self):
        with patch.object(scanner.os, "stat", side_effect=FileNotFoundError()), \
             patch.object(scanner.os.path, "isdir", return_value=True):
            self.assertEqual(scanner._preference_source(r"C:\gone\app.exe"), "已失效")

    def test_one_unreadable_manifest_does_not_hide_other_games(self):
        from unittest.mock import MagicMock
        with TemporaryDirectory() as temp:
            steamapps = Path(temp) / "steamapps"
            game = steamapps / "common" / "Game"
            game.mkdir(parents=True)
            (game / "Game.exe").touch()
            bad = steamapps / "appmanifest_1.acf"
            bad.touch()
            (steamapps / "appmanifest_2.acf").write_text('"name" "Game" "installdir" "Game"', encoding="utf-8")
            original_read = Path.read_text

            def read(path, *args, **kwargs):
                if path == bad:
                    raise PermissionError("denied")
                return original_read(path, *args, **kwargs)

            warnings = []
            with patch("winreg.OpenKey", return_value=MagicMock()), \
                 patch("winreg.QueryValueEx", return_value=(temp, 1)), \
                 patch.object(Path, "read_text", read):
                apps = scanner._scan_steam_games(set(), warning_cb=warnings.append)
            self.assertEqual([app.name for app in apps], ["Game"])
            self.assertEqual(len(warnings), 1)

    def test_cancel_inside_folder_walk(self):
        with TemporaryDirectory() as temp:
            (Path(temp) / "app.exe").touch()
            with self.assertRaises(scanner.ScanCancelled):
                scanner._scan_user_folders([temp], set(), set(), cancel_cb=lambda: True)

    def test_preference_read_error_is_not_silently_unassigned(self):
        manager = GpuPreferenceManager(demo_mode=True)
        manager.demo_mode = False
        with patch.object(scanner, "_read_start_menu_shortcuts", return_value=({}, [])), \
             patch.object(scanner, "_read_app_paths", return_value={}), \
             patch.object(scanner, "_scan_registry_apps", return_value=[]), \
             patch.object(scanner, "_scan_steam_games", return_value=[]), \
             patch.object(manager, "read_all_preferences", side_effect=PermissionError("denied")):
            with self.assertRaises(PermissionError):
                scanner.scan_all_apps(manager)


if __name__ == "__main__":
    unittest.main()
