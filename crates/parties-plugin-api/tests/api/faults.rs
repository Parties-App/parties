//! What is wrong with a package, in the kinds a person is told.

use parties_plugin_api::limits::MAX_PACKAGE_LEN;
use parties_plugin_api::{ApiVersion, Package, PackageError};
use parties_proto::v2::PluginPackageFault;

use crate::made::Plugin;

fn fault(bytes: &[u8]) -> Option<PluginPackageFault> {
    Package::read(bytes).expect_err("no package").fault()
}

#[test]
fn a_file_that_is_no_plugin_is_told_from_a_damaged_one() {
    let whole = Plugin::music().archive();
    assert_eq!(fault(b""), Some(PluginPackageFault::NoPackage));
    assert_eq!(fault(&[7; 4096]), Some(PluginPackageFault::NoPackage));
    let without_manifest = Plugin::music().without("plugin.toml").archive();
    assert_eq!(
        fault(&without_manifest),
        Some(PluginPackageFault::NoPackage)
    );
    // Cut off, and with one byte of a file another.
    let cut = &whole[..whole.len() / 2];
    assert_eq!(fault(cut), Some(PluginPackageFault::Damaged));
    let mut flipped = whole.clone();
    flipped[100] ^= 1;
    assert_eq!(fault(&flipped), Some(PluginPackageFault::Damaged));
    let broken = Plugin::music().with("icon.png", "no picture").archive();
    assert_eq!(fault(&broken), Some(PluginPackageFault::Damaged));
    let too_large = vec![0; MAX_PACKAGE_LEN + 1];
    assert_eq!(fault(&too_large), Some(PluginPackageFault::TooLarge));
}

/// It is not called damaged, although it may have what this version does not
/// know.
#[test]
fn a_package_for_another_server_is_called_that() {
    let ApiVersion { major, minor } = ApiVersion::CURRENT;
    let newer = format!("api = \"{major}.{}\"", minor + 1);
    let much_newer = format!("api = \"{}.0\"\nsmell = true", major + 1);
    for api in [&newer, &much_newer] {
        let plugin = Plugin::music().manifest("api = \"1.0\"", api);
        let plugin = plugin.with("smells/smoke.bin", "from the future");
        assert_eq!(
            fault(&plugin.archive()),
            Some(PluginPackageFault::Newer),
            "{api}"
        );
    }
    let older = format!("api = \"{}.9\"", major - 1);
    let older = Plugin::music().manifest("api = \"1.0\"", &older);
    assert_eq!(fault(&older.archive()), Some(PluginPackageFault::Older));
}

#[test]
fn a_file_that_cannot_be_read_says_nothing_about_a_plugin() {
    let nowhere = std::path::Path::new("no such file.pplug");
    let error = Package::open(nowhere).expect_err("it is not there");
    assert!(matches!(error, PackageError::Read(_)));
    assert_eq!(error.fault(), None);
}
