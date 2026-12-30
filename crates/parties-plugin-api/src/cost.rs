//! What a server part costs the host to compile and to keep, read before
//! either (docs/architecture/21-plugins.md, section 4.3).
//!
//! No compiler has a bound of its own for that: a component of a few kilobytes
//! can make it take gigabytes. What drives the cost is counted here instead,
//! and the bounds are several times what large programs have.

mod body;

use wasmparser::{
    ComponentInstance, CompositeInnerType, ConstExpr, Data, DataKind, Element, ElementItems,
    ElementKind, Encoding, Instance, Operator, Parser, Payload, SectionLimited, SubType, Table,
    TableInit, TypeRef,
};

use crate::limits::{
    INSTANCE_ITEM_LEN, MAX_CODE_WEIGHT, MAX_FUNCTION_VALUES, MAX_FUNCTION_WEIGHT,
    MAX_INSTANCE_STATE_LEN, MAX_LOOP_DEPTH, MAX_SERVER_BODIES_LEN, MAX_SERVER_FUNCTION_LEN,
    MAX_SERVER_FUNCTIONS, MAX_SERVER_INSTANCES, MAX_SERVER_MEMORIES, MAX_SERVER_MODULES,
    MAX_SERVER_SETUP, MAX_SERVER_TABLES, MAX_SERVER_TYPES,
};
use crate::shown::shown;

/// The most functions of a table wasmtime lays out while it compiles.
const MAX_LAID_OUT: u64 = 1024 * 1024;

/// Why a server part costs too much.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CostError {
    /// It is no component, or damaged.
    #[error("it is no component, or damaged: {0}")]
    Broken(String),
    /// Too many functions, those that lead into it and out of it included.
    #[error("it has more than {MAX_SERVER_FUNCTIONS} functions")]
    Functions,
    /// Too much code.
    #[error("its functions have more than {MAX_SERVER_BODIES_LEN} bytes together")]
    Bodies,
    /// One of the functions is too large.
    #[error("one of its functions has {0} bytes, {MAX_SERVER_FUNCTION_LEN} are allowed")]
    FunctionLen(usize),
    /// One of the functions branches too much for the values it has.
    #[error("one of its functions has too many branches for the number of its values")]
    FunctionWeight,
    /// All of them do together.
    #[error("its functions have too many branches for the number of their values")]
    CodeWeight,
    /// Too many loops inside of each other.
    #[error("more than {MAX_LOOP_DEPTH} loops in it lie in each other")]
    Loops,
    /// Too many types.
    #[error("it has more than {MAX_SERVER_TYPES} types")]
    Types,
    /// A function that is given or gives too much.
    #[error("one of its functions is given or gives more than {MAX_FUNCTION_VALUES} values")]
    Values,
    /// Too much that is set up when it starts.
    #[error(
        "it has more than {MAX_SERVER_SETUP} globals, pieces of data, functions put into tables \
         and steps to compute them"
    )]
    Setup,
    /// Too many modules and components inside.
    #[error("it has more than {MAX_SERVER_MODULES} modules and components inside")]
    Modules,
    /// Too many memories.
    #[error("it has more than {MAX_SERVER_MEMORIES} memories")]
    Memories,
    /// Too many tables.
    #[error("it has more than {MAX_SERVER_TABLES} tables")]
    Tables,
    /// Too many instances.
    #[error("it makes more than {MAX_SERVER_INSTANCES} instances")]
    Instances,
    /// Too much to keep for each instance.
    #[error("its instances have too many functions, imports and globals")]
    InstanceState,
    /// Components with code inside of it.
    #[error("it is put together from several components")]
    Composed,
}

/// Checks what a `server.wasm` costs to compile and to keep.
///
/// # Errors
///
/// A [`CostError`] with the first bound that is passed.
pub fn check_cost(data: &[u8]) -> Result<(), CostError> {
    let mut cost = Cost::default();
    for payload in Parser::new(0).parse_all(data) {
        cost.add(payload?)?;
    }
    if cost.instances.saturating_mul(cost.items) > MAX_INSTANCE_STATE_LEN / INSTANCE_ITEM_LEN {
        return Err(CostError::InstanceState);
    }
    Ok(())
}

impl From<wasmparser::BinaryReaderError> for CostError {
    fn from(error: wasmparser::BinaryReaderError) -> Self {
        Self::Broken(shown(error.message()))
    }
}

/// What the parser is inside of, beside the component itself.
enum Inside {
    Module(Module),
    /// Such as names an interface it exports. It has no code.
    Component,
}

/// What the bodies of a module refer to.
#[derive(Default)]
struct Module {
    types: Vec<SubType>,
    /// The number of the type of each function, imported ones first.
    functions: Vec<u32>,
    /// How many of them have been imported, or their body read.
    known: usize,
    /// How many functions each table begins with room for. Nothing for one that
    /// is imported or filled with something, for the compiler does not lay out
    /// what is in those.
    tables: Vec<Option<u64>>,
}

