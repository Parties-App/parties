//! What a server part may cost to compile and to keep: each bound is reached
//! and then passed by one.

use parties_plugin_api::limits::{
    INSTANCE_ITEM_LEN, MAX_FUNCTION_VALUES, MAX_INSTANCE_STATE_LEN, MAX_SERVER_BODIES_LEN,
    MAX_SERVER_FUNCTION_LEN, MAX_SERVER_FUNCTIONS, MAX_SERVER_INSTANCES, MAX_SERVER_MEMORIES,
    MAX_SERVER_MODULES, MAX_SERVER_SETUP, MAX_SERVER_TABLES, MAX_SERVER_TYPES,
};
use parties_plugin_api::{ComponentError, CostError, PackageError, check_cost};
use proptest::prelude::*;
use proptest::sample::Index;
use wasm_encoder::{
    BlockType, CanonicalFunctionSection, CodeSection, Component, ComponentInstanceSection,
    ComponentSectionId, ConstExpr, DataSection, ElementSection, Elements, EntityType, Function,
    FunctionSection, GlobalSection, GlobalType, ImportSection, MemorySection, MemoryType, Module,
    NestedComponentSection, RawSection, RefType, TableSection, TableType, TypeSection, ValType,
};

use crate::coded::{BRANCHES, blocks, component, cost, function, module};
use crate::made::Plugin;

#[test]
fn a_server_part_has_a_bound_on_its_functions() {
    let empty = function(0, |_| {});
    let most = vec![empty; MAX_SERVER_FUNCTIONS];
    assert_eq!(cost(&[module(0, 0, &most)]), Ok(()));
    // Those of all modules count, and those that lead into it and out of it.
    let one = module(0, 0, &most[..1]);
    let two = [module(0, 0, &most), one];
    assert_eq!(cost(&two), Err(CostError::Functions));
    let mut component = component(&[module(0, 0, &most[1..])], 1);
    let mut canonical = CanonicalFunctionSection::new();
    canonical.task_cancel();
    component.section(&canonical);
    assert_eq!(check_cost(component.as_slice()), Ok(()));
    component.section(&canonical);
    let refused = check_cost(component.as_slice());
    assert_eq!(refused, Err(CostError::Functions));
}

/// A function of exactly so many bytes, which do nothing.
fn long(len: usize) -> Function {
    // The number of its locals and its end are two of them.
    let mut function = Function::new([]);
    function.raw(vec![0x01; len - 2]);
    function.instructions().end();
    function
}

#[test]
fn a_function_and_all_of_them_have_a_length() {
    let longest = long(MAX_SERVER_FUNCTION_LEN);
    assert_eq!(
        cost(&[module(0, 0, std::slice::from_ref(&longest))]),
        Ok(())
    );
    let one_more = MAX_SERVER_FUNCTION_LEN + 1;
    assert_eq!(
        cost(&[module(0, 0, &[long(one_more)])]),
        Err(CostError::FunctionLen(one_more))
    );
    let mut most = vec![longest; MAX_SERVER_BODIES_LEN / MAX_SERVER_FUNCTION_LEN];
    assert_eq!(cost(&[module(0, 0, &most)]), Ok(()));
    most.push(function(0, |_| {}));
    assert_eq!(cost(&[module(0, 0, &most)]), Err(CostError::Bodies));
}

#[test]
fn types_have_a_number_and_a_width() {
    let types = |count: usize| {
        let mut types = TypeSection::new();
        for _ in 0..count {
            types.ty().function([], []);
        }
        let mut module = Module::new();
        module.section(&types);
        cost(&[module])
    };
    assert_eq!(types(MAX_SERVER_TYPES), Ok(()));
    assert_eq!(types(MAX_SERVER_TYPES + 1), Err(CostError::Types));
    let widest = MAX_FUNCTION_VALUES;
    assert_eq!(cost(&[module(widest, widest, &[])]), Ok(()));
    let refused = Err(CostError::Values);
    assert_eq!(cost(&[module(widest + 1, 0, &[])]), refused);
    assert_eq!(cost(&[module(0, widest + 1, &[])]), refused);
}

const NUMBER: GlobalType = GlobalType {
    val_type: ValType::I32,
    mutable: true,
    shared: false,
};

fn globals(count: usize) -> Module {
    let mut globals = GlobalSection::new();
    for _ in 0..count {
        globals.global(NUMBER, &ConstExpr::i32_const(0));
    }
    let mut module = Module::new();
    module.section(&globals);
    module
}

