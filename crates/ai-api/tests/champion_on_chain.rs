//! A champion put on the chain and its charter changed there, through the
//! management API against a stand-in for the chain's node on loopback.

use std::collections::HashMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ai_api::chain::{ChainClock, ChainDesk, ChainSettings};
use ai_api::{serve_local, ApiState, Mode, Offers, Running};
use ai_chain::champion::{champion_key, ChampionRecord};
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
const CHAMPION: [u8; 32] = [5; 32];
// A stand-in for the chain's node API.

const CHAIN: [u8; 32] = [17; 32];
const FOUNDER: [u8; 32] = [7; 32];

#[derive(Default)]
struct NodeState {
    /// Records by key, hex as the API gives them.
    records: HashMap<String, String>,
    /// How many more submits the node turns down.
    turn_down: usize,
    /// The operations submitted, with the bodies they were drafted from.
    sent: Vec<(String, Value)>,
    drafted: Option<(String, Value)>,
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
            "ops": [{"opType": "0x1101"}, {"opType": "0x1134"}, {"opType": "0x1135"}, {"opType": "0x0101"}]}),
        "held" => json!({"usedChain": true, "waitingForYou": []}),
        "state" => json!({"value": s.records.get(rest.split('?').next().unwrap())}),
        "draft" => {
            use ai_chain::tx::{Body, Tx, TxHeader};
            let b = &body["body"];
            let num = |f: &str| b[f].as_u64().or_else(|| b[f].as_str()?.parse().ok()).unwrap();
            let bytes = |f: &str| ai_keys::hex::decode(b[f].as_str().unwrap()).unwrap();
            let op = body["opType"].as_str().unwrap();
            let tx_body = match op {
                "0x0101" => Body::IdentityCreate { legacy_id: None, handle: String::new(), profile_doc_cid: vec![] },
                "0x1101" => Body::ChampionCreate {
                    champion: word(&b["champion"]),
                    charter_hash: word(&b["charterHash"]),
                    daily_out_cap: b["dailyOutCap"].as_str().unwrap().parse().unwrap(),
                    consent: bytes("consent"),
                },
                "0x1134" => Body::StoreRootSet {
                    store: num("store") as u8,
                    flags: num("flags") as u8,
                    version: num("version") as u32,
                    cid: bytes("cid"),
                    size_bytes: num("sizeBytes"),
                },
                "0x1135" => Body::ChampionUpdate {
                    champion: word(&b["champion"]),
                    fields: num("fields") as u8,
                    charter_hash: word(&b["charterHash"]),
                    daily_out_cap: b["dailyOutCap"].as_str().unwrap().parse().unwrap(),
                    paused: num("paused") as u8,
                },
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
            s.drafted = Some((op.to_string(), b.clone()));
            json!({"txId": ai_keys::hex32(&tx.tx_id(&CHAIN)), "typedData": {},
                "unsigned": ai_keys::hex::encode0x(&tx.unsigned(&CHAIN))})
        }
        "submit" if s.turn_down > 0 => {
            s.turn_down -= 1;
            return (503, json!({"error": {"code": "busy", "message": "the pool is full"}}));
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
    charter: Value,
    _running: Running,
}

impl World {
    /// A champion with both identities named, and this computer's chain
    /// wallet unlocked.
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
            charter,
            _running: running,
        };
        let (s, v) = w.post("/ai/v1/chain/wallet/create", json!({"passphrase": "a long passphrase"})).await;
        assert_eq!(s, 200, "{v}");
        let new = json!({"name": "Scribe", "passphrase": "a long passphrase", "charter": w.charter,
            "everyMinutes": 60, "model": "qwen3-8b"});
        let (s, v) = w.post("/ai/v1/champions", new).await;
        assert_eq!(s, 201, "{v}");
        w.champion = format!("/ai/v1/champions/{}", v["address"].as_str().unwrap());
        let ids = json!({"identity": ai_keys::hex32(&CHAMPION), "founderIdentity": ai_keys::hex32(&FOUNDER)});
        let (s, v) = w.act("settings", ids).await;
        assert_eq!(s, 200, "{v}");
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

    /// The operations the node took, in order.
    fn sent(&self) -> Vec<String> {
        self.chain.lock().unwrap().sent.iter().map(|(op, _)| op.clone()).collect()
    }

    /// The chain's record of the champion, as its last create or update
    /// left it.
    fn land(&self) {
        let mut s = self.chain.lock().unwrap();
        let body = s.sent.last().unwrap().1.clone();
        let record = ChampionRecord {
            founder: FOUNDER,
            charter_hash: word(&body["charterHash"]),
            daily_out_cap: body["dailyOutCap"].as_str().unwrap().parse().unwrap(),
            ..ChampionRecord::default()
        };
        s.records.insert(ai_keys::hex::encode0x(&champion_key(&CHAMPION)), ai_keys::hex::encode0x(&record.encode()));
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const CREATE: &str = "0x1101";
const UPDATE: &str = "0x1135";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_champion_whose_create_expired_is_put_on_the_chain_again() {
    let w = World::new("expired").await;
    let (s, v) = w.act("chain", json!({})).await;
    assert_eq!(s, 200, "{v}");
    // The finalized block passes the transaction's end, and has no record.
    w.chain.lock().unwrap().ahead_ms = 700_000;
    let seen = w.view().await["chainCreateTx"].clone();
    let (s, v) = w.act("chain", json!({})).await;
    assert_eq!((s, w.sent()), (200, vec![CREATE.to_string(); 2]), "{v}");
    assert!(seen.is_null(), "the page offers it again: {seen}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_champion_whose_create_failed_is_put_on_the_chain_again() {
    let w = World::new("failed").await;
    assert_eq!(w.act("chain", json!({})).await.0, 200);
    let result = json!({"code": "0x3101", "name": "REFUSED", "detail": 0, "feePaid": "1"});
    w.chain.lock().unwrap().outcome = Some(json!({"status": "failed", "height": 42, "result": result}));
    let (s, v) = w.act("chain", json!({})).await;
    assert_eq!((s, w.sent()), (200, vec![CREATE.to_string(); 2]), "{v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_create_on_its_way_or_landed_is_not_sent_again() {
    let w = World::new("landed").await;
    assert_eq!(w.act("chain", json!({})).await.0, 200);
    let (s, v) = w.act("chain", json!({})).await;
    assert_eq!((s, w.sent()), (409, vec![CREATE.to_string()]), "still pending: {v}");
    w.land();
    w.chain.lock().unwrap().ahead_ms = 700_000;
    assert!(w.view().await["chainCreateTx"].is_string());
    let (s, v) = w.act("chain", json!({})).await;
    assert_eq!((s, w.sent()), (409, vec![CREATE.to_string()]), "landed: {v}");
}

/// Changes the charter of a champion on the chain, with the chain wallet
/// locked or not, then saves the same charter once more with it unlocked:
/// both answers, and the world.
async fn change_charter(tag: &str, locked: bool) -> (u16, u16, World) {
    let w = World::new(tag).await;
    assert_eq!(w.act("chain", json!({})).await.0, 200);
    w.land();
    let mut next = w.charter.clone();
    next["purpose"] = json!("Keep other notes.");
    next["limits"]["dailyCap"] = json!("0.25");
    let body = json!({"charter": next});
    if locked {
        assert_eq!(w.post("/ai/v1/chain/wallet/lock", json!({})).await.0, 200);
    }
    let first = w.act("charter", body.clone()).await.0;
    if locked {
        assert_eq!(w.sent(), [CREATE], "a locked wallet sends nothing");
        let (s, v) = w.post("/ai/v1/chain/wallet/unlock", json!({"passphrase": "a long passphrase"})).await;
        assert_eq!(s, 200, "{v}");
    } else {
        w.land();
    }
    let again = w.act("charter", body).await.0;
    (first, again, w)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_charter_the_chain_never_got_is_sent_when_saved_again() {
    let (first, again, w) = change_charter("charter-locked", true).await;
    assert_eq!((first, again, w.sent()), (200, 200, vec![CREATE.to_string(), UPDATE.to_string()]));
    w.land();
    let v = w.view().await;
    assert_eq!((&v["onChain"]["charterMatches"], &v["charterVersion"]), (&json!(true), &json!(2)), "{v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_charter_the_chain_holds_is_not_sent_again() {
    let (first, again, w) = change_charter("charter-unlocked", false).await;
    assert_eq!((first, again, w.sent()), (200, 400, vec![CREATE.to_string(), UPDATE.to_string()]));
}
