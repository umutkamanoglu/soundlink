use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager};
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
}

impl HotkeyRegistry {
    pub fn new() -> Self {
        let manager = GlobalHotKeyManager::new().ok();
        Self {
            manager,
            id_to_action: HashMap::new(),
        }
    }

    pub fn clear_and_register(&mut self, bindings: Vec<(String, HotkeyAction)>) {
        self.id_to_action.clear();
        let Some(manager) = self.manager.as_mut() else {
            return;
        };

        for (combo, action) in bindings {
            if let Some(hk) = parse_hotkey(&combo) {
                if manager.register(hk).is_ok() {
                    self.id_to_action.insert(hk.id(), action);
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
}