#[test]
fn what_is_set_up_at_the_start_is_counted_together() {
    let most = globals(MAX_SERVER_SETUP);
    assert_eq!(cost(std::slice::from_ref(&most)), Ok(()));
    let refused = Err(CostError::Setup);
    assert_eq!(cost(&[most.clone(), globals(1)]), refused);
    let mut data = Module::new();
    data.section(DataSection::new().active(0, &ConstExpr::i32_const(0), [1]));
    assert_eq!(cost(&[most, data]), refused);
    let elements = |count: usize| {
        let nothing = vec![ConstExpr::ref_null(wasm_encoder::HeapType::FUNC); count];
        let mut elements = ElementSection::new();
        elements.passive(Elements::Expressions(RefType::FUNCREF, nothing.into()));
        let mut module = Module::new();
        module.section(&elements);
        cost(&[module])
    };
    assert_eq!(elements(MAX_SERVER_SETUP - 1), Ok(()));
    assert_eq!(elements(MAX_SERVER_SETUP), refused);
}

const TABLE: TableType = TableType {
    element_type: RefType::FUNCREF,
    minimum: 0,
    maximum: None,
    table64: false,
    shared: false,
};

/// A module with so many empty memories and tables.
fn holding(memories: usize, tables: usize) -> Module {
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
        filled.table(TABLE);
    }
    let mut module = Module::new();
    module.section(&filled).section(&own);
    module
}

#[test]
fn modules_memories_and_tables_have_a_number() {
    let empty = |count| component(&vec![module(0, 0, &[]); count], 0);
    let most = empty(MAX_SERVER_MODULES);
    assert_eq!(check_cost(most.as_slice()), Ok(()));
    let beyond = empty(MAX_SERVER_MODULES + 1);
    assert_eq!(check_cost(beyond.as_slice()), Err(CostError::Modules));
    let mut beyond = most;
    beyond.section(&NestedComponentSection(&Component::new()));
    assert_eq!(check_cost(beyond.as_slice()), Err(CostError::Modules));

    let (memories, tables) = (MAX_SERVER_MEMORIES, MAX_SERVER_TABLES);
    assert_eq!(
        cost(&[holding(memories, tables - 1), holding(0, 1)]),
        Ok(())
    );
    let two = |more: Module| cost(&[holding(memories, tables), more]);
    assert_eq!(two(holding(1, 0)), Err(CostError::Memories));
    assert_eq!(two(holding(0, 1)), Err(CostError::Tables));
}

/// A module with a table that has this much room, or an imported one, and with
/// these parts put into it one after another.
fn table(room: Option<u64>, write: impl FnOnce(&mut ElementSection)) -> Module {
    let mut module = Module::new();
    let kind = TableType {
        minimum: room.unwrap_or(0),
        ..TABLE
    };
    if room.is_some() {
        module.section(TableSection::new().table(kind));
    } else {
        module.section(ImportSection::new().import("a", "b", kind));
    }
    let mut elements = ElementSection::new();
    write(&mut elements);
    module.section(&elements);
    module
}

#[test]
fn functions_put_into_tables_count_where_the_compiler_cannot_lay_them_out() {
    const LAID_OUT: u64 = 1024 * 1024;
    let numbers = |count: usize| Elements::Functions(vec![0; count].into());
    let (most, many) = (MAX_SERVER_SETUP - 1, 100_000);
    let refused = Err(CostError::Setup);
    let at = ConstExpr::i32_const;
    let active = |room, offset: &ConstExpr, count| {
        cost(&[table(room, |all| {
            all.active(None, offset, numbers(count));
        })])
    };
    // What is only named, or lies at a fixed place of a table with room.
    let named = table(Some(0), |all| {
        all.declared(numbers(many));
    });
    assert_eq!(cost(&[named]), Ok(()));
    let first = i32::try_from(LAID_OUT).expect("small") - 100_000;
    assert_eq!(active(Some(LAID_OUT), &at(first), many), Ok(()));
    // Past that room, or past what wasmtime lays out.
    assert_eq!(active(Some(LAID_OUT), &at(first + 1), many), refused);
    assert_eq!(active(Some(2 * LAID_OUT), &at(first + 1), many), refused);
    assert_eq!(active(Some(2 * LAID_OUT), &at(-1), many), refused);
    assert_eq!(active(Some(99_999), &at(0), many), refused);
    // At a place that is computed, and in a table of somebody else.
    assert_eq!(active(Some(LAID_OUT), &sum(2), many), refused);
    assert_eq!(active(None, &at(0), many), refused);
    assert_eq!(active(None, &at(0), most), Ok(()));
    assert_eq!(active(None, &at(0), most + 1), refused);
    // For later.
    let passive = |count| {
        cost(&[table(Some(LAID_OUT), |all| {
            all.passive(numbers(count));
        })])
    };
    assert_eq!(passive(most), Ok(()));
    assert_eq!(passive(most + 1), refused);
    // wasmtime lays out nothing behind the first part it cannot.
    let behind = table(Some(LAID_OUT), |all| {
        all.active(None, &sum(2), numbers(1));
        all.active(None, &at(0), numbers(many));
    });
    assert_eq!(cost(&[behind]), refused);
}

