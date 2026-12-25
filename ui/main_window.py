from __future__ import annotations

import os
from pathlib import Path
from typing import List, Optional

from PySide6.QtCore import QFileInfo, QThread, Qt, QTimer, Signal
from PySide6.QtGui import QAction, QBrush, QColor, QFont, QKeySequence, QShortcut
from PySide6.QtWidgets import (
    QAbstractItemView,
    QButtonGroup,
    QFileDialog,
    QFileIconProvider,
    QFrame,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QMainWindow,
    QMenu,
    QMessageBox,
    QProgressBar,
    QPushButton,
    QStackedWidget,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from core.gpu_manager import GpuPreferenceManager, is_full_adapter_id
from core.i18n import tr
from core.models import AppEntry, GpuPrefMode
from core.scanner import scan_all_apps
from core.settings import (
    AppSettings,
    load_settings,
    resolve_animation,
    resolve_language,
    resolve_theme,
    save_settings,
)

from .icons import svg_icon
from .settings_page import SettingsPage
from .theme import (
    ACCENT_AMBER,
    ACCENT_CYAN,
    ACCENT_GREEN,
    ACCENT_PURPLE,
    TEXT_MUTED,
    TEXT_SECONDARY,
    build_qss,
)
from .widgets import BentoKpiCard, GpuSelectorCombo, ImmersiveTitleBar


class ScanWorker(QThread):
    progress = Signal(str, int)
    finished_apps = Signal(list)

    def __init__(
        self,
        gpu_mgr: GpuPreferenceManager,
        extra_folders: List[str],
        include_deep: bool,
    ) -> None:
        super().__init__()
        self.gpu_mgr = gpu_mgr
        self.extra_folders = extra_folders
        self.include_deep = include_deep

    def run(self) -> None:
        apps = scan_all_apps(
            self.gpu_mgr,
            extra_folders=self.extra_folders,
            include_deep_folders=self.include_deep,
            progress_cb=lambda msg, pct: self.progress.emit(msg, pct),
        )
        self.finished_apps.emit(apps)


class MainWindow(QMainWindow):
    def __init__(self, demo_mode: bool = False, settings: Optional[AppSettings] = None) -> None:
        super().__init__()
        self.demo_mode = demo_mode or (os.name != "nt")
        self.settings = settings or load_settings()
        self.lang = resolve_language(self.settings.language)
        self.gpu_mgr = GpuPreferenceManager(demo_mode=self.demo_mode)
        self.all_apps: List[AppEntry] = []
        self.extra_folders: List[str] = []
        self.active_filter = "all"
        self.search_text = ""
        self._sidebar_expanded = False
        self._worker: Optional[ScanWorker] = None
        self._icon_provider = QFileIconProvider()
        self._backed_up_once = False

        self.setWindowTitle("GpuRoute")
        self.setWindowFlags(Qt.WindowType.FramelessWindowHint | Qt.WindowType.Window)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.resize(1220, 760)
        self.setMinimumSize(940, 600)

        self._build_ui()
        self._apply_settings(rebuild_settings_page=False)
        self._bind_shortcuts()
        self._start_scan(include_deep=False)

    def _t(self, key: str, **kwargs) -> str:
        return tr(self.lang, key, **kwargs)

    def _build_ui(self) -> None:
        root_canvas = QWidget()
        root_canvas.setObjectName("RootCanvas")
        outer = QVBoxLayout(root_canvas)
        outer.setContentsMargins(0, 0, 0, 0)

        shell = QFrame()
        shell.setObjectName("AppShell")
        shell_layout = QVBoxLayout(shell)
        shell_layout.setContentsMargins(0, 0, 0, 0)
        shell_layout.setSpacing(0)

        # 1. Immersive Top Bar
        self.title_bar = ImmersiveTitleBar(demo_mode=self.demo_mode)
        self.title_bar.search_changed.connect(self._on_search_changed)
        self.title_bar.minimize_clicked.connect(self.showMinimized)
        self.title_bar.maximize_clicked.connect(self._toggle_maximize)
        self.title_bar.close_clicked.connect(self.close)
        shell_layout.addWidget(self.title_bar)

        self.progress_bar = QProgressBar()
        self.progress_bar.setObjectName("ThinProgress")
        self.progress_bar.setTextVisible(False)
        self.progress_bar.setRange(0, 100)
        self.progress_bar.setValue(0)
        shell_layout.addWidget(self.progress_bar)

        # Full-width Stacked Pages (no separate navigation column)
        self.stack = QStackedWidget()
        self.stack.addWidget(self._build_apps_page())

        self.settings_page = SettingsPage(self.settings, self.gpu_mgr.adapters, self.lang)
        self.settings_page.settings_changed.connect(self._on_settings_changed)
        self.settings_page.back_clicked.connect(lambda: self._switch_page(0))
        self.stack.addWidget(self.settings_page)
        shell_layout.addWidget(self.stack, 1)

        # Status Bar
        status = QWidget()
        status.setObjectName("StatusBar")
        status.setFixedHeight(32)
        sb = QHBoxLayout(status)
        sb.setContentsMargins(14, 0, 14, 0)
        sb.setSpacing(12)

        self.status_lbl = QLabel(self._t("status_ready"))
        self.status_lbl.setStyleSheet(f"color: {TEXT_SECONDARY}; font-size: 11.5px;")
        sb.addWidget(self.status_lbl)
        sb.addStretch()

        adapter_text = "  ·  ".join(
            f"{self._t('role_dgpu') if a.role == 'discrete' else self._t('role_igpu')}: {a.name}"
            for a in self.gpu_mgr.adapters
        )
        self.gpu_footer_lbl = QLabel(adapter_text)
        self.gpu_footer_lbl.setStyleSheet(f"color: {TEXT_MUTED}; font-size: 11px;")
        sb.addWidget(self.gpu_footer_lbl)

        shell_layout.addWidget(status)
        outer.addWidget(shell)
        self.setCentralWidget(root_canvas)

        self._switch_page(0)
        self._update_nav_layout()

    def _build_apps_page(self) -> QWidget:
        page = QWidget()
        body = QVBoxLayout(page)
        body.setContentsMargins(16, 12, 16, 12)
        body.setSpacing(10)

        # Compact numeric-only Bento KPI Row (no sparklines/bar charts)
        kpi_row = QHBoxLayout()
        kpi_row.setSpacing(10)
        self.card_total = BentoKpiCard(self._t("kpi_total"), "0", self._t("kpi_total_sub"), ACCENT_CYAN)
        self.card_dgpu = BentoKpiCard(self._t("kpi_dgpu"), "0", self._gpu_short_label("discrete"), ACCENT_AMBER)
        self.card_igpu = BentoKpiCard(self._t("kpi_igpu"), "0", self._gpu_short_label("integrated"), ACCENT_GREEN)
        self.card_specific = BentoKpiCard(self._t("kpi_specific"), "0", self._t("kpi_specific_sub"), ACCENT_PURPLE)
        for card in (self.card_total, self.card_dgpu, self.card_igpu, self.card_specific):
            kpi_row.addWidget(card, 1)
        body.addLayout(kpi_row)

        # Minimal Filter Strip: All / Assigned / Unassigned
        bar = QHBoxLayout()
        bar.setSpacing(6)
        self.filter_group = QButtonGroup(self)
        self.filter_group.setExclusive(True)
        self._filter_buttons = {}
        for key, label_key in (
            ("all", "filter_all"),
            ("assigned", "filter_assigned"),
            ("default", "filter_unassigned"),
        ):
            btn = QPushButton(self._t(label_key))
            btn.setObjectName("FilterPill")
            btn.setCheckable(True)
            btn.setChecked(key == "all")
            btn.clicked.connect(lambda _chk, k=key: self._set_filter(k))
            self.filter_group.addButton(btn)
            self._filter_buttons[key] = btn
            bar.addWidget(btn)

        bar.addStretch()

        self.btn_clean_invalid = QPushButton(self._t("btn_clean_invalid"))
        self.btn_clean_invalid.setObjectName("GhostBtn")
        self.btn_clean_invalid.setVisible(False)
        self.btn_clean_invalid.clicked.connect(self._clean_invalid_entries)
        bar.addWidget(self.btn_clean_invalid)

        self.btn_refresh = QPushButton()
        self.btn_refresh.setObjectName("GhostBtn")
        self.btn_refresh.setFixedSize(32, 30)
        self.btn_refresh.setIcon(svg_icon("refresh", TEXT_SECONDARY, 15))
        self.btn_refresh.setToolTip("刷新")
        self.btn_refresh.clicked.connect(lambda: self._start_scan(include_deep=False))
        bar.addWidget(self.btn_refresh)

        self.btn_add_dir = QPushButton()
        self.btn_add_dir.setObjectName("GhostBtn")
        self.btn_add_dir.setFixedSize(32, 30)
        self.btn_add_dir.setIcon(svg_icon("folder", TEXT_SECONDARY, 15))
        self.btn_add_dir.setToolTip("添加目录")
        self.btn_add_dir.clicked.connect(self._pick_extra_folder)
        bar.addWidget(self.btn_add_dir)

        self.btn_win_gfx = QPushButton()
        self.btn_win_gfx.setObjectName("GhostBtn")
        self.btn_win_gfx.setFixedSize(32, 30)
        self.btn_win_gfx.setIcon(svg_icon("external", TEXT_SECONDARY, 15))
        self.btn_win_gfx.setToolTip("系统显卡设置")
        self.btn_win_gfx.clicked.connect(self.gpu_mgr.open_windows_graphics_settings)
        bar.addWidget(self.btn_win_gfx)

        self.btn_settings = QPushButton()
        self.btn_settings.setObjectName("GhostBtn")
        self.btn_settings.setCheckable(True)
        self.btn_settings.setFixedSize(32, 30)
        self.btn_settings.setIcon(svg_icon("settings", TEXT_SECONDARY, 15))
        self.btn_settings.setToolTip("设置")
        self.btn_settings.clicked.connect(self._toggle_settings_page)
        bar.addWidget(self.btn_settings)

        body.addLayout(bar)

        # Flat High-Density Data Table (no category groups)
        table_card = QFrame()
        table_card.setObjectName("TableCard")
        tc_layout = QVBoxLayout(table_card)
        tc_layout.setContentsMargins(0, 0, 0, 0)

        self.table = QTableWidget(0, 5)
        self.table.setObjectName("AppTable")
        self.table.verticalHeader().setVisible(False)
        self.table.setShowGrid(False)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.ExtendedSelection)
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        self.table.customContextMenuRequested.connect(self._open_context_menu)
        self._apply_table_headers()

        header = self.table.horizontalHeader()
        header.setSectionResizeMode(0, QHeaderView.ResizeMode.Interactive)
        header.setSectionResizeMode(1, QHeaderView.ResizeMode.Fixed)
        header.setSectionResizeMode(2, QHeaderView.ResizeMode.Fixed)
        header.setSectionResizeMode(3, QHeaderView.ResizeMode.Fixed)
        header.setSectionResizeMode(4, QHeaderView.ResizeMode.Stretch)
        self.table.setColumnWidth(0, 260)
        self.table.setColumnWidth(1, 232)
        self.table.setColumnWidth(2, 112)
        self.table.setColumnWidth(3, 92)

        tc_layout.addWidget(self.table)
        body.addWidget(table_card, 1)
        return page

    def _apply_table_headers(self) -> None:
        self.table.setHorizontalHeaderLabels([
            self._t("col_app"),
            self._t("col_gpu"),
            self._t("col_status"),
            self._t("col_size"),
            self._t("col_path"),
        ])

    def _switch_page(self, idx: int) -> None:
        self.stack.setCurrentIndex(idx)
        self.btn_settings.setChecked(idx == 1)

    def _toggle_settings_page(self) -> None:
        target = 0 if self.stack.currentIndex() == 1 else 1
        self._switch_page(target)

    def _update_nav_layout(self) -> None:
        self.btn_settings.setToolTip(self._t("nav_settings"))

    def _on_settings_changed(self) -> None:
        save_settings(self.settings)
        self.gpu_mgr.apply_self_render_gpu(self.settings.render_gpu)
        self._apply_settings(rebuild_settings_page=True)

    def _apply_settings(self, rebuild_settings_page: bool = True) -> None:
        self.lang = resolve_language(self.settings.language)
        theme_mode = resolve_theme(self.settings.theme)
        qss = build_qss(
            theme_mode=theme_mode,
            ui_scale=self.settings.ui_scale,
            font_size=self.settings.font_size,
            ui_font=self.settings.ui_font,
            mono_font=self.settings.mono_font,
        )
        self.setStyleSheet(qss)

        # Retranslate dynamic labels
        self.title_bar.search_input.setPlaceholderText(self._t("search_placeholder"))
        self._filter_buttons["all"].setText(self._t("filter_all"))
        self._filter_buttons["assigned"].setText(self._t("filter_assigned"))
        self._filter_buttons["default"].setText(self._t("filter_unassigned"))
        self._apply_table_headers()
        self._update_nav_layout()
        self._update_kpis()

        for card in (self.card_total, self.card_dgpu, self.card_igpu, self.card_specific):
            card.apply_font_style(self.settings.mono_font, self.settings.font_size, self.settings.ui_scale)

        if rebuild_settings_page:
            self.settings_page.rebuild(self.lang, self.gpu_mgr.adapters)

        if self.all_apps:
            self._populate_table()

    def _gpu_short_label(self, role: str) -> str:
        for a in self.gpu_mgr.adapters:
            if a.role == role:
                return a.name.replace(" Graphics", "").replace("(TM)", "")[:18]
        return "Auto"

    def _bind_shortcuts(self) -> None:
        QShortcut(QKeySequence("Ctrl+K"), self).activated.connect(self.title_bar.search_input.setFocus)
        QShortcut(QKeySequence("Ctrl+F"), self).activated.connect(self.title_bar.search_input.setFocus)
        QShortcut(QKeySequence("F5"), self).activated.connect(lambda: self._start_scan(include_deep=False))

    def _toggle_maximize(self) -> None:
        if self.isMaximized():
            self.showNormal()
        else:
            self.showMaximized()

    def _start_scan(self, include_deep: bool = False) -> None:
        if self._worker and self._worker.isRunning():
            return
        self.progress_bar.setValue(5)
        self.status_lbl.setText(self._t("status_scanning"))
        self._worker = ScanWorker(self.gpu_mgr, self.extra_folders, include_deep)
        self._worker.progress.connect(self._on_scan_progress)
        self._worker.finished_apps.connect(self._on_scan_finished)
        self._worker.start()

    def _on_scan_progress(self, msg: str, pct: int) -> None:
        self.status_lbl.setText(msg)
        self.progress_bar.setValue(pct)

    def _on_scan_finished(self, apps: List[AppEntry]) -> None:
        self.all_apps = apps
        self.progress_bar.setValue(100)
        self._update_kpis()
        self._populate_table()
        QTimer.singleShot(800, lambda: self.progress_bar.setValue(0))

    def _set_filter(self, key: str) -> None:
        self.active_filter = key
        self._populate_table()

    def _on_search_changed(self, text: str) -> None:
        self.search_text = text.strip().lower()
        self._populate_table()

    def _matches_filter(self, app: AppEntry) -> bool:
        if self.active_filter == "assigned" and not app.is_assigned:
            return False
        if self.active_filter == "default" and app.is_assigned:
            return False
        if self.search_text:
            blob = f"{app.name} {app.publisher} {app.exe_path}".lower()
            if self.search_text not in blob:
                return False
        return True

    def _build_combo_options(self) -> List[tuple]:
        opts = [
            (self._t("pref_default"), GpuPrefMode.DEFAULT, ""),
            (self._t("pref_high"), GpuPrefMode.HIGH_PERF, ""),
            (self._t("pref_power"), GpuPrefMode.POWER_SAVING, ""),
        ]
        full_gpus = [g for g in self.gpu_mgr.adapters if is_full_adapter_id(g.adapter_id)]
        # Hide specific adapter binding on single-GPU PCs to match Windows Settings
        if len(full_gpus) >= 2:
            for gpu in full_gpus:
                role_tag = self._t("role_dgpu") if gpu.role == "discrete" else self._t("role_igpu")
                opts.append(
                    (self._t("pref_specific", name=gpu.name, role=role_tag), GpuPrefMode.SPECIFIC, gpu.adapter_id)
                )
        return opts

    def _populate_table(self) -> None:
        self.table.setUpdatesEnabled(False)
        filtered = [a for a in self.all_apps if self._matches_filter(a)]
        self.table.setRowCount(len(filtered))
        combo_opts = self._build_combo_options()
        mono_font = QFont(self.settings.mono_font)
        mono_font.setPixelSize(max(10, int(round((self.settings.font_size - 2) * (self.settings.ui_scale / 100.0)))))
        row_h = max(32, int(round(38 * (self.settings.ui_scale / 100.0))))

        for row_idx, app in enumerate(filtered):
            self.table.setRowHeight(row_idx, row_h)

            name_item = QTableWidgetItem(app.name)
            name_item.setData(Qt.ItemDataRole.UserRole, app)
            if app.exe_path and Path(app.exe_path).is_file():
                name_item.setIcon(self._icon_provider.icon(QFileInfo(app.exe_path)))
            else:
                name_item.setIcon(svg_icon("app", ACCENT_CYAN, 15))
            self.table.setItem(row_idx, 0, name_item)

            combo = GpuSelectorCombo()
            selected_idx = 0
            for idx, (label, mode, adapter_id) in enumerate(combo_opts):
                combo.addItem(label, (mode, adapter_id))
                if mode == app.gpu_mode and (
                    mode != GpuPrefMode.SPECIFIC
                    or adapter_id.upper() == app.specific_adapter_id.upper()
                ):
                    selected_idx = idx
            combo.setCurrentIndex(selected_idx)
            self._style_combo_for_mode(combo, app.gpu_mode)
            combo.currentIndexChanged.connect(lambda _i, c=combo, a=app: self._on_gpu_changed(a, c))
            self.table.setCellWidget(row_idx, 1, combo)

            if app.is_running:
                status_item = QTableWidgetItem(f"● {self._t('status_running')}")
                status_item.setForeground(QBrush(QColor(ACCENT_GREEN)))
            elif app.source == "已失效":
                status_item = QTableWidgetItem("已失效")
                status_item.setForeground(QBrush(QColor(ACCENT_AMBER)))
            else:
                status_item = QTableWidgetItem(app.source)
                status_item.setForeground(QBrush(QColor(TEXT_MUTED)))
            self.table.setItem(row_idx, 2, status_item)

            size_txt = f"{app.size_mb / 1024.0:.1f} GB" if app.size_mb >= 1024 else (f"{app.size_mb:.0f} MB" if app.size_mb > 0 else "—")
            size_item = QTableWidgetItem(size_txt)
            size_item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
            size_item.setForeground(QBrush(QColor(TEXT_SECONDARY)))
            self.table.setItem(row_idx, 3, size_item)

            path_item = QTableWidgetItem(app.exe_path)
            path_item.setToolTip(app.exe_path)
            path_item.setFont(mono_font)
            path_item.setForeground(QBrush(QColor(TEXT_MUTED)))
            self.table.setItem(row_idx, 4, path_item)

        self.table.setUpdatesEnabled(True)

    def _style_combo_for_mode(self, combo: GpuSelectorCombo, mode: GpuPrefMode) -> None:
        is_light = resolve_theme(self.settings.theme) == "light"
        if mode == GpuPrefMode.HIGH_PERF:
            fg = "#8A5A1A" if is_light else "#E8CA9B"
            combo.setStyleSheet(
                f"QComboBox#GpuCombo {{ background: rgba(207,164,106,0.16); border: 1px solid rgba(207,164,106,0.42); color: {fg}; }}"
            )
        elif mode == GpuPrefMode.POWER_SAVING:
            fg = "#1F6F52" if is_light else "#9BD5BD"
            combo.setStyleSheet(
                f"QComboBox#GpuCombo {{ background: rgba(110,192,158,0.16); border: 1px solid rgba(110,192,158,0.42); color: {fg}; }}"
            )
        elif mode == GpuPrefMode.SPECIFIC:
            fg = "#523A8A" if is_light else "#C7B8EA"
            combo.setStyleSheet(
                f"QComboBox#GpuCombo {{ background: rgba(155,134,201,0.16); border: 1px solid rgba(155,134,201,0.44); color: {fg}; }}"
            )
        else:
            combo.setStyleSheet("")

    def _on_gpu_changed(self, app: AppEntry, combo: GpuSelectorCombo) -> None:
        data = combo.currentData()
        if not data:
            return
        mode, adapter_id = data
        try:
            should_backup = not self._backed_up_once
            val = self.gpu_mgr.set_preference(app, mode, adapter_id, create_backup=should_backup)
            if should_backup:
                self._backed_up_once = True
            self._style_combo_for_mode(combo, mode)
            self._update_kpis()
            self.status_lbl.setText(f"{app.name} → {val or self._t('pref_default')}")
        except Exception as exc:
            QMessageBox.warning(self, "Error", str(exc))

    def _update_kpis(self) -> None:
        total = len(self.all_apps)
        high_cnt = sum(1 for a in self.all_apps if a.gpu_mode == GpuPrefMode.HIGH_PERF)
        power_cnt = sum(1 for a in self.all_apps if a.gpu_mode == GpuPrefMode.POWER_SAVING)
        spec_cnt = sum(1 for a in self.all_apps if a.gpu_mode == GpuPrefMode.SPECIFIC)

        self.card_total.update_metric(str(total), self._t("kpi_total_sub"), self._t("kpi_total"))
        self.card_dgpu.update_metric(str(high_cnt), self._gpu_short_label("discrete"), self._t("kpi_dgpu"))
        self.card_igpu.update_metric(str(power_cnt), self._gpu_short_label("integrated"), self._t("kpi_igpu"))
        self.card_specific.update_metric(str(spec_cnt), self._t("kpi_specific_sub"), self._t("kpi_specific"))
        invalid_cnt = sum(1 for a in self.all_apps if a.source == "已失效")
        self.btn_clean_invalid.setVisible(invalid_cnt > 0)
        self.btn_clean_invalid.setText(f"{self._t('btn_clean_invalid')} {invalid_cnt}")

    def _pick_extra_folder(self) -> None:
        folder = QFileDialog.getExistingDirectory(self, self._t("btn_add_dir"))
        if folder:
            self.extra_folders.append(folder)
            self._start_scan(include_deep=False)


    def _open_context_menu(self, pos) -> None:
        item = self.table.itemAt(pos)
        if not item:
            return
        name_item = self.table.item(item.row(), 0)
        if not name_item:
            return
        app: Optional[AppEntry] = name_item.data(Qt.ItemDataRole.UserRole)
        if not app:
            return

        menu = QMenu(self)
        act_launch = QAction("启动程序", self)
        act_launch.triggered.connect(lambda: self.gpu_mgr.launch_app(app.exe_path))
        menu.addAction(act_launch)

        act_loc = QAction("打开文件所在位置", self)
        act_loc.triggered.connect(lambda: self.gpu_mgr.open_file_location(app.exe_path))
        menu.addAction(act_loc)

        menu.addSeparator()
        act_high = QAction(self._t("pref_high"), self)
        act_high.triggered.connect(lambda: self._apply_quick_mode(app, GpuPrefMode.HIGH_PERF))
        menu.addAction(act_high)

        act_power = QAction(self._t("pref_power"), self)
        act_power.triggered.connect(lambda: self._apply_quick_mode(app, GpuPrefMode.POWER_SAVING))
        menu.addAction(act_power)

        act_reset = QAction(self._t("pref_default"), self)
        act_reset.triggered.connect(lambda: self._apply_quick_mode(app, GpuPrefMode.DEFAULT))
        menu.addAction(act_reset)

        menu.addSeparator()
        act_del = QAction("删除记录", self)
        act_del.triggered.connect(lambda: self._delete_entry(app))
        menu.addAction(act_del)
        menu.addSeparator()
        act_win = QAction("系统显卡设置", self)
        act_win.triggered.connect(self.gpu_mgr.open_windows_graphics_settings)
        menu.addAction(act_win)
        menu.exec(self.table.viewport().mapToGlobal(pos))

    def _apply_quick_mode(self, app: AppEntry, mode: GpuPrefMode) -> None:
        try:
            self.gpu_mgr.set_preference(app, mode, create_backup=not self._backed_up_once)
            self._backed_up_once = True
            self._update_kpis()
            self._populate_table()
        except Exception as exc:
            QMessageBox.warning(self, "Error", str(exc))


    def _delete_entry(self, app: AppEntry) -> None:
        try:
            self.gpu_mgr.delete_preference(app.exe_path, create_backup=not self._backed_up_once)
            self._backed_up_once = True
            if app.source in ("已失效", "商店应用", "显卡设置"):
                self.all_apps = [a for a in self.all_apps if a.normalized_path != app.normalized_path]
            else:
                app.gpu_mode = GpuPrefMode.DEFAULT
                app.specific_adapter_id = ""
                app.raw_pref_string = ""
            self._update_kpis()
            self._populate_table()
            self.status_lbl.setText(f"已删除 {app.name}")
        except Exception as exc:
            QMessageBox.warning(self, "错误", str(exc))

    def _clean_invalid_entries(self) -> None:
        invalids = [a for a in self.all_apps if a.source == "已失效"]
        if not invalids:
            return
        removed = 0
        for a in invalids:
            try:
                self.gpu_mgr.delete_preference(a.exe_path, create_backup=not self._backed_up_once)
                self._backed_up_once = True
                removed += 1
            except Exception:
                pass
        self.all_apps = [a for a in self.all_apps if a.source != "已失效"]
        self._update_kpis()
        self._populate_table()
        self.status_lbl.setText(f"已清理 {removed} 项")

    def closeEvent(self, event) -> None:  # noqa: N802
        save_settings(self.settings)
        super().closeEvent(event)
