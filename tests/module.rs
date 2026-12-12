//! `contain --patina-module` as Patina starts it: it says hello, draws a first frame when asked,
//! fills in what a jump hands it without acting, and quits when told to or when Patina goes away.

// The module protocol is macOS only, like Patina.
#![cfg(target_os = "macos")]

use contain::module::{self, FromModule, ToModule};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn start() -> Child {
    Command::new(env!("CARGO_BIN_EXE_contain"))
        .arg(module::ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("contain starts")
}

fn send(child: &mut Child, message: &ToModule) {
    module::write_frame(child.stdin.as_mut().unwrap(), &module::encode(message)).unwrap();
}

fn next(child: &mut Child) -> (Vec<u8>, FromModule) {
    let bytes = module::read_frame(child.stdout.as_mut().unwrap())
        .unwrap()
        .expect("a message");
    let message = module::decode(&bytes).unwrap();
    (bytes, message)
}

/// The output of the frame just sent.
fn output(child: &mut Child) -> Box<module::Output> {
    loop {
        match next(child) {
            (_, FromModule::Output(output)) => return output,
            // Background work asking for frames may come first.
            (_, FromModule::Repaint { .. }) => {}
            (_, FromModule::Hello { .. }) => panic!("a second hello"),
            (_, FromModule::Dialog(_)) => panic!("Contain asks for no file panel"),
        }
    }
}

fn ends_within(child: &mut Child, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    while Instant::now() < until {
        if child.try_wait().unwrap().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

fn frame(time: f64) -> ToModule {
    frame_of(time, true)
}

fn frame_of(time: f64, active: bool) -> ToModule {
    ToModule::Frame(Box::new(module::Frame {
        input: eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::ZERO,
                eframe::egui::vec2(1000.0, 700.0),
            )),
            time: Some(time),
            ..Default::default()
        },
        pixels_per_point: 2.0,
        visuals: Some(eframe::egui::Visuals::dark()),
        active,
    }))
}

fn hello(child: &mut Child) {
    send(
        child,
        &ToModule::Hello {
            protocol: module::PROTOCOL,
            patina: "0.0.0-test".to_string(),
        },
    );
}

fn journal() -> Option<Vec<u8>> {
    contain::journal::dir().and_then(|d| std::fs::read(d.join("journal")).ok())
}

/// Whether the action with this menu id is offered.
fn enabled(menus: &[module::Menu], want: &str) -> bool {
    menus.iter().flat_map(|m| &m.items).any(
        |item| matches!(item, module::MenuItem::Action { id, enabled: true, .. } if id == want),
    )
}

#[test]
fn answers_hello_and_draws_a_first_frame() {
    let before = journal();
    let mut child = start();
    hello(&mut child);
    let (bytes, hello) = next(&mut child);
    assert_eq!(module::hello_protocol(&bytes), Some(module::PROTOCOL));
    let FromModule::Hello { name, version, .. } = hello else {
        panic!("the first message is a hello")
    };
    assert_eq!(name, "Contain");
    assert_eq!(version, env!("CARGO_PKG_VERSION"));

    send(&mut child, &frame(0.0));
    let mut first = output(&mut child);
    assert!(first.drawn);
    assert!(!first.meshes.is_empty());
    // The font atlas comes with the first frame.
    assert!(!first.textures.set.is_empty());
    assert!(first.links.is_empty());
    let menus = first.menus.take().expect("menus with the first frame");
    let titles: Vec<&str> = menus.iter().map(|m| m.title.as_str()).collect();
    assert_eq!(titles, ["Contain"]);
    // Nothing filled in, nothing to do.
    assert!(!enabled(&menus, "contain.0"));

    // A second frame with nothing new: no menus again.
    send(&mut child, &frame(0.1));
    assert!(output(&mut child).menus.is_none());

    // Off screen it draws nothing; Patina keeps showing the last frame.
    send(&mut child, &frame_of(0.2, false));
    let off = output(&mut child);
    assert!(!off.drawn);
    assert!(off.meshes.is_empty());

    // A jump to a process (this test's own) fills it in: once looked up, Pause Process… is
    // offered. Nothing is done: the dialog would still have to ask.
    send(
        &mut child,
        &ToModule::Open(module::Request::Pid(std::process::id() as i32)),
    );
    let until = Instant::now() + Duration::from_secs(10);
    let mut time = 0.3;
    let offered = loop {
        send(&mut child, &frame(time));
        let out = output(&mut child);
        if out
            .menus
            .as_deref()
            .is_some_and(|m| enabled(m, "contain.0"))
        {
            break true;
        }
        if Instant::now() > until {
            break false;
        }
        time += 0.1;
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(offered, "the process was looked up");

    send(&mut child, &ToModule::Quit);
    assert!(ends_within(&mut child, Duration::from_secs(5)));
    assert_eq!(journal(), before, "opening wrote nothing to the journal");
}

#[test]
fn quits_when_patina_goes_away() {
    let mut child = start();
    hello(&mut child);
    let _ = next(&mut child);
    drop(child.stdin.take());
    assert!(ends_within(&mut child, Duration::from_secs(5)));
}

#[test]
fn leaves_a_patina_of_another_protocol() {
    let mut child = start();
    send(
        &mut child,
        &ToModule::Hello {
            protocol: module::PROTOCOL + 1,
            patina: "99.0.0".to_string(),
        },
    );
    // It still says who it is, so that Patina can say which side needs an update.
    let (bytes, _) = next(&mut child);
    assert_eq!(module::hello_protocol(&bytes), Some(module::PROTOCOL));
    assert!(ends_within(&mut child, Duration::from_secs(5)));
}
