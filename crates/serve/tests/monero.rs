//! How money gets stuck in a Monero wallet that three people share, and what gets out of it (`docs/design.md` §41.3): a node of
//! Monero's own on a private chain nobody else is on, and a wallet program of its own for each person. No real money, and nothing
//! leaves this computer. `cargo test -p webcraft-serve --test monero -- --ignored`, with `monerod`, `monero-wallet-rpc` and
//! `monero-wallet-cli` on the path (Ubuntu's package `monero` has them).
#![cfg(unix)]

mod common;

use common::monero::{Chain, Wallet, XMR, exchange, others, rounds, settle, shared};
use serde_json::json;

/// Row 1. After the first round every wallet shows an address, the same one, that looks like any other and isn't the order's. Money
/// sent there is gone. Worse, a wallet that saw it arrive can't pay out the order's own money afterwards: a little is enough, so
/// one of the three could do it on purpose. A copy opened once the wallet is finished never saw it, and pays.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn the_address_before_the_wallet_is_finished_is_a_trap() {
    let chain = Chain::new("early");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let three = [&b, &s, &k];
    let mut early = String::new();
    rounds(&three, |round| {
        if round == 0 {
            early = b.address();
            assert!(early.len() == 95 && three.iter().all(|w| w.address() == early), "all three agree on it");
            chain.pay(&early, XMR / 1000, 0);
            assert!(three.iter().all(|w| w.holds() == XMR / 1000), "and say that the money came");
        }
        assert_eq!(three.map(Wallet::ready), [round == 2; 3], "only this tells it from the real one");
    });
    let address = b.address();
    assert_ne!(address, early);
    chain.pay(&address, 2 * XMR, 0);
    assert!(settle(&chain, &b, &s).unwrap_err().contains("rejected"));
    let (b, s) = (chain.copy_of(&b), chain.copy_of(&s));
    assert_eq!(b.holds(), 2 * XMR, "the early money is no one's");
    assert_eq!(settle(&chain, &b, &s), Ok(2 * XMR));
}

/// Row 1. With one message missing no wallet goes on, and nothing calls itself finished.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn a_missing_message_stops_the_wallet_from_being_finished() {
    let chain = Chain::new("missing");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let mut said = [&b, &s, &k].map(|w| w.text("prepare_multisig", json!({"enable_multisig_experimental": true}), "multisig_info")).to_vec();
    for method in ["make_multisig", "exchange_multisig_keys"] {
        said = [&b, &s, &k]
            .iter()
            .enumerate()
            .map(|(i, w)| w.text(method, json!({"multisig_info": others(&said, i), "threshold": 2, "password": "p"}), "multisig_info"))
            .collect();
        let short = json!({"multisig_info": [said[1]], "password": "p"});
        assert!(b.ask("exchange_multisig_keys", short).unwrap_err().contains("more participants"));
        assert!(!b.ready());
    }
}

/// Row 2. The file and the long code bring the key back and sign. The 25 words that the wallet showed when it was new don't.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn a_copy_brings_the_key_back_and_signs_with_it() {
    let chain = Chain::new("copy");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let new = b.secret();
    let address = shared(&[&b, &s, &k]);
    let code = b.secret();
    assert_eq!(new.split_whitespace().count(), 25);
    assert!(code != new && code.chars().all(|c| c.is_ascii_hexdigit()), "the finished wallet has another secret, and it isn't words");

    chain.pay(&address, XMR, 0);
    let copy = chain.copy_of(&b);
    drop(b);
    assert_eq!(copy.address(), address);
    assert_eq!(settle(&chain, &copy, &s), Ok(XMR));

    chain.pay(&address, XMR, 0);
    let again = chain.restored(&code);
    assert_eq!(again.address(), address);
    assert_eq!(settle(&chain, &again, &s), Ok(XMR));

    let words = chain.wallet();
    words.ask("close_wallet", json!({})).unwrap();
    words.ask("restore_deterministic_wallet", json!({"filename": "old", "password": "p", "seed": new, "restore_height": 0})).unwrap();
    assert_ne!(words.address(), address);
}

