//! Keyboard shortcuts.
//!
//! Defaults match the specification. Every binding can be overridden through the
//! `shortcuts` map in `settings.json` (e.g. `"open_folder": "Ctrl+Shift+O"`); an in-app
//! shortcut editor is planned. Invalid override strings are ignored.

use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Command {
    Open,
    OpenFolder,
    Save,
    SaveAs,
    Undo,
    Redo,
    CopyImage,
    Prev,
    Next,
    ZoomIn,
    ZoomOut,
    FitToWindow,
    ActualSize,
    RotateCw,
    ToggleEditor,
    ToggleProperties,
    ToggleFullscreen,
    Slideshow,
    Escape,
}

impl Command {
    pub const ALL: [Command; 19] = [
        Command::Open,
        Command::OpenFolder,
        Command::Save,
        Command::SaveAs,
        Command::Undo,
        Command::Redo,
        Command::CopyImage,
        Command::Prev,
        Command::Next,
        Command::ZoomIn,
        Command::ZoomOut,
        Command::FitToWindow,
        Command::ActualSize,
        Command::RotateCw,
        Command::ToggleEditor,
        Command::ToggleProperties,
        Command::ToggleFullscreen,
        Command::Slideshow,
        Command::Escape,
    ];

    /// Stable identifier used in `settings.json`.
    pub fn id(self) -> &'static str {
        match self {
            Command::Open => "open",
            Command::OpenFolder => "open_folder",
            Command::Save => "save",
            Command::SaveAs => "save_as",
            Command::Undo => "undo",
            Command::Redo => "redo",
            Command::CopyImage => "copy_image",
            Command::Prev => "previous",
            Command::Next => "next",
            Command::ZoomIn => "zoom_in",
            Command::ZoomOut => "zoom_out",
            Command::FitToWindow => "fit_to_window",
            Command::ActualSize => "actual_size",
            Command::RotateCw => "rotate_cw",
            Command::ToggleEditor => "toggle_editor",
            Command::ToggleProperties => "toggle_properties",
            Command::ToggleFullscreen => "fullscreen",
            Command::Slideshow => "slideshow",
            Command::Escape => "escape",
        }
    }

    pub fn loc_key(self) -> String {
        format!("cmd.{}", self.id())
    }

    /// Single-key shortcuts must not fire while a text box has focus.
    pub fn is_plain_key(s: &KeyboardShortcut) -> bool {
        !s.modifiers.ctrl && !s.modifiers.alt && !s.modifiers.command && !s.modifiers.mac_cmd
    }
}

fn ctrl() -> Modifiers {
    Modifiers::COMMAND
}

/// Built-in bindings (a command may have several, e.g. `+` and `=`).
pub fn default_bindings() -> Vec<(Command, KeyboardShortcut)> {
    use Command::*;
    let none = Modifiers::NONE;
    vec![
        (Open, KeyboardShortcut::new(ctrl(), Key::O)),
        (
            OpenFolder,
            KeyboardShortcut::new(ctrl().plus(Modifiers::SHIFT), Key::O),
        ),
        (Save, KeyboardShortcut::new(ctrl(), Key::S)),
        (
            SaveAs,
            KeyboardShortcut::new(ctrl().plus(Modifiers::SHIFT), Key::S),
        ),
        (Undo, KeyboardShortcut::new(ctrl(), Key::Z)),
        (Redo, KeyboardShortcut::new(ctrl(), Key::Y)),
        (
            Redo,
            KeyboardShortcut::new(ctrl().plus(Modifiers::SHIFT), Key::Z),
        ),
        (CopyImage, KeyboardShortcut::new(ctrl(), Key::C)),
        (Prev, KeyboardShortcut::new(none, Key::ArrowLeft)),
        (Next, KeyboardShortcut::new(none, Key::ArrowRight)),
        (ZoomIn, KeyboardShortcut::new(none, Key::Plus)),
        (ZoomIn, KeyboardShortcut::new(none, Key::Equals)),
        (ZoomOut, KeyboardShortcut::new(none, Key::Minus)),
        (FitToWindow, KeyboardShortcut::new(ctrl(), Key::Num0)),
        (ActualSize, KeyboardShortcut::new(ctrl(), Key::Num1)),
        (RotateCw, KeyboardShortcut::new(ctrl(), Key::R)),
        (ToggleEditor, KeyboardShortcut::new(ctrl(), Key::E)),
        (
            ToggleProperties,
            KeyboardShortcut::new(Modifiers::ALT, Key::Enter),
        ),
        (ToggleFullscreen, KeyboardShortcut::new(none, Key::F11)),
        (Slideshow, KeyboardShortcut::new(none, Key::F5)),
        (Escape, KeyboardShortcut::new(none, Key::Escape)),
    ]
}

