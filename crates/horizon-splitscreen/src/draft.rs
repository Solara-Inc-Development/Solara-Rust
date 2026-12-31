//! Mutable splitscreen setup draft model (monitors, windows, placements, and validation warnings).

use crate::tiling::{View, ordered, place_ordered};
use winit::dpi::PhysicalSize;

/// Default logical dimensions of a newly opened free window.
pub const NEW_WINDOW: [f64; 2] = [854.0, 480.0];

/// Cascading offset (logical pixels) so newly opened free windows do not stack identically.
pub fn cascade(number: u8) -> f64 {
    f64::from(number.saturating_sub(2) % 6) * 32.0
}

/// Display monitor reported by the windowing system.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub at: [i32; 2],
    pub size: [u32; 2],
    pub scale: f64,
}

impl Monitor {
    /// Monitor rectangle in desktop placement coordinates (`[x, y, width, height]`).
    pub fn desktop(&self) -> [f64; 4] {
        let divisor = if cfg!(target_os = "macos") && self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        };
        [
            f64::from(self.at[0]) / divisor,
            f64::from(self.at[1]) / divisor,
            f64::from(self.size[0]) / divisor,
            f64::from(self.size[1]) / divisor,
        ]
    }
}

/// Placement policy for a splitscreen window.
#[derive(Clone, Debug, PartialEq)]
pub enum Placement {
    /// Standard window with optional recorded desktop origin and physical size.
    Free(Option<([i32; 2], [u32; 2])>),
    /// Borderless window covering the named monitor.
    Fill(String),
}

/// One configured window slot (`number == 1` is always the primary window).
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub number: u8,
    pub placement: Placement,
}

/// Destination target when moving a player on the Setup screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Window(u8),
    New,
    Fill(String),
}

/// Validation warning shown before applying a draft arrangement.
#[derive(Clone, Debug, PartialEq)]
pub enum Warning {
    Empty(u8),
    Unplugged(u8, String),
    OnWindow1(u8),
}

/// Uncommitted splitscreen window & player assignment draft.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub windows: Vec<Window>,
    pub players: Vec<u8>,
    pub two: u8,
    pub three: u8,
    pub order: Vec<usize>,
}

impl Draft {
    /// Initializes a draft with every player sharing Window 1.
    pub fn everyone_here(players: usize, window1: Placement, two: u8, three: u8) -> Self {
        Self {
            windows: vec![Window {
                number: 1,
                placement: window1,
            }],
            players: vec![1; players],
            two,
            three,
            order: Vec::new(),
        }
    }

    /// Swaps players `i` and `j`, trading both their assigned windows and relative slot order.
    pub fn swap(&mut self, i: usize, j: usize) {
        let count = self.players.len();
        if i >= count || j >= count || i == j {
            return;
        }
        self.players.swap(i, j);
        let mut perm = ordered(&self.order, count);
        if let (Some(a), Some(b)) = (
            perm.iter().position(|&p| p == i),
            perm.iter().position(|&p| p == j),
        ) {
            perm.swap(a, b);
        }
        self.order = perm;
    }

    /// Moves player `i` to position `k` among the players sharing its window.
    pub fn put_at(&mut self, i: usize, k: usize) {
        let count = self.players.len();
        if i >= count {
            return;
        }
        let target_win = self.players[i];
        let mut perm: Vec<usize> = ordered(&self.order, count)
            .into_iter()
            .filter(|&p| p != i)
            .collect();
        let peers: Vec<usize> = perm
            .iter()
            .copied()
            .filter(|&p| self.players[p] == target_win)
            .collect();
        let insert_idx = match peers.get(k) {
            Some(peer) => perm.iter().position(|p| p == peer).unwrap_or(perm.len()),
            None => peers
                .last()
                .and_then(|peer| perm.iter().position(|p| p == peer))
                .map_or(perm.len(), |idx| idx + 1),
        };
        perm.insert(insert_idx, i);
        self.order = perm;
    }

    /// Lists all players other than `i` assigned to window `number`, in display order.
    pub fn sharing(&self, i: usize, number: u8) -> Vec<usize> {
        ordered(&self.order, self.players.len())
            .into_iter()
            .filter(|&p| p != i && self.players[p] == number)
            .collect()
    }

    /// Allocates and appends a new free window with the lowest unused window number (`>= 2`).
    pub fn add_window(&mut self) -> u8 {
        self.open_with(Placement::Free(None))
    }

