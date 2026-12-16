use super::*;

#[tokio::test]
async fn incomplete_metrics_are_not_returned_as_cluster_totals() {
    use futures_util::stream;

    let snapshot = || Metrics {
        connections: 2,
        ..Metrics::default()
    };
    let partial = stream::iter([Ok(snapshot())]);
    assert!(collect_metrics(partial, 2).await.is_err());
    let invalid = stream::iter([Ok(snapshot()), Err(redis_error())]);
    assert!(collect_metrics(invalid, 2).await.is_err());
    let complete = stream::iter([Ok(snapshot()), Ok(snapshot())]);
    assert_eq!(collect_metrics(complete, 2).await.unwrap().connections, 4);
}
