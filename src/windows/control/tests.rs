use super::*;
use crate::windows::protocol::{EngineState, Snapshot, MAX_REQUEST_BYTES};
use crate::windows::{InstanceOwner, TestRoot};

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(10)
}

fn server(root: &TestRoot) -> (Client, Server, Receiver<PendingCommand>) {
    let owner = InstanceOwner::try_acquire(&root.paths()).unwrap().unwrap();
    let pool = PipePool::isolated(owner).unwrap();
    let client = Client {
        address: pool.address().clone(),
    };
    let (server, commands, _) = Server::start(pool).unwrap();
    (client, server, commands)
}

fn success() -> Outcome {
    Outcome::Success {
        snapshot: Snapshot {
            state: EngineState::Ready,
            sound_pack: "eg-oreo".into(),
            volume: 0.5,
        },
    }
}

#[test]
fn isolated_pipe_binds_identity_and_requires_a_receipt() {
    let root = TestRoot::new();
    let (client, mut server, commands) = server(&root);
    let pipe = client.connect(deadline()).unwrap();
    let identity = server.pool.identity();
    let verified = ServerProcess::verify(pipe.as_handle(), identity).unwrap();
    let mut wrong = identity.clone();
    wrong.creation_time += 1;
    assert!(ServerProcess::verify(pipe.as_handle(), &wrong).is_err());
    let request = Request::new(7, Command::Status {});
    let bytes = request.encode().unwrap();
    for chunk in bytes.chunks(5) {
        io::write_all(pipe.as_handle(), chunk, deadline(), None).unwrap();
    }
    let pending = commands.recv_deadline(deadline()).unwrap();
    assert_eq!(pending.request.request_id, 7);
    let receipt = pending.respond(success()).unwrap();
    let frame = read_frame(pipe.as_handle(), FrameBuffer::response(), deadline(), None).unwrap();
    let response = Response::decode(&frame).unwrap();
    response
        .validate_for(&request, verified.identity())
        .unwrap();
    wrong = identity.clone();
    wrong.nonce[0] ^= 1;
    assert!(matches!(
        response.validate_for(&request, &wrong),
        Err(ProtocolError::InstanceMismatch)
    ));
    assert!(receipt.is_empty());
    io::write_all(pipe.as_handle(), &RECEIPT, deadline(), None).unwrap();
    receipt.recv_deadline(deadline()).unwrap();
    server.shutdown(deadline()).unwrap();
    assert!(!verified.wait_until(Instant::now()).unwrap());
}

#[test]
fn abandoned_reply_is_not_delivery_and_pending_io_drains() {
    let root = TestRoot::new();
    let (client, mut server, commands) = server(&root);
    let pipe = client.connect(deadline()).unwrap();
    io::write_all(
        pipe.as_handle(),
        &Request::new(1, Command::Status {}).encode().unwrap(),
        deadline(),
        None,
    )
    .unwrap();
    let receipt = commands
        .recv_deadline(deadline())
        .unwrap()
        .respond(success())
        .unwrap();
    read_frame(pipe.as_handle(), FrameBuffer::response(), deadline(), None).unwrap();
    drop(pipe);
    assert!(matches!(
        receipt.recv_deadline(deadline()),
        Err(crossbeam_channel::RecvTimeoutError::Disconnected)
    ));
    let partial = client.connect(deadline()).unwrap();
    io::write_all(partial.as_handle(), b"{", deadline(), None).unwrap();
    assert!(matches!(
        io::read(partial.as_handle(), Instant::now(), None),
        Err(ControlError::Timeout)
    ));
    server.shutdown(deadline()).unwrap();
    assert!(InstanceOwner::try_acquire(&root.paths()).unwrap().is_none());
    drop(server);
    assert!(InstanceOwner::try_acquire(&root.paths()).unwrap().is_some());
}