/// Parses strings such as `Ctrl+Shift+O`, `Alt+Enter`, `F11`, `Left`.
pub fn parse_shortcut(s: &str) -> Option<KeyboardShortcut> {
    let mut mods = Modifiers::NONE;
    let mut key: Option<Key> = None;
    for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" | "command" => mods = mods.plus(Modifiers::COMMAND),
            "shift" => mods = mods.plus(Modifiers::SHIFT),
            "alt" | "option" => mods = mods.plus(Modifiers::ALT),
            other => {
                if key.is_some() {
                    return None;
                }
                key = Some(match other {
                    "left" => Key::ArrowLeft,
                    "right" => Key::ArrowRight,
                    "up" => Key::ArrowUp,
                    "down" => Key::ArrowDown,
                    "plus" | "+" => Key::Plus,
                    "minus" | "-" => Key::Minus,
                    "esc" => Key::Escape,
                    _ => {
                        let mut c = other.chars();
                        let cap: String = c
                            .next()
                            .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                            .unwrap_or_default();
                        Key::from_name(&cap).or_else(|| Key::from_name(part))?
                    }
                });
            }
        }
    }
    key.map(|k| KeyboardShortcut::new(mods, k))
}

/// Bindings after applying user overrides (an override replaces *all* defaults of that command).
pub fn bindings_with_overrides(
    overrides: &BTreeMap<String, String>,
) -> Vec<(Command, KeyboardShortcut)> {
    let mut out = default_bindings();
    for cmd in Command::ALL {
        if let Some(sc) = overrides.get(cmd.id()).and_then(|s| parse_shortcut(s)) {
            out.retain(|(c, _)| *c != cmd);
            out.push((cmd, sc));
        }
    }
    // More specific shortcuts (more modifiers) first, so Ctrl+Shift+O wins over Ctrl+O.
    out.sort_by_key(|(_, s)| {
        std::cmp::Reverse(
            [
                s.modifiers.ctrl,
                s.modifiers.shift,
                s.modifiers.alt,
                s.modifiers.command,
            ]
            .iter()
            .filter(|b| **b)
            .count(),
        )
    });
    out
}

pub fn format_shortcut(s: &KeyboardShortcut) -> String {
    let mut parts: Vec<String> = Vec::new();
    if s.modifiers.command || s.modifiers.ctrl {
        parts.push("Ctrl".into());
    }
    if s.modifiers.alt {
        parts.push("Alt".into());
    }
    if s.modifiers.shift {
        parts.push("Shift".into());
    }
    parts.push(match s.logical_key {
        Key::ArrowLeft => "Left Arrow".to_string(),
        Key::ArrowRight => "Right Arrow".to_string(),
        Key::Plus | Key::Equals => "+".to_string(),
        Key::Minus => "-".to_string(),
        Key::Num0 => "0".to_string(),
        Key::Num1 => "1".to_string(),
        k => k.name().to_string(),
    });
    parts.join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_shortcuts() {
        let s = parse_shortcut("Ctrl+Shift+O").unwrap();
        assert_eq!(s.logical_key, Key::O);
        assert!(s.modifiers.shift && s.modifiers.command);
        assert_eq!(parse_shortcut("F11").unwrap().logical_key, Key::F11);
        assert_eq!(
            parse_shortcut("alt+enter").unwrap().modifiers,
            Modifiers::ALT
        );
        assert_eq!(parse_shortcut("Left").unwrap().logical_key, Key::ArrowLeft);
        assert!(parse_shortcut("Ctrl+").is_none());
        assert!(parse_shortcut("A+B").is_none());
        assert!(parse_shortcut("nonsense-key").is_none());
    }

    #[test]
    fn defaults_cover_the_whole_specification() {
        let b = default_bindings();
        for cmd in Command::ALL {
            assert!(
                b.iter().any(|(c, _)| *c == cmd),
                "no default binding for {cmd:?}"
            );
        }
        // No two commands share a shortcut.
        for (i, (c1, s1)) in b.iter().enumerate() {
            for (c2, s2) in b.iter().skip(i + 1) {
                if s1 == s2 {
                    assert_eq!(c1, c2, "duplicate shortcut {s1:?}");
                }
            }
        }
    }

    #[test]
    fn overrides_replace_defaults_and_bad_values_are_ignored() {
        let mut o = BTreeMap::new();
        o.insert("fullscreen".to_string(), "F10".to_string());
        o.insert("slideshow".to_string(), "not a shortcut ++".to_string());
        let b = bindings_with_overrides(&o);
        let fs: Vec<_> = b
            .iter()
            .filter(|(c, _)| *c == Command::ToggleFullscreen)
            .collect();
        assert_eq!(fs.len(), 1);
        assert_eq!(fs[0].1.logical_key, Key::F10);
        assert!(
            b.iter()
                .any(|(c, s)| *c == Command::Slideshow && s.logical_key == Key::F5)
        );
    }

    #[test]
    fn specific_shortcuts_sort_first() {
        let b = bindings_with_overrides(&BTreeMap::new());
        let i_open = b.iter().position(|(c, _)| *c == Command::Open).unwrap();
        let i_folder = b
            .iter()
            .position(|(c, _)| *c == Command::OpenFolder)
            .unwrap();
        assert!(i_folder < i_open);
    }

    #[test]
    fn formatting() {
        assert_eq!(
            format_shortcut(&parse_shortcut("Ctrl+Shift+S").unwrap()),
            "Ctrl + Shift + S"
        );
        assert_eq!(
            format_shortcut(&parse_shortcut("Left").unwrap()),
            "Left Arrow"
        );
    }
}
