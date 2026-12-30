//! Code no compiler writes, made by hand.

use parties_plugin_api::limits::MAX_FUNCTION_WEIGHT;
use parties_plugin_api::{CostError, check_cost};
use wasm_encoder::{
    BlockType, CodeSection, Component, Function, FunctionSection, InstanceSection, InstructionSink,
    Module, ModuleArg, ModuleSection, TypeSection, ValType,
};

/// A component of these modules, each of them instantiated so many times.
pub fn component(modules: &[Module], times: usize) -> Component {
    let mut component = Component::new();
    for module in modules {
        component.section(&ModuleSection(module));
    }
    let mut instances = InstanceSection::new();
    for module in 0..number(modules.len()) {
        for _ in 0..times {
            instances.instantiate(module, Vec::<(&str, ModuleArg)>::new());
        }
    }
    component.section(&instances);
    component
}

pub fn cost(modules: &[Module]) -> Result<(), CostError> {
    check_cost(&component(modules, 1).finish())
}

pub fn number(count: usize) -> u32 {
    u32::try_from(count).expect("a small number")
}

/// A module whose functions are given and give so many numbers.
pub fn module(params: usize, results: usize, bodies: &[Function]) -> Module {
    let mut module = Module::new();
    let mut types = TypeSection::new();
    let numbers = |count| vec![ValType::I32; count];
    types.ty().function(numbers(params), numbers(results));
    module.section(&types);
    let mut functions = FunctionSection::new();
    let mut code = CodeSection::new();
    for body in bodies {
        functions.function(0);
        code.function(body);
    }
    module.section(&functions).section(&code);
    module
}

/// A function with so many numbers of its own.
pub fn function(locals: usize, write: impl FnOnce(&mut InstructionSink<'_>)) -> Function {
    let mut function = Function::new([(number(locals), ValType::I32)]);
    write(&mut function.instructions());
    function.instructions().end();
    function
}

/// One function by itself.
pub fn weigh(locals: usize, write: impl FnOnce(&mut InstructionSink<'_>)) -> Result<(), CostError> {
    cost(&[module(0, 0, &[function(locals, write)])])
}

/// How many blocks with a branch reach the bound with a thousand values. Each
/// has two places that weigh 20 more, and a condition.
pub const BRANCHES: usize = MAX_FUNCTION_WEIGHT as usize / 2043;

/// Writes `count` blocks, each of which may be left early.
pub fn blocks(code: &mut InstructionSink<'_>, count: usize) {
    for _ in 0..count {
        code.block(BlockType::Empty).local_get(0).br_if(0).end();
    }
}