#[test]
fn a_table_filled_with_something_is_not_laid_out() {
    let nothing = ConstExpr::ref_null(wasm_encoder::HeapType::FUNC);
    let kind = TableType {
        minimum: 100_000,
        ..TABLE
    };
    let mut module = Module::new();
    module.section(TableSection::new().table_with_init(kind, &nothing));
    let numbers = Elements::Functions(vec![0; 100_000].into());
    let mut elements = ElementSection::new();
    elements.active(None, &ConstExpr::i32_const(0), numbers);
    module.section(&elements);
    assert_eq!(cost(&[module]), Err(CostError::Setup));
}

/// A long sum, which wasm-encoder and the compiler both take.
fn sum(steps: usize) -> ConstExpr {
    let one = ConstExpr::i32_const(0);
    (0..steps / 2).fold(one, |sum, _| sum.with_i32_const(1).with_i32_add())
}

#[test]
fn a_long_expression_counts_with_each_step() {
    let global = |steps: usize| {
        let mut module = Module::new();
        module.section(GlobalSection::new().global(NUMBER, &sum(steps)));
        cost(&[module])
    };
    let refused = Err(CostError::Setup);
    assert_eq!(global(MAX_SERVER_SETUP - 2), Ok(()));
    assert_eq!(global(MAX_SERVER_SETUP), refused);
    let mut data = Module::new();
    data.section(DataSection::new().active(0, &sum(MAX_SERVER_SETUP), [1]));
    assert_eq!(cost(&[data]), refused);
    let nothing = || ConstExpr::ref_null(wasm_encoder::HeapType::FUNC);
    let mut elements = ElementSection::new();
    let numbers = Elements::Functions(vec![].into());
    elements.active(Some(0), &sum(MAX_SERVER_SETUP), numbers);
    let mut module = Module::new();
    module.section(&elements);
    assert_eq!(cost(&[module]), refused);
    let long = (0..=MAX_SERVER_SETUP).fold(nothing(), |long, _| long.with_i32_add());
    let mut elements = ElementSection::new();
    elements.passive(Elements::Expressions(
        RefType::FUNCREF,
        vec![long.clone()].into(),
    ));
    let mut module = Module::new();
    module.section(&elements);
    assert_eq!(cost(&[module]), refused);
    let mut module = Module::new();
    module.section(TableSection::new().table_with_init(TABLE, &long));
    assert_eq!(cost(&[module]), refused);
}

#[test]
fn there_are_only_so_many_instances() {
    let small = [module(0, 0, &[])];
    let most = component(&small, MAX_SERVER_INSTANCES);
    assert_eq!(check_cost(most.as_slice()), Ok(()));
    let beyond = component(&small, MAX_SERVER_INSTANCES + 1).finish();
    assert_eq!(check_cost(&beyond), Err(CostError::Instances));
    // Those of components are instances too.
    let mut whole = most;
    whole.section(&NestedComponentSection(&Component::new()));
    let mut instances = ComponentInstanceSection::new();
    instances.instantiate(
        0,
        Vec::<(&str, wasm_encoder::ComponentExportKind, u32)>::new(),
    );
    whole.section(&instances);
    assert_eq!(check_cost(whole.as_slice()), Err(CostError::Instances));
}

