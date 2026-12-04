use std::error::Error;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use unitas_net::{
    Channel, DisconnectReason, NetSimProfile, SimAlteration, TransportEvent, TransportHost, MAGIC,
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
        thread::sleep(Duration::from_millis(5));
    }
    Ok((all_a, all_b))
}

#[test]
fn two_hosts_exchange_reliable_and_unreliable_messages_and_disconnect() -> Result<(), Box<dyn Error>>
{
    let mut server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;

    let client_conn = client.connect(server_addr, b"hello-v2".to_vec())?;

    let (server_events, client_events) = pump_until(
        &mut server,
        &mut client,
        Duration::from_secs(2),
        |se, ce| {
            se.iter().any(|e| matches!(e, TransportEvent::Connected(_)))
                && ce.iter().any(|e| matches!(e, TransportEvent::Connected(_)))
        },
    )?;

    let server_conn = server_events
        .iter()
        .find_map(|e| match e {
            TransportEvent::Connected(id) => Some(*id),
            _ => None,
        })
        .ok_or("the server reported no connection")?;
    assert!(client_events
        .iter()
        .any(|e| matches!(e, TransportEvent::Connected(id) if *id == client_conn)));

    client.send(client_conn, Channel::Reliable, b"reliable-1")?;
    client.send(client_conn, Channel::Unreliable, b"unreliable-1")?;

    let (server_msgs, _) =
        pump_until(&mut server, &mut client, Duration::from_secs(2), |se, _| {
            let has_rel = se.iter().any(|e| {
                matches!(
                    e,
                    TransportEvent::Message {
                        channel: Channel::Reliable,
                        payload,
                        ..
                    } if payload == b"reliable-1"
                )
            });
            let has_unrel = se.iter().any(|e| {
                matches!(
                    e,
                    TransportEvent::Message {
                        channel: Channel::Unreliable,
                        payload,
                        ..
                    } if payload == b"unreliable-1"
                )
            });
            has_rel && has_unrel
        })?;

    assert!(server_msgs.iter().any(|e| matches!(
        e,
        TransportEvent::Message {
            conn,
            channel: Channel::Reliable,
            payload,
        } if *conn == server_conn && payload == b"reliable-1"
    )));

    client.disconnect(client_conn)?;
    let (server_disc, _) =
        pump_until(&mut server, &mut client, Duration::from_secs(2), |se, _| {
            se.iter().any(|e| {
                matches!(
                    e,
                    TransportEvent::Disconnected(id, DisconnectReason::Closed) if *id == server_conn
                )
            })
        })?;
    assert!(server_disc.iter().any(|e| matches!(
        e,
        TransportEvent::Disconnected(id, DisconnectReason::Closed) if *id == server_conn
    )));
    Ok(())
}

