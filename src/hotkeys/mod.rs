use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager};
use gpui_kit::gpui::Keystroke;
use std::collections::HashMap;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyAction {
    StopAll,
    TogglePause,
    ToggleMicMute,
    TogglePassthrough,
    PlaySound(String),
}

pub struct HotkeyRegistry {
    manager: Option<GlobalHotKeyManager>,
    id_to_action: HashMap<u32, HotkeyAction>,
    registered_hotkeys: Vec<HotKey>,
}

impl HotkeyRegistry {
    pub fn new() -> Self {
        let manager = GlobalHotKeyManager::new().ok();
        Self {
            manager,
            id_to_action: HashMap::new(),
            registered_hotkeys: Vec::new(),
        }
    }

    pub fn clear_and_register(&mut self, bindings: Vec<(String, HotkeyAction)>) {
        self.id_to_action.clear();
        let Some(manager) = self.manager.as_mut() else {
            return;
        };

        if !self.registered_hotkeys.is_empty() {
            let _ = manager.unregister_all(&self.registered_hotkeys);
            self.registered_hotkeys.clear();
        }

        for (combo, action) in bindings {
            if let Some(hk) = parse_hotkey(&combo) {
                if manager.register(hk).is_ok() {
                    self.id_to_action.insert(hk.id(), action);
                    self.registered_hotkeys.push(hk);
                }
            }
        }
    }

    pub fn poll_actions(&self) -> Vec<HotkeyAction> {
        let mut actions = Vec::new();
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state == global_hotkey::HotKeyState::Pressed {
                if let Some(action) = self.id_to_action.get(&event.id) {
                    actions.push(action.clone());
                }
            }
        }
        actions
    }
}

pub fn format_gpui_keystroke(ks: &Keystroke) -> Option<String> {
    let raw_key = ks.key.trim();
    if raw_key.is_empty() {
        return None;
    }
    let lower = raw_key.to_lowercase();
    if matches!(
        lower.as_str(),
        "control" | "shift" | "alt" | "platform" | "meta" | "super"
    ) {
        return None;
    }

    let key_label = if lower.starts_with('f') && lower[1..].parse::<u8>().is_ok() {
        lower.to_uppercase()
    } else if lower == "space" {
        "Space".to_string()
    } else if lower.len() == 1 {
        lower.to_uppercase()
    } else {
        let mut chars = lower.chars();
        match chars.next() {
            Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            None => return None,
        }
    };

    if parse_code(&key_label.to_uppercase()).is_none() {
        return None;
    }

    let mut parts = Vec::new();
    if ks.modifiers.control {
        parts.push("Ctrl".to_string());
    }
    if ks.modifiers.shift {
        parts.push("Shift".to_string());
    }
    if ks.modifiers.alt {
        parts.push("Alt".to_string());
    }
    parts.push(key_label);
    Some(parts.join("+"))
}

pub fn parse_hotkey(combo: &str) -> Option<HotKey> {
    let parts: Vec<&str> = combo
        .split('+')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }

    let mut mods = Modifiers::empty();
    let mut key_code: Option<Code> = None;

    for (i, part) in parts.iter().enumerate() {
        let upper = part.to_uppercase();
        if i < parts.len() - 1 {
            match upper.as_str() {
                "CTRL" | "CONTROL" => mods |= Modifiers::CONTROL,
                "SHIFT" => mods |= Modifiers::SHIFT,
                "ALT" => mods |= Modifiers::ALT,
                "WIN" | "SUPER" | "META" => mods |= Modifiers::SUPER,
                _ => return None,
            }
        } else {
            key_code = parse_code(&upper);
        }
    }

    let code = key_code?;
    Some(HotKey::new(if mods.is_empty() { None } else { Some(mods) }, code))
}

fn parse_code(s: &str) -> Option<Code> {
    match s {
        "F1" => Some(Code::F1),
        "F2" => Some(Code::F2),
        "F3" => Some(Code::F3),
        "F4" => Some(Code::F4),
        "F5" => Some(Code::F5),
        "F6" => Some(Code::F6),
        "F7" => Some(Code::F7),
        "F8" => Some(Code::F8),
        "F9" => Some(Code::F9),
        "F10" => Some(Code::F10),
        "F11" => Some(Code::F11),
        "F12" => Some(Code::F12),
        "SPACE" => Some(Code::Space),
        "ESC" | "ESCAPE" => Some(Code::Escape),
        _ => {
            if s.len() == 1 {
                let ch = s.chars().next()?;
                if ch.is_ascii_alphabetic() {
                    let key_name = format!("Key{ch}");
                    return Code::from_str(&key_name).ok();
                }
                if ch.is_ascii_digit() {
                    let key_name = format!("Digit{ch}");
                    return Code::from_str(&key_name).ok();
                }
            }
            Code::from_str(s).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_hotkey_combos() {
        assert!(parse_hotkey("Ctrl+Shift+S").is_some());
        assert!(parse_hotkey("F9").is_some());
        assert!(parse_hotkey("Alt+1").is_some());
        assert!(parse_hotkey("").is_none());
    }

    #[test]
    fn formats_gpui_keystroke_to_hotkey_string() {
        let mut ks = Keystroke::parse("ctrl-shift-f1").expect("valid keystroke");
        assert_eq!(format_gpui_keystroke(&ks), Some("Ctrl+Shift+F1".to_string()));
        ks = Keystroke::parse("alt-1").expect("valid keystroke");
        assert_eq!(format_gpui_keystroke(&ks), Some("Alt+1".to_string()));
    }
}
