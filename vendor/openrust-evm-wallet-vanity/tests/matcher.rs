use openrust_evm_wallet_vanity::vanity::Rule;
use openrust_web3::alloy::primitives::Address;

#[test]
fn rule_writes_exclude_and_reads_existing_checkpoints() {
    let rule: Rule =
        serde_json::from_value(serde_json::json!({ "exclude_middle": "4,7" })).unwrap();
    assert_eq!(rule.exclude, "4,7");
    assert_eq!(
        serde_json::to_value(rule).unwrap(),
        serde_json::json!({ "prefix": "", "suffix": "", "exclude": "4,7" })
    );
}

#[test]
fn matcher_checks_nibbles_and_only_excludes_middle() {
    let check = |start: &str, end: &str, exclude: &str| Rule {
        prefix: start.into(),
        suffix: end.into(),
        exclude: exclude.into(),
    };
    let address: Address = format!("0x4a{}b4", "0".repeat(36)).parse().unwrap();
    assert!(check("4A", "B4", "4").compile().unwrap().matches(address));
    assert!(!check("4", "4", "a").compile().unwrap().matches(address));
    assert!(
        check("4A", "B4", "4, 7, a")
            .compile()
            .unwrap()
            .matches(address)
    );
    assert!(
        !check("4", "4", "4, 7, A")
            .compile()
            .unwrap()
            .matches(address)
    );
    let all = check("", "", "").compile().unwrap();
    assert!(all.matches(address));
    assert_eq!(all.probability(), 1.0);
    let exact = check(&"1".repeat(39), "2", "").compile().unwrap();
    assert_eq!(exact.probability(), 16_f64.powi(-40));
    assert_eq!(
        check("88", "", "").compile().unwrap().probability(),
        1.0 / 256.0
    );
    assert!(check("", "", "0123456789abcdef").compile().is_err());
    assert!(check("x", "", "").compile().is_err());
}
