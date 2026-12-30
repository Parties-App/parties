//! What makes a compiler slow and hungry within one function.
//!
//! At every place where ways of a function part or meet, a compiler works with
//! every value that is alive there. So their number is added up over all of
//! these places. Loops that lie in each other cost more than that, and have a
//! bound of their own.

use wasmparser::{
    BlockType, ContType, FrameKind, FuncType, FunctionBody, ModuleArity, Operator, RefType, SubType,
};

use super::{CostError, Module};
use crate::limits::MAX_LOOP_DEPTH;

/// What a place where ways part or meet weighs without any value.
const PLACE_WEIGHS: u64 = 20;
/// What an instruction weighs beside the values it is given and gives when it can
/// be a dozen instructions of the machine for a few bytes of WebAssembly: a call,
/// and every one on several numbers at once (SIMD).
const LONG_WEIGHS: u64 = 40;
/// The same for one that can be two dozen of them or several calls.
const LONGEST_WEIGHS: u64 = 120;
/// The byte all instructions on several numbers begin with.
const SIMD_PREFIX: u8 = 0xfd;
/// The places of a check whether the time of the plugin is up. There is one
/// where a function begins, at every loop, and before what fills or copies.
const CHECK_WAYS: u64 = 3;
/// How many times a value a block is given or gives, times the blocks of the
/// function, weigh as much as a value where ways part. A value that goes from
/// block to block is looked for in all of those before.
const HANDED_ON_WEIGHS: u64 = 4;

/// Adds up what the function with this number weighs.
pub(super) fn weigh(
    module: &Module,
    function: usize,
    code: &FunctionBody<'_>,
) -> Result<u64, CostError> {
    let kind = module.functions.get(function).ok_or_else(unknown)?;
    let mut body = Body::new(module, *kind)?;
    for locals in code.get_locals_reader()? {
        let (locals, _) = locals?;
        body.locals = body.locals.saturating_add(u64::from(locals));
    }
    // Each of them is given a value where the function begins.
    body.part(1 + CHECK_WAYS);
    let (bytes, start) = (code.as_bytes(), code.range().start);
    for operator in code.get_operators_reader()?.into_iter_with_offsets() {
        let (operator, at) = operator?;
        let is_simd = bytes.get(at - start) == Some(&SIMD_PREFIX);
        body.step(&operator, is_simd)?;
    }
    let handed_on = body.joins.saturating_mul(body.handed);
    Ok(body.weight.saturating_add(handed_on / HANDED_ON_WEIGHS))
}

fn unknown() -> CostError {
    CostError::Broken("a function does not say what it is".to_owned())
}

/// A block, a loop or a branch of the function.
struct Frame {
    block: BlockType,
    kind: FrameKind,
    /// The values below it.
    below: u64,
    /// Nothing leads to it.
    is_dead: bool,
}

struct Body<'a> {
    module: &'a Module,
    frames: Vec<Frame>,
    loops: usize,
    locals: u64,
    /// The values that wait for an operator.
    stack: u64,
    /// Nothing leads here. A compiler leaves it out.
    is_dead: bool,
    weight: u64,
    /// The blocks, loops and branches so far.
    joins: u64,
    /// The values they are given and give, one after another.
    handed: u64,
}

impl<'a> Body<'a> {
    fn new(module: &'a Module, kind: u32) -> Result<Self, CostError> {
        let mut body = Self {
            module,
            frames: Vec::new(),
            loops: 0,
            locals: 0,
            stack: 0,
            is_dead: false,
            weight: 0,
            joins: 0,
            handed: 0,
        };
        let block = BlockType::FuncType(kind);
        let (params, _) = body.block_type_arity(block).ok_or_else(unknown)?;
        body.locals = u64::from(params);
        body.enter(block, FrameKind::Block, 0)?;
        Ok(body)
    }

