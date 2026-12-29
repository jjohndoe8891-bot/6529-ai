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
async fn opening(first: u16) {
    let secret = [42; 32];
    let account = ai_keys::eip712::address_of_secret(&secret).unwrap();
    let now = now_ms();
    let rec = records::Channel {
        payer: ai_chain::tx::address_word(&account),
        provider: ai_chain::tx::address_word(&Address([8; 20])),
        asset_id: register::fake6529(),
        deposited: 1_000_000_000_000_000_000,
        paid: 0,
        key_type: 2,
        key: [7; 32],
        opened_at: now + 1000,
        expires_at: now + 86_400_000,
        settle_at: now + 172_800_000,
    };
    let tx = ai_chain::tx::Tx {
        header: ai_chain::tx::TxHeader::wallet(19, &account, 0, (now, now + 3_600_000), 1_000_000_000, 100_000),
        body: Body::ChannelOpen {
            provider: rec.provider,
            amount: rec.deposited,
            expires_at: rec.expires_at,
            key_type: 2,
            key: rec.key,
        },
    };
    let id = tx.tx_id(&NETWORK);
    let sig = ai_keys::eip712::sign(&secret, &id).unwrap();
    let signed = tx.signed(&NETWORK, &sig);
    let mut tries = 0;
    let d=local(move |path,b|{
 let read=stamp("head",now);
 if path=="/v1/submit" {
 assert_eq!(b["signed"],hx(&signed));tries+=1;
 // draft.rs:2703-2727,662; reads.rs:73-74. Timeout *after* relay.
 let (code,message)=match (first,tries){
 (504,1)=>("timeout","the node's pool didn't answer in time; ask GET /v1/tx/{txId}"),
 (422,1)=>("inadmissible","refused"),
 (503,1)=>("unavailable","the node's pool isn't running"),
 _=>return (200,j!({"read":read,"data":{"txId":hx(&id),"accepted":true}}))};
 return(first,j!({"read":read,"error":{"code":code,"message":message}}));
 }
 assert_ne!(first,422);
 // draft.rs:2745-2765; routes.rs:1132, reads.rs:1568-1571, json.rs:53-58.
 if path==format!("/v1/tx/{}",hx(&id)) {return(200,j!({"read":stamp("finalized",now),"data":{"txId":hx(&id),"status":"in_block","final":false,"height":43,"result":{"code":"0x0000","name":"OK","detail":0,"feePaid":"1"}}}));}
 let key=hx(&records::channel_key(&records::channel_id(&id))); assert_eq!(path,format!("/v1/state/{key}?at=head"));
 (200,j!({"read":stamp("head",now+1000),"data":{"key":key,"value":hx(&rec.encode())}}))
 }).await;
    // Seed only the checked draft. Exercise the real outside-signature route.
    let prepared = Prepared { network: NETWORK, typed_data: tx.typed_data(&NETWORK), tx, tx_id: id };
    lock(&d.drafts).push(Pending { prepared, account, op: "CHANNEL_OPEN", made_ms: now });
    let state = crate::ApiState::new(
        ai_engines::Engines::new(Default::default()).unwrap(),
        Arc::new(ai_store::Store::open_in_memory().unwrap()),
        "owner".into(),
        crate::Mode::Local,
    )
    .unwrap();
    state.set_chain(Some(d.clone()));
    let server = crate::serve_local(state, 0).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let send = || {
        client
            .post(format!("http://127.0.0.1:{}/ai/v1/chain/submit", server.port))
            .bearer_auth("owner")
            .json(&j!({"txId":hx(&id),"signature":hx(&sig)}))
            .send()
    };
    let r = send().await.unwrap();
    assert_eq!(r.status().as_u16(), 409, "{}", r.text().await.unwrap());
    if first == 503 {
        assert_eq!(d.channels.stored().paying[0].state, "failed");
        assert_eq!(send().await.unwrap().status().as_u16(), 200);
    }
    // One tick: claims follows paying before it tries to upgrade the weak state.
    crate::chain_channels::claims(std::sync::Weak::new(), d.clone()).await;
    server.stop().await;
    let rows = d.channels.stored().paying;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, if first == 422 { "failed" } else { "open" });
}
#[tokio::test]
async fn timeout_then_inclusion() {
    opening(504).await;
}
#[tokio::test]
async fn definite_refusal() {
    opening(422).await;
}
#[tokio::test]
async fn retry_same_bytes() {
    opening(503).await;
}
