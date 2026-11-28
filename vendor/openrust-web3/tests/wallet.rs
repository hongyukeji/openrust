use openrust_web3::{
    PrivateKeySigner,
    alloy::{primitives::Address, signers::SignerSync},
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
