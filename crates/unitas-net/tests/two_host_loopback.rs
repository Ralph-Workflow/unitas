use std::error::Error;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::thread;
use std::time::{Duration, Instant};

use unitas_net::{Channel, DisconnectReason, TransportEvent, TransportHost};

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
