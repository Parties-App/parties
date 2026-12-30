//! `plugins/escape` with more at its end than a compiler puts there.

use wasm_encoder::{
    CanonicalFunctionSection, CodeSection, ComponentSection, ComponentTypeSection, EntityType,
    ExportKind, Function, FunctionSection, ImportSection, InstanceSection, MemorySection,
    MemoryType, Module, ModuleArg, ModuleSection, RefType, StartSection, TableSection, TableType,
    TypeSection, ValType,
};
use wasmparser::{
    CanonicalFunction, ComponentAlias, ComponentExternalKind, ComponentTypeRef, ExternalKind,
    Parser, Payload,
};

use super::escape;

/// How many there are of everything that has a number in the component.
#[derive(Default)]
struct Numbers {
    modules: u32,
    instances: u32,
    functions: u32,
    types: u32,
}

impl Numbers {
    fn of(component: &[u8]) -> Self {
        let mut numbers = Self::default();
        let mut inside = 0;
        for payload in Parser::new(0).parse_all(component) {
            let payload = payload.expect("a component");
            match &payload {
                Payload::ModuleSection { .. } | Payload::ComponentSection { .. } => {
                    if matches!(payload, Payload::ModuleSection { .. }) && inside == 0 {
                        numbers.modules += 1;
                    }
                    inside += 1;
                }
                Payload::End(_) => inside -= 1,
                _ if inside == 0 => numbers.add(payload),
                _ => {}
            }
        }
        numbers
    }

    fn add(&mut self, payload: Payload<'_>) {
        match payload {
            Payload::InstanceSection(section) => self.instances += section.count(),
            Payload::ComponentTypeSection(section) => self.types += section.count(),
            Payload::ComponentImportSection(section) => {
                let types = section.into_iter().filter(|import| {
                    let kind = import.as_ref().expect("an import").ty;
                    matches!(kind, ComponentTypeRef::Type(_))
                });
                self.types += u32::try_from(types.count()).expect("few");
            }
            Payload::ComponentExportSection(section) => {
                let types = section.into_iter().filter(|export| {
                    export.as_ref().expect("an export").kind == ComponentExternalKind::Type
                });
                self.types += u32::try_from(types.count()).expect("few");
            }
            Payload::ComponentCanonicalSection(section) => {
                let core = section.into_iter().filter(|function| {
                    let function = function.as_ref().expect("a function");
                    !matches!(function, CanonicalFunction::Lift { .. })
                });
                self.functions += u32::try_from(core.count()).expect("few");
            }
            Payload::ComponentAliasSection(section) => {
                for alias in section {
                    match alias.expect("an alias") {
                        ComponentAlias::InstanceExport {
                            kind: ComponentExternalKind::Type,
                            ..
                        } => self.types += 1,
                        ComponentAlias::CoreInstanceExport {
                            kind: ExternalKind::Func,
                            ..
                        } => self.functions += 1,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

fn add(component: &mut Vec<u8>, section: &impl ComponentSection) {
    section.append_to_component(component);
}

/// With this module, and so many instances of it.
pub fn with_module(module: &Module, times: usize) -> Vec<u8> {
    let mut component = escape().to_vec();
    let number = Numbers::of(&component).modules;
    add(&mut component, &ModuleSection(module));
    let mut instances = InstanceSection::new();
    for _ in 0..times {
        instances.instantiate(number, Vec::<(&str, ModuleArg)>::new());
    }
    add(&mut component, &instances);
    component
}

/// A module with nothing in it but so many empty memories and tables.
pub fn holding(memories: usize, tables: usize) -> Module {
    let mut own = MemorySection::new();
    for _ in 0..memories {
        own.memory(MemoryType {
            minimum: 0,
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        });
    }
    let mut filled = TableSection::new();
    for _ in 0..tables {
        filled.table(TableType {
            element_type: RefType::FUNCREF,
            minimum: 0,
            maximum: None,
            table64: false,
            shared: false,
        });
    }
    let mut module = Module::new();
    module.section(&filled).section(&own);
    module
}

/// Makes so many handles of a resource of its own when it starts.
pub fn with_handles(count: i32) -> Vec<u8> {
    let mut component = escape().to_vec();
    let numbers = Numbers::of(&component);
    let mut types = ComponentTypeSection::new();
    types.resource(ValType::I32, None);
    add(&mut component, &types);
    let mut canonical = CanonicalFunctionSection::new();
    canonical.resource_new(numbers.types);
    add(&mut component, &canonical);
    add(&mut component, &ModuleSection(&maker(count)));
    let mut instances = InstanceSection::new();
    instances.export_items([("new", ExportKind::Func, numbers.functions)]);
    let given = ModuleArg::Instance(numbers.instances);
    instances.instantiate(numbers.modules, [("host", given)]);
    add(&mut component, &instances);
    component
}

/// Calls the function `new` so many times when it starts.
fn maker(count: i32) -> Module {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32], [ValType::I32]);
    types.ty().function([], []);
    let mut imports = ImportSection::new();
    imports.import("host", "new", EntityType::Function(0));
    let mut functions = FunctionSection::new();
    functions.function(1);
    let mut start = Function::new([(1, ValType::I32)]);
    let mut code = start.instructions();
    code.i32_const(count).local_set(0);
    code.loop_(wasm_encoder::BlockType::Empty);
    code.i32_const(0).call(0).drop();
    code.local_get(0).i32_const(1).i32_sub().local_tee(0);
    code.br_if(0).end().end();
    let mut bodies = CodeSection::new();
    bodies.function(&start);
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions);
    module.section(&StartSection { function_index: 1 });
    module.section(&bodies);
    module
}
