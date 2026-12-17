use std::collections::BTreeSet;
use std::fmt::Write;

use clap::{Arg, ArgMatches, Command};

use super::{Application, Output};

pub(super) fn command() -> Command {
    Command::new("completion")
        .about("Generate shell completion scripts")
        .arg(
            Arg::new("shell")
                .required(true)
                .value_parser(["bash", "zsh", "fish", "powershell"]),
        )
}

// 只把可直接放入四种 Shell 的标识符写入脚本，不插入帮助文本或默认值。
fn token(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || "-_:./".contains(c))
}

fn options(command: &Command) -> BTreeSet<String> {
    let mut values = BTreeSet::new();
    for arg in command.get_arguments().filter(|arg| !arg.is_hide_set()) {
        for long in arg.get_long_and_visible_aliases().unwrap_or_default() {
            if token(long) {
                values.insert(format!("--{long}"));
            }
        }
        for short in arg.get_short_and_visible_aliases().unwrap_or_default() {
            if short.is_alphanumeric() {
                values.insert(format!("-{short}"));
            }
        }
    }
    values
}

pub(super) fn run(
    registry: &Application,
    console: &Command,
    matches: &ArgMatches,
    output: &mut Output,
) -> i32 {
    let shell = matches
        .get_one::<String>("shell")
        .expect("required shell")
        .as_str();
    let global = options(console);
    let mut names = BTreeSet::new();
    let mut cases = String::new();
    for command in console
        .get_subcommands()
        .filter(|cmd| !cmd.is_hide_set() && registry.is_implemented(cmd.get_name()))
    {
        let flags = options(command)
            .union(&global)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        for name in std::iter::once(command.get_name())
            .chain(command.get_visible_aliases())
            .filter(|name| token(name))
        {
            names.insert(name);
            match shell {
                "fish" => writeln!(
                    cases,
                    "complete -c artisan -f -n '__fish_seen_subcommand_from {name}' -a '{flags}'"
                ),
                "powershell" => writeln!(cases, "        '{name}' = '{flags}'"),
                _ => writeln!(cases, "        {name}) candidates='{flags}' ;;"),
            }
            .expect("write to String");
        }
    }
    let root = names
        .into_iter()
        .chain(global.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    let template = match shell {
        "bash" => include_str!("completion/bash"),
        "zsh" => include_str!("completion/zsh"),
        "fish" => include_str!("completion/fish"),
        "powershell" => include_str!("completion/powershell"),
        _ => unreachable!(),
    };
    output
        .stdout
        .push_str(&template.replace("@ROOT@", &root).replace("@CASES@", &cases));
    0
}
