use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;

use goxlr_mini_daemon::{DaemonConfig, run_daemon};
use goxlr_mini_proto::ipc::ConnectionState;
use goxlr_mini_proto::{
    ChannelId, FaderId, InputDevice, IpcRequest, IpcResponse, MicEqBand, OutputDevice,
    PickupStatus, Submix, SyncMode, send_ipc_request,
};

#[test]
fn mock_daemon_ipc_handles_soft_pickup_routing_eq_and_profile_persistence() {
    let tmp = std::env::temp_dir().join(format!("goxlr-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create tmp");

    let sock = tmp.join("goxlr-mini.sock");
    let profile_path = tmp.join("profile.toml");

    let cfg = DaemonConfig {
        socket_path: sock.clone(),
        profile_path: profile_path.clone(),
        mock: true,
        mock_zero_pacing: true,
        poll_interval: Duration::from_millis(25),
    };

    let stop = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready_rx) = mpsc::channel();
    let cfg_clone = cfg.clone();
    let stop_clone = Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        run_daemon(&cfg_clone, stop_clone, Some(ready_tx)).expect("run mock daemon");
    });

    ready_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("daemon ready");

    // 1. Initial status: mock connected, soft pickup unlatched on Fader A (hw=128, target=200).
    let IpcResponse::Status(st) =
        send_ipc_request(&sock, &IpcRequest::GetStatus).expect("get status")
    else {
        panic!("expected status response");
    };
    assert_eq!(st.connection, ConnectionState::MockConnected);
    assert_eq!(st.hardware.firmware.to_string(), "1.3.0.0");
    assert_eq!(st.faders[0].channel, ChannelId::Mic);
    assert_eq!(st.faders[0].target_volume, 200);
    assert!(matches!(
        st.faders[0].pickup,
        PickupStatus::WaitingMoveUp {
            hardware: 128,
            target: 200
        }
    ));

    // 2. Move Fader A hardware pot below target (to 150) -> target stays preserved at 200.
    assert!(matches!(
        send_ipc_request(
            &sock,
            &IpcRequest::SimulateHardwarePot {
                fader: FaderId::A,
                position: 150
            }
        ),
        Ok(IpcResponse::Ack { .. })
    ));
    let IpcResponse::Status(st_mid) =
        send_ipc_request(&sock, &IpcRequest::GetStatus).expect("status mid")
    else {
        panic!("expected status");
    };
    assert_eq!(st_mid.faders[0].target_volume, 200);
    assert!(matches!(
        st_mid.faders[0].pickup,
        PickupStatus::WaitingMoveUp {
            hardware: 150,
            target: 200
        }
    ));

    // 3. Sweep Fader A across target (to 204) -> latches and tracks hardware!
    assert!(matches!(
        send_ipc_request(
            &sock,
            &IpcRequest::SimulateHardwarePot {
                fader: FaderId::A,
                position: 204
            }
        ),
        Ok(IpcResponse::Ack { .. })
    ));
    let IpcResponse::Status(st_latched) =
        send_ipc_request(&sock, &IpcRequest::GetStatus).expect("status latched")
    else {
        panic!("expected status");
    };
    assert_eq!(st_latched.faders[0].pickup, PickupStatus::Latched);
    assert_eq!(st_latched.faders[0].target_volume, 204);

    // 4. Toggle Mix2 routing, mute, monitored mix B, 6-band EQ, and save TOML profile.
    assert!(matches!(
        send_ipc_request(
            &sock,
            &IpcRequest::SetRoute {
                input: InputDevice::System,
                output: OutputDevice::Mix2,
                enabled: true
            }
        ),
        Ok(IpcResponse::Ack { .. })
    ));
    assert!(matches!(
        send_ipc_request(&sock, &IpcRequest::SetMonitoredMix { mix: Submix::MixB }),
        Ok(IpcResponse::Ack { .. })
    ));
    assert!(matches!(
        send_ipc_request(
            &sock,
            &IpcRequest::SetMicEq {
                band: MicEqBand::Khz3,
                gain_db: 4
            }
        ),
        Ok(IpcResponse::Ack { .. })
    ));
    assert!(matches!(
        send_ipc_request(&sock, &IpcRequest::SaveProfile { path: None }),
        Ok(IpcResponse::Ack { .. })
    ));
    assert!(profile_path.exists());

    // 5. Force apply saved profile and verify Mix2 route & EQ persist cleanly.
    assert!(matches!(
        send_ipc_request(
            &sock,
            &IpcRequest::ApplyProfile {
                path: Some(profile_path.clone()),
                mode: SyncMode::ForceApply
            }
        ),
        Ok(IpcResponse::Ack { .. })
    ));
    let IpcResponse::Status(final_st) =
        send_ipc_request(&sock, &IpcRequest::GetStatus).expect("final status")
    else {
        panic!("expected status");
    };
    assert!(final_st.profile.routing.system.mix2);
    assert_eq!(final_st.profile.monitored_mix, Submix::MixB);
    assert_eq!(final_st.profile.mic.eq.khz_3_db, 4);

    assert!(matches!(
        send_ipc_request(&sock, &IpcRequest::Shutdown),
        Ok(IpcResponse::Ack { .. })
    ));
    handle.join().expect("daemon join");
    let _ = std::fs::remove_dir_all(&tmp);
}
