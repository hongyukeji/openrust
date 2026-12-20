//! 只检查安装后的应用，跳过注释和字符串中的示例，保留源码位置。
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::{fs, path::Path};

fn feature_line(tokens: TokenStream) -> Option<usize> {
    fn contains_feature(tokens: TokenStream) -> bool {
        let mut key = false;
        for t in tokens {
            match &t {
                TokenTree::Punct(p) if key && p.as_char() == '=' => return true,
                TokenTree::Group(g) if contains_feature(g.stream()) => return true,
                _ => {}
            }
            key = matches!(t,TokenTree::Ident(i) if i=="feature");
        }
        false
    }
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match &token {
            TokenTree::Group(group) => {
                if let Some(line) = feature_line(group.stream()) {
                    return Some(line);
                }
            }
            TokenTree::Ident(id) if id == "cfg" || id == "cfg_attr" => {
                if matches!(tokens.peek(),Some(TokenTree::Punct(p)) if p.as_char()=='!') {
                    tokens.next();
                }
                if matches!(tokens.peek(),Some(TokenTree::Group(g)) if g.delimiter()==Delimiter::Parenthesis && contains_feature(g.stream()))
                {
                    return Some(id.span().start().line);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn check(root: &Path) {
    fn visit(file: &Path) {
        if file.is_dir() {
            for child in fs::read_dir(file).unwrap() {
                visit(&child.unwrap().path());
            }
        } else if file.is_file() && file.extension().is_some_and(|s| s == "rs") {
            let source = fs::read_to_string(file).unwrap();
            let tokens = source
                .parse()
                .unwrap_or_else(|e| panic!("{} {e}", file.display()));
            if let Some(line) = feature_line(tokens) {
                panic!("应用源码出现功能分支 {}:{line}", file.display())
            }
        }
    }
    for entry in [
        "main.rs",
        "lib.rs",
        "build.rs",
        "app",
        "bootstrap",
        "config",
        "routes",
        "database",
    ] {
        visit(&root.join(entry));
    }
}

#[test]
fn conditional_features() {
    for input in [
        "#![cfg(feature=\"a\")]",
        "#[cfg_attr(any(unix,feature=\"b\"),ignore)]",
        "fn x(){ cfg!\n(all(feature=\"a\")) }",
    ] {
        assert_eq!(feature_line(input.parse().unwrap()), Some(1));
    }
    assert_eq!(feature_line("// #[cfg(feature=123)]\n/* cfg!(feature=123) */ #[cfg(test)] const CODE:&str=r\"cfg!(feature=1)\";".parse().unwrap()),None);
}
