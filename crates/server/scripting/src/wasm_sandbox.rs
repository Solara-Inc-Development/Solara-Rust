//! Phase 37 pure-Rust, zero-C-dependency sandboxed WebAssembly (`.wasm`) binary validator
//! and fuel-metered MVP interpreter implementing `ServerPlugin`.
//!
//! Security invariants:
//! - Zero `.unwrap()`/`.expect()` on untrusted `.wasm` bytes.
//! - Hard caps on module size (`2 MiB`), linear memory pages (`16` = `1 MiB`), stack depth, and fuel.
//! - No arbitrary WASI or OS imports allowed (only explicitly allow-listed `solara` host symbols).

use server_api::{PermissionSet, PluginManifestV2, PluginMeta, RegionTickSummary, ServerPlugin};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use thiserror::Error;

pub const MAX_WASM_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_WASM_MEMORY_PAGES: u32 = 16;
pub const MAX_WASM_STACK_DEPTH: usize = 256;
pub const MAX_WASM_CALL_DEPTH: usize = 32;
pub const MAX_WASM_LOCALS: usize = 1024;
pub const WASM_PAGE_BYTES: usize = 65_536;
const MAX_WASM_TYPES: usize = 1024;
const MAX_WASM_FUNCTIONS: usize = 1024;
const MAX_WASM_EXPORTS: usize = 1024;
const MAX_WASM_PLUGINS: usize = 64;
const ALLOWED_SOLARA_IMPORTS: &[&str] = &["log", "get_tick"];