/// What is kept for all of the instances: functions, imports and globals.
#[test]
fn what_instances_take_is_bounded_together() {
    let items = MAX_INSTANCE_STATE_LEN / INSTANCE_ITEM_LEN / MAX_SERVER_INSTANCES;
    let state = |functions: usize, imports: usize, globals: usize| {
        let mut module = Module::new();
        let mut types = TypeSection::new();
        types.ty().function([], []);
        module.section(&types);
        let mut imported = ImportSection::new();
        for _ in 0..imports {
            imported.import("a", "b", EntityType::Function(0));
        }
        module.section(&imported);
        let mut own = FunctionSection::new();
        let mut code = CodeSection::new();
        for _ in 0..functions {
            own.function(0);
            code.function(&function(0, |_| {}));
        }
        module.section(&own);
        let mut numbers = GlobalSection::new();
        for _ in 0..globals {
            numbers.global(NUMBER, &ConstExpr::i32_const(0));
        }
        module.section(&numbers).section(&code);
        check_cost(component(&[module], MAX_SERVER_INSTANCES).as_slice())
    };
    assert_eq!(state(items - 200, 100, 100), Ok(()));
    let refused = Err(CostError::InstanceState);
    assert_eq!(state(items - 199, 100, 100), refused);
    assert_eq!(state(items - 200, 101, 100), refused);
    assert_eq!(state(items - 200, 100, 101), refused);
}

#[test]
fn a_component_inside_has_no_code_and_makes_nothing() {
    let refused = |inner: &Component| {
        let mut outer = Component::new();
        outer.section(&NestedComponentSection(inner));
        assert_eq!(check_cost(outer.as_slice()), Err(CostError::Composed));
    };
    refused(&component(&[module(0, 0, &[])], 0));
    refused(&component(&[], 0));
    let mut inner = Component::new();
    inner.section(&NestedComponentSection(&Component::new()));
    refused(&inner);
    let mut inner = Component::new();
    inner.section(CanonicalFunctionSection::new().task_cancel());
    refused(&inner);
    let mut inner = Component::new();
    inner.section(&ComponentInstanceSection::new());
    refused(&inner);
}

#[test]
fn what_cannot_be_read_is_no_component() {
    let broken = |data: &[u8]| {
        let refused = check_cost(data);
        assert!(matches!(refused, Err(CostError::Broken(_))), "{refused:?}");
    };
    broken(b"");
    broken(b"no code");
    broken(&module(0, 0, &[]).finish());
    // A function without a type, one with an end too many, and a branch out.
    let mut untyped = Module::new();
    untyped.section(&RawSection {
        id: 10,
        data: &[1, 2, 0, 0x0b],
    });
    broken(component(&[untyped], 0).as_slice());
    let ends = function(0, |code| {
        code.end().end();
    });
    broken(component(&[module(0, 0, &[ends])], 0).as_slice());
    let out = function(0, |code| {
        code.br(7);
    });
    broken(component(&[module(0, 0, &[out])], 0).as_slice());
    let mut cut = Component::new();
    cut.section(&RawSection {
        id: ComponentSectionId::CoreModule.into(),
        data: b"\0asm",
    });
    broken(cut.as_slice());
}

#[test]
fn a_package_with_such_a_server_part_is_refused() {
    let plugin = Plugin::music();
    let mut server = plugin.files["server.wasm"].clone();
    // The same component, with one more module at its end.
    let heavy = function(1000, |code| blocks(code, 2 * BRANCHES));
    let heavy = component(&[module(0, 0, &[heavy])], 0).finish();
    server.extend_from_slice(&heavy[8..]);
    match plugin.with("server.wasm", server).refused() {
        PackageError::Component { file, error } => {
            assert_eq!(file, "server.wasm");
            assert_eq!(error, ComponentError::Cost(CostError::FunctionWeight));
        }
        other => panic!("{other}"),
    }
}

/// Some of everything that is read.
fn varied() -> Vec<u8> {
    let body = function(3, |code| {
        blocks(code, 3);
        code.loop_(BlockType::Empty)
            .local_get(0)
            .if_(BlockType::Empty);
        code.i32_const(1).call(0).drop().else_().br(1).end().end();
        code.block(BlockType::Empty)
            .local_get(1)
            .br_table([0, 1], 0)
            .end();
        code.local_get(2);
    });
    let mut with_data = holding(1, 1);
    with_data.section(DataSection::new().active(0, &sum(4), [1, 2]));
    component(&[module(1, 1, &[body]), globals(3), with_data], 2).finish()
}

proptest! {
    #[test]
    fn a_changed_component_is_weighed_or_refused(changes in proptest::collection::vec((any::<Index>(), any::<u8>()), 1..4)) {
        static WHOLE: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(varied);
        prop_assert_eq!(check_cost(&WHOLE), Ok(()));
        let mut bytes = WHOLE.clone();
        for (at, value) in changes {
            let at = at.index(bytes.len());
            bytes[at] = value;
        }
        let _ = check_cost(&bytes);
    }
}
