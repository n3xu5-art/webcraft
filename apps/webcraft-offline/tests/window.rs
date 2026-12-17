//! WC-37b: the sidecar's window, driven by keyboard and through its accessibility tree, with real parcels, real keys and the online side's
//! `take` (`docs/design.md` §28).

use std::path::{Path, PathBuf};

use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use webcraft_offline::{make_key, read_secret};
use webcraft_offline_app::{Network, Places, Sidecar, grouped, network, store};
use webcraft_parcel::{Taken, Wanted, make, take};

const PASS: &str = "correct horse battery 9";
const SPARE: &str = "another long passphrase 7";

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("window-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("makes it");
    dir
}

/// A list of interfaces as Linux gives it: each `(name, flags, operstate)`.
fn interfaces(dir: &Path, list: &[(&str, &str, &str)]) -> PathBuf {
    let root = dir.join("net");
    let _ = std::fs::remove_dir_all(&root);
    for (name, flags, state) in list {
        std::fs::create_dir_all(root.join(name)).expect("makes it");
        std::fs::write(root.join(name).join("flags"), format!("{flags}\n")).expect("writes");
        std::fs::write(root.join(name).join("operstate"), format!("{state}\n")).expect("writes");
    }
    root
}

const LOOPBACK: (&str, &str, &str) = ("lo", "0x9", "unknown");

fn places(dir: &Path, parcel: Option<PathBuf>) -> Places {
    Places { parcel, keys: dir.join("keys"), interfaces: Some(interfaces(dir, &[LOOPBACK])), media: Vec::new() }
}

fn window(sidecar: Sidecar) -> Harness<'static, Sidecar> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 1400.0))
        .with_accessibility_check(true)
        .build_ui_state(|ui, sidecar: &mut Sidecar| sidecar.ui(ui), sidecar);
    harness.run();
    harness
}