    fn open_with(&mut self, placement: Placement) -> u8 {
        let number = (2..=u8::MAX)
            .find(|n| self.windows.iter().all(|w| w.number != *n))
            .unwrap_or(u8::MAX);
        self.windows.push(Window { number, placement });
        number
    }

    /// Assigns player `i` to `spot`, opening a new window when requested.
    pub fn place_player(&mut self, i: usize, spot: Spot) {
        if i >= self.players.len() {
            return;
        }
        let number = match spot {
            Spot::Window(n) if self.windows.iter().any(|w| w.number == n) => n,
            Spot::Window(_) => return,
            Spot::New => self.add_window(),
            Spot::Fill(name) => self.open_with(Placement::Fill(name)),
        };
        self.players[i] = number;
    }

    /// Drops empty windows except Window 1 and any window numbers listed in `keep`.
    pub fn drop_empty(&mut self, keep: &[u8]) {
        let players = &self.players;
        self.windows
            .retain(|w| w.number == 1 || players.contains(&w.number) || keep.contains(&w.number));
    }

    /// Returns `true` when no player is assigned to window `number`.
    pub fn empty(&self, number: u8) -> bool {
        !self.players.contains(&number)
    }

    /// Collects non-blocking warnings for empty, unplugged, or Window-1-overlapping windows.
    pub fn warnings(&self, monitors: &[Monitor], main: &str) -> Vec<Warning> {
        let mut list = Vec::new();
        for win in &self.windows {
            if let Placement::Fill(name) = &win.placement
                && !monitors.iter().any(|m| &m.name == name)
            {
                list.push(Warning::Unplugged(win.number, name.clone()));
            } else if win.number != 1 && win.placement == Placement::Fill(main.to_owned()) {
                list.push(Warning::OnWindow1(win.number));
            } else if !self.players.contains(&win.number) {
                list.push(Warning::Empty(win.number));
            }
        }
        list
    }

    /// Resolves each window's desktop origin and physical size (`None` if redirected to Window 1).
    pub fn rects(&self, monitors: &[Monitor], main: &str) -> Vec<Option<([i32; 2], [u32; 2])>> {
        let primary = monitors
            .iter()
            .find(|m| m.name == main)
            .or_else(|| monitors.first());
        let default_rect = |number: u8| {
            let (desk, scale, px_to_desk) = primary.map_or(([0.0; 4], 1.0, 1.0), |m| {
                let d = m.desktop();
                (d, m.scale, d[2] / f64::from(m.size[0].max(1)))
            });
            let size = NEW_WINDOW.map(|v| (v * scale).round() as u32);
            let offset = cascade(number) * scale * px_to_desk;
            let x = desk[0] + (desk[2] - f64::from(size[0]) * px_to_desk) * 0.5 + offset;
            let y = desk[1] + (desk[3] - f64::from(size[1]) * px_to_desk) * 0.5 + offset;
            ([x as i32, y as i32], size)
        };

        self.windows
            .iter()
            .map(|win| {
                let resolved = match &win.placement {
                    Placement::Free(Some(rect)) => Some(*rect),
                    Placement::Free(None) => Some(default_rect(win.number)),
                    Placement::Fill(name) if win.number != 1 && name == main => None,
                    Placement::Fill(name) => monitors.iter().find(|m| &m.name == name).map(|m| {
                        let d = m.desktop();
                        ([d[0] as i32, d[1] as i32], m.size)
                    }),
                };
                if win.number == 1 {
                    resolved.or_else(|| Some(default_rect(1)))
                } else {
                    resolved
                }
            })
            .collect()
    }

    /// Computes preview viewports (indexed by player) matching the post-Apply tiling layout.
    pub fn preview(&self, monitors: &[Monitor], main: &str) -> Vec<View> {
        let rects = self.rects(monitors, main);
        let find_idx = |number: u8| self.windows.iter().position(|w| w.number == number);
        let win1 = find_idx(1).unwrap_or(0);
        let assigned: Vec<usize> = self
            .players
            .iter()
            .map(|&n| {
                find_idx(n)
                    .filter(|&i| rects.get(i).is_some_and(Option::is_some))
                    .unwrap_or(win1)
            })
            .collect();
        let sizes: Vec<PhysicalSize<u32>> = rects
            .iter()
            .map(|opt| {
                opt.map_or(PhysicalSize::new(1, 1), |(_, [w, h])| {
                    PhysicalSize::new(w, h)
                })
            })
            .collect();
        place_ordered(&assigned, &self.order, &sizes, self.two, self.three)
    }
}
