use openrust::model::{BelongsTo, BelongsToMany, Model, join_row, model};

#[join_row(table = "cyclic_typed_links")]
struct CycleLink {
    weight: i64,
}

macro_rules! model_node {
    ($name:ident, $related:ident) => {
        #[model]
        struct $name {
            id: i64,
            parent_id: Option<i64>,
            #[belongs_to]
            parent: BelongsTo<Option<$related>>,
            #[belongs_to_many(
                table = "cyclic_links",
                foreign_join_key = "source_id",
                related_join_key = "target_id"
            )]
            peers: BelongsToMany<$related>,
            #[belongs_to_many(foreign_join_key = "source_id", related_join_key = "target_id")]
            weighted_peers: BelongsToMany<$related, CycleLink>,
        }
    };
}

model_node!(NodeOne, NodeTwo);
model_node!(NodeTwo, NodeThree);
model_node!(NodeThree, NodeFour);
model_node!(NodeFour, NodeFive);
model_node!(NodeFive, NodeSix);
model_node!(NodeSix, NodeSeven);
model_node!(NodeSeven, NodeEight);
model_node!(NodeEight, NodeOne);

#[test]
fn cyclic_many_to_many_models_are_send_and_sync() {
    fn require_send_and_sync<T: Send + Sync>() {}
    require_send_and_sync::<NodeOne>();
    require_send_and_sync::<BelongsToMany<NodeTwo>>();
    require_send_and_sync::<BelongsToMany<NodeTwo, CycleLink>>();

    let model = NodeOne::from_state(Default::default());
    assert!(!model.parent.is_loaded());
    assert!(!model.peers.is_loaded());
    assert!(!model.weighted_peers.is_loaded());
}
