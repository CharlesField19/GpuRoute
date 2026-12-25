"""Dynamic Fluent Design (Dark/Light) + Bento Grid QSS generator."""

from __future__ import annotations

from typing import Dict

ACCENT_CYAN = "#6FB8C9"
ACCENT_GREEN = "#6EC09E"
ACCENT_PURPLE = "#9B86C9"
ACCENT_AMBER = "#CFA46A"

DARK_PALETTE: Dict[str, str] = {
    "bg_canvas": "#181818",
    "bg_surface": "#1F1F1F",
    "bg_elevated": "#242424",
    "bg_hover": "#282828",
    "bg_status": "#1A1A1A",
    "bg_header": "#1C1C1C",
    "border_subtle": "rgba(255, 255, 255, 0.08)",
    "border_soft": "rgba(255, 255, 255, 0.05)",
    "border_strong": "rgba(255, 255, 255, 0.14)",
    "row_hover": "rgba(255, 255, 255, 0.04)",
    "row_select": "rgba(111, 184, 201, 0.12)",
    "text_primary": "#ECECEC",
    "text_secondary": "#A0A0A0",
    "text_muted": "#6E6E6E",
    "scroll_thumb": "rgba(255, 255, 255, 0.14)",
    "scroll_hover": "rgba(255, 255, 255, 0.24)",
    "accent_btn_bg": "rgba(111, 184, 201, 0.16)",
    "accent_btn_border": "rgba(111, 184, 201, 0.36)",
    "accent_btn_text": "#9BD3DF",
    "combo_bg": "#242424",
    "popup_bg": "#232323",
    "nav_active_bg": "rgba(111, 184, 201, 0.14)",
}

LIGHT_PALETTE: Dict[str, str] = {
    "bg_canvas": "#F4F5F7",
    "bg_surface": "#FFFFFF",
    "bg_elevated": "#EAECEF",
    "bg_hover": "#E2E5EA",
    "bg_status": "#ECEEF2",
    "bg_header": "#F8F9FB",
    "border_subtle": "rgba(0, 0, 0, 0.09)",
    "border_soft": "rgba(0, 0, 0, 0.05)",
    "border_strong": "rgba(0, 0, 0, 0.16)",
    "row_hover": "rgba(0, 0, 0, 0.035)",
    "row_select": "rgba(42, 134, 156, 0.12)",
    "text_primary": "#1A1D21",
    "text_secondary": "#555B65",
    "text_muted": "#7D8490",
    "scroll_thumb": "rgba(0, 0, 0, 0.16)",
    "scroll_hover": "rgba(0, 0, 0, 0.28)",
    "accent_btn_bg": "rgba(42, 134, 156, 0.12)",
    "accent_btn_border": "rgba(42, 134, 156, 0.36)",
    "accent_btn_text": "#1F6D80",
    "combo_bg": "#F7F8FA",
    "popup_bg": "#FFFFFF",
    "nav_active_bg": "rgba(42, 134, 156, 0.12)",
}

TEXT_PRIMARY = DARK_PALETTE["text_primary"]
TEXT_SECONDARY = DARK_PALETTE["text_secondary"]
TEXT_MUTED = DARK_PALETTE["text_muted"]


def get_palette(theme_mode: str) -> Dict[str, str]:
    return LIGHT_PALETTE if theme_mode == "light" else DARK_PALETTE


