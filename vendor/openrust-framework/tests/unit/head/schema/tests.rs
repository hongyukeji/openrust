use super::*;

fn problem(schema: &impl Schema) -> String {
    match SchemaEntry::new(schema) {
        SchemaEntry::Invalid(problem) => problem.to_string(),
        SchemaEntry::Valid(json) => panic!("expected a problem, got {json}"),
    }
}

#[test]
fn schemas_get_a_context_and_their_type_first() {
    let entry = SchemaEntry::new(
        &Product::new()
            .name("Shoes")
            .offers(Offer::new().price(49).currency("USD")),
    );

    assert_eq!(
        entry,
        SchemaEntry::Valid(
            r#"{"@context":"https://schema.org","@type":"Product","name":"Shoes","offers":{"@type":"Offer","price":49,"priceCurrency":"USD"}}"#
                .to_owned()
        )
    );
}

#[test]
fn breadcrumbs_and_questions_number_and_nest_themselves() {
    let trail = SchemaEntry::new(
        &Breadcrumbs::new()
            .item("Home", "https://a.test")
            .item("Shop", "https://a.test/shop"),
    );
    let faq = SchemaEntry::new(&Faq::new().question("Is it free?", "Yes."));

    assert_eq!(
        trail,
        SchemaEntry::Valid(
            concat!(
                r#"{"@context":"https://schema.org","@type":"BreadcrumbList","itemListElement":["#,
                r#"{"@type":"ListItem","position":1,"name":"Home","item":"https://a.test"},"#,
                r#"{"@type":"ListItem","position":2,"name":"Shop","item":"https://a.test/shop"}]}"#,
            )
            .to_owned()
        )
    );
    assert_eq!(
        faq,
        SchemaEntry::Valid(
            concat!(
                r#"{"@context":"https://schema.org","@type":"FAQPage","mainEntity":["#,
                r#"{"@type":"Question","name":"Is it free?","acceptedAnswer":{"@type":"Answer","text":"Yes."}}]}"#,
            )
            .to_owned()
        )
    );
}

#[test]
fn problems_name_the_type_and_the_path_of_the_bad_value() {
    let nested = Product::new()
        .name("Shoes")
        .offers(Offer::new().currency("USD").price(Value::Null));
    let in_a_list = Thing::new("Recipe").set("recipeIngredient", ["flour", ""]);

    assert_eq!(
        problem(&nested),
        "the `Product` schema has a null value at `offers.price`"
    );
    assert_eq!(
        problem(&in_a_list),
        "the `Recipe` schema has an empty string at `recipeIngredient[1]`"
    );
    assert_eq!(
        problem(&Thing::new("Event").set("location", Map::new())),
        "the `Event` schema has an empty object at `location`"
    );
    assert_eq!(
        problem(&Thing::new("Event").set("performers", Vec::<String>::new())),
        "the `Event` schema has an empty array at `performers`"
    );
    assert_eq!(problem(&Thing::new(" ")), "a schema has an empty `@type`");
}
