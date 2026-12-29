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
use ai_chain::tx::{Body as Op, Tx, TxHeader};
async fn transfers(between: bool) {
    let secret = [42; 32];
    let account = ai_keys::eip712::address_of_secret(&secret).unwrap();
    let held = Arc::new(Mutex::new(Vec::new()));
    let pool = held.clone();
    let mut draft = None;
    let desk=local(move |path,b| {
 let now=now_ms();let read=stamp("finalized",now);let head=stamp("head",now);
 let data=match path {
 // routes.rs:1625-1635; draft.rs:2930-2958.
 "/v1/status"=>j!({"node":"local","ready":true,"ruleVersion":19,"finalized":read,"head":head}),
 "/v1/ops"=>j!({"ruleVersion":19,"currencyAsset":ai_keys::hex32(&register::fake6529()),"ops":[{"opType":0x0901}]}),
 // draft.rs:94,1532-1538,2151-2160: head's next, not pool's.
 "/v1/draft"=>{
 let next=u64::from(between && !pool.lock().unwrap().is_empty());
 let nonce=b.get("nonce").map_or(next,|n|n.to_string().trim_matches('"').parse().unwrap());
 let tx=Tx{header:TxHeader::wallet(19,&account,nonce,(now,now+3_600_000),1_000_000_000,100_000),body:Op::BalanceTransfer{asset_id:register::fake6529(),amount:b["body"]["amount"].as_str().unwrap().parse().unwrap(),recipient_kind:ai_chain::records::HOLDER_ADDRESS,recipient:ai_chain::tx::address_word(&Address([8;20])),memo:None}};
 assert_eq!(b["body"],tx.body.json());
 let id=tx.tx_id(&NETWORK); let sig=ai_keys::eip712::sign(&secret,&id).unwrap();
 draft=Some((tx.signed(&NETWORK,&sig),id,nonce,tx.header.tip_per_ru));
 j!({"txId":ai_keys::hex32(&id),"unsigned":ai_keys::hex::encode0x(&tx.unsigned(&NETWORK)),"typedData":tx.typed_data(&NETWORK)})
 },
 // draft.rs:2711-2719. Keep both versions as chain-node/tests/mempool_rules.rs:69-76.
 "/v1/submit"=>{let (bytes,id,nonce,tip)=draft.take().unwrap();assert_eq!(b["signed"],ai_keys::hex::encode0x(&bytes));pool.lock().unwrap().push((nonce,tip,id));j!({"txId":ai_keys::hex32(&id),"accepted":true})},
 _=>panic!("{path}")};(200,j!({"read":if path=="/v1/draft"||path=="/v1/submit"{head}else{read},"data":data}))
 }).await;
    let state = crate::ApiState::new(
        ai_engines::Engines::new(Default::default()).unwrap(),
        Arc::new(ai_store::Store::open_in_memory().unwrap()),
        "owner".into(),
        crate::Mode::Local,
    )
    .unwrap();
    desk.read_once().await;
    let file = std::env::temp_dir().join(format!("nonce-{}-{between}-{}", std::process::id(), now_ms()));
    let wallet = Wallet::import(&file, &ai_keys::hex32(&secret), "only a test wallet").unwrap();
    std::fs::remove_file(file).unwrap();
    *lock(&desk.wallet.unlocked) = Some(Arc::new(wallet));
    for amount in ["1", "2"] {
        let action =
            Action { amount: Some(amount.into()), to: Some(Address([8; 20]).to_string()), ..Action::bare("transfer") };
        if let Err(r) = send_one(&state, &desk, &account, &action).await {
            let (_, why) = refusal(r).await;
            assert!(!between && amount == "2" && why.contains("nonce"), "{why}");
        }
    }
    let rows = held.lock().unwrap();
    assert!(!rows.is_empty());
    if rows.len() == 2 {
        assert_ne!(rows[0].2, rows[1].2);
    }
    // chain-tx/src/mempool.rs:61-65, chain-node/src/sm/mempool.rs:966-970:
    // equal zero tips cannot replace; two held at the next nonce stop selection.
    assert_eq!(
        rows.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(),
        if between { vec![(0, 0), (1, 0)] } else { vec![(0, 0)] }
    );
}
#[tokio::test]
async fn unchanged_head() {
    transfers(false).await;
}
#[tokio::test]
async fn advanced_head() {
    transfers(true).await;
}
