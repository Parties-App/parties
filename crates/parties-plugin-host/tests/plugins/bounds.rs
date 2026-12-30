//! What a component may have beside its memory, with components no compiler
//! makes.

use parties_plugin_api::limits::{
    MAX_FUNCTION_WEIGHT, MAX_SERVER_INSTANCES, MAX_SERVER_MEMORIES, MAX_SERVER_TABLES,
};
use parties_plugin_host::CompileError;
use parties_plugin_host::limits::MAX_HANDLES;
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, DataSection, ElementSection, Elements, Function,
    FunctionSection, GlobalSection, GlobalType, MemorySection, MemoryType, Module, RefType,
    TableSection, TableType, TypeSection, ValType,
};

use crate::common::grown::{holding, with_handles, with_module};
use crate::common::{Escape, MANIFEST, host, reason};

/// Runs a component that must still be the plugin it was.
async fn works(component: Vec<u8>, what: &str) {
    let code = host().compile(component).await.expect(what);
    let mut escape = Escape::start_in(host(), code, MANIFEST, |_| {});
    escape.open_page(1, 1).await;
    escape.expect(&[("say hello", "say hello")]).await;
}

/// Runs a component that must not start, and answers why.
async fn fails(component: Vec<u8>, what: &str) -> String {
    let code = host().compile(component).await.expect(what);
    let mut escape = Escape::start_in(host(), code, MANIFEST, |_| {});
    reason(&escape.ended().await.0)
}

async fn refused(component: Vec<u8>) -> String {
    match host().compile(component).await {
        Err(CompileError::Code(reason)) => reason,
        other => panic!("{other:?}"),
    }
}

/// What it reckons with several numbers at once is right, on every processor.
#[tokio::test]
async fn it_reckons_with_several_numbers_at_once() {
    let mut escape = Escape::start().await;
    let plain = "49,64,81,100 10,9,64,49 2147483647,-1,0,7 3,1,2,2 23089744183296";
    let relaxed = "15,17,19,21 7,7,7,7 15,7,19,7 15,17,18,18 21,24,27,30";
    escape
        .expect(&[("reckon plain 7", plain), ("reckon relaxed 7", relaxed)])
        .await;
}

// What Rust makes has one memory, two tables and three instances.

#[tokio::test]
async fn memories_of_all_instances_have_a_number() {
    let two = holding(2, 0);
    let most = (MAX_SERVER_MEMORIES - 1) / 2;
    works(with_module(&two, most), "as many memories as it may").await;
    let why = fails(with_module(&two, most + 1), "one too many").await;
    assert!(why.contains("memory count too high"), "{why}");
}

#[tokio::test]
async fn tables_of_all_instances_have_a_number() {
    let two = holding(0, 2);
    let most = (MAX_SERVER_TABLES - 2) / 2;
    works(with_module(&two, most), "as many tables as it may").await;
    let why = fails(with_module(&two, most + 1), "one too many").await;
    assert!(why.contains("table count too high"), "{why}");
}

#[tokio::test]
async fn instances_have_a_number() {
    let empty = holding(0, 0);
    let most = MAX_SERVER_INSTANCES - 3;
    works(with_module(&empty, most), "as many instances as it may").await;
    let why = refused(with_module(&empty, most + 1)).await;
    assert!(why.contains("instances"), "{why}");
}

#[tokio::test]
async fn handles_of_its_own_have_a_number() {
    let most = i32::try_from(MAX_HANDLES).expect("few");
    // It needs a few for itself.
    works(with_handles(most - 200), "as many handles as it may").await;
    let why = fails(with_handles(most + 1), "too many").await;
    assert!(why.contains("handle"), "{why}");
}

/// Nothing but globals: what the host keeps for them was a gigabyte once.
#[tokio::test]
async fn what_an_instance_holds_beside_its_memory_is_counted() {
    let mut globals = GlobalSection::new();
    let number = GlobalType {
        val_type: ValType::I64,
        mutable: true,
        shared: false,
    };
    for _ in 0..300_000 {
        globals.global(number, &ConstExpr::i64_const(0));
    }
    let mut module = Module::new();
    module.section(&globals);
    let why = refused(with_module(&module, 13)).await;
    assert!(why.contains("globals"), "{why}");
}

/// A small function a compiler needs gigabytes for.
#[tokio::test]
async fn what_costs_too_much_is_not_compiled() {
    let mut types = TypeSection::new();
    types.ty().function([], []);
    let mut functions = FunctionSection::new();
    functions.function(0);
    let mut body = Function::new([(1000, ValType::I32)]);
    let mut code = body.instructions();
    for _ in 0..MAX_FUNCTION_WEIGHT / 1000 {
        code.block(BlockType::Empty).local_get(0).br_if(0).end();
    }
    code.end();
    let mut bodies = CodeSection::new();
    bodies.function(&body);
    let mut module = Module::new();
    module.section(&types).section(&functions).section(&bodies);
    let why = refused(with_module(&module, 1)).await;
    assert!(why.contains("too many branches"), "{why}");
}

/// Tables and a memory whose first contents the compiler lays out: five
/// mebibytes for one element, and twice as much as there is data.
fn laid_out(tables: u32) -> Module {
    const ELEMENTS: i32 = 1 << 20;
    const DATA: usize = 5 * 1024 * 1024;
    let mut types = TypeSection::new();
    types.ty().function([], []);
    let mut functions = FunctionSection::new();
    functions.function(0);
    let (mut own, mut elements) = (TableSection::new(), ElementSection::new());
    for table in 0..tables {
        own.table(TableType {
            element_type: RefType::FUNCREF,
            minimum: 1 << 20,
            maximum: None,
            table64: false,
            shared: false,
        });
        let last = ConstExpr::i32_const(ELEMENTS - 1);
        elements.active(Some(table), &last, Elements::Functions(vec![0].into()));
    }
    let mut memories = MemorySection::new();
    memories.memory(MemoryType {
        minimum: 320,
        maximum: None,
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    let mut data = DataSection::new();
    for offset in [0, 3 * DATA - 100_000] {
        let offset = i32::try_from(offset).expect("it fits");
        data.active(0, &ConstExpr::i32_const(offset), vec![1; DATA]);
    }
    let mut body = Function::new([]);
    body.instructions().end();
    let mut bodies = CodeSection::new();
    bodies.function(&body);
    let mut module = Module::new();
    module.section(&types).section(&functions).section(&own);
    module.section(&memories).section(&elements);
    module.section(&bodies).section(&data);
    module
}

#[tokio::test]
async fn what_is_large_when_it_is_compiled_is_not_kept() {
    let fits = host().compile(with_module(&laid_out(1), 1)).await;
    assert!(fits.is_ok(), "{fits:?}");
    let why = refused(with_module(&laid_out(6), 1)).await;
    assert_eq!(why, "it is too large when it is compiled");
}
