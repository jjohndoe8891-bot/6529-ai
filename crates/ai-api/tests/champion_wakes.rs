//! Whole wakes of a champion against stand-ins on loopback: a provider on
//! the network whose engine is a stand-in, and a stand-in sandbox that
//! prints what the source reader would. Some wakes also run against
//! stand-ins for Kubo and the chain's node.

use std::collections::{BTreeSet, HashMap};
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ai_api::chain::{ChainClock, ChainDesk, ChainSettings};
use ai_api::champions::charter::{Charter, Limits, Source, StoreDecl};
use ai_api::champions::{wake, Champion, NewChampion};
use ai_api::network::LocalEngines;
use ai_api::offers::{EgressOffer, HostBackend, HostOffer, IpfsOffer};
use ai_api::{ApiState, Mode, Offers};
use ai_egress::{Egress, EgressConfig};
use ai_engines::{Engines, Secret, SupervisorOptions};
use ai_host::{BoxFuture, ExecOutput, ExecRequest, HostError, SessionId};
use ai_keys::serving::ServingKey;
use ai_keys::Address;
use ai_net::doc::{model_id, ModelManifest};
use ai_net::{Keypair, Net, NetConfig, NetworkId, OfferedModel, Policy, ProviderSetup, Timing};
use ai_store::Store;
use ai_types::{Engine, Modality};
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use tokio::net::TcpListener;

/// An engine that proposes one document citing every input it is shown.
async fn engine(seen: Arc<Mutex<Vec<String>>>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let seen = seen.clone();
            tokio::spawn(async move {
                let svc = service_fn(move |req: Request<Incoming>| {
                    let seen = seen.clone();
                    async move {
                        let b = req.into_body().collect().await.unwrap().to_bytes();
                        let v: Value = serde_json::from_slice(&b).unwrap_or_default();
                        let user = v["messages"][1]["content"].as_str().unwrap_or_default().to_string();
                        let ids: Vec<u32> = user
                            .lines()
                            .filter_map(|l| l.strip_prefix("Input ")?.split(' ').next()?.parse().ok())
                            .collect();
                        let n = seen.lock().unwrap().len();
                        seen.lock().unwrap().push(user);
                        let answer = json!({"accept": [{"store": 0, "title": format!("Fact {n}"), "text": "Body.", "sources": ids}],
                            "summary": "ok"}).to_string();
                        let text = format!(
                            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                            json!({"choices": [{"delta": {"content": answer}, "finish_reason": "stop"}]}),
                            json!({"choices": [], "usage": {"prompt_tokens": 7, "completion_tokens": 3}})
                        );
                        Ok::<_, Infallible>(
                            Response::builder()
                                .header("content-type", "text/event-stream")
                                .body(Full::new(Bytes::from(text)))
                                .unwrap(),
                        )
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(s), svc).await;
            });
        }
    });
    base
}

fn config(providers: Vec<ai_net::Multiaddr>) -> NetConfig {
    NetConfig {
        network: NetworkId::new("6529-ai-api-test").unwrap(),
        listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()],
        announce: vec![],
        providers: providers.into_iter().map(ai_net::ProviderEntry::at).collect(),
        peer_key: Keypair::generate_ed25519(),
        policy: Policy::default(),
        prove_account: true,
        timing: Timing { refresh: Duration::from_secs(2), ..Timing::default() },
        software: "6529-ai/test".into(),
        data_dir: None,
        dialing: ai_net::Dialing::DIRECT,
        onion_service: false,
        dial_private_addrs: true,
        post_quantum: true,
    }
}

#[derive(Default)]
struct Sandbox {
    stdout: Mutex<Vec<u8>>,
}

