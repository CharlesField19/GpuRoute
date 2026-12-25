from __future__ import annotations

from typing import Callable, List

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QFont
from PySide6.QtWidgets import (
    QComboBox,
    QFontComboBox,
    QFrame,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QScrollArea,
    QSlider,
    QVBoxLayout,
    QWidget,
)

from core.i18n import tr
from core.models import GpuAdapter
from core.settings import (
    AppSettings,
    DEFAULT_MONO_FONT,
    DEFAULT_UI_FONT,
)


def _divider() -> QFrame:
    line = QFrame()
    line.setObjectName("SettingDivider")
    return line


def _setting_row(
    title: str,
    desc: str,
    control: QWidget,
    reset_label: str = "",
    on_reset: Callable[[], None] | None = None,
) -> QWidget:
    row = QWidget()
    lay = QHBoxLayout(row)
    lay.setContentsMargins(16, 12, 16, 12)
    lay.setSpacing(14)

    text_col = QVBoxLayout()
    text_col.setContentsMargins(0, 0, 0, 0)
    text_col.setSpacing(3)

    t_lbl = QLabel(title)
    t_lbl.setObjectName("SettingTitle")
    d_lbl = QLabel(desc)
    d_lbl.setObjectName("SettingDesc")
    d_lbl.setWordWrap(True)
    text_col.addWidget(t_lbl)
    text_col.addWidget(d_lbl)
    lay.addLayout(text_col, 1)

    right_col = QHBoxLayout()
    right_col.setSpacing(8)
    right_col.addWidget(control)

    if on_reset and reset_label:
        btn = QPushButton(reset_label)
        btn.setObjectName("GhostBtn")
        btn.setCursor(Qt.CursorShape.PointingHandCursor)
        btn.clicked.connect(on_reset)
        right_col.addWidget(btn)

    lay.addLayout(right_col)
    return row