/// What was counted so far.
#[derive(Default)]
struct Cost {
    inside: Vec<Inside>,
    functions: usize,
    bodies: usize,
    weight: u64,
    types: usize,
    setup: usize,
    modules: usize,
    memories: usize,
    tables: usize,
    instances: usize,
    /// What wasmtime keeps for every instance of a module, over all modules.
    items: usize,
}

/// Adds to a count that has a bound.
fn count(sum: &mut usize, more: usize, most: usize, error: CostError) -> Result<(), CostError> {
    *sum = sum.saturating_add(more);
    if *sum > most { Err(error) } else { Ok(()) }
}

impl Cost {
    fn add(&mut self, payload: Payload<'_>) -> Result<(), CostError> {
        match payload {
            Payload::Version {
                encoding: Encoding::Module,
                ..
            } if self.inside.is_empty() => {
                return Err(CostError::Broken("it is a module".to_owned()));
            }
            Payload::ModuleSection { .. } => {
                self.enter(Inside::Module(Module::default()))?;
            }
            Payload::ComponentSection { .. } => self.enter(Inside::Component)?,
            Payload::End(_) => {
                self.inside.pop();
            }
            Payload::InstanceSection(section) => self.core_instances(section)?,
            Payload::ComponentInstanceSection(section) => self.component_instances(section)?,
            Payload::ComponentCanonicalSection(section) => {
                self.only_outermost()?;
                self.functions(section.count())?;
            }
            Payload::MemorySection(section) => {
                let more = size(section.count());
                count(
                    &mut self.memories,
                    more,
                    MAX_SERVER_MEMORIES,
                    CostError::Memories,
                )?;
            }
            Payload::TableSection(section) => self.tables(section)?,
            Payload::DataSection(section) => self.data(section)?,
            Payload::ElementSection(section) => self.elements(section)?,
            Payload::GlobalSection(section) => {
                self.setup(section.count())?;
                for global in section {
                    self.expression(&global?.init_expr)?;
                }
            }
            payload => self.add_to_module(payload)?,
        }
        Ok(())
    }

