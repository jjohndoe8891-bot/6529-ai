use super::*;
use http_body_util::{BodyExt, Full};
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use serde_json::{json as j, Value as J};
use std::convert::Infallible;
const NETWORK: B32 = [17; 32];
// 6529-validator ada0150, chain-api/src/api_mode: routes.rs:69-80,
// 194-198,297-304 (stamps and envelopes). Only fields used by the client.
fn stamp(at: &str, time: u64) -> J {
    j!({"at":at,"height":42,"root":ai_keys::hex32(&[3;32]),"slot":50,"time":time,
        "finalizedHeight":42,"headHeight":42,"network":ai_keys::hex32(&NETWORK)})
}
async fn local(answer: impl FnMut(&str, J) -> (u16, J) + Send + 'static) -> std::sync::Arc<ChainDesk> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = format!("http://{}", listener.local_addr().unwrap());
    let answer = std::sync::Arc::new(std::sync::Mutex::new(answer));
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let answer = answer.clone();
            tokio::spawn(async move {
                let svc = service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
                    let answer = answer.clone();
                    async move {
                        let (parts, b) = req.into_parts();
                        let bytes = b.collect().await.unwrap().to_bytes();
                        let body = if bytes.is_empty() { J::Null } else { serde_json::from_slice(&bytes).unwrap() };
                        let (code, data) = answer.lock().unwrap()(&parts.uri.to_string(), body);
                        Ok::<_, Infallible>(
                            hyper::Response::builder()
                                .status(code)
                                .body(Full::new(bytes::Bytes::from(data.to_string())))
                                .unwrap(),
                        )
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(stream), svc).await;
            });
        }
    });
    ChainDesk::new(
        crate::chain::ChainSettings {
            api,
            network: Some(NETWORK),
            refresh: std::time::Duration::from_secs(30),
            max_lag: std::time::Duration::from_secs(3600),
            max_fee: u128::MAX,
            data_dir: None,
            clock: Default::default(),
        },
        reqwest::Client::builder().no_proxy().build().unwrap(),
    )
}
// Load the persisted shape, including the *transaction* deadline, not the
// (usually much later) channel end. Older clients ignore the extra field.
async fn follow(state: &str, status: &'static str, at: u64, present: bool) -> String {
    follow_row(state, status, at, present, false).await
}
// `old`: a row an earlier version saved, with no transaction deadline and,
// as after a cooperative close, no settlement time.
async fn follow_row(state: &str, status: &'static str, at: u64, present: bool, old: bool) -> String {
    let open = [5; 32];
    let id = records::channel_id(&open);
    let close = [6; 32];
    let closing = state == "closing";
    let tx = if closing { close } else { open };
    let mut polls = 0;
    let d=local(move |path,_| {
 let read=stamp("finalized",at);
 if path==format!("/v1/tx/{}",h32(&tx)){
 polls+=1;
 // draft.rs:2731-2738,2750-2764,2786-2794: missing is local;
 // a failed execution isn't permanent until final is true.
 // tests/tx_status.rs:132-192; draft.rs:2791-2794.
 if status=="unavailable" {return(503,j!({"read":read,"error":{"code":"unavailable","message":"that transaction isn't in a block on this node's chain, and its pool didn't answer; ask again shortly"}}));}
 if status=="no_read" {return(503,j!({"read":read,"error":{"code":"unavailable","message":"this node hasn't read its chain yet; ask again shortly"}}));}
 if status=="missing" {return(404,j!({"read":read,"error":{"code":"not_found","message":"neither a block on this node's chain nor its pool holds that transaction"}}));}
// A rebuilt index (chain-node store/index/mod.rs): in a block, no result.
 if status=="rebuilt" {return(200,j!({"read":read,"data":{"txId":h32(&tx),"status":"final","final":true,"height":42,"result":null}}));}
 if status=="pending" {return(200,j!({"read":read,"data":{"txId":h32(&tx),"status":"pending","row":null}}));}
 let provisional=status=="reorg"&&polls==1;
 let failed=status=="failed"||provisional;
 let mut read=read;
 if provisional {read["height"]=j!(41);read["finalizedHeight"]=j!(41);}
 let result=j!({"code":if failed{"0x2901"}else{"0x0000"},"name":if failed{"REFUSED"}else{"OK"},"detail":0,"feePaid":"1"});
 let data=j!({"txId":h32(&tx),"status":if failed{"failed"}else{"final"},"final":!provisional,"height":42,"result":result});
 return (200,j!({"read":read,"data":data}));
 }
 // routes.rs:54,1132; reads.rs:1568-1571; json.rs:53-58.
 let key=hex::encode0x(&records::channel_key(&id));let head=path.ends_with("?at=head");
 assert_eq!(path,format!("/v1/state/{key}{}",if head{"?at=head"}else{""}));
 // A block that isn't final hasn't changed the finalized record yet.
 let here=if status=="reorg"&&polls==1&&!head {closing} else {present};
 let value=here.then(||hex::encode0x(&Channel{payer:word(&Address([2;20])),provider:word(&Address([3;20])),asset_id:register::fake6529(),deposited:1_000_000_000_000_000_000,paid:0,key_type:2,key:[7;32],opened_at:1,expires_at:86_400_000,settle_at:172_800_000}.encode()));
 (200,j!({"read":if head{stamp("head",at)}else{read},"data":{"key":key,"value":value}}))
 }).await;
    let row:Paying=serde_json::from_value(j!({"channelId":h32(&id),"openTx":h32(&open),"payer":Address([2;20]).to_string(),"provider":Address([3;20]).to_string(),"deposited":"1000000000000000000","expiresAt":86_400_000,"settleAt":if closing{172_800_000}else{0},"state":state,"closeTx":closing.then(||h32(&close)),"txExpiresAt":3_600_000})).unwrap();
    let mut row: Paying = row;
    if old {
        row.settle_at = 0;
        let mut saved = serde_json::to_value(&row).unwrap();
        saved.as_object_mut().unwrap().remove("txExpiresAt");
        row = serde_json::from_value(saved).unwrap();
    }
    d.channels.change(|s| s.paying.push(row));
    d.follow_paying().await;
    if matches!(status, "reorg" | "unavailable" | "no_read" | "pending") || (status == "missing" && at < 3_600_000) {
        assert_eq!(d.channels.stored().paying[0].state, state, "first {status}");
    }
    d.follow_paying().await;
    d.channels.stored().paying.remove(0).state
}
#[tokio::test]
async fn expired_open() {
    assert_eq!(follow("opening", "missing", 3_600_001, false).await, "failed");
}
#[tokio::test]
async fn settled_after_missing_close() {
    assert_eq!(follow("closing", "missing", 172_800_001, false).await, "closed");
}
#[tokio::test]
async fn expired_close_still_funded() {
    assert_eq!(follow("closing", "missing", 3_600_001, true).await, "open");
}
#[tokio::test]
async fn final_close() {
    assert_eq!(follow("closing", "final", 172_800_001, false).await, "closed");
}
#[tokio::test]
async fn early_absence() {
    for state in ["opening", "closing"] {
        // The finalized record shows no outcome yet.
        let unchanged = state == "closing";
        assert_eq!(follow(state, "missing", 100, unchanged).await, state);
        assert_eq!(follow(state, "pending", 100, unchanged).await, state);
    }
}
#[tokio::test]
async fn old_rows() {
    assert_eq!(follow_row("closing", "missing", 86_400_001, false, true).await, "closed");
    assert_eq!(follow_row("closing", "missing", 86_400_001, true, true).await, "open");
    assert_eq!(follow_row("opening", "missing", 86_400_001, false, true).await, "failed");
    assert_eq!(follow_row("closing", "missing", 3_600_001, true, true).await, "closing");
}
#[tokio::test]
async fn result_not_recorded() {
    assert_eq!(follow("opening", "rebuilt", 100, true).await, "open");
    assert_eq!(follow("closing", "rebuilt", 100, false).await, "closed");
}
#[tokio::test]
async fn unavailable_after_expiry() {
    for state in ["opening", "closing"] {
        for status in ["unavailable", "no_read"] {
            assert_eq!(follow(state, status, 172_800_001, false).await, state);
        }
    }
}
#[tokio::test]
async fn provisional_failure() {
    assert_eq!(follow("opening", "reorg", 100, true).await, "open");
    assert_eq!(follow("closing", "reorg", 100, false).await, "closed");
}
#[tokio::test]
async fn final_failure() {
    assert_eq!(follow("opening", "failed", 100, false).await, "failed");
}
