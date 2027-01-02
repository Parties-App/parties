//! What the command says about the programs as they are.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use serde_json::Value;

use super::known::{WITHOUT_TEXT, WORKS};
use super::*;
use crate::windows::TARGET;

/// Every product for every target it is shipped for.
const SHIPPED: [(Product, &str); 8] = [
    (Product::Client, TARGET),
    (Product::Server, TARGET),
    (Product::Server, "x86_64-unknown-linux-gnu"),
    (Product::Server, "aarch64-unknown-linux-gnu"),
    (Product::Client, "aarch64-apple-darwin"),
    (Product::Client, "x86_64-unknown-linux-gnu"),
    (Product::Android, "aarch64-linux-android"),
    (Product::Ios, "aarch64-apple-ios"),
];

/// The papers of a product. What comes from Gradle and from the NDK is made up:
/// the computers these tests run on have neither.
fn papers_here(product: Product, target: &str) -> Papers {
    let beside = match product {
        Product::Client | Product::Server | Product::Plugins | Product::Ios => {
            return papers(product, target).expect("every text");
        }
        Product::Android => {
            let ndk = ndk::tests::an_ndk("The libc++ library is dual licensed");
            let list = java::tests::a_list(java::tests::APACHE, r#"["a notice"]"#, "1.7.10");
            let mut parts = java::parts(&list).expect("the libraries");
            parts.extend(ndk::parts(ndk.path()).expect("an NDK"));
            parts
        }
    };
    papers_with(product, target, &beside).expect("every licence has its text")
}

static PAPERS: LazyLock<Vec<Papers>> = LazyLock::new(|| {
    SHIPPED
        .iter()
        .map(|(product, target)| papers_here(*product, target))
        .collect()
});

fn bills() -> impl Iterator<Item = (&'static str, Value)> {
    PAPERS
        .iter()
        .flat_map(|papers| &papers.boms)
        .map(|(name, text)| {
            let bill = serde_json::from_str(text).expect("JSON");
            (name.as_str(), bill)
        })
}

#[test]
fn every_package_has_notices_of_what_is_in_it() {
    let has = |papers: &Papers, name: &str| papers.notices.contains(&format!("\n{name}"));
    let [client, windows, linux, arm, mac, desktop, android, ios] = PAPERS.as_slice() else {
        panic!("eight");
    };
    for papers in &*PAPERS {
        for name in [
            "SQLite 3.",
            "Opus 1.",
            "ring 0.",
            "rav1d 1.",
            "Rust standard library 1.",
        ] {
            assert!(has(papers, name), "{name}");
        }
        // Only a test, a build script or a macro needs these.
        for name in ["tempfile ", "cc ", "serde_derive ", "syn "] {
            assert!(!has(papers, name), "{name}");
        }
        // Nothing of the choice that is not taken.
        assert!(!papers.notices.contains("GNU GENERAL PUBLIC LICENSE"));
        assert!(!papers.notices.contains('\r'));
    }
    // `partiesctl` speaks to the Secret Service of Linux over D-Bus, and the
    // client there to the desktop as well.
    for papers in [linux, arm, desktop] {
        assert!(has(papers, "zbus 6."));
    }
    for papers in [client, windows, mac, android, ios] {
        assert!(!has(papers, "zbus "));
    }
    for name in ["Phosphor Icons", "lurq 0.", "NVIDIA Video Codec SDK"] {
        assert!(has(client, name), "{name}");
    }
    assert!(
        client
            .notices
            .contains("the Parties client and its installer")
    );
    for name in ["Phosphor Icons", "lurq 0.", "objc2-screen-capture-kit 0."] {
        assert!(has(mac, name), "{name}");
    }
    assert!(!has(mac, "windows") && !mac.notices.contains("its installer"));
    assert!(!has(client, "objc2"));
    for name in ["Phosphor Icons", "lurq 0.", "pulseaudio ", "ksni 0."] {
        assert!(has(desktop, name), "{name}");
    }
    let public_domain = "This is free and unencumbered software released into the public domain";
    assert!(desktop.notices.contains(public_domain));
    assert!(!has(desktop, "windows") && !has(desktop, "objc2"));
    assert!(!desktop.notices.contains("its installer"));
    assert!(!has(linux, "lurq "));
    assert!(has(windows, "windows-service ") && !has(windows, "pulseaudio "));
    assert!(has(linux, "pulseaudio ") && !has(linux, "windows"));
    assert!(has(arm, "pulseaudio "));
    // What runs the plugins is in the server and in the clients for desktops.
    for papers in [windows, linux, arm, client, mac, desktop] {
        for name in [
            "wasmtime ",
            "cranelift-assembler-x64 ",
            "Mathematics of",
            "VIXL",
        ] {
            assert!(has(papers, name), "{name}");
        }
        assert!(papers.notices.contains("LLVM Exceptions to the Apache 2.0"));
        assert!(papers.notices.contains("Copyright 2015, VIXL authors"));
    }
    // No code of a plugin runs on a phone.
    for papers in [android, ios] {
        assert!(!has(papers, "wasmtime") && !has(papers, "cranelift"));
    }
    for name in [
        "lurq 0.",
        "jni-sys 0.",
        "GameActivity and GameTextInput (C++, with the native app glue) 4.",
        "org.example:one 1.2",
        "Guava (UnsignedLongs, translated to Kotlin)\n    Part of: org.jetbrains.kotlin:kotlin-stdlib 1.",
        "Android NDK: libc++, libc++abi, libunwind and compiler-rt 30.0.1",
    ] {
        assert!(has(android, name), "{name}");
    }
    // It is built from a workspace that our crates are no members of.
    for name in ["parties-", "windows", "pulseaudio ", "objc2"] {
        assert!(!has(android, name), "{name}");
    }
    assert!(android.notices.contains("\na notice\n"));
    for name in [
        "objc2-ui-kit 0.",
        "lurq 0.",
        "Phosphor Icons\n",
        "Inter 4.",
        "xcb-proto (the descriptions of the X11 protocol, translated to Rust) 1.",
    ] {
        assert!(has(ios, name), "{name}");
    }
    assert!(ios.notices.contains("in the Parties client for iOS\n"));
    for name in [
        "parties-",
        "windows",
        "objc2-app-kit",
        "android",
        "ndk",
        "jni",
        "GameActivity",
        "rustls-platform-verifier-android",
    ] {
        assert!(!has(ios, name), "{name}");
    }
}

/// For the machine this runs on, a phone's file would lack what only a phone gets.
#[test]
fn what_runs_on_phones_is_never_made_for_this_machine_unasked() {
    let usual = |product: Product| product.target(None).expect("a target");
    assert_eq!(usual(Product::Android), "aarch64-linux-android");
    assert_eq!(usual(Product::Ios), "aarch64-apple-ios");
    let this_machine = host().expect("rustc runs");
    assert_eq!(usual(Product::Client), this_machine);
    assert_eq!(usual(Product::Server), this_machine);
    // Nor for one part of a plugin where the other was meant.
    let said = Product::Plugins
        .target(None)
        .expect_err("two parts")
        .to_string();
    assert!(
        said.contains("wasm32-wasip2 or wasm32-unknown-unknown"),
        "{said}"
    );
    for product in Product::ALL {
        let named = product.target(Some("a-b-c")).expect("a target");
        assert_eq!(named, "a-b-c", "{product:?}");
    }
}

/// The two files are written from the same parts, and a reader of one finds
/// what a reader of the other does.
#[test]
fn the_page_says_what_the_notices_say() {
    let [others @ .., android, ios] = PAPERS.as_slice() else {
        panic!("some");
    };
    assert!(others.iter().all(|papers| papers.page.is_none()));
    for papers in [android, ios] {
        the_page_and_the_notices_agree(papers);
    }
}

fn the_page_and_the_notices_agree(papers: &Papers) {
    let page: Value = serde_json::from_str(papers.page.as_deref().expect("a page")).expect("JSON");
    let keys = |value: &Value| -> Vec<_> {
        let object = value.as_object().expect("an object");
        object.keys().cloned().collect()
    };
    assert_eq!(keys(&page), ["own", "parts", "texts"]);
    assert!(
        page["own"]
            .as_str()
            .expect("text")
            .starts_with("MIT License")
    );

    let texts = page["texts"].as_array().expect("a list");
    let line = "=".repeat(78);
    let texts_start = papers.notices.find(&line).expect("the first text");
    let list = papers.notices[..texts_start].trim_end();
    let mut entries = list
        .split("\n\n")
        .skip_while(|entry| !entry.contains("\n    Licence:"));
    let mut used = BTreeSet::new();
    for part in page["parts"].as_array().expect("a list") {
        assert_eq!(
            keys(part),
            [
                "authors", "licence", "name", "part_of", "source", "texts", "version"
            ]
        );
        let text = |field: &str| part[field].as_str();
        let (name, licence) = (text("name").expect("text"), text("licence").expect("text"));
        let version = text("version").map_or(String::new(), |version| format!(" {version}"));
        let mut entry = format!("{name}{version}\n");
        if let Some(owner) = text("part_of") {
            entry += &format!("    Part of: {owner}\n");
        }
        entry += &format!("    Licence: {licence}\n");
        let authors = part["authors"].as_array().expect("a list");
        let authors: Vec<_> = authors.iter().filter_map(Value::as_str).collect();
        if !authors.is_empty() {
            entry += &format!("    Authors: {}\n", authors.join(", "));
        }
        if let Some(source) = text("source") {
            entry += &format!("    Source:  {source}\n");
        }
        let places = part["texts"].as_array().expect("a list");
        let places: Vec<_> = places.iter().filter_map(Value::as_u64).collect();
        assert!(!places.is_empty(), "{name}");
        assert!(places.iter().all(|at| *at < texts.len() as u64), "{name}");
        let numbers: Vec<_> = places.iter().map(|at| (at + 1).to_string()).collect();
        entry += &format!("    Texts:   {}", numbers.join(", "));
        assert_eq!(entries.next(), Some(entry.as_str()));
        used.extend(places);
    }
    assert_eq!(entries.next(), None);
    assert_eq!(used.len(), texts.len(), "every text belongs to a part");
    let mut rest = papers.notices.as_str();
    for (at, text) in texts.iter().enumerate() {
        let start = format!("\n{line}\nText {}. Used by: ", at + 1);
        let (_, from) = rest.split_once(&start).expect("the text of this number");
        let (_, text_and_rest) = from.split_once(&format!("\n{line}\n\n")).expect("its end");
        rest = text_and_rest
            .strip_prefix(text.as_str().expect("text"))
            .expect("the text");
    }
    assert_eq!(rest, "\n");
}

/// The tables say nothing about crates that are gone.
#[test]
fn every_entry_of_the_tables_is_used() {
    let found: BTreeSet<_> = bills()
        .flat_map(|(_, bill)| {
            let components = bill["components"].as_array().expect("a list").clone();
            components.into_iter().filter_map(|one| {
                let version = one["version"].as_str().unwrap_or_default();
                Some((one["name"].as_str()?.to_owned(), version.to_owned()))
            })
        })
        .collect();
    for known in WITHOUT_TEXT {
        let is_it = |(name, version): &(String, String)| {
            name == known.name && version.starts_with(known.version)
        };
        assert!(found.iter().any(is_it), "{} {}", known.name, known.version);
    }
    for work in WORKS {
        let is_it = |(name, _): &(String, String)| name == work.name;
        assert!(found.iter().any(is_it), "{}", work.name);
    }
}

#[test]
fn the_same_sources_give_the_same_files() {
    let (product, target) = SHIPPED[0];
    assert_eq!(papers(product, target).expect("again"), PAPERS[0]);
}

/// What the CycloneDX schema asks of the parts that are used here.
#[test]
fn a_bill_of_materials_is_well_formed() {
    let mut names = Vec::new();
    for (name, bill) in bills() {
        names.push(name);
        assert_eq!(bill["bomFormat"], "CycloneDX", "{name}");
        assert_eq!(bill["specVersion"], sbom::SPEC_VERSION);
        assert_eq!(bill["version"], 1);
        let program = &bill["metadata"]["component"];
        assert_eq!(program["type"], "application");
        assert!(name.starts_with(&format!("{}-", program["name"].as_str().expect("text"))));

        let components = bill["components"].as_array().expect("a list");
        assert!(components.len() > 20, "{name}");
        let mut known = BTreeSet::from([program["bom-ref"].as_str().expect("text")]);
        for one in components {
            let text = |field: &str| one[field].as_str().unwrap_or_default();
            assert_eq!(text("type"), "library", "{one}");
            assert!(!text("name").is_empty(), "{one}");
            assert!(known.insert(text("bom-ref")), "{one} twice");
            let licence = one["licenses"][0]["expression"].as_str().expect("text");
            let read = expression::Expression::parse(licence).expect(licence);
            assert_eq!(read.to_string(), licence, "written the way SPDX does");
            let purl = text("purl");
            assert!(purl.is_empty() || purl.starts_with("pkg:"), "{purl}");
            assert!(!purl.contains(['+', ' ']), "{purl}");
            if let Some(hash) = one.get("hashes") {
                assert_eq!(hash[0]["alg"], "SHA-256");
                let digest = hash[0]["content"].as_str().expect("text");
                assert_eq!(digest.len(), 64);
                assert!(digest.chars().all(|digit| digit.is_ascii_hexdigit()));
            } else {
                // Out of the workspace, from Git, or inside of a crate.
                assert!(!purl.starts_with("pkg:cargo/") || purl.contains("vcs_url="));
            }
        }
        let dependencies = bill["dependencies"].as_array().expect("a list");
        let mut told = BTreeSet::new();
        for one in dependencies {
            assert!(
                told.insert(one["ref"].as_str().expect("text")),
                "{one} twice"
            );
            let needs = one["dependsOn"].as_array().expect("a list");
            let distinct: BTreeSet<_> = needs.iter().filter_map(Value::as_str).collect();
            assert_eq!(distinct.len(), needs.len(), "{one}");
            assert!(distinct.is_subset(&known), "{one}");
        }
        assert_eq!(told, known, "{name}: every part says what it needs");
    }
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(names[0], format!("parties-{version}-{TARGET}.cdx.json"));
    assert_eq!(
        names[11],
        format!("parties-ios-{version}-aarch64-apple-ios.cdx.json")
    );
    assert_eq!(names.len(), 12);
    let of_an_installer = names.iter().filter(|name| name.contains("setup"));
    assert!(of_an_installer.eq([&format!("parties-setup-{version}-{TARGET}.cdx.json")]));
}

#[test]
fn a_crate_with_a_correction_of_ours_is_not_called_the_one_of_the_registry() {
    let (_, bill) = bills()
        .find(|(name, _)| name.starts_with("parties-") && name.contains(TARGET))
        .expect("the client");
    let components = bill["components"].as_array().expect("a list");
    let swash = components.iter().find(|one| one["name"] == "swash");
    let swash = swash.expect("what draws the glyphs (vendor/swash)");
    let version = swash["version"].as_str().expect("text");
    assert_eq!(swash["bom-ref"], format!("parties:swash@{version}"));
    assert!(swash.get("purl").is_none(), "{swash}");
    let from = &swash["pedigree"]["ancestors"][0];
    assert_eq!(from["purl"], format!("pkg:cargo/swash@{version}"));
}

/// Its bill has the Java libraries and the NDK beside the crates, and knows our
/// crates from the ones in `vendor/`.
#[test]
fn the_bill_for_android_has_what_is_no_crate() {
    let (_, bill) = bills()
        .find(|(name, _)| name.starts_with("libparties_android-"))
        .expect("the client for Android");
    let components = bill["components"].as_array().expect("a list");
    let named = |name: &str| {
        let one = components.iter().find(|one| one["name"] == name);
        one.unwrap_or_else(|| panic!("{name}"))
    };
    let java = "pkg:maven/org.example/one@1.2";
    assert_eq!(named("org.example:one")["purl"], java);
    let ndk = named("Android NDK: libc++, libc++abi, libunwind and compiler-rt");
    assert_eq!(ndk["version"], "30.0.1");
    let program = &bill["metadata"]["component"]["bom-ref"];
    let dependencies = bill["dependencies"].as_array().expect("a list");
    let of_the_program = dependencies.iter().find(|one| one["ref"] == *program);
    let needs = of_the_program.expect("there")["dependsOn"]
        .as_array()
        .expect("a list");
    assert!(needs.contains(&java.into()) && needs.contains(&ndk["bom-ref"]));
    let kotlin = "pkg:maven/org.jetbrains.kotlin/kotlin-stdlib@1.7.10";
    let of_kotlin = dependencies.iter().find(|one| one["ref"] == kotlin);
    let inside = of_kotlin.expect("there")["dependsOn"]
        .as_array()
        .expect("a list");
    assert_eq!(inside.len(), 3, "{inside:?}");

    assert!(named("parties-core").get("pedigree").is_none());
    let corrected = |one: &&Value| one.get("pedigree").is_some();
    let corrected: Vec<_> = components
        .iter()
        .filter(corrected)
        .map(|one| &one["name"])
        .collect();
    assert_eq!(
        corrected,
        ["cosmic-text", "jni-sys", "quinn-proto", "swash"]
    );
}

#[test]
fn the_files_are_written_with_the_notices_first() {
    let temp = tempfile::tempdir().expect("a directory");
    let out = temp.path().join("new");
    let written = write(&PAPERS[1], &out).expect("written");
    assert_eq!(written.len(), 3);
    assert_eq!(written[0], out.join(NOTICES_FILE));
    let text = fs::read_to_string(&written[0]).expect("read");
    assert_eq!(text, PAPERS[1].notices);

    for phone in [&PAPERS[6], &PAPERS[7]] {
        let written = write(phone, &temp.path().join("phone")).expect("written");
        let names: Vec<_> = written.iter().filter_map(|path| path.file_name()).collect();
        assert_eq!(names.len(), 3);
        assert_eq!(names[..2], [NOTICES_FILE, PAGE_FILE]);
    }
}
