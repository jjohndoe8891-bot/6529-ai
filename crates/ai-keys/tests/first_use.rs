//! Several first requests for a key at once agree on the key that is kept.

use std::sync::Barrier;

use ai_keys::serving::{key_path, ServingKey};

/// Every caller gets the key in the file, whichever caller made it.
#[test]
fn first_requests_at_once_all_get_the_key_that_is_kept() {
    let root = std::env::temp_dir().join(format!("ai-keys-first-use-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (mut errors, mut lost, mut first) = (0, 0, None);
    let rounds = 200;
    for round in 0..rounds {
        let dir = root.join(round.to_string());
        let start = Barrier::new(4);
        let got: Vec<Result<[u8; 32], String>> = std::thread::scope(|s| {
            let callers: Vec<_> = (0..4)
                .map(|_| {
                    s.spawn(|| {
                        start.wait();
                        ServingKey::load_or_create(&dir).map(|k| k.public()).map_err(|e| e.to_string())
                    })
                })
                .collect();
            callers.into_iter().map(|c| c.join().unwrap()).collect()
        });
        let kept = ServingKey::load(&key_path(&dir)).map(|k| k.map(|k| k.public()));
        for g in got {
            match (g, &kept) {
                (Ok(k), Ok(Some(f))) if k == *f => {}
                (Ok(_), k) => {
                    lost += 1;
                    first.get_or_insert(format!(
                        "round {round}: a caller got a key that isn't the kept one ({})",
                        k.is_ok()
                    ));
                }
                (Err(e), _) => {
                    errors += 1;
                    first.get_or_insert(format!("round {round}: {e}"));
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!((lost, errors), (0, 0), "(keys not kept, errors) in {rounds} rounds of 4 callers; first: {first:?}");
}

/// The control: one caller at a time always gets the kept key.
#[test]
fn first_requests_in_turn_get_the_key_that_is_kept() {
    let root = std::env::temp_dir().join(format!("ai-keys-in-turn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for round in 0..200 {
        let dir = root.join(round.to_string());
        let got: Vec<_> = (0..4).map(|_| ServingKey::load_or_create(&dir).unwrap().public()).collect();
        let kept = ServingKey::load(&key_path(&dir)).unwrap().unwrap().public();
        assert!(got.iter().all(|k| *k == kept), "round {round}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