#[test]
fn one_host_serves_two_clients_at_once() -> Result<(), Box<dyn Error>> {
    let mut server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut first = TransportHost::bind(loopback_addr())?;
    let mut second = TransportHost::bind(loopback_addr())?;
    let first_conn = first.connect(server_addr, Vec::new())?;
    let second_conn = second.connect(server_addr, Vec::new())?;

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut server_events = Vec::new();
    let mut first_events = Vec::new();
    let mut second_events = Vec::new();
    while Instant::now() < deadline {
        server_events.extend(server.poll_events()?);
        first_events.extend(first.poll_events()?);
        second_events.extend(second.poll_events()?);
        let connected = |events: &[TransportEvent]| {
            events
                .iter()
                .filter(|event| matches!(event, TransportEvent::Connected(_)))
                .count()
        };
        if connected(&server_events) >= 2
            && connected(&first_events) >= 1
            && connected(&second_events) >= 1
        {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let connected: Vec<_> = server_events
        .iter()
        .filter_map(|event| match event {
            TransportEvent::Connected(id) => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(
        connected.len(),
        2,
        "the host must report both clients: {server_events:?}"
    );
    assert_ne!(connected[0], connected[1]);

    first.send(first_conn, Channel::Reliable, b"from-first")?;
    second.send(second_conn, Channel::Reliable, b"from-second")?;
    let (server_msgs, _) = pump_until(&mut server, &mut first, Duration::from_secs(3), |se, _| {
        se.iter()
            .filter(|e| matches!(e, TransportEvent::Message { .. }))
            .count()
            >= 2
    })?;
    let payloads: Vec<Vec<u8>> = server_msgs
        .iter()
        .filter_map(|event| match event {
            TransportEvent::Message { payload, .. } => Some(payload.clone()),
            _ => None,
        })
        .collect();
    assert!(
        payloads.contains(&b"from-first".to_vec()),
        "the first client's message must arrive: {payloads:?}"
    );
    assert!(
        payloads.contains(&b"from-second".to_vec()),
        "the second client's message must arrive: {payloads:?}"
    );
    Ok(())
}

#[test]
fn a_message_lost_by_the_simulator_is_recovered_by_the_retransmission() -> Result<(), Box<dyn Error>>
{
    let mut server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    let client_conn = client.connect(server_addr, Vec::new())?;
    let (server_events, client_events) = pump_until(
        &mut server,
        &mut client,
        Duration::from_secs(5),
        |se, ce| {
            se.iter().any(|e| matches!(e, TransportEvent::Connected(_)))
                && ce.iter().any(|e| matches!(e, TransportEvent::Connected(_)))
        },
    )?;
    assert!(
        server_events
            .iter()
            .any(|e| matches!(e, TransportEvent::Connected(_))),
        "the server must report the connection"
    );
    assert!(
        client_events
            .iter()
            .any(|e| matches!(e, TransportEvent::Connected(_))),
        "the client must report the connection: {client_events:?}"
    );

    client.set_sim_profile_with_seed(
        Some(NetSimProfile {
            delay_ms: 0,
            jitter_ms: 0,
            loss_rate: 0.5,
            duplication_rate: 0.0,
        }),
        1,
    );
    client.send(client_conn, Channel::Reliable, b"survives-loss")?;
    let (server_msgs, _) =
        pump_until(&mut server, &mut client, Duration::from_secs(8), |se, _| {
            se.iter().any(|e| {
                matches!(
                    e,
                    TransportEvent::Message { payload, .. } if payload == b"survives-loss"
                )
            })
        })?;
    assert!(
        server_msgs.iter().any(|e| matches!(
            e,
            TransportEvent::Message { payload, .. } if payload == b"survives-loss"
        )),
        "the retransmission must deliver the lost message: {server_msgs:?}"
    );
    assert!(
        client
            .sim_alterations()
            .iter()
            .any(|alteration| matches!(alteration, SimAlteration::Dropped)),
        "the simulator must have dropped a packet for the retransmission to matter"
    );
    Ok(())
}

#[test]
fn a_peer_that_speaks_another_version_is_refused_with_the_version_mismatch(
) -> Result<(), Box<dyn Error>> {
    let mut server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let peer = UdpSocket::bind(loopback_addr())?;
    peer.set_read_timeout(Some(Duration::from_millis(50)))?;

    let mut stale = vec![0u8; 16];
    stale[0..2].copy_from_slice(&MAGIC.to_be_bytes());
    stale[2] = 1;
    stale[3] = 1;
    peer.send_to(&stale, server_addr)?;

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut refused = false;
    let mut buffer = [0u8; 2048];
    while Instant::now() < deadline && !refused {
        let _ = server.poll_events()?;
        if let Ok((len, _)) = peer.recv_from(&mut buffer) {
            if let Ok(packet) = unitas_net::Packet::decode(&buffer[..len]) {
                refused = packet.kind == unitas_net::MessageKind::Refuse
                    && packet.payload == b"version_mismatch";
            }
        }
    }
    assert!(
        refused,
        "the host must refuse a peer that speaks another protocol version"
    );

    let events = server.poll_events()?;
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, TransportEvent::Connected(_))),
        "the mismatched peer must not become a session: {events:?}"
    );
    Ok(())
}

#[test]
fn server_refusal_delivers_refused_reason_to_client() -> Result<(), Box<dyn Error>> {
    let mut server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;

    let client_conn = client.connect(server_addr, Vec::new())?;

    let (server_events, _) =
        pump_until(&mut server, &mut client, Duration::from_secs(2), |se, _| {
            se.iter().any(|e| matches!(e, TransportEvent::Connected(_)))
        })?;

    let server_conn = server_events
        .iter()
        .find_map(|e| match e {
            TransportEvent::Connected(id) => Some(*id),
            _ => None,
        })
        .ok_or("the server reported no connection")?;

    server.refuse(server_conn, "server full")?;

    let (_, client_events) = pump_until(
        &mut server,
        &mut client,
        Duration::from_secs(2),
        |_, ce| {
            ce.iter().any(|e| {
                matches!(
                    e,
                    TransportEvent::Disconnected(id, DisconnectReason::Refused(_)) if *id == client_conn
                )
            })
        },
    )?;

    assert!(client_events.iter().any(|e| matches!(
        e,
        TransportEvent::Disconnected(id, DisconnectReason::Refused(reason))
            if *id == client_conn && reason == "server full"
    )));
    Ok(())
}
