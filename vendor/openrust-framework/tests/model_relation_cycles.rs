use openrust::model::{BelongsTo, HasMany, Model, model};

macro_rules! model_node {
    ($name:ident, $related:ident) => {
        #[model]
        struct $name {
            id: i64,
            parent_id: Option<i64>,
            #[belongs_to]
            parent: BelongsTo<Option<$related>>,
            #[has_many(foreign_key = "parent_id")]
            children: HasMany<$related>,
        }
    };
}

model_node!(BranchOne, BranchTwo);
model_node!(BranchTwo, BranchThree);
model_node!(BranchThree, BranchFour);
model_node!(BranchFour, BranchFive);
model_node!(BranchFive, BranchSix);
model_node!(BranchSix, BranchSeven);
model_node!(BranchSeven, BranchEight);
model_node!(BranchEight, BranchNine);
model_node!(BranchNine, BranchTen);
model_node!(BranchTen, BranchEleven);
model_node!(BranchEleven, BranchTwelve);
model_node!(BranchTwelve, BranchThirteen);
model_node!(BranchThirteen, BranchFourteen);
model_node!(BranchFourteen, BranchFifteen);
model_node!(BranchFifteen, BranchSixteen);
model_node!(BranchSixteen, BranchSeventeen);
model_node!(BranchSeventeen, BranchEighteen);
model_node!(BranchEighteen, BranchNineteen);
model_node!(BranchNineteen, BranchTwenty);
model_node!(BranchTwenty, BranchOne);

#[test]
fn cyclic_relation_models_are_send_and_sync() {
    fn require_send_and_sync<T: Send + Sync>() {}
    require_send_and_sync::<BranchOne>();
    let model = BranchOne::from_state(Default::default());
    assert!(!model.parent.is_loaded());
    assert!(!model.children.is_loaded());
}
