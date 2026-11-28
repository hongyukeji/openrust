use std::{
    collections::HashMap,
    io::{self, IsTerminal, Write as _},
    path::{Path, PathBuf},
};

use zeroize::Zeroizing;

use crate::{
    Error, invalid,
    vanity::Rule,
    vanity_command::{Request, syntax},
};

pub async fn run() -> Result<i32, Error> {
    let desktop = cfg!(windows) && std::env::args_os().nth(1).is_none();
    if desktop {
        let _ = writeln!(io::stdout(), "EVM 钱包靓号\n------------------------------");
    }
    let args = match syntax("evm-wallet-vanity").try_get_matches() {
        Ok(args) => args,
        Err(error) => {
            let status = i32::from(error.use_stderr());
            error.print()?;
            return Ok(status);
        }
    };
    let root = match std::env::var_os("APP_BASE_PATH") {
        Some(path) if Path::new(&path).is_absolute() => PathBuf::from(path),
        Some(_) => return Err(invalid("APP_BASE_PATH 必须是绝对路径")),
        None => std::env::current_exe()?
            .parent()
            .ok_or_else(|| invalid("找不到程序目录"))?
            .to_owned(),
    };
    let env_path = root.join(".env");
    let values = match std::fs::read_to_string(&env_path) {
        Ok(contents) => {
            let contents = contents.strip_prefix('\u{feff}').unwrap_or(&contents);
            dotenvy::from_read_iter(contents.as_bytes())
                .collect::<Result<HashMap<_, _>, _>>()
                .map_err(|_| invalid(format!("无法解析 {}", env_path.display())))?
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => HashMap::new(),
        Err(error) => return Err(error.into()),
    };
    let setting = |key: &str| std::env::var(key).ok().or_else(|| values.get(key).cloned());
    let request = Request::parse(
        |key| {
            if desktop {
                match key {
                    "resume" => setting("EVM_WALLET_VANITY_RESUME"),
                    "count" => setting("EVM_WALLET_VANITY_COUNT"),
                    _ => None,
                }
                .filter(|value| !value.is_empty())
            } else {
                args.get_one::<String>(key).cloned()
            }
        },
        args.get_flag("estimate"),
        || {
            Ok(Rule {
                prefix: setting("EVM_WALLET_VANITY_PREFIX").unwrap_or_default(),
                suffix: setting("EVM_WALLET_VANITY_SUFFIX").unwrap_or_default(),
                exclude_middle: setting("EVM_WALLET_VANITY_EXCLUDE").unwrap_or_default(),
            })
        },
    )?;
    let secret =
        if let (true, Some(new)) = (args.get_flag("password"), request.password_confirmation()) {
            let password = read_password("钱包任务密码（可留空）")?;
            if new && password != read_password("再次输入钱包任务密码（空密码再次回车）")?
            {
                return Err(invalid("两次输入的密码不一致"));
            }
            password
        } else {
            Zeroizing::default()
        };
    let storage = setting("APP_STORAGE_PATH")
        .map(PathBuf::from)
        .filter(|path| path != Path::new(""))
        .map_or_else(|| root.join("storage"), |path| root.join(path));
    let output = desktop.then(|| root.join("wallets"));
    request
        .execute(
            &storage.join("app/evm-wallet-vanity"),
            &secret,
            output.as_deref(),
            |message| {
                let _ = writeln!(io::stdout(), "{message}");
            },
        )
        .await
}

fn read_password(label: &str) -> Result<Zeroizing<String>, Error> {
    if io::stdin().is_terminal() {
        return rpassword::prompt_password(format!("{label} "))
            .map(Zeroizing::new)
            .map_err(Into::into);
    }
    let mut password = Zeroizing::new(String::new());
    if io::stdin().read_line(&mut password)? == 0 {
        return Err(invalid("未收到钱包任务密码输入"));
    }
    if password.ends_with('\n') {
        password.pop();
        if password.ends_with('\r') {
            password.pop();
        }
    }
    Ok(password)
}
