use super::{HTML401_NAMES, escape};

#[test]
fn keeps_recognized_entities_and_escapes_unknown_names() {
    assert!(HTML401_NAMES.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(
        escape("&amp;&AElig;&unknown;<"),
        "&amp;&AElig;&amp;unknown;&lt;"
    );
}
