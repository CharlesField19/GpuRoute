from __future__ import annotations

from typing import Optional

from PySide6.QtCore import QPoint, QSize, Qt, Signal
from PySide6.QtGui import QFont
from PySide6.QtWidgets import (
    QComboBox,
    QFrame,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .icons import svg_icon, svg_pixmap
from .theme import ACCENT_CYAN, TEXT_MUTED, TEXT_SECONDARY


class BentoKpiCard(QFrame):
    """Compact equal-width Bento metric card with Tabular Figures only (no sparklines)."""

    def __init__(
        self,
        title: str,
        value: str,
        sub_label: str,
        accent_hex: str,
        parent: Optional[QWidget] = None,
    ) -> None:
        super().__init__(parent)
        self.setObjectName("KpiCard")
        self.setMinimumHeight(74)
        self.setMaximumHeight(92)
        self._accent_hex = accent_hex

        root = QVBoxLayout(self)
        root.setContentsMargins(14, 10, 14, 10)
        root.setSpacing(4)

        top_row = QHBoxLayout()
        top_row.setContentsMargins(0, 0, 0, 0)
        top_row.setSpacing(6)

        dot = QLabel()
        dot.setFixedSize(7, 7)
        dot.setStyleSheet(f"background-color: {accent_hex}; border-radius: 3px;")
        top_row.addWidget(dot)

        self.title_lbl = QLabel(title)
        self.title_lbl.setStyleSheet("font-size: 11.5px; font-weight: 500; opacity: 0.78;")
        top_row.addWidget(self.title_lbl)
        top_row.addStretch()

        self.sub_lbl = QLabel(sub_label)
        self.sub_lbl.setStyleSheet(f"color: {TEXT_MUTED}; font-size: 10.5px;")
        top_row.addWidget(self.sub_lbl)
        root.addLayout(top_row)

        self.value_lbl = QLabel(value)
        font = QFont("Cascadia Mono", 22)
        font.setStyleHint(QFont.StyleHint.Monospace)
        font.setBold(True)
        try:
            if hasattr(font, "setFeature") and hasattr(QFont, "Tag"):
                font.setFeature(QFont.Tag.fromString("tnum"), 1)
        except Exception:
            pass
        self.value_lbl.setFont(font)
        root.addWidget(self.value_lbl)

    def apply_font_style(self, mono_font: str, font_size: int, ui_scale: int) -> None:
        s = max(0.8, min(1.5, ui_scale / 100.0))
        val_px = max(18, int(round((font_size + 10) * s)))
        font = QFont(mono_font)
        font.setPixelSize(val_px)
        font.setBold(True)
        try:
            if hasattr(font, "setFeature") and hasattr(QFont, "Tag"):
                font.setFeature(QFont.Tag.fromString("tnum"), 1)
        except Exception:
            pass
        self.value_lbl.setFont(font)

    def update_metric(self, value: str, sub_label: str = "", title: str = "") -> None:
        self.value_lbl.setText(value)
        if sub_label:
            self.sub_lbl.setText(sub_label)
        if title:
            self.title_lbl.setText(title)


class ImmersiveTitleBar(QWidget):
    """Frameless title bar integrating menu toggle, brand, global search, and window controls."""

    search_changed = Signal(str)
    minimize_clicked = Signal()
    maximize_clicked = Signal()
    close_clicked = Signal()

    def __init__(self, demo_mode: bool = False, parent: Optional[QWidget] = None) -> None:
        super().__init__(parent)
        self.setObjectName("TitleBar")
        self.setFixedHeight(46)
        self._drag_pos: Optional[QPoint] = None

        layout = QHBoxLayout(self)
        layout.setContentsMargins(8, 0, 8, 0)
        layout.setSpacing(8)

        logo = QLabel()
        logo.setPixmap(svg_pixmap("logo", ACCENT_CYAN, 17))
        layout.addWidget(logo)

        title = QLabel("GpuRoute")
        title.setObjectName("BrandTitle")
        layout.addWidget(title)

        layout.addStretch(1)

        search_wrap = QWidget()
        search_wrap.setFixedWidth(330)
        search_wrap.setFixedHeight(28)
        search_layout = QHBoxLayout(search_wrap)
        search_layout.setContentsMargins(0, 0, 0, 0)

        self.search_input = QLineEdit()
        self.search_input.setObjectName("GlobalSearch")
        self.search_input.setPlaceholderText("搜索应用、路径")
        self.search_input.setFixedHeight(28)
        self.search_input.setClearButtonEnabled(True)
        self.search_input.textChanged.connect(self.search_changed.emit)
        search_layout.addWidget(self.search_input)

        s_icon = QLabel(self.search_input)
        s_icon.setPixmap(svg_pixmap("search", TEXT_MUTED, 14))
        s_icon.setGeometry(9, 7, 14, 14)
        s_icon.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)

        layout.addWidget(search_wrap)
        layout.addStretch(1)

        for icon_name, obj_name, signal in (
            ("min", "WinBtn", self.minimize_clicked),
            ("max", "WinBtn", self.maximize_clicked),
            ("close", "WinCloseBtn", self.close_clicked),
        ):
            btn = QPushButton()
            btn.setObjectName(obj_name)
            btn.setFixedSize(32, 28)
            btn.setIcon(svg_icon(icon_name, TEXT_SECONDARY, 12))
            btn.setIconSize(QSize(12, 12))
            btn.clicked.connect(signal.emit)
            layout.addWidget(btn)

    def mousePressEvent(self, event) -> None:  # noqa: N802
        if event.button() == Qt.MouseButton.LeftButton:
            self._drag_pos = event.globalPosition().toPoint() - self.window().frameGeometry().topLeft()
        super().mousePressEvent(event)

    def mouseMoveEvent(self, event) -> None:  # noqa: N802
        if self._drag_pos is not None and event.buttons() == Qt.MouseButton.LeftButton:
            if not self.window().isMaximized():
                self.window().move(event.globalPosition().toPoint() - self._drag_pos)
        super().mouseMoveEvent(event)

    def mouseReleaseEvent(self, event) -> None:  # noqa: N802
        self._drag_pos = None
        super().mouseReleaseEvent(event)

    def mouseDoubleClickEvent(self, event) -> None:  # noqa: N802
        if event.button() == Qt.MouseButton.LeftButton:
            self.maximize_clicked.emit()
        super().mouseDoubleClickEvent(event)


class GpuSelectorCombo(QComboBox):
    """Inline compact GPU selector embedded directly inside table rows."""

    def __init__(self, parent: Optional[QWidget] = None) -> None:
        super().__init__(parent)
        self.setObjectName("GpuCombo")
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setSizeAdjustPolicy(QComboBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon)
        self.setMinimumWidth(182)
