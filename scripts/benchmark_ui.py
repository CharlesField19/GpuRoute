"""Reproducible offscreen table baseline; does not access the registry."""
import json
import os
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from time import perf_counter

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from PySide6.QtWidgets import QApplication
from core.models import AppEntry
from core.settings import AppSettings
from ui.main_window import MainWindow


class BenchmarkWindow(MainWindow):
    def _start_scan(self, include_deep=False):
        pass


def main() -> None:
    with TemporaryDirectory(prefix="gpuroute-benchmark-") as directory:
        os.environ["GPUROUTE_CONFIG_DIR"] = directory
        app = QApplication([])
        window = BenchmarkWindow(demo_mode=True, settings=AppSettings(theme="dark"))
        window.gpu_mgr.refresh_adapters()
        results = []
        for count in (100, 1000, 5000):
            window.search_text = ""
            window.all_apps = [AppEntry(f"Example {i}", f"C:/gpuroute-benchmark/{i}/app.exe") for i in range(count)]
            window._icon_cache.clear()
            start = perf_counter()
            window._populate_table()
            cold = perf_counter() - start
            start = perf_counter()
            window._populate_table()
            cached = perf_counter() - start
            window.search_text = "example 42"
            start = perf_counter()
            window._populate_table()
            filtered = perf_counter() - start
            results.append({"apps": count, "cold_ms": round(cold * 1000, 1),
                            "cached_ms": round(cached * 1000, 1), "filter_ms": round(filtered * 1000, 1),
                            "matching_rows": sum(not window.table.isRowHidden(i)
                                                 for i in range(window.table.rowCount()))})
            app.processEvents()
        window.close()
        print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
