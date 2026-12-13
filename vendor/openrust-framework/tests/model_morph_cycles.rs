use openrust::model::{Model, MorphTo, MorphType, model, morph};

macro_rules! morph_node {
    ($model:ident, $target:ident, $next:ident) => {
        #[morph]
        enum $target {
            Next($next),
        }

        #[model]
        struct $model {
            id: i64,
            parent_type: MorphType<$target>,
            parent_id: i64,
            previous_type: Option<MorphType<$target>>,
            previous_id: Option<i64>,
            #[morph_to]
            parent: MorphTo<$target>,
            #[morph_to]
            previous: MorphTo<Option<$target>>,
        }
    };
}

morph_node!(NodeOne, TargetOne, NodeTwo);
morph_node!(NodeTwo, TargetTwo, NodeThree);
morph_node!(NodeThree, TargetThree, NodeFour);
morph_node!(NodeFour, TargetFour, NodeFive);
morph_node!(NodeFive, TargetFive, NodeSix);
morph_node!(NodeSix, TargetSix, NodeSeven);
morph_node!(NodeSeven, TargetSeven, NodeEight);
morph_node!(NodeEight, TargetEight, NodeNine);
morph_node!(NodeNine, TargetNine, NodeTen);
morph_node!(NodeTen, TargetTen, NodeEleven);
morph_node!(NodeEleven, TargetEleven, NodeTwelve);
morph_node!(NodeTwelve, TargetTwelve, NodeThirteen);
morph_node!(NodeThirteen, TargetThirteen, NodeFourteen);
morph_node!(NodeFourteen, TargetFourteen, NodeFifteen);
morph_node!(NodeFifteen, TargetFifteen, NodeSixteen);
morph_node!(NodeSixteen, TargetSixteen, NodeOne);

#[test]
fn cyclic_morph_models_are_send_and_sync() {
    fn require_send_and_sync<T: Send + Sync>() {}
    require_send_and_sync::<NodeOne>();
    let model = NodeOne::from_state(Default::default());
    assert!(!model.parent.is_loaded());
    assert!(!model.previous.is_loaded());
}