fn has(harness: &Harness<'_, Sidecar>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

fn says(harness: &Harness<'_, Sidecar>, text: &str) -> bool {
    harness.root().children_recursive().any(|n| {
        let node = n.accesskit_node();
        node.label().is_some_and(|l| l.contains(text)) || node.value().is_some_and(|v| v.contains(text))
    })
}

fn focused(harness: &Harness<'_, Sidecar>) -> Option<(Role, String)> {
    harness
        .root()
        .children_recursive()
        .find(|n| n.accesskit_node().is_focused())
        .map(|n| (n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default()))
}

/// Types into the field named `label`, a plain or a password one.
fn type_into(harness: &mut Harness<'_, Sidecar>, label: &str, text: &str) {
    let role = if harness.query_by_role_and_label(Role::PasswordInput, label).is_some() { Role::PasswordInput } else { Role::TextInput };
    let field = harness.get_by_role_and_label(role, label);
    field.focus();
    field.type_text(text);
    harness.run();
}

fn click(harness: &mut Harness<'_, Sidecar>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    harness.run();
}

/// In a test every folder is on one disk; on a real machine the parcel's stick and the spare's are others. Says so where the window asks.
fn same_disk_is_fine(harness: &mut Harness<'_, Sidecar>) {
    for label in ["This disk stays here: the parcel was copied onto it", "I know, and I'll keep the spare there"] {
        if harness
            .query_by_role_and_label(Role::CheckBox, label)
            .is_some_and(|c| c.accesskit_node().toggled() != Some(egui::accesskit::Toggled::True))
        {
            harness.get_by_role_and_label(Role::CheckBox, label).click();
            harness.run();
        }
    }
}

fn enabled(harness: &Harness<'_, Sidecar>, label: &str) -> bool {
    !harness.get_by_role_and_label(Role::Button, label).accesskit_node().is_disabled()
}

/// Walks `makeKeys` from the list of needs, by the window: the key in use into `dir/keys`, the spare into `spare`.
fn make_both(harness: &mut Harness<'_, Sidecar>, spare: &Path) {
    click(harness, "Start: make the keys for tips");
    assert!(has(harness, Role::Heading, "Make the keys for tips: step 1 of 5"));
    assert!(says(harness, "A lost passphrase loses everything sealed to its key"), "it says what a lost passphrase costs");
    assert!(says(harness, "aren't post-quantum"), "and that the keys aren't post-quantum");
    click(harness, "Continue");
    assert!(has(harness, Role::Heading, "Make the keys for tips: step 2 of 5"));
    assert_eq!(focused(harness).map(|f| f.0), Some(Role::TextInput), "the name field takes the keyboard");
    type_into(harness, "A passphrase (at least 12 characters)", PASS);
    type_into(harness, "The passphrase again", PASS);
    same_disk_is_fine(harness);
    click(harness, "Make the key");
    assert!(has(harness, Role::Heading, "Make the keys for tips: step 3 of 5"), "{:?}", harness.state().problem());
    type_into(harness, "A passphrase (at least 12 characters)", SPARE);
    type_into(harness, "The passphrase again", SPARE);
    type_into(harness, "The folder on the spare's stick", &spare.display().to_string());
    same_disk_is_fine(harness);
    click(harness, "Make the spare and save it");
    assert!(has(harness, Role::Heading, "Make the keys for tips: step 4 of 5"), "{:?}", harness.state().problem());
    type_into(harness, "The spare's passphrase", SPARE);
    click(harness, "Read the spare back");
    assert!(has(harness, Role::Heading, "Make the keys for tips: step 5 of 5"), "{:?}", harness.state().problem());
    click(harness, "Put the public keys in the parcel");
}

fn key_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// A first parcel made, opened in the window, and its keys made there; then taken back with every fingerprint accepted.
fn keys_through_the_window(dir: &Path, data: &Path) -> (PathBuf, PathBuf) {
    let parcel = dir.join("first.parcel");
    make(&parcel, "The Quiet Ledger", data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let mut harness = window(Sidecar::new(places(dir, Some(parcel.clone()))));
    let spare = dir.join("spare-stick");
    make_both(&mut harness, &spare);
    assert!(has(&harness, Role::Heading, "What The Quiet Ledger asks for"), "back at the list");
    assert!(harness.state().status().starts_with("out/tips.pub.asc holds the public parts of both keys"), "{}", harness.state().status());
    let (taken, _) = take(&parcel, data, &[], now()).expect("taken");
    let [Taken::ToConfirm { fingerprints, .. }] = taken.as_slice() else { panic!("{taken:?}") };
    for fingerprint in fingerprints {
        assert!(harness.state().status().contains(&grouped(fingerprint)), "the window shows {fingerprint} as parcel take does");
    }
    let (taken, _) = take(&parcel, data, fingerprints, now()).expect("taken");
    assert!(matches!(taken.as_slice(), [Taken::Installed { .. }]), "{taken:?}");
    (dir.join("keys"), spare)
}

// ---- The network -----------------------------------------------------------------------------------------------------------------

#[test]
fn the_network_is_read_from_what_the_system_lists() {
    let dir = folder("net");
    assert_eq!(network::look(Some(&interfaces(&dir, &[LOOPBACK]))), Network::Off);
    let up = interfaces(&dir, &[LOOPBACK, ("eth0", "0x1003", "up"), ("wlan0", "0x1003", "dormant"), ("tun0", "0x1091", "unknown")]);
    assert_eq!(network::look(Some(&up)), Network::On(vec!["eth0".into(), "tun0".into()]), "a tunnel says unknown, and is up");
    let off = interfaces(&dir, &[LOOPBACK, ("eth0", "0x1002", "down"), ("eth1", "0x1003", "down")]);
    assert_eq!(network::look(Some(&off)), Network::Off, "switched off, or with no cable");
    assert_eq!(network::look(Some(&dir.join("nowhere"))), Network::Unknown);
    assert_eq!(network::look(None), Network::Unknown);
}

#[test]
fn an_online_machine_is_said_plainly_and_a_secret_step_waits_for_the_person_to_say_so() {
    let dir = folder("online");
    let data = dir.join("data");
    let parcel = dir.join("p.parcel");
    make(&parcel, "Site", &data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let mut places = places(&dir, Some(parcel));
    places.interfaces = Some(interfaces(&dir, &[LOOPBACK, ("eth0", "0x1003", "up")]));
    let net = places.interfaces.clone().expect("a list");
    let mut harness = window(Sidecar::new(places));
    assert!(says(&harness, "This machine is online (eth0). Unplug it, or turn its network off, before you go on."));
    click(&mut harness, "Start: make the keys for tips");
    click(&mut harness, "Continue");
    type_into(&mut harness, "A passphrase (at least 12 characters)", PASS);
    type_into(&mut harness, "The passphrase again", PASS);
    same_disk_is_fine(&mut harness);
    assert!(!enabled(&harness, "Make the key"), "it waits for the person to say they'll go on");
    harness.get_by_role_and_label(Role::CheckBox, "I know it's online, and I'll go on").click();
    harness.run();
    assert!(enabled(&harness, "Make the key"), "never refused: the person may know better");
    // Another interface comes up: asked again.
    interfaces(&dir, &[LOOPBACK, ("eth0", "0x1003", "up"), ("wlan0", "0x1003", "up")]);
    click(&mut harness, "Look again");
    assert!(says(&harness, "This machine is online (eth0, wlan0)."));
    assert!(!enabled(&harness, "Make the key"), "what the person said was for eth0 alone");
    // Turned off: nothing to say yes to.
    std::fs::remove_dir_all(&net).expect("removes");
    interfaces(&dir, &[LOOPBACK]);
    click(&mut harness, "Look again");
    assert_eq!(harness.state().status(), "This machine is offline now.");
    assert!(enabled(&harness, "Make the key"));
}

// ---- Opening ---------------------------------------------------------------------------------------------------------------------

#[test]
fn a_parcel_is_opened_by_keyboard_and_a_bad_one_is_refused_in_words() {
    let dir = folder("open");
    let data = dir.join("data");
    let parcel = dir.join("p.parcel");
    make(&parcel, "The Quiet Ledger", &data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let mut harness = window(Sidecar::new(places(&dir, None)));
    assert!(has(&harness, Role::Heading, "Open a parcel"));
    assert!(says(&harness, "This machine is offline"), "the network is said at the start");
    assert_eq!(focused(&harness), Some((Role::TextInput, "The parcel's folder (its name ends in .parcel)".into())), "the field takes the keyboard");
    harness
        .get_by_role_and_label(Role::TextInput, "The parcel's folder (its name ends in .parcel)")
        .type_text(&dir.join("nothing").display().to_string());
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.state().problem().is_some_and(|p| p.starts_with("That can't be opened: the parcel")), "{:?}", harness.state().problem());
    let status = harness.root().children_recursive().find(|n| n.accesskit_node().role() == Role::Status).expect("a status line");
    assert!(status.accesskit_node().label().is_some_and(|l| l.starts_with("That can't be opened")), "the refusal is read out");
    let field = harness.get_by_role_and_label(Role::TextInput, "The parcel's folder (its name ends in .parcel)");
    field.focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, "The parcel's folder (its name ends in .parcel)").type_text(&parcel.display().to_string());
    harness.key_press(Key::Enter);
    harness.run();
    assert!(has(&harness, Role::Heading, "What The Quiet Ledger asks for"), "{:?}", harness.state().problem());
    assert!(says(&harness, "Make the keys for tips: a key in use and a spare, each with its own passphrase."));
    assert_eq!(focused(&harness), Some((Role::Button, "Start: make the keys for tips".into())), "the first need's button takes the keyboard");
}

#[test]
fn parcels_on_the_sticks_plugged_in_are_offered() {
    let dir = folder("media");
    let media = dir.join("media");
    let parcel = media.join("STICK").join("site.parcel");
    make(&parcel, "Site", &dir.join("data"), &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    std::fs::create_dir_all(media.join("STICK").join("not-a.parcel")).expect("makes it");
    assert_eq!(store::parcels_on(std::slice::from_ref(&media)), vec![parcel.clone()]);
    let mut places = places(&dir, None);
    places.media = vec![media];
    let mut harness = window(Sidecar::new(places));
    click(&mut harness, &format!("Use {}", parcel.display()));
    click(&mut harness, "Open");
    assert!(has(&harness, Role::Heading, "What Site asks for"));
}

// ---- makeKeys --------------------------------------------------------------------------------------------------------------------

#[test]
fn keys_made_in_the_window_go_back_public_and_stay_here_secret() {
    let dir = folder("make");
    let data = dir.join("data");
    let (keys, spare) = keys_through_the_window(&dir, &data);
    // The key in use is kept here and the spare on its stick, each protected, each by its own passphrase, readable by its owner only.
    let [kept] = key_files(&keys).try_into().expect("one key here");
    let [spared] = key_files(&spare).try_into().expect("one key on the spare's stick");
    let kept_text = std::fs::read_to_string(&kept).expect("reads");
    let spare_text = std::fs::read_to_string(&spared).expect("reads");
    assert!(read_secret(&kept_text, PASS).is_ok() && read_secret(&kept_text, SPARE).is_err());
    assert!(read_secret(&spare_text, SPARE).is_ok() && read_secret(&spare_text, PASS).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(std::fs::metadata(&kept).expect("there").permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(&keys).expect("there").permissions().mode() & 0o777, 0o700);
    }
    // Nothing secret is anywhere in the parcel.
    for file in key_files(&dir.join("first.parcel/out")) {
        assert!(!std::fs::read_to_string(&file).expect("reads").contains("PRIVATE KEY"), "{}", file.display());
    }
    // What the server now seals, the key in use opens.
    let installed = std::fs::read(data.join("seal/tips.pub.asc")).expect("in place");
    let sealed = webcraft_seal::Recipients::parse(&installed).expect("serve reads it").seal("message:\n    hi\n", now()).expect("sealed");
    let secret = read_secret(&kept_text, PASS).expect("unlocks");
    assert_eq!(webcraft_offline::open(&secret, PASS, sealed.as_bytes()).expect("opens"), "message:\n    hi\n");
}

#[test]
fn a_need_already_answered_is_not_done_twice() {
    let dir = folder("twice");
    let data = dir.join("data");
    keys_through_the_window(&dir, &data);
    let harness = window(Sidecar::new(places(&dir, Some(dir.join("first.parcel")))));
    assert!(says(&harness, "Done: its answer is already in out/."));
    assert!(!has(&harness, Role::Button, "Start: make the keys for tips"));
}

#[test]
fn passphrases_are_checked_and_a_secret_key_is_never_kept_in_the_parcel() {
    let dir = folder("refuse");
    let data = dir.join("data");
    let parcel = dir.join("p.parcel");
    make(&parcel, "Site", &data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let mut harness = window(Sidecar::new(places(&dir, Some(parcel.clone()))));
    click(&mut harness, "Start: make the keys for tips");
    // The keys' folder inside the parcel: refused before anything is made.
    let field = harness.get_by_role_and_label(Role::TextInput, "The folder for the key in use");
    field.focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    type_into(&mut harness, "The folder for the key in use", &parcel.join("out").display().to_string());
    click(&mut harness, "Continue");
    assert!(harness.state().problem().is_some_and(|p| p.starts_with("A secret key is never kept in the parcel")), "{:?}", harness.state().problem());
    let field = harness.get_by_role_and_label(Role::TextInput, "The folder for the key in use");
    field.focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    type_into(&mut harness, "The folder for the key in use", &dir.join("keys").display().to_string());
    click(&mut harness, "Continue");
    // Two passphrases that differ; one too short.
    type_into(&mut harness, "A passphrase (at least 12 characters)", PASS);
    type_into(&mut harness, "The passphrase again", "something else entirely");
    same_disk_is_fine(&mut harness);
    click(&mut harness, "Make the key");
    assert_eq!(harness.state().problem(), Some("The two passphrases aren't the same. Type it again, twice."));
    assert!(key_files(&dir.join("keys")).is_empty(), "nothing made");
    // The same passphrase for the spare as for the key in use.
    harness.get_by_role_and_label(Role::PasswordInput, "The passphrase again").focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    type_into(&mut harness, "The passphrase again", PASS);
    click(&mut harness, "Make the key");
    assert!(has(&harness, Role::Heading, "Make the keys for tips: step 3 of 5"), "{:?}", harness.state().problem());
    type_into(&mut harness, "A passphrase (at least 12 characters)", PASS);
    type_into(&mut harness, "The passphrase again", PASS);
    type_into(&mut harness, "The folder on the spare's stick", &parcel.display().to_string());
    same_disk_is_fine(&mut harness);
    click(&mut harness, "Make the spare and save it");
    assert_eq!(harness.state().problem(), Some("The spare needs a passphrase of its own, not the one of the key in use."));
    // Its own passphrase, but into the parcel: refused.
    for label in ["A passphrase (at least 12 characters)", "The passphrase again"] {
        harness.get_by_role_and_label(Role::PasswordInput, label).focus();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
        harness.run();
        type_into(&mut harness, label, SPARE);
    }
    click(&mut harness, "Make the spare and save it");
    assert!(harness.state().problem().is_some_and(|p| p.starts_with("A secret key is never kept in the parcel")), "{:?}", harness.state().problem());
    for file in key_files(&parcel).into_iter().chain(key_files(&parcel.join("out"))) {
        assert!(!file.to_string_lossy().ends_with(".secret.asc"), "{}", file.display());
    }
}

#[test]
fn a_key_exported_from_gnupg_can_be_used_instead_of_made() {
    let dir = folder("import");
    let data = dir.join("data");
    let parcel = dir.join("p.parcel");
    make(&parcel, "Site", &data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    // Stands for `gpg --export-secret-keys --armor`: a protected secret key in a file.
    let exported = make_key("Exported", PASS).expect("a key");
    let export = dir.join("exported.asc");
    std::fs::write(&export, &exported.secret).expect("writes");
    let mut harness = window(Sidecar::new(places(&dir, Some(parcel.clone()))));
    click(&mut harness, "Start: make the keys for tips");
    click(&mut harness, "Continue");
    harness.get_by_role_and_label(Role::RadioButton, "Use a key exported from GnuPG").click();
    harness.run();
    type_into(&mut harness, "The exported key's file", &export.display().to_string());
    type_into(&mut harness, "Its passphrase", "not the passphrase at all");
    same_disk_is_fine(&mut harness);
    click(&mut harness, "Use this key");
    assert_eq!(harness.state().problem(), Some("The passphrase doesn't unlock all of that key."));
    harness.get_by_role_and_label(Role::PasswordInput, "Its passphrase").focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    type_into(&mut harness, "Its passphrase", PASS);
    click(&mut harness, "Use this key");
    assert!(has(&harness, Role::Heading, "Make the keys for tips: step 3 of 5"), "{:?}", harness.state().problem());
    assert!(harness.state().status().contains(&grouped(&exported.fingerprint)), "{}", harness.state().status());
    assert!(store::find(&dir.join("keys"), &exported.fingerprint).is_some(), "a copy is kept with the others");
    assert_eq!(std::fs::read_to_string(&export).expect("reads"), exported.secret, "the export is left as it was");
}

// ---- checkKeys -------------------------------------------------------------------------------------------------------------------

#[test]
fn a_check_finds_the_key_in_use_asks_where_the_spare_is_and_the_online_side_believes_it() {
    let dir = folder("check");
    let data = dir.join("data");
    let (keys, spare) = keys_through_the_window(&dir, &data);
    let parcel = dir.join("check.parcel");
    make(&parcel, "The Quiet Ledger", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    let mut harness = window(Sidecar::new(places(&dir, Some(parcel.clone()))));
    click(&mut harness, "Start: check the keys of tips");
    assert!(has(&harness, Role::Heading, "Check the keys of tips"));
    assert!(says(&harness, "one line for each key: opened, with the test's value, or not opened"));
    click(&mut harness, "Continue");
    assert!(has(&harness, Role::Heading, "Check the keys of tips: key 1 of 2"));
    assert!(says(&harness, &format!("Found in {}.", keys.display())), "the key in use is found where it is kept");
    type_into(&mut harness, "Its passphrase", PASS);
    harness.key_press(Key::Enter);
    harness.run();
    assert!(has(&harness, Role::Heading, "Check the keys of tips: key 2 of 2"), "{:?}", harness.state().problem());
    assert!(says(&harness, "If it's the spare, plug in its stick and say where its file is."));
    // The key in use's file, given for the spare: refused.
    let main_file = key_files(&keys).pop().expect("a key");
    type_into(&mut harness, "The key's file", &main_file.display().to_string());
    type_into(&mut harness, "Its passphrase", PASS);
    click(&mut harness, "Unlock");
    assert_eq!(harness.state().problem(), Some("That file holds another key, not this one."));
    assert_eq!(
        harness.get_by_role_and_label(Role::PasswordInput, "Its passphrase").accesskit_node().value().as_deref(),
        Some(""),
        "typed for another key: wiped"
    );
    let field = harness.get_by_role_and_label(Role::TextInput, "The key's file");
    field.focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    type_into(&mut harness, "The key's file", &key_files(&spare).pop().expect("a spare").display().to_string());
    type_into(&mut harness, "Its passphrase", SPARE);
    click(&mut harness, "Unlock");
    assert!(has(&harness, Role::Heading, "Check the keys of tips: open the tests"), "{:?}", harness.state().problem());
    click(&mut harness, "Open the tests");
    assert!(harness.state().status().starts_with("2 of 2 keys opened their test."), "{}", harness.state().status());
    let (taken, _) = take(&parcel, &data, &[], now()).expect("taken");
    let [Taken::Checked { opened, not, .. }] = taken.as_slice() else { panic!("{taken:?}") };
    assert_eq!((opened.len(), not.len()), (2, 0), "{taken:?}");
    assert!(taken[0].settled());
}

#[test]
fn a_key_that_isnt_here_is_answered_not_opened() {
    let dir = folder("skip");
    let data = dir.join("data");
    keys_through_the_window(&dir, &data);
    let parcel = dir.join("check.parcel");
    make(&parcel, "The Quiet Ledger", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    let mut harness = window(Sidecar::new(places(&dir, Some(parcel.clone()))));
    click(&mut harness, "Start: check the keys of tips");
    click(&mut harness, "Continue");
    type_into(&mut harness, "Its passphrase", PASS);
    click(&mut harness, "Unlock");
    click(&mut harness, "This key isn't here");
    assert!(says(&harness, "not here: answered not opened"));
    click(&mut harness, "Open the tests");
    assert!(harness.state().status().starts_with("1 of 2 keys opened their test."), "{}", harness.state().status());
    let (taken, _) = take(&parcel, &data, &[], now()).expect("taken");
    let [Taken::Checked { opened, .. }] = taken.as_slice() else { panic!("{taken:?}") };
    assert_eq!(opened.len(), 1);
    assert!(!taken[0].settled(), "a key that didn't answer leaves the check open");
}

#[test]
fn tips_are_read_one_at_a_time_saved_only_outside_the_parcel_and_only_their_numbers_go_back() {
    let dir = folder("tips");
    let data = dir.join("data");
    keys_through_the_window(&dir, &data);
    let keys = webcraft_seal::Recipients::parse(&std::fs::read(data.join("seal/tips.pub.asc")).expect("in place")).expect("reads");
    let tips = vec![
        ("a1".to_owned(), keys.seal("message:\n    The ledger is kept in the cellar.\n", now()).expect("sealed")),
        ("b2".to_owned(), keys.seal("message:\n    Ask for Ruth.\n", now()).expect("sealed")),
    ];
    let parcel = dir.join("tips.parcel");
    make(&parcel, "The Quiet Ledger", &data, &[Wanted::OpenTips { list: "tips".into(), tips }], now()).expect("made");
    let mut harness = window(Sidecar::new(places(&dir, Some(parcel.clone()))));
    assert!(says(&harness, "Read the 2 sealed tips of tips, one at a time, with a key of tips."));
    click(&mut harness, "Start: read the tips of tips");
    assert!(has(&harness, Role::Heading, "Read the tips of tips"));
    assert!(says(&harness, "never in the parcel, which goes back to the online machine"));
    assert!(says(&harness, "A screen can be watched, or filmed."));
    click(&mut harness, "Continue");
    assert!(has(&harness, Role::Heading, "Read the tips of tips: unlock a key"));
    // The key in use is found where it is kept, and offered.
    let main_file = key_files(&dir.join("keys")).pop().expect("a key");
    assert!(has(&harness, Role::Button, &format!("Use {}", main_file.display())));
    type_into(&mut harness, "Its passphrase", "not the passphrase at all");
    click(&mut harness, "Unlock and open the tips");
    assert!(harness.state().problem().is_some_and(|p| p.contains("doesn't unlock")), "{:?}", harness.state().problem());
    assert_eq!(
        harness.get_by_role_and_label(Role::PasswordInput, "Its passphrase").accesskit_node().value().as_deref(),
        Some(""),
        "a wrong passphrase is wiped"
    );
    type_into(&mut harness, "Its passphrase", PASS);
    harness.key_press(Key::Enter);
    harness.run();
    assert!(has(&harness, Role::Heading, "Tip 1 of 2"), "{:?}", harness.state().problem());
    assert!(harness.state().status().starts_with("Opened 2 of 2 tips."), "{}", harness.state().status());
    assert!(says(&harness, "The ledger is kept in the cellar."), "the tip is shown, to be read");
    harness.get_by_role_and_label(Role::CheckBox, "I've read this one").click();
    harness.run();
    // Never saved into the parcel; saved outside it.
    type_into(&mut harness, "The folder to save it in", &parcel.join("out").display().to_string());
    same_disk_is_fine(&mut harness);
    click(&mut harness, "Save this tip as a file");
    assert!(harness.state().problem().is_some_and(|p| p.contains("never saved in the parcel")), "{:?}", harness.state().problem());
    let kept = dir.join("kept");
    std::fs::create_dir(&kept).expect("makes it");
    let field = harness.get_by_role_and_label(Role::TextInput, "The folder to save it in");
    field.focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    type_into(&mut harness, "The folder to save it in", &kept.display().to_string());
    assert!(!enabled(&harness, "Save this tip as a file"), "a tick given for one folder isn't one for another");
    same_disk_is_fine(&mut harness);
    click(&mut harness, "Save this tip as a file");
    assert!(harness.state().status().starts_with("Saved as "), "{:?}", harness.state().problem());
    assert_eq!(std::fs::read_to_string(kept.join("tips-a1.txt")).expect("saved"), "message:\n    The ledger is kept in the cellar.\n");
    click(&mut harness, "Next tip");
    assert!(has(&harness, Role::Heading, "Tip 2 of 2"));
    assert!(says(&harness, "Ask for Ruth."));
    click(&mut harness, "I've finished reading");
    assert!(has(&harness, Role::Heading, "Read the tips of tips: what goes back"));
    assert!(says(&harness, "You marked 1 of 2 tips read."));
    harness.get_by_role_and_label(Role::CheckBox, "Send back the numbers of the tips I marked read").click();
    harness.run();
    click(&mut harness, "Finish, and forget the tips");
    assert!(has(&harness, Role::Heading, "What The Quiet Ledger asks for"), "back at the list");
    assert!(!says(&harness, "cellar"), "what the tips said is gone from the window");
    assert_eq!(std::fs::read_to_string(parcel.join("out/tips.read.txt")).expect("written"), "a1\n");
    for entry in std::fs::read_dir(&parcel).expect("reads").flatten().chain(std::fs::read_dir(parcel.join("out")).expect("reads").flatten()) {
        if entry.path().is_file() {
            assert!(!std::fs::read_to_string(entry.path()).unwrap_or_default().contains("cellar"), "{:?}", entry.path());
        }
    }
    click(&mut harness, "I'm done here");
    assert!(says(&harness, "out/tips.read.txt: the ids of the tips you chose to say you read, or none. Nothing any tip said."));
    let (taken, _) = take(&parcel, &data, &[], now()).expect("taken");
    assert_eq!(taken, [Taken::Opened { list: "tips".into(), read: vec!["a1".into()] }]);
}

#[test]
fn the_last_screen_says_what_is_in_out_in_words() {
    let dir = folder("leave");
    let data = dir.join("data");
    keys_through_the_window(&dir, &data);
    let mut harness = window(Sidecar::new(places(&dir, Some(dir.join("first.parcel")))));
    click(&mut harness, "I'm done here");
    assert!(has(&harness, Role::Heading, "Before you take the stick away"));
    assert!(says(&harness, "out/tips.pub.asc: the public parts of the keys, for the server. Nothing secret."));
    assert!(says(&harness, "Nothing is sent from this machine"));
    assert_eq!(focused(&harness), Some((Role::Button, "Back to the list".into())));
}

#[test]
fn fingerprints_are_grouped_by_four_as_parcel_take_shows_them() {
    assert_eq!(grouped("0123456789ABCDEF0123"), "0123 4567 89AB CDEF 0123");
    assert_eq!(grouped(""), "");
}
