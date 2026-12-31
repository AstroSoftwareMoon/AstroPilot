//! A simulated desktop: nothing real is captured or posted. Used by
//! `astropilot demo`, `--fake` and the tests. Typing changes the picture, so
//! the screen-settle logic behaves as it does on a real screen.

use astropilot_core::frame::{demo_desktop, demo_targets};
use astropilot_core::grammar::Command;
use astropilot_core::{Element, Executor, Frame, Mode, Screen};
use async_trait::async_trait;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct DemoState {
    pub typed: String,
    pub log: Vec<String>,
}

#[derive(Clone)]
pub struct DemoScreen {
    pub state: Arc<Mutex<DemoState>>,
    pub width: u32,
    pub height: u32,
}

impl DemoScreen {
    pub fn new(state: Arc<Mutex<DemoState>>) -> Self {
        Self { state, width: 1280, height: 800 }
    }
}

#[async_trait]
impl Screen for DemoScreen {
    async fn capture(&self) -> anyhow::Result<Frame> {
        let typed = self.state.lock().unwrap().typed.clone();
        Frame::from_rgba(demo_desktop(self.width, self.height, &typed), self.width, self.height, (0, 0), self.width)
    }
    async fn elements(&self) -> Vec<Element> {
        let ((fx, fy), (bx, by)) = demo_targets(self.width, self.height);
        let typed = self.state.lock().unwrap().typed.clone();
        let el = |id, role: &str, name: &str, x, w| Element {
            id,
            role: role.into(),
            name: name.into(),
            rect: (x - w / 2, 220, w, 36),
            enabled: true,
            ..Default::default()
        };
        debug_assert!(fy == by && (220..256).contains(&fy));
        vec![Element { editable: true, value: Some(typed), ..el(1, "textfield", "Search", fx, 460) }, el(2, "button", "Search", bx, 150)]
    }
    fn front_app(&self) -> Option<String> {
        Some("Directory (demo)".into())
    }
}

pub struct DemoExecutor {
    pub state: Arc<Mutex<DemoState>>,
}

#[async_trait]
impl Executor for DemoExecutor {
    async fn execute(&self, cmd: &Command, _frame: &Frame, _mode: Mode) -> anyhow::Result<()> {
        let mut s = self.state.lock().unwrap();
        if let Command::Type { text } = cmd {
            s.typed.push_str(text);
        }
        if let Command::Press { keys } = cmd {
            if keys.last().map(|k| k == "a").unwrap_or(false) {
                s.typed.clear();
            }
        }
        s.log.push(cmd.to_line());
        Ok(())
    }
}
