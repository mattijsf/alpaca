// SPDX-License-Identifier: GPL-3.0-or-later

//! Desktop App ↔ App handoff and remote command integration tests.

mod common;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use alpaca_app::{command, Menu};
use alpaca_connect::{NodeConfig, RemoteCommand};
use alpaca_player::Status;

fn loopback_config(id: &str, name: &str) -> NodeConfig {
    NodeConfig {
        device_id: id.to_string(),
        device_name: name.to_string(),
        platform: "macos".to_string(),
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        enable_discovery: false,
        discovery_port: 0,
    }
}

#[test]
fn desktop_handoff_transfers_queue_eq_and_pauses_sender() {
    let dir = common::scratch("app_connect_handoff");
    let wav = common::song(&dir, "tone.wav");

    let mut sender = common::start("", &dir.join("sender"));
    sender
        .start_connect_with(loopback_config("desk-a", "Living Room"))
        .expect("start sender connect");

    let mut receiver = common::start("", &dir.join("receiver"));
    receiver
        .start_connect_with(loopback_config("desk-b", "Studio Desk"))
        .expect("start receiver connect");

    let recv_node = receiver.connect_node().expect("receiver node");
    sender
        .connect_node()
        .expect("sender node")
        .add_peer(recv_node.device().clone(), recv_node.listen_addr());

    // Discovered peer appears in the menu bar's Play -> Handoff to Device submenu.
    let bar = sender.menu(Menu::Bar);
    assert!(bar.contains("Handoff to Device"));
    assert!(bar.contains("Studio Desk (macos)"));

    // Load a local WAV on sender, configure EQ + repeat, and start playing.
    sender.play(&[wav]);
    {
        let mut p = sender.player.borrow_mut();
        p.set_repeat(true);
        p.set_eq_enabled(true);
        p.set_eq_preamp(150);
        p.set_eq_band(0, 200);
    }
    assert_eq!(sender.player.borrow().status(), Status::Playing);

    // Trigger handoff via the menu command ID.
    sender.command(command::HANDOFF);
    assert_eq!(
        sender.player.borrow().status(),
        Status::Paused,
        "sender pauses after handing off"
    );

    // Receiver steps and applies the incoming handoff.
    receiver.step();
    {
        let p = receiver.player.borrow();
        assert_eq!(p.entries().len(), 1);
        assert!(p.entries()[0]
            .path
            .to_string_lossy()
            .starts_with("http://127.0.0.1:"));
        assert!(p.repeat());
        assert!(p.eq_enabled());
        assert_eq!(p.eq_preamp(), 150);
        assert_eq!(p.eq_bands()[0], 200);
        assert_eq!(p.status(), Status::Playing);
    }

    // Sender can also remote-control receiver's volume and transport.
    sender
        .send_remote_command("desk-b", &RemoteCommand::SetVolume { volume: 123 })
        .expect("remote volume");
    receiver.step();
    assert_eq!(receiver.player.borrow().volume(), 123);
}
