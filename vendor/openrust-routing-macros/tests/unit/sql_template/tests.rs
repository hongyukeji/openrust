use super::*;

#[test]
fn templates_reject_non_value_interpolation_and_ambiguous_parameters() {
    for sql in [
        "SELECT '{value}'",
        "SELECT \"{value}\"",
        "SELECT `{value}`",
        "SELECT $$ {value} $$",
        "SELECT $tag$ {value} $tag$",
        "SELECT 1 -- {value}",
        "SELECT 1 # {value}",
        "SELECT 1 /* outer /* nested */ {value} */",
        "SELECT {value + 1}",
        "SELECT {user.id()}",
        "SELECT {users[0].id}",
        "SELECT {module::value}",
        "SELECT {values*}",
        "SELECT {...users()}",
        "SELECT {...users(name, email())}",
        "SELECT {...users(name, profile[0])}",
        "SELECT {...users(name, 1 + 1)}",
        "SELECT {...users(name, \"email\")}",
        "SELECT {...users[0](name)}",
        "SELECT {...users(name)} -- {...ids}",
        "SELECT {value",
        "SELECT value}",
        "SELECT ?",
        "SELECT $1",
        "SELECT 'unclosed",
        "SELECT /* unclosed",
    ] {
        let literal = LitStr::new(sql, Span::call_site());
        let input = syn::parse2(quote! { connection, #literal }).unwrap();
        assert!(expand(input).is_err(), "accepted invalid template: {sql}");
    }

    for sql in [
        "SELECT {value}, {...values}, {value}",
        "SELECT {user.id}, {user.profile.email}, {...user.roles}, {pair.0}",
        "INSERT INTO users VALUES {...users(name, profile.email, optional,)}",
        "INSERT INTO users VALUES {...batch.users(name)}, {...pairs(0, 1)}",
        "SELECT '{{json}}', 'it''s quoted', {value}",
        "SELECT $tag$ {{literal}} $tag$, {value}",
        "SELECT 1 /* outer /* nested */ comment */ + {value}",
        "SELECT 1 -- {{comment}}\n + {value}",
        "SELECT * FROM posts WHERE tags && ARRAY[{tag}] AND tags[{index}] = {tag}",
        "SELECT data #>> '{{a,b}}' FROM posts WHERE id = {tag}",
        "SELECT data #>> {path}, data #> {path}, data #- {path} FROM posts",
    ] {
        let literal = LitStr::new(sql, Span::call_site());
        let input = syn::parse2(quote! { connection, #literal }).unwrap();
        assert!(expand(input).is_ok(), "rejected valid template: {sql}");
    }
}

#[test]
fn raw_accepts_bound_lists_and_trusted_expressions() {
    for input in [
        r#""score > {points} and status in ({...states})""#,
        r#"sqlx::AssertSqlSafe("tags ? 'gift'")"#,
    ] {
        assert!(expand_raw(syn::parse_str(input).unwrap()).is_ok());
    }
    for input in [
        r#""values {...rows(id, name)}""#,
        r#""score > ?""#,
        r#""'{value}'""#,
    ] {
        assert!(expand_raw(syn::parse_str(input).unwrap()).is_err());
    }
}
