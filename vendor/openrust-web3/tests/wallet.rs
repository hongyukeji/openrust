use openrust_web3::{
    PrivateKeySigner,
    alloy::{primitives::Address, signers::SignerSync},
    vanity::Rule,
};

#[test]
fn wallet_matches_known_address_and_recovers_signature() {
    let mut key = [0; 32];
    key[31] = 1;
    let signer = PrivateKeySigner::from_slice(&key).unwrap();
    let address: Address = "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf"
        .parse()
        .unwrap();
    assert_eq!(signer.address(), address);
    let message = b"openrust wallet test";
    let signature = signer.sign_message_sync(message).unwrap();
    assert_eq!(
        signature.recover_address_from_msg(message).unwrap(),
        address
    );
}

#[test]
fn matcher_checks_nibbles_and_only_excludes_middle() {
    let check = |start: &str, end: &str, exclude: &str| Rule {
        prefix: start.into(),
        suffix: end.into(),
        exclude_middle: exclude.into(),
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
