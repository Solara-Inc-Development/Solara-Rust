//! Phase 35 Command Block & Structure Block entities for creative/map-making servers.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CommandBlockMode {
    #[default]
    Impulse,
    Chain,
    Repeat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandBlockEntity {
    pub mode: CommandBlockMode,
    pub command: String,
    pub conditional: bool,
    pub always_active: bool,
    pub track_output: bool,
    pub powered: bool,
    pub success_count: i32,
    pub last_output: String,
}

impl Default for CommandBlockEntity {
    fn default() -> Self {
        Self {
            mode: CommandBlockMode::Impulse,
            command: String::new(),
            conditional: false,
            always_active: false,
            track_output: true,
            powered: false,
            success_count: 0,
            last_output: String::new(),
        }
    }
}

impl CommandBlockEntity {
    /// Returns `true` if this block should execute its command on the current tick/pulse.
    pub fn should_execute(&self, prev_powered: bool, prev_succeeded: bool) -> bool {
        if self.command.trim().is_empty() {
            return false;
        }
        if self.conditional && !prev_succeeded {
            return false;
        }
        let active = self.always_active || self.powered;
        match self.mode {
            CommandBlockMode::Impulse => active && !prev_powered,
            CommandBlockMode::Repeat => active,
            CommandBlockMode::Chain => active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StructureBlockMode {
    #[default]
    Save,
    Load,
    Corner,
    Data,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructureSnapshot {
    pub name: String,
    pub size: [u8; 3],
    pub blocks: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructureBlockEntity {
    pub mode: StructureBlockMode,
    pub name: String,
    pub offset: [i32; 3],
    pub size: [u8; 3],
    pub include_entities: bool,
    pub integrity_percent: u8,
}

impl Default for StructureBlockEntity {
    fn default() -> Self {
        Self {
            mode: StructureBlockMode::Save,
            name: String::new(),
            offset: [0, 1, 0],
            size: [1, 1, 1],
            include_entities: false,
            integrity_percent: 100,
        }
    }
}

impl StructureBlockEntity {
    pub const MAX_SIZE: u8 = 48;

    pub fn set_size(&mut self, sx: u8, sy: u8, sz: u8) {
        self.size = [
            sx.clamp(1, Self::MAX_SIZE),
            sy.clamp(1, Self::MAX_SIZE),
            sz.clamp(1, Self::MAX_SIZE),
        ];
    }

    pub fn save_region(
        &self,
        mut read_block: impl FnMut(i32, i32, i32) -> u32,
    ) -> StructureSnapshot {
        let [sx, sy, sz] = [
            self.size[0].min(Self::MAX_SIZE),
            self.size[1].min(Self::MAX_SIZE),
            self.size[2].min(Self::MAX_SIZE),
        ];
        let mut blocks = Vec::with_capacity(usize::from(sx) * usize::from(sy) * usize::from(sz));
        for dy in 0..i32::from(sy) {
            for dz in 0..i32::from(sz) {
                for dx in 0..i32::from(sx) {
                    let (Some(x), Some(y), Some(z)) = (
                        self.offset[0].checked_add(dx),
                        self.offset[1].checked_add(dy),
                        self.offset[2].checked_add(dz),
                    ) else {
                        blocks.push(0);
                        continue;
                    };
                    blocks.push(read_block(x, y, z));
                }
            }
        }
        StructureSnapshot {
            name: self.name.clone(),
            size: [sx, sy, sz],
            blocks,
        }
    }

    pub fn load_region(
        &self,
        snap: &StructureSnapshot,
        mut write_block: impl FnMut(i32, i32, i32, u32),
    ) -> usize {
        let [sx, sy, sz] = [
            snap.size[0].min(Self::MAX_SIZE),
            snap.size[1].min(Self::MAX_SIZE),
            snap.size[2].min(Self::MAX_SIZE),
        ];
        let mut idx = 0usize;
        'outer: for dy in 0..i32::from(sy) {
            for dz in 0..i32::from(sz) {
                for dx in 0..i32::from(sx) {
                    let Some(&state) = snap.blocks.get(idx) else {
                        break 'outer;
                    };
                    if let (Some(x), Some(y), Some(z)) = (
                        self.offset[0].checked_add(dx),
                        self.offset[1].checked_add(dy),
                        self.offset[2].checked_add(dz),
                    ) {
                        write_block(x, y, z, state);
                    }
                    idx += 1;
                }
            }
        }
        idx
    }
}
