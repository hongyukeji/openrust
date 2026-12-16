use super::*;

#[test]
fn disconnected_reads_use_a_case_insensitive_allowlist() {
    for name in ["gEt", "hgetall", "ZRANGE"] {
        assert!(is_read(&::redis::cmd(name)));
    }
    for name in ["INCR", "GETDEL", "SET", "EVALSHA", "CUSTOM"] {
        assert!(!is_read(&::redis::cmd(name)));
    }
}