const WASM_MAGIC: [u8; 4] = [0x00, b'a', b's', b'm'];
const WASM_VERSION: [u8; 4] = [0x01, 0x00, 0x00, 0x00];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WasmError {
    #[error("WASM module exceeds max size ({0} bytes)")]
    ModuleTooLarge(usize),
    #[error("invalid WASM header magic or version")]
    InvalidHeader,
    #[error("truncated or malformed WASM binary: {0}")]
    Malformed(&'static str),
    #[error("memory limit exceeded ({requested} pages > {max} allowed)")]
    MemoryLimitExceeded { requested: u32, max: u32 },
    #[error("disallowed host import `{module}::{name}`")]
    DisallowedImport { module: String, name: String },
    #[error("missing exported function `{0}`")]
    MissingExport(String),
    #[error("WASM execution ran out of fuel")]
    OutOfFuel,
    #[error("WASM trap: {0}")]
    Trap(&'static str),
    #[error("I/O error: {0}")]
    Io(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FuncType {
    params: usize,
    results: usize,
}

/// Validated, sandboxed pure-Rust WebAssembly module.
#[derive(Debug, Clone)]
pub struct WasmModule {
    types: Vec<FuncType>,
    func_type_indices: Vec<usize>,
    exports: HashMap<String, usize>,
    bodies: Vec<(u32, Vec<u8>)>, // (extra_local_count, body_bytecode)
    initial_memory_pages: u32,
    max_memory_pages: u32,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self) -> Result<u8, WasmError> {
        let b = *self
            .bytes
            .get(self.pos)
            .ok_or(WasmError::Malformed("unexpected EOF"))?;
        self.pos += 1;
        Ok(b)
    }

    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], WasmError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(WasmError::Malformed("length overflow"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(WasmError::Malformed("unexpected EOF in slice"))?;
        self.pos = end;
        Ok(slice)
    }

    fn read_leb_u32(&mut self) -> Result<u32, WasmError> {
        let mut out = 0u32;
        let mut shift = 0u32;
        for i in 0..5 {
            let b = self.read_u8()?;
            if i == 4 && b > 0x0F {
                return Err(WasmError::Malformed("LEB128 u32 overflow"));
            }
            out |= u32::from(b & 0x7F) << shift;
            if (b & 0x80) == 0 {
                return Ok(out);
            }
            shift += 7;
        }
        Err(WasmError::Malformed("invalid LEB128 u32"))
    }

    fn read_leb_i32(&mut self) -> Result<i32, WasmError> {
        let mut out = 0i32;
        let mut shift = 0u32;
        for i in 0..5 {
            let b = self.read_u8()?;
            if i == 4 && b > 0x07 && !(0x78..=0x7F).contains(&b) {
                return Err(WasmError::Malformed("LEB128 i32 overflow"));
            }
            out |= i32::from(b & 0x7F) << shift;
            shift += 7;
            if (b & 0x80) == 0 {
                if shift < 32 && (b & 0x40) != 0 {
                    out |= !0i32 << shift;
                }
                return Ok(out);
            }
        }
        Err(WasmError::Malformed("invalid LEB128 i32"))
    }

    fn read_name(&mut self) -> Result<String, WasmError> {
        let len = self.read_leb_u32()? as usize;
        let raw = self.read_bytes(len)?;
        std::str::from_utf8(raw)
            .map(str::to_string)
            .map_err(|_| WasmError::Malformed("non-UTF8 name"))
    }
}

impl WasmModule {
    /// Parses and validates untrusted `.wasm` binary bytes against strict sandbox limits.
    pub fn parse(bytes: &[u8], max_memory_pages: u32) -> Result<Self, WasmError> {
        if bytes.len() > MAX_WASM_BYTES {
            return Err(WasmError::ModuleTooLarge(bytes.len()));
        }
        if bytes.len() < 8 || bytes[0..4] != WASM_MAGIC || bytes[4..8] != WASM_VERSION {
            return Err(WasmError::InvalidHeader);
        }
        let allowed_pages = max_memory_pages.min(MAX_WASM_MEMORY_PAGES);
        let mut cur = Cursor::new(&bytes[8..]);
        let mut types = Vec::new();
        let mut func_type_indices = Vec::new();
        let mut exports = HashMap::new();
        let mut bodies = Vec::new();
        let mut initial_memory_pages = 0u32;
        let mut max_declared_pages = 0u32;
        let mut seen_sections = 0u16;

        while cur.remaining() > 0 {
            let sec_id = cur.read_u8()?;
            if sec_id > 12 {
                return Err(WasmError::Malformed("invalid section id"));
            }
            if sec_id != 0 {
                let bit = 1u16 << sec_id;
                if (seen_sections & bit) != 0 {
                    return Err(WasmError::Malformed("duplicate WASM section"));
                }
                seen_sections |= bit;
            }
            let sec_len = cur.read_leb_u32()? as usize;
            let sec_bytes = cur.read_bytes(sec_len)?;
            let mut s = Cursor::new(sec_bytes);

            match sec_id {
                1 => {
                    // Type section
                    let count = s.read_leb_u32()? as usize;
                    if count > MAX_WASM_TYPES {
                        return Err(WasmError::Malformed("too many types"));
                    }
                    for _ in 0..count {
                        if s.read_u8()? != 0x60 {
                            return Err(WasmError::Malformed("expected functype 0x60"));
                        }
                        let p_cnt = s.read_leb_u32()? as usize;
                        if p_cnt > 128 {
                            return Err(WasmError::Malformed("too many function params"));
                        }
                        let p_types = s.read_bytes(p_cnt)?;
                        if !p_types.iter().all(|&t| matches!(t, 0x7C..=0x7F)) {
                            return Err(WasmError::Malformed("invalid param value type"));
                        }
                        let r_cnt = s.read_leb_u32()? as usize;
                        if r_cnt > 1 {
                            return Err(WasmError::Malformed("multi-value results not supported"));
                        }
                        let r_types = s.read_bytes(r_cnt)?;
                        if !r_types.iter().all(|&t| matches!(t, 0x7C..=0x7F)) {
                            return Err(WasmError::Malformed("invalid result value type"));
                        }
                        types.push(FuncType {
                            params: p_cnt,
                            results: r_cnt,
                        });
                    }
                    if s.remaining() != 0 {
                        return Err(WasmError::Malformed("trailing bytes in type section"));
                    }
                }
                2 => {
                    // Import section — deny all non-allow-listed host imports and reject
                    // unimplemented imports instead of silently shifting function indices.
                    let count = s.read_leb_u32()? as usize;
                    let mut saw_solara_import = false;
                    for _ in 0..count {
                        let module = s.read_name()?;
                        let name = s.read_name()?;
                        let desc = s.read_u8()?;
                        if module != "solara" || !ALLOWED_SOLARA_IMPORTS.contains(&name.as_str()) {
                            return Err(WasmError::DisallowedImport { module, name });
                        }
                        match desc {
                            0 | 2 => {
                                let _ = s.read_leb_u32()?;
                                if desc == 2 {
                                    let flags = s.read_u8()?;
                                    let _min = s.read_leb_u32()?;
                                    if (flags & 1) != 0 {
                                        let _max = s.read_leb_u32()?;
                                    }
                                }
                            }
                            1 => {
                                let _elem = s.read_u8()?;
                                let flags = s.read_u8()?;
                                let _min = s.read_leb_u32()?;
                                if (flags & 1) != 0 {
                                    let _max = s.read_leb_u32()?;
                                }
                            }
                            3 => {
                                let _valtype = s.read_u8()?;
                                let _mut = s.read_u8()?;
                            }
                            _ => return Err(WasmError::Malformed("invalid import descriptor")),
                        }
                        saw_solara_import = true;
                    }
                    if s.remaining() != 0 {
                        return Err(WasmError::Malformed("trailing bytes in import section"));
                    }
                    if saw_solara_import {
                        return Err(WasmError::Malformed(
                            "host imports are not supported in sandbox VM",
                        ));
                    }
                }
                3 => {
                    // Function section
                    let count = s.read_leb_u32()? as usize;
                    if count > MAX_WASM_FUNCTIONS {
                        return Err(WasmError::Malformed("too many functions"));
                    }
                    for _ in 0..count {
                        func_type_indices.push(s.read_leb_u32()? as usize);
                    }
                    if s.remaining() != 0 {
                        return Err(WasmError::Malformed("trailing bytes in function section"));
                    }
                }
                5 => {
                    // Memory section
                    let count = s.read_leb_u32()? as usize;
                    if count > 1 {
                        return Err(WasmError::Malformed("multiple memories not supported"));
                    }
                    for _ in 0..count {
                        let flags = s.read_u8()?;
                        if flags > 1 {
                            return Err(WasmError::Malformed("unsupported memory flags"));
                        }
                        let min = s.read_leb_u32()?;
                        let has_max = (flags & 1) != 0;
                        let max = if has_max { s.read_leb_u32()? } else { min };
                        if has_max && max < min {
                            return Err(WasmError::Malformed("memory max less than min"));
                        }
                        if min > allowed_pages || max > allowed_pages {
                            return Err(WasmError::MemoryLimitExceeded {
                                requested: min.max(max),
                                max: allowed_pages,
                            });
                        }
                        initial_memory_pages = min;
                        max_declared_pages = if has_max { max } else { allowed_pages };
                    }
                    if s.remaining() != 0 {
                        return Err(WasmError::Malformed("trailing bytes in memory section"));
                    }
                }
                7 => {
                    // Export section
                    let count = s.read_leb_u32()? as usize;
                    if count > MAX_WASM_EXPORTS {
                        return Err(WasmError::Malformed("too many exports"));
                    }
                    for _ in 0..count {
                        let name = s.read_name()?;
                        let kind = s.read_u8()?;
                        let index = s.read_leb_u32()? as usize;
                        if kind == 0 && exports.insert(name, index).is_some() {
                            return Err(WasmError::Malformed("duplicate export name"));
                        }
                    }
                    if s.remaining() != 0 {
                        return Err(WasmError::Malformed("trailing bytes in export section"));
                    }
                }
                10 => {
                    // Code section
                    let count = s.read_leb_u32()? as usize;
                    if count > MAX_WASM_FUNCTIONS {
                        return Err(WasmError::Malformed("too many function bodies"));
                    }
                    for _ in 0..count {
                        let body_len = s.read_leb_u32()? as usize;
                        let body_raw = s.read_bytes(body_len)?;
                        let mut bc = Cursor::new(body_raw);
                        let local_groups = bc.read_leb_u32()? as usize;
                        if local_groups > MAX_WASM_LOCALS {
                            return Err(WasmError::Malformed("too many local groups"));
                        }
                        let mut extra_locals = 0u32;
                        for _ in 0..local_groups {
                            let c = bc.read_leb_u32()?;
                            let ty = bc.read_u8()?;
                            if !matches!(ty, 0x7C..=0x7F) {
                                return Err(WasmError::Malformed("invalid local value type"));
                            }
                            extra_locals = extra_locals
                                .checked_add(c)
                                .ok_or(WasmError::Malformed("local count overflow"))?;
                            if extra_locals as usize > MAX_WASM_LOCALS {
                                return Err(WasmError::Malformed("too many function locals"));
                            }
                        }
                        let code = bc.bytes[bc.pos..].to_vec();
                        if code.last() != Some(&0x0B) {
                            return Err(WasmError::Malformed("missing function end opcode"));
                        }
                        bodies.push((extra_locals, code));
                    }
                    if s.remaining() != 0 {
                        return Err(WasmError::Malformed("trailing bytes in code section"));
                    }
                }
                _ => {
                    // Ignore custom/data/name/element/table/global/start sections cleanly
                }
            }
        }

        if func_type_indices.len() != bodies.len() {
            return Err(WasmError::Malformed("func/code section mismatch"));
        }
        for &type_idx in &func_type_indices {
            if type_idx >= types.len() {
                return Err(WasmError::Malformed("invalid func type index"));
            }
        }
        for &func_idx in exports.values() {
            if func_idx >= func_type_indices.len() {
                return Err(WasmError::Malformed("invalid export func index"));
            }
        }

        Ok(Self {
            types,
            func_type_indices,
            exports,
            bodies,
            initial_memory_pages,
            max_memory_pages: max_declared_pages,
        })
    }

    pub fn has_export(&self, name: &str) -> bool {
        self.exports.contains_key(name)
    }

    /// Calls an exported `i32` function inside the fuel-metered sandbox VM.
    pub fn call_i32(
        &self,
        export_name: &str,
        args: &[i32],
        fuel_limit: u64,
    ) -> Result<Option<i32>, WasmError> {
        let &func_idx = self
            .exports
            .get(export_name)
            .ok_or_else(|| WasmError::MissingExport(export_name.to_string()))?;
        let mut fuel = fuel_limit;
        let init_bytes = (self.initial_memory_pages as usize)
            .checked_mul(WASM_PAGE_BYTES)
            .ok_or(WasmError::Trap("memory size overflow"))?;
        let mut mem = Vec::new();
        mem.try_reserve_exact(init_bytes)
            .map_err(|_| WasmError::Trap("memory allocation failed"))?;
        mem.resize(init_bytes, 0u8);
        self.exec_func(func_idx, args, &mut fuel, &mut mem, 0)
    }

    fn exec_func(
        &self,
        func_idx: usize,
        args: &[i32],
        fuel: &mut u64,
        mem: &mut Vec<u8>,
        depth: usize,
    ) -> Result<Option<i32>, WasmError> {
        if depth >= MAX_WASM_CALL_DEPTH {
            return Err(WasmError::Trap("call stack overflow"));
        }
        let &type_idx = self
            .func_type_indices
            .get(func_idx)
            .ok_or(WasmError::Malformed("invalid func index"))?;
        let ftype = self
            .types
            .get(type_idx)
            .ok_or(WasmError::Malformed("invalid type index"))?;
        if args.len() != ftype.params {
            return Err(WasmError::Trap("argument count mismatch"));
        }
        let (extra_locals, code) = self
            .bodies
            .get(func_idx)
            .ok_or(WasmError::Malformed("missing func body"))?;
        let total_locals = ftype
            .params
            .checked_add(*extra_locals as usize)
            .filter(|&n| n <= MAX_WASM_LOCALS)
            .ok_or(WasmError::Trap("local count limit exceeded"))?;
        let mut locals = vec![0i32; total_locals];
        for (i, &a) in args.iter().enumerate() {
            locals[i] = a;
        }
        let mut stack: Vec<i32> = Vec::with_capacity(32);
        let mut cur = Cursor::new(code);

        while cur.remaining() > 0 {
            if *fuel == 0 {
                return Err(WasmError::OutOfFuel);
            }
            *fuel -= 1;
            let op = cur.read_u8()?;
            match op {
                0x00 => return Err(WasmError::Trap("unreachable")),
                0x01 => {}            // nop
                0x0B | 0x0F => break, // end / return
                0x10 => {
                    // call
                    let callee = cur.read_leb_u32()? as usize;
                    let &ct = self
                        .func_type_indices
                        .get(callee)
                        .ok_or(WasmError::Trap("bad call index"))?;
                    let ctype = self.types.get(ct).ok_or(WasmError::Trap("bad call type"))?;
                    if stack.len() < ctype.params {
                        return Err(WasmError::Trap("stack underflow"));
                    }
                    let split = stack.len() - ctype.params;
                    let call_args: Vec<i32> = stack.drain(split..).collect();
                    if let Some(res) = self.exec_func(callee, &call_args, fuel, mem, depth + 1)? {
                        push_bounded(&mut stack, res)?;
                    }
                }
                0x1A => {
                    let _ = stack.pop().ok_or(WasmError::Trap("stack underflow"))?;
                }
                0x20 => {
                    let idx = cur.read_leb_u32()? as usize;
                    let v = *locals.get(idx).ok_or(WasmError::Trap("bad local.get"))?;
                    push_bounded(&mut stack, v)?;
                }
                0x21 => {
                    let idx = cur.read_leb_u32()? as usize;
                    let v = stack.pop().ok_or(WasmError::Trap("stack underflow"))?;
                    let slot = locals
                        .get_mut(idx)
                        .ok_or(WasmError::Trap("bad local.set"))?;
                    *slot = v;
                }
                0x28 => {
                    // i32.load (WASM linear memory addresses are unsigned u32)
                    let align = cur.read_leb_u32()?;
                    if align > 2 {
                        return Err(WasmError::Trap("invalid memory alignment"));
                    }
                    let offset = cur.read_leb_u32()? as usize;
                    let addr =
                        stack.pop().ok_or(WasmError::Trap("stack underflow"))? as u32 as usize;
                    let start = addr
                        .checked_add(offset)
                        .ok_or(WasmError::Trap("memory OOB"))?;
                    let end = start.checked_add(4).ok_or(WasmError::Trap("memory OOB"))?;
                    let bytes = mem.get(start..end).ok_or(WasmError::Trap("memory OOB"))?;
                    push_bounded(
                        &mut stack,
                        i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
                    )?;
                }
                0x36 => {
                    // i32.store (WASM linear memory addresses are unsigned u32)
                    let align = cur.read_leb_u32()?;
                    if align > 2 {
                        return Err(WasmError::Trap("invalid memory alignment"));
                    }
                    let offset = cur.read_leb_u32()? as usize;
                    let val = stack.pop().ok_or(WasmError::Trap("stack underflow"))?;
                    let addr =
                        stack.pop().ok_or(WasmError::Trap("stack underflow"))? as u32 as usize;
                    let start = addr
                        .checked_add(offset)
                        .ok_or(WasmError::Trap("memory OOB"))?;
                    let end = start.checked_add(4).ok_or(WasmError::Trap("memory OOB"))?;
                    let dst = mem
                        .get_mut(start..end)
                        .ok_or(WasmError::Trap("memory OOB"))?;
                    dst.copy_from_slice(&val.to_le_bytes());
                }
                0x3F => {
                    // memory.size
                    if cur.read_u8()? != 0x00 {
                        return Err(WasmError::Trap("invalid memory index"));
                    }
                    let pages = mem.len() / WASM_PAGE_BYTES;
                    push_bounded(&mut stack, i32::try_from(pages).unwrap_or(i32::MAX))?;
                }
                0x40 => {
                    // memory.grow (strictly bounded by declared and host max pages)
                    if cur.read_u8()? != 0x00 {
                        return Err(WasmError::Trap("invalid memory index"));
                    }
                    let delta = stack.pop().ok_or(WasmError::Trap("stack underflow"))? as u32;
                    let cur_pages = u32::try_from(mem.len() / WASM_PAGE_BYTES).unwrap_or(u32::MAX);
                    let result = match cur_pages.checked_add(delta) {
                        Some(new_pages) if new_pages <= self.max_memory_pages => {
                            let add_bytes = (delta as usize).checked_mul(WASM_PAGE_BYTES);
                            match add_bytes {
                                Some(extra) if mem.try_reserve_exact(extra).is_ok() => {
                                    mem.resize(mem.len() + extra, 0u8);
                                    cur_pages as i32
                                }
                                _ => -1,
                            }
                        }
                        _ => -1,
                    };
                    push_bounded(&mut stack, result)?;
                }
                0x41 => {
                    let v = cur.read_leb_i32()?;
                    push_bounded(&mut stack, v)?;
                }
                0x46 => bin_op(&mut stack, |a, b| i32::from(a == b))?,
                0x48 => bin_op(&mut stack, |a, b| i32::from(a < b))?,
                0x4A => bin_op(&mut stack, |a, b| i32::from(a > b))?,
                0x6A => bin_op(&mut stack, i32::wrapping_add)?,
                0x6B => bin_op(&mut stack, i32::wrapping_sub)?,
                0x6C => bin_op(&mut stack, i32::wrapping_mul)?,
                0x6D => bin_op_fallible(&mut stack, |a, b| {
                    if b == 0 {
                        return Err(WasmError::Trap("division by zero"));
                    }
                    a.checked_div(b).ok_or(WasmError::Trap("integer overflow"))
                })?,
                0x6E => bin_op_fallible(&mut stack, |a, b| {
                    if b == 0 {
                        return Err(WasmError::Trap("division by zero"));
                    }
                    Ok(((a as u32) / (b as u32)) as i32)
                })?,
                0x6F => bin_op_fallible(&mut stack, |a, b| {
                    if b == 0 {
                        return Err(WasmError::Trap("division by zero"));
                    }
                    Ok(if a == i32::MIN && b == -1 { 0 } else { a % b })
                })?,
                0x70 => bin_op_fallible(&mut stack, |a, b| {
                    if b == 0 {
                        return Err(WasmError::Trap("division by zero"));
                    }
                    Ok(((a as u32) % (b as u32)) as i32)
                })?,
                0x71 => bin_op(&mut stack, |a, b| a & b)?,
                0x72 => bin_op(&mut stack, |a, b| a | b)?,
                0x73 => bin_op(&mut stack, |a, b| a ^ b)?,
                _ => return Err(WasmError::Trap("unsupported opcode")),
            }
        }

        if ftype.results > 0 {
            stack
                .pop()
                .map(Some)
                .ok_or(WasmError::Trap("missing return value"))
        } else {
            Ok(None)
        }
    }
}

fn push_bounded(stack: &mut Vec<i32>, val: i32) -> Result<(), WasmError> {
    if stack.len() >= MAX_WASM_STACK_DEPTH {
        return Err(WasmError::Trap("value stack overflow"));
    }
    stack.push(val);
    Ok(())
}

fn bin_op(stack: &mut Vec<i32>, f: impl FnOnce(i32, i32) -> i32) -> Result<(), WasmError> {
    let b = stack.pop().ok_or(WasmError::Trap("stack underflow"))?;
    let a = stack.pop().ok_or(WasmError::Trap("stack underflow"))?;
    push_bounded(stack, f(a, b))
}

fn bin_op_fallible(
    stack: &mut Vec<i32>,
    f: impl FnOnce(i32, i32) -> Result<i32, WasmError>,
) -> Result<(), WasmError> {
    let b = stack.pop().ok_or(WasmError::Trap("stack underflow"))?;
    let a = stack.pop().ok_or(WasmError::Trap("stack underflow"))?;
    push_bounded(stack, f(a, b)?)
}

/// Sandboxed `.wasm` plugin adapter implementing `ServerPlugin`.
#[derive(Debug, Clone)]
pub struct WasmPlugin {
    manifest: PluginManifestV2,
    module: WasmModule,
}

impl WasmPlugin {
    pub fn from_bytes(manifest: PluginManifestV2, wasm_bytes: &[u8]) -> Result<Self, WasmError> {
        let module = WasmModule::parse(wasm_bytes, manifest.wasm_max_memory_pages)?;
        Ok(Self { manifest, module })
    }

    pub fn manifest(&self) -> &PluginManifestV2 {
        &self.manifest
    }

    pub fn module(&self) -> &WasmModule {
        &self.module
    }

    pub fn invoke_i32(&self, export_name: &str, args: &[i32]) -> Result<Option<i32>, WasmError> {
        self.module
            .call_i32(export_name, args, self.manifest.wasm_fuel_limit)
    }
}

impl ServerPlugin for WasmPlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: self.manifest.id.clone(),
            name: self.manifest.name.clone(),
            version: self.manifest.version.clone(),
            authors: self.manifest.authors.clone(),
        }
    }

    fn on_tick(&self, summary: &RegionTickSummary) {
        if self.module.has_export("on_tick") {
            let _ = self.invoke_i32("on_tick", &[summary.tick_number as i32]);
        }
    }
}