    fn step(&mut self, operator: &Operator<'_>, is_simd: bool) -> Result<(), CostError> {
        let (takes, gives) = operator.operator_arity(self).ok_or_else(unknown)?;
        let (takes, gives) = (u64::from(takes), u64::from(gives));
        match operator {
            Operator::End => {
                let frame = self.frames.pop().ok_or_else(unknown)?;
                self.loops -= usize::from(frame.kind == FrameKind::Loop);
                self.stack = frame.below.saturating_add(gives);
                self.is_dead = frame.is_dead;
                return Ok(());
            }
            Operator::Else => {
                let frame = self.frames.last_mut().ok_or_else(unknown)?;
                frame.kind = FrameKind::Else;
                self.stack = frame.below.saturating_add(gives);
                self.is_dead = frame.is_dead;
                self.part(1);
                return Ok(());
            }
            _ => {}
        }
        self.part(ways(operator));
        let own = own_weight(operator, is_simd);
        let handed_over = takes.saturating_add(gives);
        self.weight = self.weight.saturating_add(own.saturating_add(handed_over));
        self.stack = self.stack.saturating_sub(takes).saturating_add(gives);
        match operator {
            Operator::Block { blockty } => self.enter(*blockty, FrameKind::Block, gives),
            Operator::Loop { blockty } => self.enter(*blockty, FrameKind::Loop, gives),
            Operator::If { blockty } => self.enter(*blockty, FrameKind::If, gives),
            _ => {
                self.is_dead |= is_end_of_way(operator);
                Ok(())
            }
        }
    }

    fn enter(&mut self, block: BlockType, kind: FrameKind, params: u64) -> Result<(), CostError> {
        self.loops += usize::from(kind == FrameKind::Loop);
        let (_, results) = self.block_type_arity(block).ok_or_else(unknown)?;
        self.joins += 1;
        self.handed = self.handed.saturating_add(params + u64::from(results));
        if self.loops > MAX_LOOP_DEPTH {
            return Err(CostError::Loops);
        }
        self.frames.push(Frame {
            block,
            kind,
            below: self.stack.saturating_sub(params),
            is_dead: self.is_dead,
        });
        Ok(())
    }

    /// So many ways begin or end here.
    fn part(&mut self, ways: u64) {
        if !self.is_dead {
            let values = self.locals.saturating_add(self.stack);
            let values = values.saturating_add(PLACE_WEIGHS);
            self.weight = self.weight.saturating_add(ways.saturating_mul(values));
        }
    }
}

/// How many places an operator leads to beside the next one, or is one of. Some
/// look like one step and are several for the compiler: these are the blocks
/// wasmtime 48 makes of them.
fn ways(operator: &Operator<'_>) -> u64 {
    match operator {
        Operator::Block { .. }
        | Operator::Br { .. }
        | Operator::BrIf { .. }
        | Operator::BrOnNull { .. }
        | Operator::BrOnNonNull { .. } => 1,
        Operator::If { .. } => 2,
        Operator::Loop { .. } => 2 + CHECK_WAYS,
        Operator::BrTable { targets } => u64::from(targets.len()).saturating_add(1),
        // A function is put into its table when it is first asked for.
        Operator::TableGet { .. }
        | Operator::CallIndirect { .. }
        | Operator::ReturnCallIndirect { .. } => 2,
        Operator::TableFill { .. } => 2 + CHECK_WAYS,
        Operator::TableGrow { .. } => 5 + CHECK_WAYS,
        Operator::TableInit { .. } => 4 + CHECK_WAYS,
        // One loop forwards and one backwards, with a `table.get` in each.
        Operator::TableCopy { .. } => 8 + CHECK_WAYS,
        Operator::MemoryFill { .. }
        | Operator::MemoryCopy { .. }
        | Operator::MemoryInit { .. }
        | Operator::MemoryGrow { .. } => CHECK_WAYS,
        _ => 0,
    }
}

/// What an instruction weighs by itself. How long it gets depends on the
/// processor: these are the longest of what wasmtime 48 makes for x86-64 with and
/// without the newer instructions, and for aarch64.
fn own_weight(operator: &Operator<'_>, is_simd: bool) -> u64 {
    if is_longest(operator) {
        LONGEST_WEIGHS
    } else if is_simd || is_call(operator) || is_long(operator) {
        LONG_WEIGHS
    } else {
        0
    }
}

fn is_call(operator: &Operator<'_>) -> bool {
    matches!(
        operator,
        Operator::Call { .. }
            | Operator::CallIndirect { .. }
            | Operator::CallRef { .. }
            | Operator::ReturnCall { .. }
            | Operator::ReturnCallIndirect { .. }
            | Operator::ReturnCallRef { .. }
    )
}

