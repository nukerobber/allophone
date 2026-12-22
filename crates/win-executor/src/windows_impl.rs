use std::mem::size_of;

use allophone_protocol::{DesktopAction, KeyModifier};
use anyhow::{anyhow, Result};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY,
    VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11, VK_F12,
    VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};

use crate::ActionExecutor;

/// Native Windows action executor powered by Win32 `SendInput`.
pub struct WindowsSendInputExecutor;

impl ActionExecutor for WindowsSendInputExecutor {
    fn execute(&self, action: &DesktopAction) -> Result<()> {
        match action {
            DesktopAction::LeftClick => send_mouse_click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            DesktopAction::DoubleClick => {
                send_mouse_click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)?;
                std::thread::sleep(std::time::Duration::from_millis(45));
                send_mouse_click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
            }
            DesktopAction::RightClick => {
                send_mouse_click(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
            }
            DesktopAction::Scroll { delta_y } => send_mouse_wheel(*delta_y),
            DesktopAction::KeyPress { key } => {
                let vk = parse_virtual_key(key)?;
                send_inputs(&[key_down(vk), key_up(vk)])
            }
            DesktopAction::KeyCombo { modifiers, key } => {
                let vk = parse_virtual_key(key)?;
                let mod_vks: Vec<VIRTUAL_KEY> = modifiers.iter().map(modifier_to_vk).collect();

                let mut seq = Vec::with_capacity(mod_vks.len() * 2 + 2);
                for &m in &mod_vks {
                    seq.push(key_down(m));
                }
                seq.push(key_down(vk));
                seq.push(key_up(vk));
                for &m in mod_vks.iter().rev() {
                    seq.push(key_up(m));
                }
                send_inputs(&seq)
            }
            DesktopAction::TypeText { text } => send_unicode_text(text),
            DesktopAction::UndoLast => {
                let seq = [
                    key_down(VK_CONTROL),
                    key_down(VIRTUAL_KEY(b'Z' as u16)),
                    key_up(VIRTUAL_KEY(b'Z' as u16)),
                    key_up(VK_CONTROL),
                ];
                send_inputs(&seq)
            }
            DesktopAction::PauseListening
            | DesktopAction::ConfirmPending
            | DesktopAction::CancelPending => Ok(()),
        }
    }
}

fn send_inputs(inputs: &[INPUT]) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent == 0 {
        return Err(anyhow!(
            "Win32 SendInput returned 0 (target window may be elevated via UIPI)"
        ));
    }
    Ok(())
}

fn send_mouse_click(
    down: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
    up: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
) -> Result<()> {
    let seq = [
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: down,
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: up,
                    ..Default::default()
                },
            },
        },
    ];
    send_inputs(&seq)
}

fn send_mouse_wheel(delta_y: i32) -> Result<()> {
    let seq = [INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                mouseData: delta_y as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                ..Default::default()
            },
        },
    }];
    send_inputs(&seq)
}

fn send_unicode_text(text: &str) -> Result<()> {
    let mut seq = Vec::new();
    for ch in text.chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            seq.push(key_down(VK_RETURN));
            seq.push(key_up(VK_RETURN));
            continue;
        }
        let mut buf = [0_u16; 2];
        for &mut unit in ch.encode_utf16(&mut buf) {
            seq.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        ..Default::default()
                    },
                },
            });
            seq.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            });
        }
    }
    send_inputs(&seq)
}

fn key_down(vk: VIRTUAL_KEY) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: KEYBD_EVENT_FLAGS(0),
                ..Default::default()
            },
        },
    }
}

fn key_up(vk: VIRTUAL_KEY) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: KEYEVENTF_KEYUP,
                ..Default::default()
            },
        },
    }
}

fn modifier_to_vk(m: &KeyModifier) -> VIRTUAL_KEY {
    match m {
        KeyModifier::Ctrl => VK_CONTROL,
        KeyModifier::Alt => VK_MENU,
        KeyModifier::Shift => VK_SHIFT,
        KeyModifier::Win => VK_LWIN,
    }
}

fn parse_virtual_key(name: &str) -> Result<VIRTUAL_KEY> {
    let normalized = name.trim().to_ascii_uppercase();
    if normalized.len() == 1 {
        let ch = normalized.as_bytes()[0];
        if ch.is_ascii_alphanumeric() {
            return Ok(VIRTUAL_KEY(ch as u16));
        }
    }
    let vk = match normalized.as_str() {
        "ENTER" | "RETURN" => VK_RETURN,
        "BACKSPACE" | "BACK" => VK_BACK,
        "TAB" => VK_TAB,
        "SPACE" => VK_SPACE,
        "ESC" | "ESCAPE" => VK_ESCAPE,
        "DELETE" | "DEL" => VK_DELETE,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "PAGEUP" | "PGUP" => VK_PRIOR,
        "PAGEDOWN" | "PGDN" => VK_NEXT,
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "F1" => VK_F1,
        "F2" => VK_F2,
        "F3" => VK_F3,
        "F4" => VK_F4,
        "F5" => VK_F5,
        "F6" => VK_F6,
        "F7" => VK_F7,
        "F8" => VK_F8,
        "F9" => VK_F9,
        "F10" => VK_F10,
        "F11" => VK_F11,
        "F12" => VK_F12,
        other => return Err(anyhow!("Unsupported virtual key name: {other}")),
    };
    Ok(vk)
}