/// Loads all `*.wasm` plugins from `dir` under the given default `PermissionSet`.
pub fn load_wasm_plugins(
    dir: &Path,
    default_perms: &PermissionSet,
) -> Result<Vec<WasmPlugin>, WasmError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let dir_meta = fs::symlink_metadata(dir).map_err(|e| WasmError::Io(e.to_string()))?;
    if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
        return Err(WasmError::Io("plugin directory is invalid".into()));
    }
    let mut paths = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| WasmError::Io(e.to_string()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("wasm") {
            paths.push(path);
        }
    }
    paths.sort();

    let mut out = Vec::new();
    for path in paths.into_iter().take(MAX_WASM_PLUGINS) {
        if path.parent() != Some(dir) {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if fname.contains("..")
            || fname.contains('/')
            || fname.contains('\\')
            || fname.contains('\0')
        {
            continue;
        }
        let smeta = fs::symlink_metadata(&path).map_err(|e| WasmError::Io(e.to_string()))?;
        if smeta.file_type().is_symlink() || !smeta.file_type().is_file() {
            continue;
        }
        if smeta.len() > MAX_WASM_BYTES as u64 {
            return Err(WasmError::ModuleTooLarge(
                usize::try_from(smeta.len()).unwrap_or(usize::MAX),
            ));
        }
        let file = fs::File::open(&path).map_err(|e| WasmError::Io(e.to_string()))?;
        let meta = file.metadata().map_err(|e| WasmError::Io(e.to_string()))?;
        if !meta.is_file() {
            return Err(WasmError::Io(format!(
                "plugin path is not a regular file: {}",
                path.display()
            )));
        }
        if meta.len() > MAX_WASM_BYTES as u64 {
            return Err(WasmError::ModuleTooLarge(
                usize::try_from(meta.len()).unwrap_or(usize::MAX),
            ));
        }
        let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
        file.take((MAX_WASM_BYTES as u64) + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| WasmError::Io(e.to_string()))?;
        if bytes.len() > MAX_WASM_BYTES {
            return Err(WasmError::ModuleTooLarge(bytes.len()));
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("wasm-plugin");
        let mut manifest = PluginManifestV2::sandboxed_default(stem, stem, "0.1.0");
        manifest.permissions = default_perms.clone();
        out.push(WasmPlugin::from_bytes(manifest, &bytes)?);
    }
    Ok(out)
}
