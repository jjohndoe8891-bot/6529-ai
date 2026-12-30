//! A champion's own identity made on the chain, through the management API
//! against a stand-in for the chain's node on loopback.

use std::collections::HashMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ai_api::chain::{ChainClock, ChainDesk, ChainSettings};
use ai_api::{serve_local, ApiState, Mode, Offers, Running};
use ai_chain::champion::{address_binding_key, identity_of_create, ADDRESS_BINDING};
use ai_engines::{Engines, SupervisorOptions};
use ai_keys::Address;
use ai_store::Store;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use tokio::net::TcpListener;

const OWNER: &str = "owner-token-for-tests";
const CHAIN: [u8; 32] = [17; 32];
const IDENTITY_CREATE: &str = "0x0101";

#[derive(Default)]
struct NodeState {
    /// Records by key, hex as the API gives them.
    records: HashMap<String, String>,
    /// The operation submitted each time, and the last one's txId.
    sent: Vec<String>,
    drafted: Option<String>,
    last_id: String,
    /// What `/v1/tx` answers for every transaction; pending while none.
    outcome: Option<Value>,
    /// Added to this computer's clock for the block times.
    ahead_ms: u64,
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

fn word(v: &Value) -> [u8; 32] {
    ai_keys::hex::decode_fixed::<32>(v.as_str().unwrap()).unwrap()
}

fn node_answer(s: &mut NodeState, path: &str, body: &Value) -> (u16, Value) {
    let read = json!({"at": "finalized", "height": 42, "root": ai_keys::hex32(&[3; 32]), "slot": 50,
        "time": unix_ms() + s.ahead_ms, "finalizedHeight": 42, "headHeight": 42, "network": ai_keys::hex32(&CHAIN)});
    let (route, rest) =
        path.trim_start_matches("/v1/").split_once('/').unwrap_or((path.trim_start_matches("/v1/"), ""));
    let data = match route {
        "status" => json!({"node": "stand-in", "ready": true, "ruleVersion": 9, "finalized": read, "head": read}),
        "ops" => json!({"ruleVersion": 9, "currencyAsset": ai_keys::hex32(&ai_chain::register::fake6529()),
            "ops": [{"opType": IDENTITY_CREATE}]}),
        "held" => json!({"usedChain": true, "waitingForYou": []}),
        "state" => json!({"value": s.records.get(rest.split('?').next().unwrap())}),
        "draft" => {
            use ai_chain::tx::{Body, Tx, TxHeader};
            let op = body["opType"].as_str().unwrap();
            let tx_body = match op {
                IDENTITY_CREATE => {
                    Body::IdentityCreate { legacy_id: None, handle: String::new(), profile_doc_cid: vec![] }
                }
                other => panic!("a draft of {other}"),
            };
            let now = unix_ms();
            let header = TxHeader {
                rule_version: 9,
                principal: word(&body["principal"]),
                key_type: 1,
                key_id: ai_chain::tx::address_word(&Address::parse(body["signer"].as_str().unwrap()).unwrap()),
                auth_ref: None,
                nonce_lane: 0,
                nonce: s.sent.len() as u64,
                not_before: now,
                expires_at: now + 600_000,
                eth_ref: None,
                fee_mode: 3,
                sponsor_ref: None,
                max_fee: 1_000,
                max_work: 1,
                tip_per_ru: 0,
            };
            let tx = Tx { header, body: tx_body };
            s.drafted = Some(op.to_string());
            json!({"txId": ai_keys::hex32(&tx.tx_id(&CHAIN)), "typedData": {},
                "unsigned": ai_keys::hex::encode0x(&tx.unsigned(&CHAIN))})
        }
        "submit" => {
            let sent = s.drafted.take().unwrap();
            s.sent.push(sent);
            json!({"txId": s.last_id})
        }
        "tx" => match &s.outcome {
            Some(o) => o.clone(),
            None => json!({"status": "pending"}),
        },
        _ => return (404, json!({"error": {"code": "not_found", "message": path}})),
    };
    if route == "draft" {
        s.last_id = data["txId"].as_str().unwrap().to_string();
    }
    (200, json!({"read": read, "data": data}))
}

/// Serves the stand-in node, and gives `state` a chain desk that read it.
async fn node(state: &ApiState, dir: &Path) -> (Arc<Mutex<NodeState>>, Arc<ChainDesk>) {
    let s = Arc::new(Mutex::new(NodeState::default()));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = format!("http://{}", l.local_addr().unwrap());
    let shared = s.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let s = shared.clone();
            tokio::spawn(async move {
                let svc = service_fn(move |req: Request<Incoming>| {
                    let s = s.clone();
                    async move {
                        let path = req.uri().to_string();
                        let b = req.into_body().collect().await.unwrap().to_bytes();
                        let (code, v) =
                            node_answer(&mut s.lock().unwrap(), &path, &serde_json::from_slice(&b).unwrap_or_default());
                        let body = Full::new(Bytes::from(v.to_string()));
                        Ok::<_, Infallible>(Response::builder().status(code).body(body).unwrap())
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(c), svc).await;
            });
        }
    });
    let settings = ChainSettings {
        api,
        network: Some(CHAIN),
        refresh: Duration::from_secs(30),
        max_lag: Duration::from_secs(3_600),
        max_fee: 1_000_000,
        data_dir: Some(dir.to_path_buf()),
        clock: ChainClock::Computer,
    };
    let desk = ChainDesk::new(settings, reqwest::Client::builder().no_proxy().build().unwrap());
    desk.read_once().await;
    state.set_chain(Some(desk.clone()));
    (s, desk)
}

