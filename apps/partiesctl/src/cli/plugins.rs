//! `plugins ...`

use std::path::PathBuf;

use clap::{ArgAction, ArgMatches, Command as Grammar};
use parties_plugin_api::manifest::PluginId;

use super::{group, is_set, leaf, many, no_duplicates, one, positional, required, switch};
use crate::command::{PackageFrom, PluginCommand, Secret, SetTo};
use crate::values;

fn plugin_arg() -> clap::Arg {
    positional(
        "plugin",
        "The plugin, by its id, for example org.example.music",
    )
    .value_name("PLUGIN")
    .value_parser(plugin_id)
}

fn plugin_id(text: &str) -> Result<String, String> {
    PluginId::parse(text)
        .map(|id| id.to_string())
        .ok_or_else(|| "not the id of a plugin, such as org.example.music".to_owned())
}

/// An id says nothing of a file: a file with such a name is taken when a slash
/// stands before it. But `music.pplug` could be an id as well, and is what
/// people call a package.
fn package_from(named: PathBuf, is_included: bool) -> Result<PackageFrom, String> {
    let id = named.to_str().and_then(PluginId::parse);
    let id = id.filter(|id| is_included || !id.as_str().ends_with(".pplug"));
    match id {
        Some(id) => Ok(PackageFrom::Server {
            id: id.to_string(),
            is_certain: is_included,
        }),
        None if is_included => Err(format!(
            "--included takes the id of a plugin, and {} is none",
            named.display()
        )),
        None => Ok(PackageFrom::File(named)),
    }
}

pub(super) fn grammar() -> Grammar {
    group("plugins", "Plugins of the server")
        .subcommand(leaf(
            "list",
            "List the plugins with their state and their settings (ManageServer)",
        ))
        .subcommand(
            leaf(
                "install",
                "Install a plugin, or a newer version of one that is installed (the owner)",
            )
            .arg(
                positional(
                    "package",
                    "A file that ends in .pplug, or the id of a plugin that comes with the \
                     server, as `plugins list` names it. What ends in .pplug or has a slash \
                     in it is a file. An id that is the name of a file here too is refused: \
                     write ./ID for the file, or --included",
                )
                .value_parser(clap::value_parser!(PathBuf)),
            )
            .arg(switch(
                "included",
                "The plugin that comes with the server, also when a file here has its id as its name",
            )),
        )
        .subcommand(
            leaf(
                "approve",
                "Show what a plugin asks for, and allow it after a yes (the owner)",
            )
            .arg(plugin_arg())
            .arg(switch("yes", "Allow it without the question")),
        )
        .subcommand(
            leaf("set", "Change a setting of a plugin (ManageServer)")
                .arg(plugin_arg())
                .arg(positional("key", "The setting, as `plugins list` names it").value_name("KEY"))
                .arg(
                    positional(
                        "value",
                        "The value: a text, a number, true or false, one of the choices, or the ids of \
                         roles with commas between. Leave it out for a secret: it is asked for and not \
                         shown, or read from the first line of standard input",
                    )
                    .value_name("VALUE")
                    .required(false)
                    .allow_hyphen_values(true),
                )
                .arg(
                    // Taken so that no error repeats them: they may be the
                    // rest of a secret.
                    positional("more", "Words behind the value")
                        .required(false)
                        .num_args(1..)
                        .action(ArgAction::Append)
                        .allow_hyphen_values(true)
                        .hide(true),
                )
                .arg(
                    switch("unset", "Take the value away; what the plugin itself says holds again")
                        .conflicts_with("value"),
                ),
        )
        .subcommand(
            leaf(
                "channels",
                "Say in which channels a plugin works: in these and no others (ManageServer; the \
                 owner alone adds one for a plugin that listens or reads)",
            )
            .arg(plugin_arg())
            .arg(
                positional("channel", "The ids of the channels")
                    .required(false)
                    .num_args(1..)
                    .action(ArgAction::Append)
                    .value_parser(values::id)
                    .required_unless_present("none"),
            )
            .arg(switch("none", "In no channel").conflicts_with("channel")),
        )
        .subcommand(leaf("on", "Turn a plugin on (ManageServer)").arg(plugin_arg()))
        .subcommand(leaf("off", "Turn a plugin off (ManageServer)").arg(plugin_arg()))
        .subcommand(
            leaf(
                "log",
                "Print the last lines of what a plugin wrote and what the server noted about it (the owner)",
            )
            .arg(plugin_arg()),
        )
        .subcommand(leaf(
            "activities",
            "List what runs of the plugins in the channels, and who started it",
        ))
        .subcommand(
            leaf(
                "end",
                "End an activity (ManageChannels in its channel; MuteMembers for one with sound)",
            )
            .arg(
                positional("activity", "Its id, as `plugins activities` shows it")
                    .value_name("ACTIVITY")
                    .value_parser(values::id),
            ),
        )
        .subcommand(
            leaf(
                "remove",
                "Remove a plugin with its settings, its secrets and all it keeps (the owner)",
            )
            .arg(plugin_arg())
            .arg(switch(
                "keep-files",
                "Leave its folder; a later install of the plugin finds it",
            )),
        )
}

