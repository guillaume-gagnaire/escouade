//! A start on files another program holds (ESC-915): read once let go, else told and left whole.

use crate::core::Core;
use crate::i18n::Lang;
use crate::paths::{test_dir, DataDir, READ_PATIENCE};
use crate::startfiles;
use escouade_model::backups;
use tauri::test::mock_app;

const SETTINGS: &str = r#"{"language":"en","accounts":[{"id":"a1","name":"Perso"}]}"#;
#[cfg(windows)]
const STATE: &str = r##"{"projects":[{"id":"p1","name":"Atelier","path":"/tmp/atelier","color":"#fff"}],"tickets":[{"id":"t1","projectId":"p1","key":"ATL-1","title":"Un"}]}"##;

fn load(data: &DataDir) -> std::sync::Arc<Core> {
    let app = mock_app();
    let (core, _rx) = Core::load(app.handle().clone(), data.clone());
    std::mem::forget(app);
    core
}

fn data(name: &str) -> DataDir {
    let data = DataDir::new(test_dir(name).join("data"));
    data.ensure().unwrap();
    data
}

#[cfg(windows)]
fn written(data: &DataDir) {
    std::fs::write(data.settings_file(), SETTINGS).unwrap();
    std::fs::write(data.state_file(), STATE).unwrap();
    std::fs::write(data.sync_queue_file(), "[]").unwrap();
}

/// The files opened shared with no one, as an antivirus, a backup or a synchronisation may hold them.
#[cfg(windows)]
fn held(data: &DataDir) -> Vec<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    [data.settings_file(), data.state_file()]
        .iter()
        .map(|f| {
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(f)
                .unwrap()
        })
        .collect()
}

/// What `Core::load` gives on files held an instant: the two tests seen red once (« Aucun compte Claude Code ») had
/// settings written with an account, and a core without it.
#[cfg(windows)]
#[test]
fn files_held_an_instant_are_read_once_let_go() {
    let data = data("esc915-instant");
    written(&data);
    let hold = held(&data);
    let let_go = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        drop(hold);
    });
    let core = load(&data);
    let_go.join().unwrap();
    assert!(core.settings.read().accounts.iter().any(|a| a.id == "a1"));
    assert_eq!(core.projects.read().len(), 1);
    assert_eq!(core.tickets.read().len(), 1);
    assert!(backups::notices(data.root()).is_empty());
    // Nothing is refused afterwards.
    core.save_state().unwrap();
    core.stop_for_good();
}

#[cfg(windows)]
#[test]
fn the_start_waits_for_the_files_then_refuses_and_says_what_to_do() {
    let data = data("esc915-refused");
    written(&data);
    let hold = held(&data);
    let refused = startfiles::check(&data).unwrap_err();
    let fr = refused.text(Lang::Fr);
    let en = refused.text(Lang::En);
    for text in [&fr, &en] {
        assert!(text.contains("settings.json"), "{text}");
        assert!(text.contains("state.json"), "{text}");
        assert!(!text.contains("sync-queue.json"), "{text}");
        assert!(text.contains("os error 32"), "{text}");
        assert!(text.contains(&data.root().display().to_string()), "{text}");
    }
    assert!(fr.contains("Ferme-le, puis relance Escouade"), "{fr}");
    assert!(en.contains("Close it, then start Escouade again"), "{en}");
    // A process without a window (`escouade-server`) does not start either.
    let e = crate::headless::Headless::start(data.clone())
        .err()
        .expect("refused");
    assert!(e.is::<startfiles::Unreadable>(), "{e:#}");
    drop(hold);
    assert_eq!(
        std::fs::read(data.settings_file()).unwrap(),
        SETTINGS.as_bytes()
    );
    assert_eq!(std::fs::read(data.state_file()).unwrap(), STATE.as_bytes());
    // Let go, « Réessayer » finds them.
    startfiles::check(&data).unwrap();
}

/// Even a core loaded without that check never writes its defaults over files it could not read.
#[cfg(windows)]
#[test]
fn files_never_read_are_never_written_over() {
    let data = data("esc915-intact");
    written(&data);
    let hold = held(&data);
    let core = load(&data);
    assert!(core.projects.read().is_empty());
    drop(hold);
    assert!(core.save_state().is_err());
    core.save_now();
    core.write_settings_file();
    let settings = core.settings.read().clone();
    assert!(core.save_settings(settings).is_err());
    core.stop_for_good();
    assert_eq!(
        std::fs::read(data.settings_file()).unwrap(),
        SETTINGS.as_bytes()
    );
    assert_eq!(std::fs::read(data.state_file()).unwrap(), STATE.as_bytes());
}

#[test]
fn a_first_start_waits_for_nothing_and_tells_nothing() {
    let data = data("esc915-first");
    let start = std::time::Instant::now();
    startfiles::check(&data).unwrap();
    assert!(start.elapsed() < READ_PATIENCE / 2);
    let core = load(&data);
    assert!(backups::notices(data.root()).is_empty());
    core.save_state().unwrap();
    core.stop_for_good();
    startfiles::check(&data).unwrap();
}

/// On every system: a file refused by the system (here a folder in its place) is told, those beside it are not.
#[test]
fn a_file_that_cannot_be_read_is_named_alone() {
    let data = data("esc915-named");
    std::fs::write(data.settings_file(), SETTINGS).unwrap();
    std::fs::create_dir_all(data.root().join("teams").join("teams.json")).unwrap();
    let text = startfiles::check(&data).unwrap_err().text(Lang::En);
    assert!(text.contains("teams.json"), "{text}");
    assert!(!text.contains("settings.json"), "{text}");
}

/// A file the app does without (`startfiles::others`) lets it start, and no write of that run goes over it.
#[cfg(windows)]
#[test]
fn files_the_app_does_without_let_it_start_and_stay_whole() {
    use std::os::windows::fs::OpenOptionsExt;
    let data = data("esc915-others");
    written(&data);
    let others = startfiles::others(&data);
    let kept = b"{\"kept\":true}";
    let hold: Vec<_> = others
        .iter()
        .map(|f| {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, kept).unwrap();
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(f)
                .unwrap()
        })
        .collect();
    startfiles::check(&data).unwrap();
    let app = crate::headless::Headless::start(data.clone()).unwrap();
    assert_eq!(app.core.projects.read().len(), 1);
    // Let go while the app runs: what it writes of its own still does not go over them.
    drop(hold);
    for f in &others {
        assert!(crate::paths::write_atomic(f, b"{}").is_err(), "{f:?}");
        assert_eq!(std::fs::read(f).unwrap(), kept, "{f:?}");
    }
    app.core.save_state().unwrap();
    app.core.stop_for_good();
}

/// The same on every system (a folder in the place of each): those of `others` start, those of `needed` are all told.
#[test]
fn only_the_files_the_app_needs_refuse_the_start() {
    let data = data("esc915-sorts");
    for f in startfiles::others(&data) {
        std::fs::create_dir_all(f).unwrap();
    }
    startfiles::check(&data).unwrap();
    for f in startfiles::needed(&data) {
        std::fs::create_dir_all(f).unwrap();
    }
    let text = startfiles::check(&data).unwrap_err().text(Lang::En);
    let told = |f: &std::path::Path| {
        let name = f.strip_prefix(data.root()).unwrap().display().to_string();
        text.contains(&format!("• {name}: "))
    };
    for f in startfiles::needed(&data) {
        assert!(told(&f), "{f:?} not in {text}");
    }
    for f in startfiles::others(&data) {
        assert!(!told(&f), "{f:?} in {text}");
    }
}
