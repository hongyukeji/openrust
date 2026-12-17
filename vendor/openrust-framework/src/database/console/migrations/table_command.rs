use super::{
    Application, Artisan, Command, CommandDefinition, ConsoleError, ConsoleFuture, Input,
    MigrationCreator, Output, Path, Syntax,
};
use std::{fs, io};

struct TableCommand {
    definition: CommandDefinition,
    table: &'static str,
    template: &'static str,
}

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    for (command, alias, table, template) in [
        (
            "make:queue-table",
            "queue:table",
            "jobs",
            "pub use openrust::queue::JobsTable as Definition;\n",
        ),
        (
            "make:queue-batches-table",
            "queue:batches-table",
            "job_batches",
            "pub use openrust::queue::JobBatchTables as Definition;\n",
        ),
        (
            "make:queue-failed-table",
            "queue:failed-table",
            "failed_jobs",
            "pub use openrust::queue::FailedJobsTable as Definition;\n",
        ),
        (
            "make:session-table",
            "session:table",
            "sessions",
            include_str!("sessions.rs.stub"),
        ),
    ] {
        let syntax = Syntax::new(command)
            .visible_alias(alias)
            .about(format!("创建 {table} 数据表迁移"));
        artisan.add_command(Box::new(TableCommand {
            definition: CommandDefinition::new(syntax),
            table,
            template,
        }))?;
    }
    Ok(())
}

impl Command for TableCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.definition
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        use crate::contracts::foundation::Application as _;
        Box::pin(async move {
            let root = app.base_path().to_owned();
            let table = self.table;
            let template = self.template;
            let path = tokio::task::spawn_blocking(move || {
                let _lock = crate::foundation::console::source_edit::lock_source(&root)?;
                let directory = root.join("database/migrations");
                create(&directory, table, template).map_err(|error| {
                    if error.kind() == io::ErrorKind::AlreadyExists {
                        ConsoleError::new(format!("已存在 {table} 表迁移"))
                    } else {
                        ConsoleError::new(error.to_string())
                    }
                })
            })
            .await
            .map_err(|error| ConsoleError::new(error.to_string()))??;
            output.info(&format!(
                "已创建迁移 {}，重新编译应用后生效",
                path.display()
            ));
            Ok(0)
        })
    }
}

fn create(directory: &Path, table: &str, template: &str) -> io::Result<std::path::PathBuf> {
    fs::create_dir_all(directory)?;
    // 默认骨架在用户迁移中创建会话表，在一条队列迁移中创建整组表。
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "rs") || !path.is_file() {
            continue;
        }
        let tokens = fs::read_to_string(&path)?
            .parse::<proc_macro2::TokenStream>()
            .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} {error}", path.display()),
                )
            })?;
        if defines_queue_migration(&tokens, table) || defines_table(tokens, table) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
    }
    MigrationCreator.create_from_template(&format!("create_{table}_table"), directory, template)
}

// 独立迁移可以改名，按生成器导出的 Definition 判断它负责的表。
fn defines_queue_migration(tokens: &proc_macro2::TokenStream, table: &str) -> bool {
    use syn::{Item, UseTree};
    if table == "sessions" {
        return false;
    }
    let Ok(file) = syn::parse2::<syn::File>(tokens.clone()) else {
        return false;
    };
    file.items.iter().any(|item| {
        let Item::Use(item) = item else { return false };
        let UseTree::Path(root) = &item.tree else {
            return false;
        };
        let UseTree::Path(module) = &*root.tree else {
            return false;
        };
        let UseTree::Rename(name) = &*module.tree else {
            return false;
        };
        root.ident == "openrust"
            && module.ident == "queue"
            && name.rename == "Definition"
            && (name.ident == "QueueTables"
                || match table {
                    "jobs" => name.ident == "JobsTable",
                    "failed_jobs" => name.ident == "FailedJobsTable",
                    "job_batches" => name.ident == "JobBatchTables",
                    _ => false,
                })
    })
}

fn defines_table(tokens: proc_macro2::TokenStream, table: &str) -> bool {
    use proc_macro2::{Delimiter, TokenTree};
    let tokens: Vec<_> = tokens.into_iter().collect();
    for (index, token) in tokens.iter().enumerate() {
        let TokenTree::Group(group) = token else {
            continue;
        };
        let prefix = &tokens[..index];
        if group.delimiter() == Delimiter::Parenthesis
            && let [.., TokenTree::Punct(dot), TokenTree::Ident(method)] = prefix
            && dot.as_char() == '.'
            && method == "create"
            && let Some(TokenTree::Literal(name)) = group.stream().into_iter().next()
            && syn::parse_str::<syn::LitStr>(&name.to_string()).is_ok_and(|name| {
                name.value() == table
                    || (table == "job_batches" && name.value() == "job_batch_jobs")
            })
        {
            return true;
        }
        if table != "sessions"
            && let [
                ..,
                TokenTree::Ident(module),
                TokenTree::Punct(a),
                TokenTree::Punct(b),
                TokenTree::Ident(name),
                TokenTree::Punct(bang),
            ] = prefix
            && module == "queue"
            && a.as_char() == ':'
            && b.as_char() == ':'
            && name == "tables"
            && bang.as_char() == '!'
        {
            return true;
        }
        if defines_table(group.stream(), table) {
            return true;
        }
    }
    false
}
