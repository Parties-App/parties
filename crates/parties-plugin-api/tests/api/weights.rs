//! What the functions of a server part weigh for a compiler: the bound is
//! nearly reached and then passed.

use parties_plugin_api::CostError;
use parties_plugin_api::limits::{
    MAX_CODE_WEIGHT, MAX_FUNCTION_VALUES, MAX_FUNCTION_WEIGHT, MAX_LOOP_DEPTH,
};
use wasm_encoder::{BlockType, HeapType, InstructionSink, ValType};

use crate::coded::{BRANCHES, blocks, cost, function, module, weigh};

#[test]
fn branches_weigh_as_much_as_there_are_values() {
    // A little of it is for the beginning.
    let (fits, beyond) = (BRANCHES - 10, BRANCHES + 10);
    assert_eq!(weigh(1000, |code| blocks(code, fits)), Ok(()));
    let refused = Err(CostError::FunctionWeight);
    assert_eq!(weigh(1000, |code| blocks(code, beyond)), refused);
    // Values that wait for an operator are values too.
    let waiting = |count| {
        move |code: &mut InstructionSink<'_>| {
            for _ in 0..999 {
                code.local_get(0);
            }
            blocks(code, count);
            for _ in 0..999 {
                code.drop();
            }
        }
    };
    assert_eq!(weigh(1, waiting(fits)), Ok(()));
    assert_eq!(weigh(1, waiting(beyond)), refused);
    // And so are those a function is given.
    let given = |count| module(50, 0, &[function(950, |code| blocks(code, count))]);
    assert_eq!(cost(&[given(fits)]), Ok(()));
    assert_eq!(cost(&[given(beyond)]), refused);
}

#[test]
fn every_way_a_function_parts_is_counted() {
    let refused = Err(CostError::FunctionWeight);
    let table = |targets: usize| {
        weigh(1000, |code| {
            code.block(BlockType::Empty).local_get(0);
            code.br_table(vec![0; targets], 0).end();
        })
    };
    assert_eq!(table(2 * BRANCHES - 10), Ok(()));
    assert_eq!(table(2 * BRANCHES + 10), refused);
    let ifs = |count: usize| {
        weigh(1000, |code| {
            for _ in 0..count {
                code.local_get(0).if_(BlockType::Empty).else_().end();
            }
        })
    };
    // One place inside, one after it and one for the other way.
    assert_eq!(ifs(BRANCHES * 2 / 3 - 10), Ok(()));
    assert_eq!(ifs(BRANCHES * 2 / 3 + 10), refused);
    let loops = |count: usize| {
        weigh(1000, |code| {
            for _ in 0..count {
                code.loop_(BlockType::Empty).br(0).end();
            }
        })
    };
    // Beside the loop and what follows, the check whether the time is up.
    assert_eq!(loops(BRANCHES / 3 - 10), Ok(()));
    assert_eq!(loops(BRANCHES / 3 + 10), refused);
}

