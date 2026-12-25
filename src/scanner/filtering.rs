//! One set of baseline whitelist/filter rules for every discovery source.
use crate::domain::is_directory_prefix;
use std::collections::BTreeMap;

// The baseline regexes contain only literal alternatives except unins\d*,
// .net\s+ and ^KB\d{6,}$. Preserve their Python Unicode semantics without
// adding a second heavyweight parsing/regex dependency to the native rewrite.
fn regex_fold(text: &str) -> String {
    text.chars()
        .flat_map(|c| match c {
            'İ' | 'ı' => 'i'.to_lowercase(),
            'ſ' => 's'.to_lowercase(),
            _ => c.to_lowercase(),
        })
        .collect()
}
pub fn python_whitespace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}
fn decimal_digit(c: char) -> bool {
    // Unicode 15.0 Nd ranges, matching the actual Python baseline's UCD.
    // Mathematical digits are five adjacent decimal alphabets (50 scalars).
    let c = c as u32;
    (0x1d7ce..0x1d800).contains(&c)
        || [
            0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6,
            0xd66, 0xde6, 0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0,
            0x1a80, 0x1a90, 0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0,
            0xaa50, 0xabf0, 0xff10, 0x104a0, 0x10d30, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x112f0,
            0x11450, 0x114d0, 0x11650, 0x116c0, 0x11730, 0x118e0, 0x11950, 0x11c50, 0x11d50,
            0x11da0, 0x11f50, 0x16a60, 0x16ac0, 0x16b50, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e950,
            0x1fbf0,
        ]
        .iter()
        .any(|start| (*start..*start + 10).contains(&c))
}

pub fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || ('\u{4e00}'..='\u{9fff}').contains(c)
        })
        .collect()
}
pub fn exe_stem_display(path: &str) -> String {
    let base = path.rsplit(['\\', '/']).next().unwrap_or(path);
    base.rsplit_once('.')
        .filter(|(stem, extension)| !stem.is_empty() && !extension.is_empty())
        .map(|(stem, _)| stem)
        .unwrap_or(base)
        .into()
}
pub fn is_exe(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".exe")
}
pub fn is_junk_exe(path: &str) -> bool {
    // unins\d* already matches the literal prefix unins, so a literal search
    // is equivalent to the original unanchored regex alternative.
    // The baseline _exe_stem helper differs from pathlib's display stem for
    // a leading/trailing dot; preserve that distinction for regex filtering.
    let base = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = base.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(base);
    let stem = regex_fold(&stem.to_lowercase());
    [
        "unins",
        "uninstall",
        "uninst",
        "setup",
        "install",
        "installer",
        "vcredist",
        "vc_redist",
        "dxsetup",
        "crashhandler",
        "crashpad",
        "crashreporter",
        "env_detect",
        "glcheck",
        "finderlive",
        "obs-ffmpeg",
        "subprocess",
        "elevate",
        "notification_helper",
        "updater",
    ]
    .iter()
    .any(|p| stem.contains(p))
}
pub fn is_runtime_package(name: &str) -> bool {
    let lower = regex_fold(name);
    let literal = [
        "microsoft visual c++",
        "asp.net",
        "windows sdk",
        "webview2 runtime",
        "directx",
        "vulkan runtime",
        "opengl",
        "redistributable",
        "update for windows",
        "hotfix",
        "service pack",
        "physx system software",
        "microsoft edge webview2",
        "windows desktop runtime",
        "windows app runtime",
        "microsoft gameinput",
    ];
    if literal.iter().any(|s| lower.contains(s)) {
        return true;
    }
    // Original .net\s+(runtime|sdk|desktop|core|framework|targeting): require
    // at least one whitespace and consume all of it before the alternatives.
    lower.match_indices(".net").any(|(i, _)| {
        let rest = &lower[i + 4..];
        let trimmed = rest.trim_start_matches(python_whitespace);
        trimmed.len() != rest.len()
            && [
                "runtime",
                "sdk",
                "desktop",
                "core",
                "framework",
                "targeting",
            ]
            .iter()
            .any(|s| trimmed.starts_with(s))
    })
}
pub fn skip_shortcut(name: &str) -> bool {
    let lower = regex_fold(name);
    [
        "uninstall",
        "卸载",
        "unins",
        "readme",
        "说明",
        "帮助",
        "help",
        "manual",
        "文档",
        "faq",
        "website",
        "官网",
        "homepage",
        "license",
        "许可",
        "release notes",
        "更新日志",
        "检查更新",
        "check for updates",
        "repair",
        "修复",
        "reset",
        "重置",
        "troubleshoot",
        "诊断",
    ]
    .iter()
    .any(|s| lower.contains(s))
}
pub fn skip_directory(name: &str) -> bool {
    name.to_lowercase().starts_with("crash") || skip_directory_exact(name)
}
pub fn skip_directory_exact(name: &str) -> bool {
    let lower = name.to_lowercase();
    [
        "windows",
        "system32",
        "syswow64",
        "$recycle.bin",
        "node_modules",
        ".git",
        "cache",
        "temp",
        "tmp",
        "logs",
        "log",
        "plugins",
        "plugin",
        "extensions",
        "helpers",
        "helper",
        "cef",
        "webview",
        "webview2",
        "runtime",
        "runtimes",
        "redist",
        "vc_redist",
        "dx",
        "directx",
        "locales",
        "swiftshader",
        "crashreports",
        "crashpad",
        "diagnostics",
        "update",
        "updates",
        "installer",
    ]
    .contains(&lower.as_str())
}
pub fn uninstall_allowed(key: &str, fields: &BTreeMap<String, String>) -> bool {
    let get = |name: &str| {
        fields
            .get(name)
            .map(|s| s.trim_matches(python_whitespace))
            .unwrap_or("")
    };
    let folded = regex_fold(key);
    let folded = folded.strip_suffix('\n').unwrap_or(&folded);
    let kb = folded
        .strip_prefix("kb")
        .is_some_and(|digits| digits.chars().count() >= 6 && digits.chars().all(decimal_digit));
    !kb && !get("DisplayName").is_empty()
        && !get("UninstallString").is_empty()
        && fields
            .get("SystemComponent")
            .map(String::as_str)
            .unwrap_or("")
            != "1"
        && get("ParentKeyName").is_empty()
        && !["security update", "update rollup", "hotfix"]
            .contains(&get("ReleaseType").to_lowercase().as_str())
        && !is_runtime_package(get("DisplayName"))
}
pub fn match_shortcut_target(
    name: &str,
    install: &str,
    shortcuts: &[(String, String)],
) -> Option<String> {
    let key = slug(name);
    if !key.is_empty() {
        if let Some((_, target)) = shortcuts.iter().find(|(name, _)| slug(name) == key) {
            return Some(target.clone());
        }
    }
    if !install.is_empty() {
        if let Some((_, target)) = shortcuts
            .iter()
            .find(|(_, target)| is_directory_prefix(install.trim_matches('"'), target))
        {
            return Some(target.clone());
        }
    }
    if key.chars().count() >= 4 {
        if let Some((_, target)) = shortcuts.iter().find(|(name, _)| {
            let sc = slug(name);
            !sc.is_empty() && (sc.contains(&key) || key.contains(&sc))
        }) {
            return Some(target.clone());
        }
    }
    None
}

