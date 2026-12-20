use super::*;
use crate::aliyun::CURRENT;
const ID: &str = "image-reference";
fn reply(mode: &str) -> Reply {
    let data = match mode {
        "" => json!({"RiskLevel":"none","Result":[]}),
        "high" | "invalid-confidence" => {
            json!({"RiskLevel":"high","Result":[{"Label":"violent_explosion","Confidence":if mode=="high"{88.5}else{101.0}}]})
        }
        "missing-results" => json!({"RiskLevel":"none"}),
        "sampled" => json!({"RiskLevel":"none","Result":[],"FrameNum":1}),
        "ambiguous" => json!({"RiskLevel":"none","Result":[{"Label":"nonLabel"}]}),
        "unknown" => return Reply::json(json!({"Code":400,"RequestId":"missing-image"})),
        _ => panic!("未知测试场景 {mode}"),
    };
    Reply::json(json!({"Code":200,"Data":data,"RequestId":ID}))
}
#[test]
fn versioned_labels() {
    let allow = json!({"decision":"Allow","request_id":ID,"labels":[]});
    let driver = ImageDriver {
        name: "aliyun-image",
        uri: "/",
        secrets: CURRENT.to_vec(),
        private: CURRENT[1].1,
        files: [
            include_bytes!("../../../../moderation/fixtures/aliyun0.png"),
            include_bytes!("../../../../moderation/fixtures/aliyun1.png"),
        ],
        reply,
    };
    driver.exercise(&allow,8,|s|{
        let [first,latest]=s.images.versions.clone();
        assert_eq!(s.version(0),allow);
        assert_eq!(s.post("high",Some(&latest),&[],200),json!({
            "decision":"Block","request_id":ID,
            "labels":[{"category":"violence","provider":"violent_explosion","confidence":{"value":88.5,"maximum":100}}]
        }));
        s.invalid();
        for (mode,ver) in [("invalid-confidence",&latest),("missing-results",&first)]{
            assert_eq!(s.post(mode,Some(ver),&[],502),json!({"error":"Protocol"}));
        }
        for mode in ["sampled","ambiguous"]{
            assert_eq!(s.post(mode,Some(&first),&[],200),json!({"decision":null,"request_id":ID,"labels":[]}));
        }
        s.missing();
    });
}