/// One step for whoever writes it and several blocks for the compiler.
#[test]
fn a_step_that_hides_branches_weighs_like_them() {
    type Write = fn(&mut InstructionSink<'_>);
    let hidden: [(&str, usize, Write); 14] = [
        ("table.get", 2, |code| {
            code.local_get(0).table_get(0).drop();
        }),
        ("call_indirect", 2, |code| {
            code.local_get(0).call_indirect(0, 0);
        }),
        ("table.fill", 5, |code| {
            code.local_get(0).ref_null(HeapType::FUNC).local_get(0);
            code.table_fill(0);
        }),
        ("table.grow", 8, |code| {
            code.ref_null(HeapType::FUNC).local_get(0).table_grow(0);
            code.drop();
        }),
        ("table.init", 7, |code| {
            code.local_get(0).local_get(0).local_get(0).table_init(0, 0);
        }),
        ("table.copy", 11, |code| {
            code.local_get(0).local_get(0).local_get(0).table_copy(0, 0);
        }),
        ("memory.fill", 3, |code| {
            code.local_get(0).local_get(0).local_get(0).memory_fill(0);
        }),
        ("memory.copy", 3, |code| {
            code.local_get(0)
                .local_get(0)
                .local_get(0)
                .memory_copy(0, 0);
        }),
        ("memory.init", 3, |code| {
            code.local_get(0)
                .local_get(0)
                .local_get(0)
                .memory_init(0, 0);
        }),
        ("memory.grow", 3, |code| {
            code.local_get(0).memory_grow(0).drop();
        }),
        ("br_on_null", 1, |code| {
            code.block(BlockType::Empty).ref_null(HeapType::FUNC);
            code.br_on_null(0).drop().end();
        }),
        ("br_on_non_null", 1, |code| {
            code.block(BlockType::Result(ValType::FUNCREF));
            code.ref_null(HeapType::FUNC).br_on_non_null(0);
            code.ref_null(HeapType::FUNC).end().drop();
        }),
        ("two of them", 4, |code| {
            code.local_get(0).table_get(0).drop();
            code.local_get(0).table_get(0).drop();
        }),
        ("nothing", 0, |code| {
            code.local_get(0).drop();
        }),
    ];
    for (name, ways, write) in hidden {
        // The blocks around the last ones are places too.
        let ways = ways + usize::from(name.starts_with("br_"));
        let steps = |count: usize| {
            weigh(10_000, |code| {
                for _ in 0..count {
                    write(code);
                }
            })
        };
        let most = MAX_FUNCTION_WEIGHT as usize / 10_020;
        if ways == 0 {
            assert_eq!(steps(10 * most), Ok(()), "{name}");
            continue;
        }
        let refused = Err(CostError::FunctionWeight);
        assert_eq!(steps((most - 5) / ways), Ok(()), "{name}");
        assert_eq!(steps(most / ways + 1), refused, "{name}");
    }
}

#[test]
fn what_nothing_leads_to_weighs_nothing_and_what_follows_does() {
    let hidden = |after: usize| {
        weigh(1000, |code| {
            code.block(BlockType::Empty).br(0);
            blocks(code, 2 * BRANCHES);
            code.end();
            blocks(code, after);
        })
    };
    assert_eq!(hidden(BRANCHES - 10), Ok(()));
    assert_eq!(hidden(BRANCHES + 10), Err(CostError::FunctionWeight));
    let after_else = weigh(1000, |code| {
        code.local_get(0)
            .if_(BlockType::Empty)
            .unreachable()
            .else_();
        blocks(code, BRANCHES + 10);
        code.end();
    });
    assert_eq!(after_else, Err(CostError::FunctionWeight));
}

#[test]
fn a_value_that_goes_from_block_to_block_weighs_with_their_number() {
    // Twice as many weigh four times as much.
    let handed = |count: usize| {
        weigh(1, |code| {
            for _ in 0..count {
                code.block(BlockType::Result(ValType::I32)).local_get(0);
                code.end().local_set(0);
            }
        })
    };
    assert_eq!(handed(1900), Ok(()));
    assert_eq!(handed(2100), Err(CostError::FunctionWeight));
}

#[test]
fn a_call_weighs_what_it_hands_over() {
    let calls = |count: usize| {
        let give = |code: &mut InstructionSink<'_>| {
            for _ in 0..MAX_FUNCTION_VALUES {
                code.i32_const(0);
            }
        };
        let body = function(0, |code| {
            give(code);
            for _ in 0..count {
                code.call(0);
            }
        });
        cost(&[module(MAX_FUNCTION_VALUES, MAX_FUNCTION_VALUES, &[body])])
    };
    // And 40 for the call itself.
    let most = MAX_FUNCTION_WEIGHT as usize / (2 * MAX_FUNCTION_VALUES + 40);
    assert_eq!(calls(most - 5), Ok(()));
    assert_eq!(calls(most + 5), Err(CostError::FunctionWeight));
}

/// A few bytes of them are a dozen instructions of the machine or more.
#[test]
fn what_gets_long_in_the_machine_weighs_more() {
    // Each takes one value and gives one.
    let fits = |weight: usize, on_lanes: bool, step: fn(&mut InstructionSink<'_>)| {
        let chain = |count: usize| {
            weigh(0, |code| {
                code.i32_const(1);
                if on_lanes {
                    code.i8x16_splat();
                }
                for _ in 0..count {
                    step(code);
                }
                code.drop();
            })
        };
        let most = MAX_FUNCTION_WEIGHT as usize / (weight + 2);
        assert_eq!(chain(most - 10), Ok(()));
        assert_eq!(chain(most + 10), Err(CostError::FunctionWeight));
    };
    fits(40, true, |code| _ = code.f32x4_sqrt());
    fits(120, true, |code| _ = code.i8x16_popcnt());
    fits(120, true, |code| _ = code.i32x4_relaxed_trunc_f32x4_u());
    // Those on one number are no exception.
    fits(40, false, |code| _ = code.i32_clz());
    fits(120, false, |code| _ = code.i32_popcnt());
}

/// Four bytes for fifty thousand numbers, which are all set to zero.
#[test]
fn the_values_a_function_begins_with_weigh_too() {
    let idle = function(50_000, |_| {});
    // The beginning, and the check whether the time is up.
    let weight = 4 * 50_020;
    let most = usize::try_from(MAX_CODE_WEIGHT / weight).expect("few");
    let functions = vec![idle; most + 1];
    assert_eq!(cost(&[module(0, 0, &functions[1..])]), Ok(()));
    let refused = cost(&[module(0, 0, &functions)]);
    assert_eq!(refused, Err(CostError::CodeWeight));
}

#[test]
fn all_functions_weigh_together() {
    let heavy = function(1000, |code| blocks(code, BRANCHES - 10));
    let most = usize::try_from(MAX_CODE_WEIGHT / MAX_FUNCTION_WEIGHT).expect("few");
    let functions = vec![heavy; most + 1];
    assert_eq!(cost(&[module(0, 0, &functions[1..])]), Ok(()));
    assert_eq!(
        cost(&[module(0, 0, &functions)]),
        Err(CostError::CodeWeight)
    );
}

#[test]
fn loops_lie_in_each_other_up_to_a_depth() {
    let loops = |depth: usize| {
        weigh(0, |code| {
            // Those beside each other do not count.
            for _ in 0..2 {
                for _ in 0..depth {
                    code.loop_(BlockType::Empty);
                }
                for _ in 0..depth {
                    code.end();
                }
            }
        })
    };
    assert_eq!(loops(MAX_LOOP_DEPTH), Ok(()));
    assert_eq!(loops(MAX_LOOP_DEPTH + 1), Err(CostError::Loops));
}
