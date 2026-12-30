//! `joincode ...`

use clap::{ArgAction, ArgMatches, Command as Grammar};

use super::{
    all_arg, group, id_arg, is_set, leaf, limit_arg, many, no_duplicates, one, option, required,
    switch, text_of,
};
use crate::command::Command;
use crate::{text, values};

pub(super) fn grammar() -> Grammar {
    group("joincode", "Join codes")
        .subcommand(
            leaf(
                "create",
                "Create a join code; the code is shown once (CreateJoinCodes)",
            )
            .arg(option(
                "label",
                "TEXT",
                "Free text for the creator, for example who the code is for",
            ))
            .arg(
                option(
                    "uses",
                    "N",
                    "How often the code can be redeemed; more than once needs ManageJoinCodes [default: 1]",
                )
                .value_parser(values::count),
            )
            .arg(
                option(
                    "lifetime",
                    "DURATION",
                    "How long the code is valid [default: the server's, seven days]",
                )
                .value_parser(text::parse_seconds),
            )
            .arg(
                option("role", "ID", "A role the code grants; may be repeated")
                    .action(ArgAction::Append)
                    .value_parser(values::id),
            ),
        )
        .subcommand(
            leaf(
                "list",
                "List join codes: one's own, or everyone's with ManageJoinCodes",
            )
            .arg(
                option("before", "ID", "Continue a listing: only codes created before this one")
                    .value_parser(values::id),
            )
            .arg(limit_arg(
                "How many codes at most; the server gives at most 100 [default: 50]",
            ))
            .arg(all_arg())
            .arg(switch(
                "include-inactive",
                "Also list codes that are spent, expired or revoked",
            ))
            .arg(option("creator", "ID", "Only codes this member created").value_parser(values::id)),
        )
        .subcommand(
            leaf(
                "revoke",
                "Revoke a join code that is still active (one's own, or ManageJoinCodes)",
            )
            .arg(id_arg("id", "The id of the join code")),
        )
}

pub(super) fn command(name: &str, leaf: &ArgMatches) -> Result<Command, String> {
    Ok(match name {
        "create" => {
            let roles = many::<u64>(leaf, "role");
            no_duplicates(&roles)?;
            Command::JoinCodeCreate {
                label: text_of(leaf, "label"),
                max_uses: one(leaf, "uses").unwrap_or(0),
                lifetime: one(leaf, "lifetime").unwrap_or(0),
                roles,
            }
        }
        "list" => Command::JoinCodeList {
            before: one(leaf, "before").unwrap_or(0),
            limit: one(leaf, "limit").unwrap_or(0),
            all: is_set(leaf, "all"),
            include_inactive: is_set(leaf, "include-inactive"),
            creator: one(leaf, "creator").unwrap_or(0),
        },
        _ => Command::JoinCodeRevoke {
            id: required(leaf, "id")?,
        },
    })
}
