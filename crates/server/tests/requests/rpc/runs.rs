//! The streamed wear run on both doors.

use super::*;

#[tokio::test]
#[serial]
async fn a_run_streams_the_same_lines_on_both_doors() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let payload = wear_payload()["payload"].clone();

    let by_rest = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&json!({ "payload": payload }))
        .await;
    assert_eq!(by_rest.status_code(), 200, "{}", by_rest.text());
    let by_rpc = write(
        &site,
        "wear",
        &json!({ "id": FEMALE_TITAN, "payload": payload, "code": null }),
    )
    .await;
    assert_eq!(by_rpc.status_code(), 200, "{}", by_rpc.text());
    assert_eq!(by_rpc.header("content-type"), "application/octet-stream");
    assert_eq!(by_rpc.header("cache-control"), "private, no-store");
    let lines = wear_lines(&by_rpc.text());
    assert_eq!(lines, wear_lines(&by_rest.text()));
    assert_eq!(lines.first().expect("a plan")["event"], "plan");
    assert_eq!(lines.last().expect("an end")["event"], "end");
}

#[tokio::test]
#[serial]
async fn one_run_at_a_time_across_both_doors() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let payload = wear_payload()["payload"].clone();
    let args = json!({ "id": FEMALE_TITAN, "payload": payload, "code": null });

    site.fake.hold_inserts.store(true, Ordering::SeqCst);
    let (first, refusals) = tokio::join!(write(&site, "wear", &args), async {
        first_change_sent(&site).await;
        let by_rpc = write(&site, "wear", &args).await;
        let by_rest = site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&json!({ "payload": payload }))
            .await;
        site.fake.hold_inserts.store(false, Ordering::SeqCst);
        (by_rest, by_rpc)
    });
    let (by_rest, by_rpc) = refusals;
    assert_eq!(first.status_code(), 200, "{}", first.text());
    assert_eq!(refused_by_rest(&by_rest), (409, ErrorCode::ApplyInProgress));
    assert_eq!(refused(&by_rpc), (409, ErrorCode::ApplyInProgress));
}

#[tokio::test]
#[serial]
async fn the_plan_of_a_run_comes_while_it_runs() {
    the_plan_arrives_before_the_run_ends(None).await;
}

#[tokio::test]
#[serial]
async fn the_plan_of_a_run_comes_while_it_runs_to_a_browser_that_takes_gzip() {
    the_plan_arrives_before_the_run_ends(Some("gzip")).await;
}
