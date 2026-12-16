use super::*;

#[test]
fn file_limit_respects_hard_limit_and_macos_ceiling() {
    assert_eq!(file_limit_target(Some(4096), true), Some(4096));
    assert_eq!(file_limit_target(Some(65536), true), Some(10_240));
    assert_eq!(file_limit_target(None, true), Some(10_240));
    assert_eq!(file_limit_target(Some(65536), false), Some(65536));
    assert_eq!(file_limit_target(None, false), None);
}