    fn add_to_module(&mut self, payload: Payload<'_>) -> Result<(), CostError> {
        let Some(Inside::Module(module)) = self.inside.last_mut() else {
            return Ok(());
        };
        match payload {
            Payload::TypeSection(section) => {
                for group in section {
                    let types = group?.into_types();
                    count(
                        &mut self.types,
                        types.len(),
                        MAX_SERVER_TYPES,
                        CostError::Types,
                    )?;
                    for kind in types {
                        check_values(&kind)?;
                        module.types.push(kind);
                    }
                }
            }
            Payload::ImportSection(section) => {
                for import in section.into_imports() {
                    self.items = self.items.saturating_add(1);
                    match import?.ty {
                        TypeRef::Func(kind) | TypeRef::FuncExact(kind) => {
                            module.functions.push(kind);
                            module.known += 1;
                        }
                        TypeRef::Table(_) => module.tables.push(None),
                        _ => {}
                    }
                }
            }
            Payload::FunctionSection(section) => {
                self.functions(section.count())?;
                let Some(Inside::Module(module)) = self.inside.last_mut() else {
                    return Ok(());
                };
                for kind in section {
                    self.items = self.items.saturating_add(1);
                    module.functions.push(kind?);
                }
            }
            Payload::CodeSectionEntry(code) => {
                let len = code.range().len();
                if len > MAX_SERVER_FUNCTION_LEN {
                    return Err(CostError::FunctionLen(len));
                }
                count(
                    &mut self.bodies,
                    len,
                    MAX_SERVER_BODIES_LEN,
                    CostError::Bodies,
                )?;
                let weight = body::weigh(module, module.known, &code)?;
                module.known += 1;
                self.weight = self.weight.saturating_add(weight);
                if weight > MAX_FUNCTION_WEIGHT {
                    return Err(CostError::FunctionWeight);
                }
                if self.weight > MAX_CODE_WEIGHT {
                    return Err(CostError::CodeWeight);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn functions(&mut self, more: u32) -> Result<(), CostError> {
        count(
            &mut self.functions,
            size(more),
            MAX_SERVER_FUNCTIONS,
            CostError::Functions,
        )
    }

    fn enter(&mut self, inside: Inside) -> Result<(), CostError> {
        self.only_outermost()?;
        self.inside.push(inside);
        count(&mut self.modules, 1, MAX_SERVER_MODULES, CostError::Modules)
    }

    /// Code in the components inside would be compiled once and run as often
    /// as they are put into each other.
    fn only_outermost(&self) -> Result<(), CostError> {
        if self.inside.is_empty() {
            Ok(())
        } else {
            Err(CostError::Composed)
        }
    }

    fn core_instances(
        &mut self,
        section: SectionLimited<'_, Instance<'_>>,
    ) -> Result<(), CostError> {
        self.only_outermost()?;
        for instance in section {
            if matches!(instance?, Instance::Instantiate { .. }) {
                self.instance()?;
            }
        }
        Ok(())
    }

    fn component_instances(
        &mut self,
        section: SectionLimited<'_, ComponentInstance<'_>>,
    ) -> Result<(), CostError> {
        self.only_outermost()?;
        for instance in section {
            if matches!(instance?, ComponentInstance::Instantiate { .. }) {
                self.instance()?;
            }
        }
        Ok(())
    }

    fn instance(&mut self) -> Result<(), CostError> {
        count(
            &mut self.instances,
            1,
            MAX_SERVER_INSTANCES,
            CostError::Instances,
        )
    }

    fn tables(&mut self, section: SectionLimited<'_, Table<'_>>) -> Result<(), CostError> {
        let more = size(section.count());
        count(&mut self.tables, more, MAX_SERVER_TABLES, CostError::Tables)?;
        for table in section {
            let table = table?;
            let room = match table.init {
                TableInit::RefNull => Some(table.ty.initial),
                TableInit::Expr(first) => {
                    self.expression(&first)?;
                    None
                }
            };
            if let Some(Inside::Module(module)) = self.inside.last_mut() {
                module.tables.push(room);
            }
        }
        Ok(())
    }

    fn data(&mut self, section: SectionLimited<'_, Data<'_>>) -> Result<(), CostError> {
        self.setup(section.count())?;
        for data in section {
            if let DataKind::Active { offset_expr, .. } = data?.kind {
                self.expression(&offset_expr)?;
            }
        }
        Ok(())
    }

    /// Each element is code that puts it into its table, except where the
    /// compiler can lay the table out: up to the first part of one it cannot.
    fn elements(&mut self, section: SectionLimited<'_, Element<'_>>) -> Result<(), CostError> {
        self.setup(section.count())?;
        let mut is_laid_out = true;
        for element in section {
            let element = element?;
            if let ElementKind::Active { offset_expr, .. } = &element.kind {
                self.expression(offset_expr)?;
                is_laid_out &= self.is_laid_out(&element);
            }
            match element.items {
                ElementItems::Functions(functions) => {
                    let costs_nothing = match element.kind {
                        ElementKind::Declared => true,
                        ElementKind::Active { .. } => is_laid_out,
                        ElementKind::Passive => false,
                    };
                    if !costs_nothing {
                        self.setup(functions.count())?;
                    }
                }
                ElementItems::Expressions(_, expressions) => {
                    self.setup(expressions.count())?;
                    for expression in expressions {
                        self.expression(&expression?)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether these are functions at a fixed place of a table of the module
    /// itself, which has room for them from the beginning.
    fn is_laid_out(&self, element: &Element<'_>) -> bool {
        let Some(Inside::Module(module)) = self.inside.last() else {
            return false;
        };
        let ElementKind::Active {
            table_index,
            offset_expr,
        } = &element.kind
        else {
            return false;
        };
        let ElementItems::Functions(functions) = &element.items else {
            return false;
        };
        let table = module.tables.get(size(table_index.unwrap_or(0)));
        let (Some(Some(room)), Some(offset)) = (table, fixed(offset_expr)) else {
            return false;
        };
        let end = u64::from(offset) + u64::from(functions.count());
        end <= (*room).min(MAX_LAID_OUT)
    }

    /// An expression is one instruction as a rule and its end, but it may be a
    /// long sum. Each more counts like another global.
    fn expression(&mut self, expression: &ConstExpr<'_>) -> Result<(), CostError> {
        for operator in expression.get_operators_reader().into_iter().skip(2) {
            operator?;
            count(&mut self.setup, 1, MAX_SERVER_SETUP, CostError::Setup)?;
        }
        Ok(())
    }

    fn setup(&mut self, more: u32) -> Result<(), CostError> {
        self.items = self.items.saturating_add(size(more));
        count(
            &mut self.setup,
            size(more),
            MAX_SERVER_SETUP,
            CostError::Setup,
        )
    }
}

/// The number an expression is, if nothing has to be computed for it.
fn fixed(expression: &ConstExpr<'_>) -> Option<u32> {
    let mut operators = expression.get_operators_reader().into_iter();
    match (operators.next(), operators.next()) {
        (Some(Ok(Operator::I32Const { value })), Some(Ok(Operator::End))) => {
            Some(value.cast_unsigned())
        }
        _ => None,
    }
}

fn check_values(kind: &SubType) -> Result<(), CostError> {
    if let CompositeInnerType::Func(kind) = &kind.composite_type.inner
        && kind.params().len().max(kind.results().len()) > MAX_FUNCTION_VALUES
    {
        return Err(CostError::Values);
    }
    Ok(())
}

fn size(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}
