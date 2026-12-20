use super::{Binaries, check};

pub(super) fn s3(suite: &Binaries) {
    crate::objects::isolated(|bucket| {
        let mut cmd = suite.test("filesystem_s3");
        for prefix in ["TEST_S3", "TEST_S3_ACL", "TEST_S3_NO_ACL"] {
            cmd.env(format!("{prefix}_ENDPOINT"), &bucket.endpoint)
                .env(format!("{prefix}_ACCESS_KEY"), &bucket.access)
                .env(format!("{prefix}_SECRET_KEY"), &bucket.secret);
        }
        check(&mut cmd, 240, 8);
    });
}
