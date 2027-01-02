//! A client part that calls its client straight from its own code.
//!
//! The tools of an author put a function of their own before each function of
//! the client that takes a text or a list, and wasmtime looks at the time where
//! that begins. The code here is put together by hand and has none: one
//! function calls the client many times in a row, and nothing of ours or of
//! wasmtime lies between.

use wasm_encoder::{
    Alias, CanonicalFunctionSection, CanonicalOption, ComponentAliasSection, ComponentExportKind,
    ComponentSection, ComponentSectionId, ExportKind, InstanceSection, ModuleArg, RawSection,
};
use wasmparser::Validator;
use wasmparser::component_types::ComponentEntityType;
use wasmparser::types::TypesRef;
use wit_component::{ComponentEncoder, StringEncoding, embed_component_metadata};
use wit_parser::Resolve;

const CLIENT: &str = "parties:plugin/client@1.0.0";
const TIME: &str = "parties:plugin/time@1.0.0";

/// All a client part can call: the interface, the function and its type.
const IMPORTS: [(&str, &str, &str); 4] = [
    (CLIENT, "send", "(param i32 i32) (result i32)"),
    (CLIENT, "wake-after", "(param i32)"),
    (CLIENT, "cue", "(param i32 i32) (result i32)"),
    (TIME, "now", "(result i64)"),
];

/// A call of each, with as much as wasmtime hands over at once.
pub const CALLS: [&str; 4] = [
    "(drop (call $send (i32.const 0) (i32.const 2097088)))",
    "(call $wake-after (i32.const 3600000))",
    "(drop (call $cue (i32.const 0) (i32.const 2097088)))",
    "(drop (call $now))",
];
pub const NOW: &str = CALLS[3];

/// The code with the memory. It answers its first word with nothing to see, and
/// a message with what lies in its table. Its page is empty.
const PAGE: &str = r#"
    (memory (export "memory") 33)
    (table (export "table") 1 funcref)
    (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32) (i32.const 1024))
    (func (export "update")
        (param $input i32) (param i64 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32) (result i32)
        (if (i32.eq (local.get $input) (i32.const 1)) (then (call_indirect (i32.const 0))))
        (i32.const 0))
    (func (export "page") (result i32) (i32.const 16))"#;

/// What it does.
pub struct Bare<'a> {
    /// One of [`CALLS`].
    pub call: &'a str,
    /// How often in a row.
    pub times: usize,
    /// Whether it begins again after that, and never comes to an end.
    pub goes_on: bool,
    /// When it is started, or else when it hears a message.
    pub at_the_start: bool,
}

impl Bare<'_> {
    pub fn component(&self) -> Vec<u8> {
        let mut component = page();
        let mut validator = Validator::new();
        let types = validator.validate_all(&component).expect("a component");
        let calls = wat::parse_str(self.calls()).expect("a module");
        put_behind(&mut component, types.as_ref(), &calls);
        component
    }

    fn calls(&self) -> String {
        let calls = self.call.repeat(self.times);
        let again = if self.goes_on { "(br $again)" } else { "" };
        let start = if self.at_the_start {
            "(start $all)"
        } else {
            ""
        };
        let imports = imports(|_, name| format!(r#""client" "{name}""#));
        format!(
            r#"(module {imports} (import "page" "table" (table 1 funcref))
            (func $all (loop $again {calls} {again}))
            (elem (i32.const 0) $all) {start})"#
        )
    }
}

fn imports(name: impl Fn(&str, &str) -> String) -> String {
    IMPORTS
        .iter()
        .map(|(interface, function, takes)| {
            let name = name(interface, function);
            format!("(import {name} (func ${function} {takes}))\n")
        })
        .collect()
}

/// What the tools make of the code with the memory.
fn page() -> Vec<u8> {
    let mut resolve = Resolve::default();
    let interface = concat!(env!("CARGO_MANIFEST_DIR"), "/../parties-plugin-api/wit");
    let (package, _) = resolve.push_dir(interface).expect("the interface");
    let world = resolve.select_world(&[package], Some("client-part"));
    let world = world.expect("the world");
    // It calls none of them, but only what is named here is there for others.
    let imports = imports(|interface, name| format!(r#""{interface}" "{name}""#));
    let mut module = wat::parse_str(format!("(module {imports} {PAGE})")).expect("a module");
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8).expect("it fits");
    ComponentEncoder::default()
        .module(&module)
        .and_then(|encoder| encoder.validate(true).encode())
        .expect("a component")
}

/// Puts the module that calls behind the component, each of its imports being
/// the function of the client itself.
fn put_behind(component: &mut Vec<u8>, types: TypesRef<'_>, calls: &[u8]) {
    let kind = ComponentExportKind::Func;
    let mut functions = ComponentAliasSection::new();
    let mut lowered = CanonicalFunctionSection::new();
    for (index, (interface, name, _)) in (0..).zip(IMPORTS) {
        let instance = imported(types, interface);
        functions.alias(Alias::InstanceExport {
            instance,
            kind,
            name,
        });
        let function = types.component_function_count() + index;
        lowered.lower(
            function,
            [CanonicalOption::UTF8, CanonicalOption::Memory(0)],
        );
    }
    let mut table = ComponentAliasSection::new();
    table.alias(Alias::CoreInstanceExport {
        instance: with_table(types),
        kind: ExportKind::Table,
        name: "table",
    });
    let mut instances = InstanceSection::new();
    let client = (0..).zip(IMPORTS);
    let client: Vec<_> = client
        .map(|(index, (_, name, _))| (name, ExportKind::Func, types.function_count() + index))
        .collect();
    instances.export_items(client);
    instances.export_items([("table", ExportKind::Table, types.table_count())]);
    let made = types.core_instance_count();
    let given = [
        ("client", ModuleArg::Instance(made)),
        ("page", ModuleArg::Instance(made + 1)),
    ];
    instances.instantiate(types.module_count(), given);
    let module = RawSection {
        id: ComponentSectionId::CoreModule.into(),
        data: calls,
    };
    module.append_to_component(component);
    functions.append_to_component(component);
    lowered.append_to_component(component);
    table.append_to_component(component);
    instances.append_to_component(component);
}

/// Which instance the imported interface is.
fn imported(types: TypesRef<'_>, interface: &str) -> u32 {
    let import = types.component_item_for_import(interface);
    let Some(ComponentEntityType::Instance(import)) = import.map(|item| item.ty) else {
        panic!("{interface} is not imported");
    };
    (0..types.component_instance_count())
        .find(|index| types.component_instance_at(*index) == import)
        .expect("it is there")
}

/// Which instance the code with the memory is.
fn with_table(types: TypesRef<'_>) -> u32 {
    (0..types.core_instance_count())
        .find(|index| {
            let instance = &types[types.core_instance_at(*index)];
            instance.exports(types).contains_key("table")
        })
        .expect("it is there")
}
