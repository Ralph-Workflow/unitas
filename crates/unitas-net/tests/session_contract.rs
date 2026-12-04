use std::error::Error;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::thread;
use std::time::{Duration, Instant};

use unitas_net::{
    ConnectionId, DisconnectReason, NetSimProfile, SimAlteration, TransportEvent, TransportHost,
};

fn loopback_addr() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn pump_until<F>(
    host_a: &mut TransportHost,
    host_b: &mut TransportHost,
    timeout: Duration,
    mut predicate: F,
) -> Result<(Vec<TransportEvent>, Vec<TransportEvent>), Box<dyn Error>>
where
    F: FnMut(&[TransportEvent], &[TransportEvent]) -> bool,
{
    let deadline = Instant::now() + timeout;
    let mut all_a = Vec::new();
    let mut all_b = Vec::new();
    while Instant::now() < deadline {
        all_a.extend(host_a.poll_events()?);
        all_b.extend(host_b.poll_events()?);
        if predicate(&all_a, &all_b) {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok((all_a, all_b))
}

fn connected_id(events: &[TransportEvent]) -> Option<ConnectionId> {
    events.iter().find_map(|event| match event {
        TransportEvent::Connected(id) => Some(*id),
        _ => None,
    })
}

fn connected(
    server: &mut TransportHost,
    client: &mut TransportHost,
) -> Result<(ConnectionId, ConnectionId), Box<dyn Error>> {
    let (server_events, client_events) =
        pump_until(server, client, Duration::from_secs(2), |se, ce| {
            se.iter()
                .any(|event| matches!(event, TransportEvent::Connected(_)))
                && ce
                    .iter()
                    .any(|event| matches!(event, TransportEvent::Connected(_)))
        })?;
    let server_conn = connected_id(&server_events).ok_or("the server reported no connection")?;
    let client_conn = connected_id(&client_events).ok_or("the client reported no connection")?;
    Ok((server_conn, client_conn))
}

#[test]
fn a_connection_id_exposes_its_raw_value() {
    assert_eq!(ConnectionId(7).raw(), 7);
}

#[test]
fn a_host_at_capacity_refuses_the_next_connect_with_the_full_reason() -> Result<(), Box<dyn Error>>
{
    let mut server = TransportHost::bind_with_capacity(loopback_addr(), 1)?;
    let server_addr = server.local_addr()?;
    let mut first = TransportHost::bind(loopback_addr())?;
    let mut second = TransportHost::bind(loopback_addr())?;

    first.connect(server_addr, Vec::new())?;
    let (server_events, _) =
        pump_until(&mut server, &mut first, Duration::from_secs(2), |se, _| {
            se.iter()
                .any(|event| matches!(event, TransportEvent::Connected(_)))
        })?;
    assert_eq!(server.connection_count(), 1);
    assert!(connected_id(&server_events).is_some());

    let second_conn = second.connect(server_addr, Vec::new())?;
    let (_, second_events) =
        pump_until(&mut server, &mut second, Duration::from_secs(2), |_, ce| {
            ce.iter()
                .any(|event| matches!(event, TransportEvent::Disconnected(_, _)))
        })?;
    assert!(second_events.iter().any(|event| matches!(
        event,
        TransportEvent::Disconnected(id, DisconnectReason::Full) if *id == second_conn
    )));
    assert_eq!(server.connection_count(), 1);
    Ok(())
}

#[test]
fn refusal_reasons_map_to_their_disconnect_reasons() -> Result<(), Box<dyn Error>> {
    let cases = [
        ("unreachable", DisconnectReason::Unreachable),
        ("full", DisconnectReason::Full),
        ("auth_failed", DisconnectReason::AuthFailed),
        ("version_mismatch", DisconnectReason::VersionMismatch),
        ("host_departure", DisconnectReason::HostDeparture),
        (
            "server is busy",
            DisconnectReason::Refused("server is busy".to_string()),
        ),
    ];
    for (reason, expected) in cases {
        let mut server = TransportHost::bind(loopback_addr())?;
        let server_addr = server.local_addr()?;
        let mut client = TransportHost::bind(loopback_addr())?;
        client.connect(server_addr, Vec::new())?;
        let (server_events, _) =
            pump_until(&mut server, &mut client, Duration::from_secs(2), |se, _| {
                se.iter()
                    .any(|event| matches!(event, TransportEvent::Connected(_)))
            })?;
        let server_conn =
            connected_id(&server_events).ok_or("the server reported no connection")?;
        server.refuse(server_conn, reason)?;

        let (server_events, client_events) =
            pump_until(&mut server, &mut client, Duration::from_secs(2), |_, ce| {
                ce.iter()
                    .any(|event| matches!(event, TransportEvent::Disconnected(_, _)))
            })?;
        assert!(
            client_events.iter().any(|event| matches!(
                event,
                TransportEvent::Disconnected(_, observed) if *observed == expected
            )),
            "the peer did not observe {expected:?} for {reason}"
        );
        assert!(server_events.iter().any(|event| matches!(
            event,
            TransportEvent::Disconnected(id, observed) if *id == server_conn && *observed == expected
        )), "the refusing host did not observe {expected:?} for {reason}");
    }
    Ok(())
}

#[test]
fn handshake_payloads_travel_in_both_directions() -> Result<(), Box<dyn Error>> {
    let mut server = TransportHost::bind(loopback_addr())?;
    server.set_handshake_payload(b"server-handshake".to_vec());
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    let client_conn = client.connect(server_addr, b"client-handshake".to_vec())?;
    let (server_conn, _) = connected(&mut server, &mut client)?;

    assert_eq!(
        client.handshake_payload(client_conn),
        Some(&b"server-handshake"[..])
    );
    assert_eq!(
        server.handshake_payload(server_conn),
        Some(&b"client-handshake"[..])
    );
    Ok(())
}

#[test]
fn the_simulator_only_alters_datagrams_in_a_debug_build() -> Result<(), Box<dyn Error>> {
    let server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    client.set_sim_profile(Some(NetSimProfile {
        loss_rate: 1.0,
        ..NetSimProfile::default()
    }));
    client.connect(server_addr, Vec::new())?;
    client.poll_events()?;

    if cfg!(debug_assertions) {
        assert!(client.sim_alterations().contains(&SimAlteration::Dropped));
    } else {
        assert!(client.sim_alterations().is_empty());
    }
    Ok(())
}

#[test]
fn the_connect_timeout_fires_when_the_peer_never_answers() -> Result<(), Box<dyn Error>> {
    let silent = TransportHost::bind(loopback_addr())?;
    let silent_addr = silent.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    client.set_timeouts(Duration::from_millis(120), Duration::from_secs(1));
    let client_conn = client.connect(silent_addr, Vec::new())?;

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut timed_out = false;
    while Instant::now() < deadline && !timed_out {
        for event in client.poll_events()? {
            if let TransportEvent::Disconnected(id, DisconnectReason::Timeout) = event {
                assert_eq!(id, client_conn);
                timed_out = true;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(timed_out, "the connect timeout never fired");
    Ok(())
}

#[test]
fn the_idle_timeout_fires_when_an_established_peer_goes_silent() -> Result<(), Box<dyn Error>> {
    let mut server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    client.set_timeouts(Duration::from_millis(500), Duration::from_millis(120));
    let client_conn = client.connect(server_addr, Vec::new())?;
    connected(&mut server, &mut client)?;

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut timed_out = false;
    while Instant::now() < deadline && !timed_out {
        for event in client.poll_events()? {
            if let TransportEvent::Disconnected(id, DisconnectReason::Timeout) = event {
                assert_eq!(id, client_conn);
                timed_out = true;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(timed_out, "the idle timeout never fired");
    Ok(())
}
