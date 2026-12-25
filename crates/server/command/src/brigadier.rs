//! Clean-room Brigadier command tree matching MC `26.3` `COMMANDS` (`0x10`) wire layout.

use solara_protocol::buf::PacketWriter;

/// MC `26.3` Brigadier node flags.
pub const NODE_ROOT: u8 = 0x00;
pub const NODE_LITERAL: u8 = 0x01;
pub const NODE_ARGUMENT: u8 = 0x02;
pub const NODE_EXECUTABLE: u8 = 0x04;
pub const NODE_REDIRECT: u8 = 0x08;

/// Subset of official MC `26.3` `Registries.COMMAND_ARGUMENT_TYPE` parser IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgParser {
    Bool,
    Float,
    Integer,
    StringWord,
    GreedyString,
    EntitySelector,
    BlockPos,
    ResourceLocation,
}

impl ArgParser {
    /// Writes `(parser_id, properties)` for MC `26.3` `COMMANDS` (`0x10`).
    pub fn write_to(self, w: &mut PacketWriter) {
        match self {
            Self::Bool => w.write_varint(0),
            Self::Float => {
                w.write_varint(1);
                w.write_u8(0); // unbounded
            }
            Self::Integer => {
                w.write_varint(3);
                w.write_u8(0); // unbounded
            }
            Self::StringWord => {
                w.write_varint(5);
                w.write_varint(0); // SINGLE_WORD
            }
            Self::GreedyString => {
                w.write_varint(5);
                w.write_varint(2); // GREEDY_PHRASE
            }
            Self::EntitySelector => {
                w.write_varint(6);
                w.write_u8(0); // multi-entity selector allowed
            }
            Self::BlockPos => w.write_varint(8),
            Self::ResourceLocation => w.write_varint(37),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrigadierNodeKind {
    Root,
    Literal(String),
    Argument { name: String, parser: ArgParser },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrigadierNode {
    pub kind: BrigadierNodeKind,
    pub children: Vec<usize>,
    pub executable: bool,
    pub redirect: Option<usize>,
}

/// Directed acyclic command graph serializable directly to MC `26.3` `COMMANDS` (`0x10`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrigadierTree {
    nodes: Vec<BrigadierNode>,
    root_index: usize,
}

impl Default for BrigadierTree {
    fn default() -> Self {
        Self::new()
    }
}

impl BrigadierTree {
    pub fn new() -> Self {
        Self {
            nodes: vec![BrigadierNode {
                kind: BrigadierNodeKind::Root,
                children: Vec::new(),
                executable: false,
                redirect: None,
            }],
            root_index: 0,
        }
    }

    pub fn nodes(&self) -> &[BrigadierNode] {
        &self.nodes
    }

    pub fn root_index(&self) -> usize {
        self.root_index
    }

    pub fn add_literal(&mut self, parent: usize, name: &str, executable: bool) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(BrigadierNode {
            kind: BrigadierNodeKind::Literal(name.to_string()),
            children: Vec::new(),
            executable,
            redirect: None,
        });
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(idx);
        }
        idx
    }

    pub fn add_argument(
        &mut self,
        parent: usize,
        name: &str,
        parser: ArgParser,
        executable: bool,
    ) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(BrigadierNode {
            kind: BrigadierNodeKind::Argument {
                name: name.to_string(),
                parser,
            },
            children: Vec::new(),
            executable,
            redirect: None,
        });
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(idx);
        }
        idx
    }

    /// Serializes the entire graph as MC `26.3` `ClientboundCommandsPacket` (`0x10`) payload.
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_varint(self.nodes.len() as i32);
        for node in &self.nodes {
            let mut flags = match node.kind {
                BrigadierNodeKind::Root => NODE_ROOT,
                BrigadierNodeKind::Literal(_) => NODE_LITERAL,
                BrigadierNodeKind::Argument { .. } => NODE_ARGUMENT,
            };
            if node.executable {
                flags |= NODE_EXECUTABLE;
            }
            if node.redirect.is_some() {
                flags |= NODE_REDIRECT;
            }
            w.write_u8(flags);
            w.write_varint(node.children.len() as i32);
            for &child in &node.children {
                w.write_varint(child as i32);
            }
            if let Some(redir) = node.redirect {
                w.write_varint(redir as i32);
            }
            match &node.kind {
                BrigadierNodeKind::Root => {}
                BrigadierNodeKind::Literal(lit) => w.write_string(lit),
                BrigadierNodeKind::Argument { name, parser } => {
                    w.write_string(name);
                    parser.write_to(&mut w);
                }
            }
        }
        w.write_varint(self.root_index as i32);
        w.into_inner()
    }

    /// Returns root literal command names registered in the tree.
    pub fn root_literals(&self) -> Vec<&str> {
        let Some(root) = self.nodes.get(self.root_index) else {
            return Vec::new();
        };
        root.children
            .iter()
            .filter_map(|&idx| match self.nodes.get(idx)?.kind {
                BrigadierNodeKind::Literal(ref s) => Some(s.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// Builds the full default MC `26.3` Solara-Server Brigadier command tree.
pub fn build_default_brigadier_tree() -> BrigadierTree {
    let mut tree = BrigadierTree::new();
    let r = tree.root_index();

    for spec in crate::BUILTIN_COMMANDS {
        let lit = tree.add_literal(r, spec.name, true);
        if !spec.arg_hints.is_empty() {
            for &hint in spec.arg_hints {
                tree.add_literal(lit, hint, true);
            }
        } else if spec.completes_players {
            tree.add_argument(lit, "targets", ArgParser::EntitySelector, true);
        }
    }

    // Scoreboard sub-tree
    let sb = tree.add_literal(r, "scoreboard", false);
    let obj = tree.add_literal(sb, "objectives", false);
    let obj_add = tree.add_literal(obj, "add", false);
    let obj_name = tree.add_argument(obj_add, "objective", ArgParser::StringWord, false);
    tree.add_argument(obj_name, "criterion", ArgParser::StringWord, true);
    let obj_setdisp = tree.add_literal(obj, "setdisplay", false);
    let slot = tree.add_argument(obj_setdisp, "slot", ArgParser::StringWord, true);
    tree.add_argument(slot, "objective", ArgParser::StringWord, true);
    let ply = tree.add_literal(sb, "players", false);
    for act in ["set", "add", "remove"] {
        let a = tree.add_literal(ply, act, false);
        let t = tree.add_argument(a, "targets", ArgParser::EntitySelector, false);
        let o = tree.add_argument(t, "objective", ArgParser::StringWord, false);
        tree.add_argument(o, "score", ArgParser::Integer, true);
    }

    // Team sub-tree
    let team = tree.add_literal(r, "team", false);
    for act in ["add", "remove", "empty"] {
        let a = tree.add_literal(team, act, false);
        tree.add_argument(a, "team", ArgParser::StringWord, true);
    }
    let join = tree.add_literal(team, "join", false);
    let jt = tree.add_argument(join, "team", ArgParser::StringWord, true);
    tree.add_argument(jt, "members", ArgParser::EntitySelector, true);

    // Bossbar sub-tree
    let bb = tree.add_literal(r, "bossbar", false);
    let bb_add = tree.add_literal(bb, "add", false);
    let bb_id = tree.add_argument(bb_add, "id", ArgParser::ResourceLocation, false);
    tree.add_argument(bb_id, "name", ArgParser::GreedyString, true);
    let bb_set = tree.add_literal(bb, "set", false);
    let bbs_id = tree.add_argument(bb_set, "id", ArgParser::ResourceLocation, false);
    let bbs_val = tree.add_literal(bbs_id, "value", false);
    tree.add_argument(bbs_val, "value", ArgParser::Integer, true);

    // Title sub-tree
    let title = tree.add_literal(r, "title", false);
    let tt = tree.add_argument(title, "targets", ArgParser::EntitySelector, false);
    for sub in ["title", "subtitle", "actionbar"] {
        let s = tree.add_literal(tt, sub, false);
        tree.add_argument(s, "text", ArgParser::GreedyString, true);
    }
    tree.add_literal(tt, "clear", true);
    let times = tree.add_literal(tt, "times", false);
    let fi = tree.add_argument(times, "fadeIn", ArgParser::Integer, false);
    let st = tree.add_argument(fi, "stay", ArgParser::Integer, false);
    tree.add_argument(st, "fadeOut", ArgParser::Integer, true);

    // Worldborder sub-tree
    let wb = tree.add_literal(r, "worldborder", false);
    let wb_set = tree.add_literal(wb, "set", false);
    let wb_d = tree.add_argument(wb_set, "distance", ArgParser::Float, true);
    tree.add_argument(wb_d, "time", ArgParser::Integer, true);
    let wb_center = tree.add_literal(wb, "center", false);
    tree.add_argument(wb_center, "pos", ArgParser::BlockPos, true);
    tree.add_literal(wb, "get", true);

    // Phase 36: Reload / Function / Datapack sub-trees
    tree.add_literal(r, "reload", true);
    let func = tree.add_literal(r, "function", false);
    tree.add_argument(func, "name", ArgParser::ResourceLocation, true);
    let dp = tree.add_literal(r, "datapack", false);
    tree.add_literal(dp, "list", true);
    for act in ["enable", "disable"] {
        let a = tree.add_literal(dp, act, false);
        tree.add_argument(a, "name", ArgParser::StringWord, true);
    }

    tree
}
