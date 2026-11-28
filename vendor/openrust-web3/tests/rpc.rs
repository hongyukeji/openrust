use std::{collections::BTreeMap, sync::Arc};

use openrust::config::Repository;
use openrust_web3::{
    PrivateKeySigner, Web3Manager,
    alloy::{
        network::TransactionBuilder,
        primitives::{Address, Bytes, U256},
        providers::Provider,
        rpc::types::TransactionRequest,
        sol,
    },
};
use serde_json::json;

sol! {
    #[sol(rpc)]
    interface Constant {
        function value() external view returns (uint256);
    }
}

#[tokio::test]
#[ignore = "需要 WEB3_TEST_RPC 指定使用默认开发账户的 Anvil 节点"]
async fn reads_sends_and_calls_contract() {
    let url = std::env::var("WEB3_TEST_RPC").unwrap();
    let config = Repository::new(BTreeMap::from([(
        "web3".into(),
        json!({
            "default": "anvil",
            "connections": {
                "anvil": { "url": url, "chain_id": 31337 },
                "wrong": { "url": url, "chain_id": 1 }
            }
        }),
    )]));
    let web3 = Web3Manager::new(Arc::new(config));
    assert!(web3.connection(Some("wrong")).await.is_err());
    let rpc = web3.connection(None).await.unwrap();
    let signer: PrivateKeySigner =
        "ac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
            .parse()
            .unwrap();
    let sender = signer.address();
    assert!(rpc.get_balance(sender).await.unwrap() > U256::ZERO);
    let signing_rpc = web3.wallet_connection(None, signer).await.unwrap();
    let receiver = Address::repeat_byte(15);
    let before = rpc.get_balance(receiver).await.unwrap();
    let receipt = signing_rpc
        .send_transaction(
            TransactionRequest::default()
                .from(sender)
                .to(receiver)
                .value(U256::from(123)),
        )
        .await
        .unwrap()
        .get_receipt()
        .await
        .unwrap();
    assert!(receipt.status());
    assert_eq!(
        rpc.get_balance(receiver).await.unwrap(),
        before + U256::from(123)
    );

    // 运行时代码对任意选择器返回 ABI 编码的整数 42。
    let code: Bytes = "0x600a600c600039600a6000f3602a60005260206000f3"
        .parse()
        .unwrap();
    let receipt = signing_rpc
        .send_transaction(
            TransactionRequest::default()
                .from(sender)
                .with_deploy_code(code),
        )
        .await
        .unwrap()
        .get_receipt()
        .await
        .unwrap();
    let contract = Constant::new(receipt.contract_address.unwrap(), rpc);
    assert_eq!(contract.value().call().await.unwrap(), U256::from(42));
}