impl ai_host::Backend for Sandbox {
    fn name(&self) -> &'static str {
        "gvisor"
    }
    fn create<'a>(
        &'a self,
        _: &'a ai_host::SessionSpec,
        _: &'a ai_host::SessionNet,
        _: Option<&'a Path>,
    ) -> BoxFuture<'a, Result<(), HostError>> {
        Box::pin(async { Ok(()) })
    }
    fn start<'a>(&'a self, _: &'a SessionId) -> BoxFuture<'a, Result<(), HostError>> {
        Box::pin(async { Ok(()) })
    }
    fn exec<'a>(&'a self, _: &'a SessionId, _: &'a ExecRequest) -> BoxFuture<'a, Result<ExecOutput, HostError>> {
        Box::pin(async {
            Ok(ExecOutput { code: Some(0), stdout: self.stdout.lock().unwrap().clone(), stderr: vec![] })
        })
    }
    fn checkpoint<'a>(
        &'a self,
        _: &'a SessionId,
        _: &'a Path,
    ) -> BoxFuture<'a, Result<ai_host::Checkpoint, HostError>> {
        Box::pin(async { Err(HostError::NotSupported("checkpoint".into())) })
    }
    fn status<'a>(&'a self, _: &'a SessionId) -> BoxFuture<'a, Result<ai_host::GuestStatus, HostError>> {
        Box::pin(async { Ok(ai_host::GuestStatus::Running) })
    }
    fn stop<'a>(&'a self, _: &'a SessionId) -> BoxFuture<'a, Result<(), HostError>> {
        Box::pin(async { Ok(()) })
    }
    fn destroy<'a>(&'a self, _: &'a SessionId) -> BoxFuture<'a, Result<(), HostError>> {
        Box::pin(async { Ok(()) })
    }
}

