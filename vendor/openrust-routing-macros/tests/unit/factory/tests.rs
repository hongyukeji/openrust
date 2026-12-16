use super::*;

#[test]
fn factory_requires_a_non_generic_unit_struct() {
    let model: Path = syn::parse_str("Delivery").unwrap();
    for (source, message) in [
        ("struct DeliveryFactory(String);", "需要无字段的单元结构体"),
        ("struct DeliveryFactory<T>;", "不接受泛型结构体"),
    ] {
        let error = expand(model.clone(), syn::parse_str(source).unwrap()).unwrap_err();
        assert!(error.to_string().contains(message));
    }
}