/// Windows baseline expandvars semantics, without invoking any shell or changing
/// the environment. Injected lookup keeps fixtures deterministic and parallel-safe.
pub fn expand_windows_environment(
    text: &str,
    mut lookup: impl FnMut(&str) -> Option<String>,
) -> String {
    let mut out = String::new();
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        match bytes[i] {
            b'\'' => {
                let end = text[i + 1..]
                    .find('\'')
                    .map(|n| i + n + 2)
                    .unwrap_or(text.len());
                out.push_str(&text[i..end]);
                i = end;
            }
            b'%' | b'$' if bytes.get(i + 1) == Some(&bytes[i]) => {
                out.push(bytes[i] as char);
                i += 2;
            }
            b'%' => {
                let Some(n) = text[i + 1..].find('%') else {
                    out.push_str(&text[i..]);
                    break;
                };
                let end = i + n + 2;
                out.push_str(&lookup(&text[i + 1..end - 1]).unwrap_or_else(|| text[i..end].into()));
                i = end;
            }
            b'$' if bytes.get(i + 1) == Some(&b'{') => {
                let Some(n) = text[i + 2..].find('}') else {
                    out.push_str(&text[i..]);
                    break;
                };
                let end = i + n + 3;
                out.push_str(&lookup(&text[i + 2..end - 1]).unwrap_or_else(|| text[i..end].into()));
                i = end;
            }
            b'$' => {
                let mut end = i + 1;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || b"_-".contains(&bytes[end]))
                {
                    end += 1;
                }
                out.push_str(&lookup(&text[i + 1..end]).unwrap_or_else(|| text[i..end].into()));
                i = end;
            }
            _ => {
                let c = text[i..].chars().next().unwrap();
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    out
}