/// Those on one number. A rotation is short, and its compiler looks at it for
/// long.
fn is_long(operator: &Operator<'_>) -> bool {
    matches!(
        operator,
        Operator::I32Clz
            | Operator::I32Ctz
            | Operator::I32Rotl
            | Operator::I32Rotr
            | Operator::I64Clz
            | Operator::I64Ctz
            | Operator::I64Rotl
            | Operator::I64Rotr
            | Operator::F32Ceil
            | Operator::F32Floor
            | Operator::F32Trunc
            | Operator::F32Nearest
            | Operator::F64Ceil
            | Operator::F64Floor
            | Operator::F64Trunc
            | Operator::F64Nearest
            | Operator::I32TruncF32S
            | Operator::I32TruncF32U
            | Operator::I32TruncF64S
            | Operator::I32TruncF64U
            | Operator::I64TruncF32S
            | Operator::I64TruncF32U
            | Operator::I64TruncF64S
            | Operator::I64TruncF64U
            | Operator::I32TruncSatF32S
            | Operator::I32TruncSatF32U
            | Operator::I32TruncSatF64S
            | Operator::I32TruncSatF64U
            | Operator::I64TruncSatF32S
            | Operator::I64TruncSatF32U
            | Operator::I64TruncSatF64S
            | Operator::I64TruncSatF64U
    )
}

/// Bits are counted one by one, fractions are rounded by a call for each, and
/// pairs are added after they were taken apart, where a processor cannot do it.
fn is_longest(operator: &Operator<'_>) -> bool {
    matches!(
        operator,
        Operator::I32Popcnt
            | Operator::I64Popcnt
            | Operator::I8x16Popcnt
            | Operator::I16x8ExtAddPairwiseI8x16S
            | Operator::I16x8ExtAddPairwiseI8x16U
            | Operator::I32x4ExtAddPairwiseI16x8S
            | Operator::I32x4ExtAddPairwiseI16x8U
            | Operator::F32x4Ceil
            | Operator::F32x4Floor
            | Operator::F32x4Trunc
            | Operator::F32x4Nearest
            | Operator::F64x2Ceil
            | Operator::F64x2Floor
            | Operator::F64x2Trunc
            | Operator::F64x2Nearest
            | Operator::I32x4TruncSatF32x4S
            | Operator::I32x4TruncSatF32x4U
            | Operator::I32x4TruncSatF64x2SZero
            | Operator::I32x4TruncSatF64x2UZero
            | Operator::I32x4RelaxedTruncF32x4S
            | Operator::I32x4RelaxedTruncF32x4U
            | Operator::I32x4RelaxedTruncF64x2SZero
            | Operator::I32x4RelaxedTruncF64x2UZero
    )
}

/// Nothing follows on these.
fn is_end_of_way(operator: &Operator<'_>) -> bool {
    matches!(
        operator,
        Operator::Unreachable
            | Operator::Br { .. }
            | Operator::BrTable { .. }
            | Operator::Return
            | Operator::ReturnCall { .. }
            | Operator::ReturnCallIndirect { .. }
            | Operator::ReturnCallRef { .. }
    )
}

impl ModuleArity for Body<'_> {
    fn sub_type_at(&self, kind: u32) -> Option<&SubType> {
        self.module.types.get(usize::try_from(kind).ok()?)
    }

    fn tag_type_arity(&self, _tag: u32) -> Option<(u32, u32)> {
        // The host runs no code with exceptions.
        None
    }

    fn type_index_of_function(&self, function: u32) -> Option<u32> {
        let index = usize::try_from(function).ok()?;
        self.module.functions.get(index).copied()
    }

    fn func_type_of_cont_type(&self, _kind: &ContType) -> Option<&FuncType> {
        None
    }

    fn sub_type_of_ref_type(&self, _kind: &RefType) -> Option<&SubType> {
        None
    }

    fn control_stack_height(&self) -> u32 {
        u32::try_from(self.frames.len()).unwrap_or(u32::MAX)
    }

    fn label_block(&self, depth: u32) -> Option<(BlockType, FrameKind)> {
        let depth = usize::try_from(depth).ok()?;
        let index = self.frames.len().checked_sub(depth)?.checked_sub(1)?;
        let frame = self.frames.get(index)?;
        Some((frame.block, frame.kind))
    }
}
