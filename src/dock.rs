//! Side panels: two docks, left and right, around the main area. Each dock
//! holds some panels and shows one at a time. Panels can move between docks;
//! the layout is saved with the rest of the app state.

use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelKind {
    Sessions,
    Files,
    Diff,
    Terminal,
    Sidecar,
}

impl PanelKind {
    pub const ALL: [PanelKind; 5] = [
        PanelKind::Sessions,
        PanelKind::Files,
        PanelKind::Diff,
        PanelKind::Terminal,
        PanelKind::Sidecar,
    ];

    fn key(self) -> &'static str {
        match self {
            PanelKind::Sessions => "sessions",
            PanelKind::Files => "files",
            PanelKind::Diff => "diff",
            PanelKind::Terminal => "terminal",
            PanelKind::Sidecar => "sidecar",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockSide {
    Left,
    Right,
}

impl DockSide {
    fn key(self) -> &'static str {
        match self {
            DockSide::Left => "left",
            DockSide::Right => "right",
        }
    }

    pub fn min_width(self) -> f32 {
        match self {
            DockSide::Left => 200.,
            DockSide::Right => 280.,
        }
    }

    pub fn max_width(self) -> f32 {
        match self {
            DockSide::Left => 480.,
            DockSide::Right => 960.,
        }
    }
}

pub struct Dock {
    pub panels: Vec<PanelKind>,
    pub active: Option<PanelKind>,
    pub open: bool,
    pub width: f32,
}

impl Dock {
    fn fix_active(&mut self) {
        if !self.active.is_some_and(|kind| self.panels.contains(&kind)) {
            self.active = self.panels.first().copied();
        }
    }
}

pub struct Docks {
    pub left: Dock,
    pub right: Dock,
}

impl Default for Docks {
    /// Projects on the left as before; files and changes on the right,
    /// closed until asked for.
    fn default() -> Self {
        Self {
            left: Dock {
                panels: vec![PanelKind::Sessions],
                active: Some(PanelKind::Sessions),
                open: true,
                width: 272.,
            },
            right: Dock {
                panels: vec![
                    PanelKind::Files,
                    PanelKind::Diff,
                    PanelKind::Terminal,
                    PanelKind::Sidecar,
                ],
                active: Some(PanelKind::Files),
                open: false,
                width: 360.,
            },
        }
    }
}

impl Docks {
    pub fn dock(&self, side: DockSide) -> &Dock {
        match side {
            DockSide::Left => &self.left,
            DockSide::Right => &self.right,
        }
    }

    pub fn dock_mut(&mut self, side: DockSide) -> &mut Dock {
        match side {
            DockSide::Left => &mut self.left,
            DockSide::Right => &mut self.right,
        }
    }

    pub fn side_of(&self, kind: PanelKind) -> DockSide {
        if self.left.panels.contains(&kind) {
            DockSide::Left
        } else {
            DockSide::Right
        }
    }

    pub fn to_json(&self) -> Value {
        let dock = |dock: &Dock| {
            json!({
                "panels": dock.panels.iter().map(|kind| kind.key()).collect::<Vec<_>>(),
                "active": dock.active.map(PanelKind::key),
                "open": dock.open,
                "width": dock.width,
            })
        };
        json!({ "left": dock(&self.left), "right": dock(&self.right) })
    }

    /// Reads a saved layout. Unknown panels are dropped and panels missing
    /// from it (added in a newer version) go where the default puts them.
    pub fn from_json(value: &Value) -> Self {
        let mut docks = Docks::default();
        if !value.is_object() {
            return docks;
        }
        let mut placed = Vec::new();
        for side in [DockSide::Left, DockSide::Right] {
            let saved = &value[side.key()];
            let dock = docks.dock_mut(side);
            dock.panels = saved["panels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|key| PanelKind::from_key(key.as_str()?))
                .filter(|kind| !placed.contains(kind))
                .collect();
            placed.extend(dock.panels.iter().copied());
            dock.active = saved["active"].as_str().and_then(PanelKind::from_key);
            if let Some(open) = saved["open"].as_bool() {
                dock.open = open;
            }
            if let Some(width) = saved["width"].as_f64() {
                dock.width = (width as f32).clamp(side.min_width(), side.max_width());
            }
        }
        let defaults = Docks::default();
        for kind in PanelKind::ALL {
            if !placed.contains(&kind) {
                docks.dock_mut(defaults.side_of(kind)).panels.push(kind);
            }
        }
        docks.left.fix_active();
        docks.right.fix_active();
        docks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_round_trips() {
        let mut docks = Docks::default();
        docks.left.open = false;
        docks.right.open = true;
        docks.right.width = 480.;
        let restored = Docks::from_json(&docks.to_json());
        assert!(!restored.left.open);
        assert!(restored.right.open);
        assert_eq!(restored.right.width, 480.);
    }

    #[test]
    fn missing_and_duplicate_panels_are_fixed() {
        let saved = json!({
            "left": { "panels": ["files", "bogus"], "active": "diff", "open": true },
            "right": { "panels": ["files"], "open": false },
        });
        let docks = Docks::from_json(&saved);
        assert_eq!(
            docks.left.panels,
            vec![PanelKind::Files, PanelKind::Sessions]
        );
        assert_eq!(docks.left.active, Some(PanelKind::Files));
        assert_eq!(
            docks.right.panels,
            vec![PanelKind::Diff, PanelKind::Terminal, PanelKind::Sidecar]
        );
        assert_eq!(docks.right.active, Some(PanelKind::Diff));
    }
}