pub(super) fn command(name: &str, leaf: &ArgMatches) -> Result<PluginCommand, String> {
    let id = || required::<String>(leaf, "plugin");
    Ok(match name {
        "list" => PluginCommand::List,
        "install" => PluginCommand::Install {
            package: package_from(required(leaf, "package")?, is_set(leaf, "included"))?,
        },
        "approve" => PluginCommand::Approve {
            id: id()?,
            yes: is_set(leaf, "yes"),
        },
        "set" if leaf.contains_id("more") => {
            return Err("the value has more than one word: put quotes around it. \
                        For a secret leave the value out, and it is asked for"
                .to_owned());
        }
        "set" => PluginCommand::Set {
            id: id()?,
            key: required(leaf, "key")?,
            value: match one::<String>(leaf, "value") {
                Some(value) => SetTo::Given(Secret::new(value)),
                None if is_set(leaf, "unset") => SetTo::Unset,
                None => SetTo::Asked,
            },
        },
        "channels" => {
            let channels = many::<u64>(leaf, "channel");
            no_duplicates(&channels)?;
            PluginCommand::Channels {
                id: id()?,
                channels,
            }
        }
        "log" => PluginCommand::Log { id: id()? },
        "activities" => PluginCommand::Activities,
        "end" => PluginCommand::End {
            activity: required(leaf, "activity")?,
        },
        "remove" => PluginCommand::Remove {
            id: id()?,
            keep_files: is_set(leaf, "keep-files"),
        },
        other => PluginCommand::Enable {
            id: id()?,
            enabled: other == "on",
        },
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Parsed, parse};
    use super::*;
    use crate::command::Command;

    fn read(args: &str) -> Result<PluginCommand, String> {
        let args = ["partiesctl", "--local", "--identity", "a.key", "plugins"]
            .into_iter()
            .chain(args.split(' '));
        match parse(args, &|_| None) {
            Ok(Parsed::Run(run)) => match run.command {
                Command::Plugins(command) => Ok(command),
                other => panic!("a command about plugins, not {other:?}"),
            },
            Ok(Parsed::Print(text)) => Err(text),
            Err(error) => Err(error.0),
        }
    }

    #[test]
    fn every_command_about_plugins_is_read() {
        let id = || "org.example.music".to_owned();
        let set = |value| PluginCommand::Set {
            id: id(),
            key: "volume".to_owned(),
            value,
        };
        let given = |text: &str| SetTo::Given(Secret::new(text.to_owned()));
        let approve = |yes| PluginCommand::Approve { id: id(), yes };
        let enable = |enabled| PluginCommand::Enable { id: id(), enabled };
        let remove = |keep_files| PluginCommand::Remove {
            id: id(),
            keep_files,
        };
        let channels = |channels: &[u64]| PluginCommand::Channels {
            id: id(),
            channels: channels.to_vec(),
        };
        let install = |package| PluginCommand::Install { package };
        let file = |path: &str| install(PackageFrom::File(PathBuf::from(path)));
        let included = |id: &str, is_certain| {
            let id = id.to_owned();
            install(PackageFrom::Server { id, is_certain })
        };
        for (args, command) in [
            ("list", PluginCommand::List),
            ("install music.pplug", file("music.pplug")),
            ("install ./org.example.music", file("./org.example.music")),
            ("install packages/music", file("packages/music")),
            ("install Music", file("Music")),
            (
                "install org.example.music",
                included("org.example.music", false),
            ),
            (
                "install org.example.music --included",
                included("org.example.music", true),
            ),
            (
                "install music.pplug --included",
                included("music.pplug", true),
            ),
            ("approve org.example.music", approve(false)),
            ("approve org.example.music --yes", approve(true)),
            ("set org.example.music volume 7", set(given("7"))),
            ("set org.example.music volume -7", set(given("-7"))),
            ("set org.example.music volume", set(SetTo::Asked)),
            ("set org.example.music volume --unset", set(SetTo::Unset)),
            ("channels org.example.music 4 9", channels(&[4, 9])),
            ("channels org.example.music --none", channels(&[])),
            ("on org.example.music", enable(true)),
            ("off org.example.music", enable(false)),
            ("log org.example.music", PluginCommand::Log { id: id() }),
            ("activities", PluginCommand::Activities),
            ("end 42", PluginCommand::End { activity: 42 }),
            ("remove org.example.music", remove(false)),
            ("remove org.example.music --keep-files", remove(true)),
        ] {
            assert_eq!(read(args), Ok(command), "{args}");
        }
    }

    #[test]
    fn what_is_no_command_about_plugins_is_said_so() {
        for args in [
            "install",
            "install ./org.example.music --included",
            "approve",
            "log",
            "end",
            "end org.example.music",
            "on ../music",
            "on Org.Example.Music",
            "set org.example.music",
            "set org.example.music volume 7 --unset",
            "channels org.example.music",
            "channels org.example.music 4 4",
            "channels org.example.music 4 --none",
            "channels org.example.music general",
        ] {
            assert!(read(args).is_err(), "{args}");
        }
    }

    /// A secret has no place there. Whoever puts one there all the same does
    /// not find it in the error too.
    #[test]
    fn no_word_of_a_value_is_repeated_by_an_error() {
        for args in [
            "correct horse",
            "correct horse battery",
            "correct -horse",
            "correct --horse",
            "correct --horse=battery",
            "correct horse --unset",
            "-correct --horse",
            "correct horse --json",
            "correct -- horse",
        ] {
            let error = read(&format!("set org.example.music token {args}"));
            let error = error.expect_err(args);
            for word in ["correct", "horse", "battery"] {
                assert!(!error.contains(word), "{args}: {error}");
            }
            assert!(error.contains("leave the value out"), "{args}: {error}");
        }
    }

    #[test]
    fn a_value_of_the_command_line_is_not_in_debug_output() {
        let command = read("set org.example.music token hunter2").expect("a command");
        assert!(!format!("{command:?}").contains("hunter2"));
    }
}
