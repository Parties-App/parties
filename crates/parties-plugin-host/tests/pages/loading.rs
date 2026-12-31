//! What is a client part, and what is refused before it is compiled.

use parties_plugin_api::ComponentError;
use parties_plugin_api::limits::MAX_CODE_LEN;
use parties_plugin_host::client::LoadError;
use wasm_encoder::{CanonicalFunctionSection, ComponentSection, Module, ModuleSection, RawSection};

use crate::sketch::{Sketch, load, load_code, new_host, sketch, sketch_with_wasi, start};

/// With a module behind it that looks like one and that no compiler takes: its
/// function of no type gives a number.
fn broken_at_the_end(component: &[u8]) -> Vec<u8> {
    let mut module = Module::new();
    for (id, data) in [
        (1, &[1, 0x60, 0, 0][..]),
        (3, &[1, 0]),
        (10, &[1, 4, 0, 0x41, 42, 0x0b]),
    ] {
        module.section(&RawSection { id, data });
    }
    let mut component = component.to_vec();
    ModuleSection(&module).append_to_component(&mut component);
    component
}

#[tokio::test]
async fn what_is_not_ours_is_refused_by_its_name_before_it_is_compiled() {
    let host = new_host();
    let with_wasi = sketch_with_wasi();
    for code in [broken_at_the_end(&with_wasi), with_wasi] {
        let error = load_code(&host, code).await.expect_err("it is refused");
        let LoadError::Refused(ComponentError::Import(name)) = &error else {
            panic!("{error}");
        };
        assert!(
            name.starts_with("wasi:") && name.contains("@0.2."),
            "{name}"
        );
        assert!(error.to_string().contains(name), "{error}");
    }
    // The compiler does see the end of a component that asks for nothing else.
    let error = load_code(&host, broken_at_the_end(sketch())).await;
    let error = error.expect_err("it does not compile");
    assert!(matches!(error, LoadError::Compile(_)), "{error}");
}

#[tokio::test]
async fn a_page_has_no_tasks() {
    // They would let a call wait without taking time, and so without end.
    let mut waits = CanonicalFunctionSection::new();
    waits.waitable_set_new();
    let mut code = sketch().to_vec();
    waits.append_to_component(&mut code);
    let error = load_code(&new_host(), code)
        .await
        .expect_err("it is refused");
    assert!(matches!(error, LoadError::Compile(_)), "{error}");
    assert!(error.to_string().contains("async"), "{error}");
}

#[tokio::test]
async fn a_file_that_is_too_large_is_not_looked_at() {
    let host = new_host();
    let of_size = |len: usize| {
        let mut code = sketch().to_vec();
        code.resize(len, 0);
        code
    };
    let most = load_code(&host, of_size(MAX_CODE_LEN)).await;
    let most = most.expect_err("zeros are no section");
    assert!(matches!(most, LoadError::Refused(_)), "{most}");
    let more = load_code(&host, of_size(MAX_CODE_LEN + 1)).await;
    assert_eq!(more.expect_err("it is refused"), LoadError::TooLarge);
}

#[tokio::test]
async fn whoever_gives_up_waiting_does_not_cost_the_next_the_compiler() {
    let host = new_host();
    let given_up = tokio::time::timeout(std::time::Duration::ZERO, load(&host)).await;
    assert!(given_up.is_err());
    let code = load(&host).await;
    // The code outlives the host, and so do its pages.
    let page = host.open(start(code, "en")).expect("a page");
    drop(host);
    let mut page = Sketch::with(page);
    page.until(|page| page.nodes().len() == 3).await;
}