async fn world(tag: &str) -> (Arc<ApiState>, Arc<Champion>, Arc<Sandbox>, PathBuf, Net, Arc<Net>) {
    let dir = std::env::temp_dir().join(format!("ai-api-wake-e2e-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("images/rootfs")).unwrap();
    let engines = Engines::new(SupervisorOptions::default()).unwrap();
    engines
        .add("qwen", Modality::Chat, Engine::LlamaCpp, vec![])
        .unwrap()
        .attach(engine(Arc::default()).await, Some(Secret::new("k")));
    let provider = Net::start(config(vec![])).await.unwrap();
    let key = Arc::new(ServingKey::from_secret([3; 32]));
    let net = NetworkId::new("6529-ai-api-test").unwrap();
    let grant = ai_net::grant::sign_for_tests(&[0x42; 32], &net, 1, &[key.public()]).unwrap();
    let id = model_id(&ModelManifest { id: "qwen".into(), engine: "llama-cpp".into(), files: vec![], upstream: None });
    provider.set_provider(Some(ProviderSetup {
        key,
        grant,
        models: vec![OfferedModel {
            name: "qwen".into(),
            model_id: id,
            class: "float".into(),
            modality: "chat".into(),
            max_context: 0,
        }],
        upstreams: vec![],
        engine: Arc::new(LocalEngines::new(engines).unwrap()),
    }));
    let addr = format!("{}/p2p/{}", provider.listening()[0], provider.peer_id()).parse().unwrap();
    let requester = Arc::new(Net::start(config(vec![addr])).await.unwrap());
    let state = ApiState::with_offers(
        Engines::new(SupervisorOptions::default()).unwrap(),
        Arc::new(Store::open_in_memory().unwrap()),
        "owner-token-for-tests".into(),
        Mode::Local,
        Offers::new(),
        Some(dir.clone()),
    )
    .unwrap();
    state.set_network(Some(requester.clone()));
    let deadline = Instant::now() + Duration::from_secs(30);
    while requester.models().is_empty() {
        assert!(Instant::now() < deadline, "the model never showed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let egress = Egress::new(EgressConfig::new(dir.join("egress"))).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let listen = listener.local_addr().unwrap();
    let std::net::SocketAddr::V4(proxy) = listen else { panic!("IPv4") };
    let e = egress.clone();
    tokio::spawn(async move { e.serve(listener).await });
    state.offers.set_egress(Some(Arc::new(EgressOffer { egress, listen, sessions_listen: None })));
    let sandbox = Arc::new(Sandbox::default());
    let max = ai_host::Limits { cpu_millis: 2000, memory_bytes: 1 << 30, disk_bytes: 1 << 30, pids: 512 };
    let backend =
        HostBackend { backend: sandbox.clone(), max, images: dir.join("images"), max_sessions: 4, helper: None };
    let host = HostOffer::new(
        [(ai_types::Offer::Vm, backend)].into(),
        dir.join("host/checkpoints"),
        ai_host::SessionRange::DEFAULT,
        proxy,
    );
    state.offers.set_host(Some(Arc::new(host)));
    state.offers.set_state(ai_types::Offer::Vm, ai_types::OfferState::Running { detail: None });
    let c = state
        .champions
        .create(NewChampion {
            name: "Scribe".into(),
            passphrase: "a long passphrase".into(),
            charter: Charter {
                purpose: "Keep notes.".into(),
                sources: vec![Source { url: "https://example.org/".into(), trusted: true }],
                stores: vec![StoreDecl { name: "notes".into(), encrypted: false }],
                limits: Limits::default(),
            },
            every_minutes: 60,
            model: "qwen".into(),
            founder: None,
        })
        .await
        .unwrap();
    (state, c, sandbox, dir, provider, requester)
}

fn says(sandbox: &Sandbox, text: &str) {
    *sandbox.stdout.lock().unwrap() = json!([{"ok": true, "text": text}]).to_string().into_bytes();
}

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
            let now = unix_ms() + s.ahead_ms;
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

// A stand-in for Kubo's RPC API: each added file is one raw block.

#[derive(Default)]
struct Kubo {
    blocks: HashMap<String, Vec<u8>>,
    pins: BTreeSet<String>,
}

fn kubo_answer(k: &mut Kubo, uri: &hyper::Uri, body: &[u8]) -> (u16, Vec<u8>) {
    use ai_storage::proof::{cid_for, DAG_PB, RAW};
    let arg = uri.query().unwrap_or("").split('&').find_map(|q| q.strip_prefix("arg=")).unwrap_or("").to_string();
    let command = uri.path().trim_start_matches("/api/v0/");
    let ok = |v: Value| (200, v.to_string().into_bytes());
    let fail = |m: &str| (500, json!({"Message": m, "Code": 0}).to_string().into_bytes());
    match command {
        "add" | "block/put" => {
            let start = body.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            let end = body.windows(4).rposition(|w| w == b"\r\n--").unwrap();
            let data = body[start..end].to_vec();
            let cid = cid_for(if command == "add" { RAW } else { DAG_PB }, &data).to_string();
            let size = data.len();
            k.blocks.insert(cid.clone(), data);
            ok(
                json!({"Name": "f", "Hash": cid, "Key": cid, "Size": if command == "add" { json!(size.to_string()) } else { json!(size) }}),
            )
        }
        "block/get" => match k.blocks.get(&arg) {
            Some(b) => (200, b.clone()),
            None => fail("block was not found locally"),
        },
        "pin/add" => {
            k.pins.insert(arg.clone());
            ok(json!({"Pins": [arg]}))
        }
        "pin/rm" => {
            k.pins.remove(&arg);
            ok(json!({"Pins": [arg]}))
        }
        "pin/ls" if k.pins.contains(&arg) => ok(json!({"Keys": {arg: {"Type": "recursive"}}})),
        "pin/ls" => fail(&format!("path '{arg}' is not pinned")),
        "dag/stat" => ok(json!({"TotalSize": k.blocks.get(&arg).map_or(0, Vec::len), "UniqueBlocks": 1})),
        _ => fail("unknown command"),
    }
}

async fn kubo() -> (Arc<Mutex<Kubo>>, Arc<IpfsOffer>) {
    let k = Arc::new(Mutex::new(Kubo::default()));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = ai_storage::KuboClient::new(l.local_addr().unwrap());
    let shared = k.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let k = shared.clone();
            tokio::spawn(async move {
                let svc = service_fn(move |req: Request<Incoming>| {
                    let k = k.clone();
                    async move {
                        let uri = req.uri().clone();
                        let b = req.into_body().collect().await.unwrap().to_bytes();
                        let (code, out) = kubo_answer(&mut k.lock().unwrap(), &uri, &b);
                        let body = Full::new(Bytes::from(out));
                        Ok::<_, Infallible>(Response::builder().status(code).body(body).unwrap())
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(c), svc).await;
            });
        }
    });
    let pinner = ai_storage::Pinner::open(client.clone(), 1 << 30, None).unwrap();
    let serving = ai_storage::Serving { gateway: "127.0.0.1:9".parse().unwrap(), local_content_only: true };
    (k, Arc::new(IpfsOffer { client, pinner, serving, announce: false, peer: None, filestore: false }))
}

/// Two wakes of a champion that is on the chain, with new text at its
/// source in the first and `second` there in the second. IPFS is off in the
/// first, with `ipfs_off`, or the node turns down `turn_down` submits: what
/// the second logged past its reads.
async fn second_wake(tag: &str, second: &str, ipfs_off: bool, turn_down: usize) -> Vec<String> {
    let (state, c, sandbox, dir, provider, requester) = world(tag).await;
    let (chain, _desk) = node(&state, &dir).await;
    c.change(|f| {
        f.identity = Some(ai_keys::hex32(&[5; 32]));
        f.founder_identity = Some(ai_keys::hex32(&FOUNDER));
        f.chain_create_tx = Some(ai_keys::hex32(&[6; 32]));
    })
    .unwrap();
    let (_kubo, offer) = kubo().await;
    if !ipfs_off {
        state.offers.set_ipfs(Some(offer.clone()));
    }
    chain.lock().unwrap().turn_down = turn_down;
    says(&sandbox, "The first text.");
    wake::wake(&state, &c, "a test").await;
    let first: Vec<_> = c.log_tail(50).into_iter().filter(|e| e.wake == 1).collect();
    assert!(first.iter().any(|e| e.kind == "think"), "{first:?}");
    let recorded = first.iter().any(|e| e.text.starts_with("Recorded"));
    assert_eq!(recorded, !ipfs_off && turn_down == 0, "{first:?}");
    state.offers.set_ipfs(Some(offer));
    says(&sandbox, second);
    wake::wake(&state, &c, "a test").await;
    requester.stop().await;
    provider.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
    let log = c.log_tail(50).into_iter().filter(|e| e.wake == 2 && e.kind != "wake" && e.kind != "read");
    // Without the sizes and versions at the end.
    log.map(|e| e.text.split(" as ").next().unwrap().split(" on IPFS").next().unwrap().to_string()).collect()
}

const PUBLISHED: &str = "Published store 0, notes, version 1";
const RECORDED: &str = "Recorded store 0's root on the chain";
const NO_NEWS: &str = "Slept: nothing new at its sources, so it didn't think.";

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stores_that_waited_for_ipfs_are_published_with_nothing_new_to_read() {
    let log = second_wake("ipfs-same", "The first text.", true, 0).await;
    assert_eq!(log, [PUBLISHED, RECORDED, NO_NEWS]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stores_that_waited_for_ipfs_are_published_with_something_new_to_read() {
    let log = second_wake("ipfs-new", "The second text.", true, 0).await;
    assert!(log.iter().any(|l| l == PUBLISHED) && log.iter().any(|l| l == RECORDED), "{log:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_root_the_node_turned_down_is_recorded_with_nothing_new_to_read() {
    let log = second_wake("root-same", "The first text.", false, 1).await;
    assert_eq!(log, [RECORDED, NO_NEWS]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_root_the_node_turned_down_is_recorded_with_something_new_to_read() {
    let log = second_wake("root-new", "The second text.", false, 1).await;
    assert!(log.iter().any(|l| l == RECORDED), "{log:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wake_with_nothing_new_and_nothing_waiting_only_sleeps() {
    let log = second_wake("idle", "The first text.", false, 0).await;
    assert_eq!(log, [NO_NEWS]);
}
