use super::*;

fn error(input: TokenStream) -> String {
    expand(quote!(::inertia; #input)).unwrap_err().to_string()
}

#[test]
fn colons_suggest_arrows() {
    assert_eq!(error(quote!(user: 1)), "write `user => value`");
}

#[test]
fn entries_need_a_name() {
    assert_eq!(
        error(quote!(1 => 2)),
        "expected a prop: `name`, `name => value` or `\"name\" => value`"
    );
}

#[test]
fn conditions_need_a_block_of_props() {
    assert_eq!(error(quote!(if admin stats)), "expected curly braces");
}
