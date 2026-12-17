#[cfg(windows)]
mod windows_impl;

use allophone_protocol::DesktopAction;
use anyhow::Result;

/// Platform abstraction for executing desktop OS actions.
pub trait ActionExecutor: Send + Sync {
    fn execute(&self, action: &DesktopAction) -> Result<()>;
}

/// Safe dry-run executor used in Practice Mode and automated tests.
#[derive(Debug, Default)]
pub struct DryRunExecutor;

impl ActionExecutor for DryRunExecutor {
    fn execute(&self, action: &DesktopAction) -> Result<()> {
        tracing::info!(?action, "[practice-mode] Simulated desktop action");
        Ok(())
    }
}

/// Returns the native OS executor on Windows, or a safe dry-run fallback on other targets.
pub fn platform_executor() -> Box<dyn ActionExecutor> {
    #[cfg(windows)]
    {
        Box::new(windows_impl::WindowsSendInputExecutor)
    }
    #[cfg(not(windows))]
    {
        Box::new(DryRunExecutor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allophone_protocol::KeyModifier;

    #[test]
    fn dry_run_executes_all_action_variants() {
        let exec = DryRunExecutor;
        let actions = [
            DesktopAction::LeftClick,
            DesktopAction::DoubleClick,
            DesktopAction::RightClick,
            DesktopAction::Scroll { delta_y: -240 },
            DesktopAction::KeyPress {
                key: "Enter".into(),
            },
            DesktopAction::KeyCombo {
                modifiers: vec![KeyModifier::Ctrl],
                key: "C".into(),
            },
            DesktopAction::TypeText {
                text: "Hello".into(),
            },
            DesktopAction::UndoLast,
            DesktopAction::PauseListening,
            DesktopAction::ConfirmPending,
            DesktopAction::CancelPending,
        ];
        for action in &actions {
            exec.execute(action).unwrap();
        }
    }
}