struct World {
    api: String,
    client: reqwest::Client,
    chain: Arc<Mutex<NodeState>>,
    dir: PathBuf,
    /// The champion's path in the API.
    champion: String,
    _running: Running,
}

impl World {
    /// A champion that has sent its IDENTITY_CREATE.
    async fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("ai-api-champion-chain-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let engines = Engines::new(SupervisorOptions::default()).unwrap();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let state =
            ApiState::with_offers(engines, store, OWNER.into(), Mode::Local, Offers::new(), Some(dir.clone())).unwrap();
        let (chain, _) = node(&state, &dir).await;
        let running = serve_local(state, 0).await.unwrap();
        let charter = json!({"purpose": "Keep notes.", "sources": [{"url": "https://example.org/", "trusted": true}],
            "stores": [{"name": "notes", "encrypted": false}],
            "limits": {"dailyCap": "0.5", "perPayment": "0.1", "payees": [], "perChannel": "0.2",
                "postsPerWake": 2, "docsPerWake": 4, "agree": 2}});
        let mut w = World {
            api: format!("http://127.0.0.1:{}", running.port),
            client: reqwest::Client::builder().no_proxy().build().unwrap(),
            chain,
            dir,
            champion: String::new(),
            _running: running,
        };
        let new = json!({"name": "Scribe", "passphrase": "a long passphrase", "charter": charter,
            "everyMinutes": 60, "model": "qwen3-8b"});
        let (s, v) = w.post("/ai/v1/champions", new).await;
        assert_eq!(s, 201, "{v}");
        w.champion = format!("/ai/v1/champions/{}", v["address"].as_str().unwrap());
        let (s, v) = w.act("identity", json!({})).await;
        assert_eq!((s, w.sent()), (200, 1), "{v}");
        w
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.client.post(format!("{}{path}", self.api)).bearer_auth(OWNER).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn act(&self, what: &str, body: Value) -> (u16, Value) {
        self.post(&format!("{}/{what}", self.champion), body).await
    }

    async fn view(&self) -> Value {
        let r = self.client.get(format!("{}{}", self.api, self.champion)).bearer_auth(OWNER).send().await.unwrap();
        r.json().await.unwrap()
    }

    /// The chain binds the champion's wallet to `identity`.
    fn bind(&self, identity: [u8; 32]) {
        let wallet = Address::parse(self.champion.rsplit('/').next().unwrap()).unwrap();
        let record = ai_chain::ce::Writer::new().u16(ADDRESS_BINDING).u16(1).fixed(&identity).finish();
        let mut s = self.chain.lock().unwrap();
        s.records.insert(ai_keys::hex::encode0x(&address_binding_key(&wallet)), ai_keys::hex::encode0x(&record));
    }

    /// The identity the last IDENTITY_CREATE makes.
    fn made(&self) -> [u8; 32] {
        identity_of_create(&word(&json!(self.chain.lock().unwrap().last_id)))
    }

    fn sent(&self) -> usize {
        self.chain.lock().unwrap().sent.len()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_champion_whose_identity_create_expired_can_send_another() {
    let w = World::new("expired").await;
    // The finalized block passes the transaction's end, and binds no identity.
    w.chain.lock().unwrap().ahead_ms = 700_000;
    let seen = w.view().await["identity"].clone();
    let (s, v) = w.act("identity", json!({})).await;
    assert_eq!((s, w.sent()), (200, 2), "{v}");
    assert!(seen.is_null(), "the page offers it again: {seen}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_champion_whose_identity_create_failed_can_send_another() {
    let w = World::new("failed").await;
    let result = json!({"code": "0x3101", "name": "REFUSED", "detail": 0, "feePaid": "1"});
    w.chain.lock().unwrap().outcome = Some(json!({"status": "failed", "height": 42, "result": result}));
    let (s, v) = w.act("identity", json!({})).await;
    assert_eq!((s, w.sent()), (200, 2), "{v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_identity_create_on_its_way_or_landed_is_not_sent_again() {
    let w = World::new("landed").await;
    let (s, v) = w.act("identity", json!({})).await;
    assert_eq!((s, w.sent()), (409, 1), "still pending: {v}");
    w.bind(w.made());
    w.chain.lock().unwrap().ahead_ms = 700_000;
    assert_eq!(w.view().await["identity"], ai_keys::hex32(&w.made()));
    let (s, v) = w.act("identity", json!({})).await;
    assert_eq!((s, w.sent()), (409, 1), "landed: {v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_identity_the_founder_names_stays_when_the_create_expires() {
    let w = World::new("named").await;
    let named = ai_keys::hex32(&[5; 32]);
    assert_eq!(w.act("settings", json!({"identity": named})).await.0, 200);
    w.chain.lock().unwrap().ahead_ms = 700_000;
    assert_eq!(w.view().await["identity"], named);
}