/// Row 3. Whoever is gone, the other two finish, and nobody has to have heard from the third.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn any_two_finish_without_the_third() {
    let chain = Chain::new("two");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let address = shared(&[&b, &s, &k]);
    for (one, other, gone) in [(&b, &s, &k), (&s, &k, &b), (&b, &k, &s)] {
        // Each pair on copies of their own, as the wallets were before any payment.
        let (one, other, gone) = (chain.copy_of(one), chain.copy_of(other), chain.copy_of(gone));
        chain.pay(&address, XMR, 0);
        assert_eq!(settle(&chain, &one, &other), Ok(XMR));
        assert!(gone.holds() >= XMR, "the third wallet goes on showing money that has left");
    }
}

/// Row 4. A signature made before the last exchange is refused. A new exchange gets out of it.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn a_stale_signature_is_refused_and_another_exchange_gets_out() {
    let chain = Chain::new("stale");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    chain.pay(&shared(&[&b, &s, &k]), XMR, 0);
    exchange(&b, &s).unwrap();
    let payment = b.propose(&chain.bank().address()).unwrap();
    exchange(&b, &s).unwrap();
    assert!(s.sign(&payment).unwrap_err().contains("stale data"));
    assert_eq!(settle(&chain, &b, &s), Ok(XMR));
}

/// Row 5. Money can arrive with a lock on it: it is there, and nobody can spend it.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn locked_money_shows_and_cannot_be_spent() {
    let chain = Chain::new("lock");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    chain.pay(&shared(&[&b, &s, &k]), XMR, 1_000_000);
    assert_eq!(s.holds(), XMR);
    let shown = s.ask("get_transfers", json!({"in": true})).unwrap()["in"][0].clone();
    assert!(shown["unlock_time"] == 1_000_000 && shown["locked"] == true, "the wallet says so when it is asked: {shown}");
    assert!(settle(&chain, &b, &s).unwrap_err().contains("No unlocked balance"));
}

/// Row 6. With one payment in, a second signature pays nobody twice: both spend the same money, and the chain takes one of them.
/// With two in, it can.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn one_payment_in_cannot_be_paid_out_twice() {
    let chain = Chain::new("twice");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let address = shared(&[&b, &s, &k]);
    let to = chain.bank().address();
    let signed_twice = || {
        [(), ()].map(|()| {
            exchange(&b, &s).unwrap();
            let part = json!({"destinations": [{"amount": XMR / 2, "address": to}]});
            let payment = b.text("transfer", part, "multisig_txset");
            s.sign(&payment).unwrap()
        })
    };
    chain.pay(&address, XMR, 0);
    let [first, second] = signed_twice();
    s.send(&first).unwrap();
    assert!(s.send(&second).is_err());
    chain.mine(10);
    assert_eq!(settle(&chain, &b, &s).map(|n| n < XMR), Ok(true), "what was left");
}

/// Row 8. One key alone pays nobody, and two copies of it are still one key: a mediator and their deputy.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn one_key_alone_pays_nobody_and_a_copy_of_it_is_the_same_key() {
    let chain = Chain::new("alone");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    chain.pay(&shared(&[&b, &s, &k]), XMR, 0);
    let deputy = chain.copy_of(&k);
    assert!(settle(&chain, &k, &deputy).is_err());
    exchange(&k, &s).unwrap();
    let payment = k.propose(&chain.bank().address()).unwrap();
    assert!(k.send(&payment).unwrap_err().contains("Not enough signers"));
    assert!(k.sign(&payment).unwrap_err().contains("already signed"));
    assert_eq!(settle(&chain, &deputy, &b), Ok(XMR), "the deputy with either of the other two");
}

/// §41.1. A site that puts its own messages in place of the others' gives the buyer another address, and the mediator's signature on the
/// true one, made with a key the buyer already knows, is what shows it.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn a_site_that_swaps_the_messages_is_shown_by_the_mediators_signature() {
    let chain = Chain::new("swap");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let (site1, site2, site3) = (chain.wallet(), chain.wallet(), chain.wallet());
    let shown = shared(&[&b, &site1, &site2]);
    let real = shared(&[&site3, &s, &k]);
    assert_ne!(shown, real);
    let known = chain.wallet();
    let signature = known.text("sign", json!({"data": format!("order 7 {real}")}), "signature");
    let good = |address: &str| {
        let asked = json!({"data": format!("order 7 {address}"), "address": known.address(), "signature": signature});
        b.ask("verify", asked).unwrap()["good"] == true
    };
    assert!(good(&real) && !good(&shown));
}