#[test]
fn request_frame_limits_and_rejection_are_sticky() {
    let mut exact = FrameBuffer::request();
    assert!(!exact.feed(&[b' '; MAX_REQUEST_BYTES]).unwrap());
    assert!(exact.feed(b"\n").unwrap());
    assert_eq!(exact.finish().unwrap().len(), MAX_REQUEST_BYTES + 1);
    let mut over = FrameBuffer::request();
    over.feed(&[b' '; MAX_REQUEST_BYTES]).unwrap();
    assert!(matches!(
        over.feed(b"x"),
        Err(ProtocolError::TooLarge { .. })
    ));
    assert!(matches!(
        over.feed(b"\n"),
        Err(ProtocolError::RejectedFrame)
    ));
    let mut trailing = FrameBuffer::request();
    assert!(matches!(
        trailing.feed(b"{}\n{}\n"),
        Err(ProtocolError::TrailingData)
    ));
    assert!(matches!(
        trailing.finish(),
        Err(ProtocolError::RejectedFrame)
    ));
}

#[test]
fn malformed_frames_never_reach_the_coordinator() {
    let root = TestRoot::new();
    let (client, mut server, commands) = server(&root);
    let mut over = Request::new(9, Command::Status {}).encode().unwrap();
    over.pop();
    over.resize(MAX_REQUEST_BYTES + 1, b' ');
    over.push(b'\n');
    for message in [over, b"invalid\n".to_vec()] {
        let pipe = client.connect(deadline()).unwrap();
        io::write_all(pipe.as_handle(), &message, deadline(), None).unwrap();
        assert!(
            matches!(io::read(pipe.as_handle(),deadline(),None), Err(ref error) if peer_closed(error))
        );
        assert!(commands.is_empty());
    }
    server.shutdown(deadline()).unwrap();
}

#[test]
fn quiet_cli_uses_verified_pipe_and_returns_only_confirmed_state() {
    use crate::quiet::{control::Command as Action, QuietState};
    let root = TestRoot::new();
    let (client, mut server, commands) = server(&root);
    let mut state = QuietState::default();
    for action in [
        Action::Status {},
        Action::Snooze { minutes: 1440 },
        Action::TogglePause {},
        Action::CancelSnooze {},
    ] {
        let expected = action.clone();
        let reply = std::thread::scope(|scope| {
            let worker = scope.spawn(|| crate::windows::cli::quiet_command(&client, action));
            let hello = commands.recv_deadline(deadline()).unwrap();
            assert!(matches!(hello.request.command, Command::Status {}));
            hello
                .respond(success())
                .unwrap()
                .recv_deadline(deadline())
                .unwrap();
            let pending = commands.recv_deadline(deadline()).unwrap();
            assert!(
                matches!(&pending.request.command, Command::Quiet { command } if command == &expected)
            );
            state.apply(&expected, Duration::ZERO).unwrap();
            pending
                .respond(Outcome::Quiet {
                    quiet: state.status(Duration::ZERO),
                })
                .unwrap()
                .recv_deadline(deadline())
                .unwrap();
            worker.join().unwrap().unwrap()
        });
        assert_eq!(reply, state.status(Duration::ZERO));
    }
    assert!(commands.is_empty());
    server.shutdown(deadline()).unwrap();
}

#[test]
fn quiet_toggle_is_not_replayed_after_an_unconfirmed_reply() {
    use crate::quiet::control::{run_cli, Command as Action};
    let root = TestRoot::new();
    let (client, mut server, commands) = server(&root);
    for old_reply in [true, false] {
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                run_cli(Action::TogglePause {}, |command| {
                    crate::windows::cli::quiet_command(&client, command)
                })
            });
            let hello = commands.recv_deadline(deadline()).unwrap();
            assert!(matches!(hello.request.command, Command::Status {}));
            hello
                .respond(success())
                .unwrap()
                .recv_deadline(deadline())
                .unwrap();
            let pending = commands.recv_deadline(deadline()).unwrap();
            assert!(matches!(
                pending.request.command,
                Command::Quiet {
                    command: Action::TogglePause {}
                }
            ));
            if old_reply {
                // A legacy playback acknowledgment cannot confirm quiet state.
                let _ = pending.respond(success());
            }
            // Otherwise keep the pending request alive until the client deadline.
            let error = worker.join().unwrap().unwrap_err();
            assert!(error.to_string().contains("quiet status"));
            assert!(commands.is_empty());
        });
    }
    server.shutdown(deadline()).unwrap();
}