class SettingsPage(QScrollArea):
    """Full Settings page covering Language & Appearance, Animation, and Hardware Acceleration."""

    settings_changed = Signal()
    back_clicked = Signal()

    def __init__(
        self,
        settings: AppSettings,
        adapters: List[GpuAdapter],
        lang: str,
        parent: QWidget | None = None,
    ) -> None:
        super().__init__(parent)
        self.settings = settings
        self.adapters = adapters
        self.lang = lang
        self.setWidgetResizable(True)
        self._build()

    def rebuild(self, lang: str, adapters: List[GpuAdapter]) -> None:
        self.lang = lang
        self.adapters = adapters
        self._build()

    def _build(self) -> None:
        container = QWidget()
        root = QVBoxLayout(container)
        root.setContentsMargins(20, 16, 20, 24)
        root.setSpacing(14)

        t = lambda k: tr(self.lang, k)

        # --- Section 1: Language & Appearance ---
        top_row = QHBoxLayout()
        btn_back = QPushButton("返回")
        btn_back.setObjectName("GhostBtn")
        btn_back.clicked.connect(self.back_clicked.emit)
        top_row.addWidget(btn_back)
        top_row.addStretch()
        root.addLayout(top_row)

        sec1_lbl = QLabel(t("sec_lang_appearance"))
        sec1_lbl.setObjectName("SectionTitle")
        root.addWidget(sec1_lbl)

        sec1 = QFrame()
        sec1.setObjectName("SettingSection")
        s1 = QVBoxLayout(sec1)
        s1.setContentsMargins(0, 0, 0, 0)
        s1.setSpacing(0)

        # Language
        cb_lang = QComboBox()
        cb_lang.setObjectName("SettingCombo")
        cb_lang.setMinimumWidth(180)
        for code, lbl in (("system", t("opt_system")), ("zh_CN", "简体中文"), ("en_US", "English")):
            cb_lang.addItem(lbl, code)
        cb_lang.setCurrentIndex(max(0, cb_lang.findData(self.settings.language)))
        cb_lang.currentIndexChanged.connect(lambda: self._update("language", cb_lang.currentData()))
        s1.addWidget(_setting_row(t("set_lang"), t("set_lang_desc"), cb_lang))
        s1.addWidget(_divider())

        # Theme
        cb_theme = QComboBox()
        cb_theme.setObjectName("SettingCombo")
        cb_theme.setMinimumWidth(180)
        for code, lbl in (("system", t("opt_system")), ("light", t("opt_light")), ("dark", t("opt_dark"))):
            cb_theme.addItem(lbl, code)
        cb_theme.setCurrentIndex(max(0, cb_theme.findData(self.settings.theme)))
        cb_theme.currentIndexChanged.connect(lambda: self._update("theme", cb_theme.currentData()))
        s1.addWidget(_setting_row(t("set_theme"), t("set_theme_desc"), cb_theme))
        s1.addWidget(_divider())

        # UI Scale (80-150%)
        scale_wrap = QWidget()
        sl_lay = QHBoxLayout(scale_wrap)
        sl_lay.setContentsMargins(0, 0, 0, 0)
        sl_lay.setSpacing(8)
        scale_slider = QSlider(Qt.Orientation.Horizontal)
        scale_slider.setRange(80, 150)
        scale_slider.setSingleStep(5)
        scale_slider.setFixedWidth(130)
        scale_slider.setValue(self.settings.ui_scale)
        scale_val = QLabel(f"{self.settings.ui_scale}%")
        scale_val.setFixedWidth(40)
        scale_val.setAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        scale_slider.valueChanged.connect(lambda v: scale_val.setText(f"{v}%"))
        scale_slider.sliderReleased.connect(lambda: self._update("ui_scale", scale_slider.value()))
        sl_lay.addWidget(scale_slider)
        sl_lay.addWidget(scale_val)
        s1.addWidget(
            _setting_row(
                t("set_scale"),
                t("set_scale_desc"),
                scale_wrap,
                t("reset_default"),
                lambda: self._update("ui_scale", 100),
            )
        )
        s1.addWidget(_divider())

        # Base Font Size (11-20px)
        fs_wrap = QWidget()
        fs_lay = QHBoxLayout(fs_wrap)
        fs_lay.setContentsMargins(0, 0, 0, 0)
        fs_lay.setSpacing(8)
        fs_slider = QSlider(Qt.Orientation.Horizontal)
        fs_slider.setRange(11, 20)
        fs_slider.setFixedWidth(130)
        fs_slider.setValue(self.settings.font_size)
        fs_val = QLabel(f"{self.settings.font_size} px")
        fs_val.setFixedWidth(42)
        fs_val.setAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        fs_slider.valueChanged.connect(lambda v: fs_val.setText(f"{v} px"))
        fs_slider.sliderReleased.connect(lambda: self._update("font_size", fs_slider.value()))
        fs_lay.addWidget(fs_slider)
        fs_lay.addWidget(fs_val)
        s1.addWidget(
            _setting_row(
                t("set_font_size"),
                t("set_font_size_desc"),
                fs_wrap,
                t("reset_default"),
                lambda: self._update("font_size", 13),
            )
        )
        s1.addWidget(_divider())

        # UI Font
        cb_uifont = QFontComboBox()
        cb_uifont.setObjectName("SettingCombo")
        cb_uifont.setMinimumWidth(210)
        cb_uifont.setCurrentFont(QFont(self.settings.ui_font))
        cb_uifont.currentFontChanged.connect(lambda f: self._update("ui_font", f.family()))
        s1.addWidget(
            _setting_row(
                t("set_ui_font"),
                t("set_ui_font_desc"),
                cb_uifont,
                t("reset_default"),
                lambda: self._update("ui_font", DEFAULT_UI_FONT),
            )
        )
        s1.addWidget(_divider())

        # Mono Font
        cb_monofont = QFontComboBox()
        cb_monofont.setObjectName("SettingCombo")
        cb_monofont.setFontFilters(QFontComboBox.FontFilter.MonospacedFonts)
        cb_monofont.setMinimumWidth(210)
        cb_monofont.setCurrentFont(QFont(self.settings.mono_font))
        cb_monofont.currentFontChanged.connect(lambda f: self._update("mono_font", f.family()))
        s1.addWidget(
            _setting_row(
                t("set_mono_font"),
                t("set_mono_font_desc"),
                cb_monofont,
                t("reset_default"),
                lambda: self._update("mono_font", DEFAULT_MONO_FONT),
            )
        )
        root.addWidget(sec1)

        # --- Section 2: Animation ---
        sec2_lbl = QLabel(t("sec_animation"))
        sec2_lbl.setObjectName("SectionTitle")
        root.addWidget(sec2_lbl)

        sec2 = QFrame()
        sec2.setObjectName("SettingSection")
        s2 = QVBoxLayout(sec2)
        s2.setContentsMargins(0, 0, 0, 0)
        s2.setSpacing(0)

        cb_win_anim = QComboBox()
        cb_win_anim.setObjectName("SettingCombo")
        cb_win_anim.setMinimumWidth(180)
        for code, lbl in (("system", t("opt_system")), ("on", t("opt_on")), ("off", t("opt_off"))):
            cb_win_anim.addItem(lbl, code)
        cb_win_anim.setCurrentIndex(max(0, cb_win_anim.findData(self.settings.window_animation)))
        cb_win_anim.currentIndexChanged.connect(lambda: self._update("window_animation", cb_win_anim.currentData()))
        s2.addWidget(_setting_row(t("set_win_anim"), t("set_win_anim_desc"), cb_win_anim))
        s2.addWidget(_divider())

        cb_ui_anim = QComboBox()
        cb_ui_anim.setObjectName("SettingCombo")
        cb_ui_anim.setMinimumWidth(180)
        for code, lbl in (("system", t("opt_system")), ("on", t("opt_on")), ("off", t("opt_off"))):
            cb_ui_anim.addItem(lbl, code)
        cb_ui_anim.setCurrentIndex(max(0, cb_ui_anim.findData(self.settings.ui_animation)))
        cb_ui_anim.currentIndexChanged.connect(lambda: self._update("ui_animation", cb_ui_anim.currentData()))
        s2.addWidget(_setting_row(t("set_ui_anim"), t("set_ui_anim_desc"), cb_ui_anim))
        root.addWidget(sec2)

        # --- Section 3: Hardware Acceleration & Rendering ---
        sec3_lbl = QLabel(t("sec_render"))
        sec3_lbl.setObjectName("SectionTitle")
        root.addWidget(sec3_lbl)

        sec3 = QFrame()
        sec3.setObjectName("SettingSection")
        s3 = QVBoxLayout(sec3)
        s3.setContentsMargins(0, 0, 0, 0)
        s3.setSpacing(0)

        cb_hw = QComboBox()
        cb_hw.setObjectName("SettingCombo")
        cb_hw.setMinimumWidth(180)
        cb_hw.addItem(t("opt_on"), True)
        cb_hw.addItem(t("opt_off"), False)
        cb_hw.setCurrentIndex(0 if self.settings.hardware_accel else 1)
        cb_hw.currentIndexChanged.connect(lambda: self._update("hardware_accel", cb_hw.currentData()))
        s3.addWidget(_setting_row(t("set_hw_accel"), t("set_hw_accel_desc"), cb_hw))
        s3.addWidget(_divider())

        cb_rgpu = QComboBox()
        cb_rgpu.setObjectName("SettingCombo")
        cb_rgpu.setMinimumWidth(220)
        cb_rgpu.addItem(t("opt_auto"), "auto")
        from core.gpu_manager import is_full_adapter_id
        full_gpus = [g for g in self.adapters if is_full_adapter_id(g.adapter_id)]
        if len(full_gpus) >= 2:
            for gpu in full_gpus:
                cb_rgpu.addItem(gpu.name, gpu.adapter_id)
        cb_rgpu.setCurrentIndex(max(0, cb_rgpu.findData(self.settings.render_gpu)))
        cb_rgpu.currentIndexChanged.connect(lambda: self._update("render_gpu", cb_rgpu.currentData()))
        s3.addWidget(_setting_row(t("set_render_gpu"), t("set_render_gpu_desc"), cb_rgpu))
        root.addWidget(sec3)

        root.addStretch()
        self.setWidget(container)

    def _update(self, key: str, value) -> None:
        if getattr(self.settings, key) == value:
            return
        setattr(self.settings, key, value)
        self.settings.normalized()
        self.settings_changed.emit()