def build_qss(
    theme_mode: str = "dark",
    ui_scale: int = 100,
    font_size: int = 13,
    ui_font: str = "Segoe UI Variable Text",
    mono_font: str = "Cascadia Mono",
) -> str:
    p = get_palette(theme_mode)
    s = max(0.8, min(1.5, ui_scale / 100.0))
    fs_base = max(10, int(round(font_size * s)))
    fs_sm = max(9, int(round((font_size - 1.5) * s)))
    fs_xs = max(9, int(round((font_size - 2.5) * s)))
    fs_title = max(13, int(round((font_size + 4) * s)))
    row_h = max(30, int(round(36 * s)))
    radius_card = max(8, int(round(12 * s)))
    radius_ctrl = max(6, int(round(8 * s)))

    return f"""
* {{
    font-family: "{ui_font}", "Segoe UI", "Microsoft YaHei UI", sans-serif;
    color: {p['text_primary']};
    outline: none;
}}

QMainWindow, QWidget#RootCanvas {{
    background-color: {p['bg_canvas']};
}}

QFrame#AppShell {{
    background-color: {p['bg_canvas']};
    border: 1px solid {p['border_subtle']};
    border-radius: 10px;
}}

QWidget#TitleBar {{
    background-color: transparent;
    border-bottom: 1px solid {p['border_soft']};
}}

QLabel#BrandTitle {{
    font-size: {fs_base}px;
    font-weight: 600;
    color: {p['text_primary']};
}}

QLabel#BrandSub {{
    font-size: {fs_xs}px;
    color: {p['text_muted']};
    padding: 1px 6px;
    border: 1px solid {p['border_subtle']};
    border-radius: 4px;
}}

QLineEdit#GlobalSearch {{
    background-color: {p['bg_surface']};
    border: 1px solid {p['border_subtle']};
    border-radius: {radius_ctrl}px;
    padding: 0px 10px 0px 30px;
    font-size: {fs_sm}px;
    color: {p['text_primary']};
}}
QLineEdit#GlobalSearch:focus {{
    border: 1px solid rgba(111, 184, 201, 0.55);
    background-color: {p['bg_elevated']};
}}

QPushButton#WinBtn, QPushButton#WinCloseBtn {{
    background: transparent;
    border: none;
    border-radius: 6px;
    color: {p['text_secondary']};
}}
QPushButton#WinBtn:hover {{
    background-color: {p['row_hover']};
    color: {p['text_primary']};
}}
QPushButton#WinCloseBtn:hover {{
    background-color: #C42B1C;
    color: #FFFFFF;
}}

/* Navigation */
QFrame#SideNav {{
    background-color: {p['bg_status']};
    border-right: 1px solid {p['border_soft']};
}}
QFrame#TopNav {{
    background-color: {p['bg_status']};
    border-bottom: 1px solid {p['border_soft']};
}}
QPushButton#NavBtn {{
    background: transparent;
    border: 1px solid transparent;
    border-radius: {radius_ctrl}px;
    padding: 7px 10px;
    font-size: {fs_sm}px;
    color: {p['text_secondary']};
    text-align: left;
}}
QPushButton#NavBtn:hover {{
    background-color: {p['row_hover']};
    color: {p['text_primary']};
}}
QPushButton#NavBtn:checked {{
    background-color: {p['nav_active_bg']};
    border: 1px solid rgba(111, 184, 201, 0.30);
    color: {p['text_primary']};
    font-weight: 500;
}}

/* Bento Cards */
QFrame#KpiCard {{
    background-color: {p['bg_surface']};
    border: 1px solid {p['border_subtle']};
    border-radius: {radius_card}px;
}}
QFrame#KpiCard:hover {{
    border: 1px solid {p['border_strong']};
}}

QFrame#SettingSection {{
    background-color: {p['bg_surface']};
    border: 1px solid {p['border_subtle']};
    border-radius: {radius_card}px;
}}
QLabel#SectionTitle {{
    font-size: {fs_title}px;
    font-weight: 600;
    color: {p['text_primary']};
}}
QLabel#SettingTitle {{
    font-size: {fs_base}px;
    font-weight: 500;
    color: {p['text_primary']};
}}
QLabel#SettingDesc {{
    font-size: {fs_xs}px;
    color: {p['text_muted']};
}}
QFrame#SettingDivider {{
    background-color: {p['border_soft']};
    max-height: 1px;
    min-height: 1px;
}}

/* Filter Pills & Buttons */
QPushButton#FilterPill {{
    background-color: transparent;
    border: 1px solid transparent;
    border-radius: 7px;
    padding: 5px 12px;
    font-size: {fs_sm}px;
    color: {p['text_secondary']};
}}
QPushButton#FilterPill:hover {{
    background-color: {p['row_hover']};
    color: {p['text_primary']};
}}
QPushButton#FilterPill:checked {{
    background-color: {p['bg_elevated']};
    border: 1px solid {p['border_subtle']};
    color: {p['text_primary']};
    font-weight: 500;
}}

QPushButton#GhostBtn {{
    background-color: {p['bg_surface']};
    border: 1px solid {p['border_subtle']};
    border-radius: {radius_ctrl}px;
    padding: 5px 11px;
    font-size: {fs_sm}px;
    color: {p['text_primary']};
}}
QPushButton#GhostBtn:hover {{
    background-color: {p['bg_hover']};
    border: 1px solid {p['border_strong']};
}}

QPushButton#AccentBtn {{
    background-color: {p['accent_btn_bg']};
    border: 1px solid {p['accent_btn_border']};
    border-radius: {radius_ctrl}px;
    padding: 5px 12px;
    font-size: {fs_sm}px;
    font-weight: 500;
    color: {p['accent_btn_text']};
}}
QPushButton#AccentBtn:hover {{
    border: 1px solid {ACCENT_CYAN};
}}

/* Table */
QFrame#TableCard {{
    background-color: {p['bg_surface']};
    border: 1px solid {p['border_subtle']};
    border-radius: {radius_card}px;
}}

QTableWidget#AppTable {{
    background-color: transparent;
    border: none;
    font-size: {fs_base}px;
    gridline-color: {p['border_soft']};
    selection-background-color: {p['row_select']};
    selection-color: {p['text_primary']};
}}
QTableWidget#AppTable::item {{
    padding: 2px 8px;
    border-bottom: 1px solid {p['border_soft']};
    min-height: {row_h}px;
}}
QTableWidget#AppTable::item:hover {{
    background-color: {p['row_hover']};
}}
QTableWidget#AppTable::item:selected {{
    background-color: {p['row_select']};
}}

QHeaderView::section {{
    background-color: {p['bg_header']};
    color: {p['text_muted']};
    font-size: {fs_xs}px;
    font-weight: 600;
    padding: 8px 10px;
    border: none;
    border-bottom: 1px solid {p['border_subtle']};
}}

/* Inputs / Combos / Spin */
QComboBox#GpuCombo, QComboBox#SettingCombo, QSpinBox#SettingSpin, QFontComboBox#SettingCombo {{
    background-color: {p['combo_bg']};
    border: 1px solid {p['border_subtle']};
    border-radius: 6px;
    padding: 3px 8px;
    font-size: {fs_sm}px;
    color: {p['text_primary']};
    min-height: 26px;
}}
QComboBox#GpuCombo:hover, QComboBox#SettingCombo:hover, QSpinBox#SettingSpin:hover {{
    background-color: {p['bg_hover']};
    border: 1px solid {p['border_strong']};
}}
QComboBox::drop-down {{
    border: none;
    width: 18px;
}}
QComboBox QAbstractItemView {{
    background-color: {p['popup_bg']};
    border: 1px solid {p['border_strong']};
    border-radius: 8px;
    padding: 4px;
    selection-background-color: {p['row_select']};
    selection-color: {p['text_primary']};
}}

QSlider::groove:horizontal {{
    height: 4px;
    background: {p['border_strong']};
    border-radius: 2px;
}}
QSlider::sub-page:horizontal {{
    background: {ACCENT_CYAN};
    border-radius: 2px;
}}
QSlider::handle:horizontal {{
    background: {p['text_primary']};
    border: 1px solid {ACCENT_CYAN};
    width: 14px;
    height: 14px;
    margin: -5px 0;
    border-radius: 7px;
}}

QCheckBox#ToggleSwitch {{
    spacing: 8px;
    font-size: {fs_sm}px;
    color: {p['text_primary']};
}}

QScrollArea {{
    border: none;
    background: transparent;
}}

QScrollBar:vertical {{
    background: transparent;
    width: 8px;
    margin: 4px 2px 4px 2px;
}}
QScrollBar::handle:vertical {{
    background: {p['scroll_thumb']};
    border-radius: 4px;
    min-height: 28px;
}}
QScrollBar::handle:vertical:hover {{
    background: {p['scroll_hover']};
}}
QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {{
    height: 0px;
}}

QMenu {{
    background-color: {p['popup_bg']};
    border: 1px solid {p['border_strong']};
    border-radius: 8px;
    padding: 4px;
}}
QMenu::item {{
    padding: 6px 14px;
    border-radius: 5px;
    font-size: {fs_sm}px;
}}
QMenu::item:selected {{
    background-color: {p['row_select']};
}}

QProgressBar#ThinProgress {{
    background-color: {p['border_soft']};
    border: none;
    max-height: 2px;
}}
QProgressBar#ThinProgress::chunk {{
    background-color: {ACCENT_CYAN};
}}

QWidget#StatusBar {{
    background-color: {p['bg_status']};
    border-top: 1px solid {p['border_soft']};
    border-bottom-left-radius: 10px;
    border-bottom-right-radius: 10px;
}}
"""


APP_QSS = build_qss("dark")
