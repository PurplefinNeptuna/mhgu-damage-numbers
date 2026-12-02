//! Behavior tests use copied records and fake game memory; no emulator or installed package is involved.
use damage_numbers_core::{capture::*, mailbox::*, presentation::*, *};
use std::sync::Arc;
mod common;
use common::*;

#[test]
fn filters_duplicates_and_bounds() {
    let mut m = Model::default();
    m.reset(1);
    assert!(m.capture(hit(1)));
    assert!(!m.capture(hit(1)));
    let mut remote = hit(2);
    remote.owner = Owner::RemotePlayer;
    assert!(!m.capture(remote));
    remote.source = Source::Monster;
    assert!(m.capture(remote));
    for serial in 3..400 {
        m.capture(hit(serial));
    }
    assert_eq!(m.pending(), 256);
    assert_eq!(m.queue_drops, 143);
    m.update(0.2, true);
    assert_eq!(m.count, 128);
    assert_eq!(m.active_drops, 128);
    assert_eq!(m.numbers[0].key.serial, 272);
    m.update(1.1, true);
    assert_eq!(m.count, 0);
}
#[test]
fn feedback_updates_pending_and_visible() {
    let mut m = Model::default();
    m.reset(1);
    let e = hit(1);
    m.capture(e);
    assert!(m.bounce(e.key));
    m.update(0.2, true);
    assert_eq!(tint(m.numbers[0]), Tint::Gray);
    m.reset(2);
    assert!(!m.bounce(e.key));
}
#[test]
fn disabling_clears_hits_and_invalid_settings_preserve_previous() {
    let mut m = Model::default();
    m.reset(1);
    m.capture(hit(1));
    let old = m.settings;
    assert!(!m.configure(Settings {
        scale: f32::NAN,
        ..old
    }));
    assert_eq!(m.settings, old);
    assert!(m.configure(Settings {
        enabled: false,
        ..old
    }));
    assert_eq!(m.pending(), 0);
}
#[test]
fn mailbox_overflow_retains_newest() {
    let m = Mailbox::new();
    for serial in 1..=300 {
        m.publish(Record {
            serial,
            ..Record::default()
        });
    }
    let mut cursor = Cursor::default();
    for serial in 45..=300 {
        assert_eq!(m.read(&mut cursor).unwrap().serial, serial);
    }
    assert!(m.read(&mut cursor).is_none());
    assert_eq!(cursor.overwritten, 44);
}
#[test]
fn concurrent_mailbox_snapshots_are_never_torn() {
    let m = Arc::new(Mailbox::new());
    let producer = m.clone();
    let thread = std::thread::spawn(move || {
        for serial in 1..=20000 {
            producer.publish(Record {
                serial,
                damage: serial as i32,
                flags: serial ^ 0xdeadbeef,
                tick: serial as u64 * 3,
                ..Record::default()
            });
        }
    });
    let mut cursor = Cursor::default();
    while !thread.is_finished() {
        if let Some(r) = m.read(&mut cursor) {
            assert_eq!(r.damage, r.serial as i32);
            assert_eq!(r.flags, r.serial ^ 0xdeadbeef);
            assert_eq!(r.tick, r.serial as u64 * 3);
        }
    }
    thread.join().unwrap();
    while let Some(r) = m.read(&mut cursor) {
        assert_eq!(r.damage, r.serial as i32);
    }
}
#[test]
fn nested_collision_and_damage_keep_native_return_identity() {
    let mut memory = Fake::scene();
    memory.region(0xb000, 12);
    let mut state = CaptureState::new(Some(0));
    let m = Mailbox::new();
    let mut frame = RawFrame::default();
    frame.r[1] = 0x7000;
    frame.r[2] = 0x8000;
    frame.r[3] = 0xb000;
    frame.r[13] = 0xaaaa;
    assert!(state.enter(0, &frame, 0x9000, &memory));
    frame.r[0] = 0x8000;
    frame.r[1] = 3;
    frame.r[13] = 0xbbbb;
    assert!(state.enter(1, &frame, 0x8f00, &memory));
    frame.r[0] = 123;
    assert_eq!(state.leave(&frame, 0x8f00, true, &memory, &m), Some(0xbbbb));
    let r = m.read(&mut Cursor::default()).unwrap();
    assert_eq!((r.damage, r.monster, r.part, r.actor), (123, 0x8000, 3, 0));
    assert_eq!(state.leave(&frame, 0x9000, true, &memory, &m), Some(0xaaaa));
    assert!(state.leave(&frame, 0x9000, true, &memory, &m).is_none());
}
#[test]
fn collision_position_failures_request_center_without_losing_native_scope() {
    // Keep a valid outer collision live: rejecting an inner position must not
    // lose its return scope or fall back to the outer collision's coordinates.
    for position in [
        None,
        Some([f32::NAN, 0.0, 0.0]),
        Some([0.0, f32::INFINITY, 0.0]),
        Some([0.0, 0.0, f32::NEG_INFINITY]),
        Some([0.0, 0.0, 0.0]),
        Some([1.0, 2.0, 3.0]),
    ] {
        let mut memory = Fake::scene();
        memory.region(0xb000, 12);
        for (i, value) in [10.0f32, 20.0, 30.0].into_iter().enumerate() {
            memory.put(0xb000 + 4 * i as u32, value.to_bits());
        }
        if let Some(values) = position {
            memory.region(0xc000, 12);
            for (i, value) in values.into_iter().enumerate() {
                memory.put(0xc000 + 4 * i as u32, value.to_bits());
            }
        }
        let mut state = CaptureState::new(Some(0));
        let mailbox = Mailbox::new();
        let mut frame = RawFrame::default();
        frame.r[1] = 0x7000;
        frame.r[2] = 0x8000;
        frame.r[3] = 0xb000;
        frame.r[13] = 0xaaaa;
        assert!(state.enter(0, &frame, 0xa000, &memory));
        frame.r[3] = 0xc000;
        frame.r[13] = 0xbbbb;
        assert!(state.enter(0, &frame, 0x9000, &memory));
        frame.r[0] = 0x8000;
        frame.r[1] = 3;
        frame.r[13] = 0xcccc;
        assert!(state.enter(1, &frame, 0x8f00, &memory));
        frame.r[0] = 123;
        assert_eq!(
            state.leave(&frame, 0x8f00, true, &memory, &mailbox),
            Some(0xcccc)
        );
        let mut cursor = Cursor::default();
        let record = mailbox.read(&mut cursor).unwrap();
        if let Some(values) = position.filter(|v| v.iter().all(|n| n.is_finite())) {
            assert_eq!(
                record.position,
                Vec3 {
                    x: values[0],
                    y: values[1],
                    z: values[2]
                }
            );
        } else {
            assert!(
                !record.position.valid(),
                "failed capture became world origin"
            );
        }
        let event = Event {
            position: record.position.valid().then_some(record.position),
            ..hit(1)
        };
        assert_eq!(
            event.position.is_some(),
            position.is_some_and(|v| v.iter().all(|n| n.is_finite()))
        );
        let mut model = Model::default();
        model.reset(1);
        assert!(model.capture(event));
        assert_eq!(
            state.leave(&frame, 0x9000, true, &memory, &mailbox),
            Some(0xbbbb)
        );
        frame.r[0] = 0x8000;
        frame.r[13] = 0xdddd;
        assert!(state.enter(1, &frame, 0x9f00, &memory));
        frame.r[0] = 456;
        assert_eq!(
            state.leave(&frame, 0x9f00, true, &memory, &mailbox),
            Some(0xdddd)
        );
        assert_eq!(
            mailbox.read(&mut cursor).unwrap().position,
            Vec3 {
                x: 10.0,
                y: 20.0,
                z: 30.0
            }
        );
        assert_eq!(
            state.leave(&frame, 0xa000, true, &memory, &mailbox),
            Some(0xaaaa)
        );
        assert_eq!(state.depth, 0);
    }
}
#[test]
fn overflow_quarantines_until_unwind() {
    let memory = Fake::scene();
    let mut state = CaptureState::new(Some(0));
    let m = Mailbox::new();
    let frame = RawFrame::default();
    for i in 0..64 {
        assert!(state.enter(2, &frame, i, &memory));
    }
    assert!(!state.enter(2, &frame, 64, &memory));
    assert!(state.quarantine);
    for i in (0..64).rev() {
        assert_eq!(state.leave(&frame, i, true, &memory, &m), Some(0));
    }
    assert!(!state.quarantine);
    assert_eq!(state.depth, 0);
}
#[test]
fn thread_exit_does_not_destroy_published_records() {
    let m = Arc::new(Mailbox::new());
    let producer = m.clone();
    std::thread::spawn(move || {
        let _state = CaptureState::new(Some(0));
        producer.publish(Record {
            serial: 77,
            ..Record::default()
        });
    })
    .join()
    .unwrap();
    assert_eq!(m.read(&mut Cursor::default()).unwrap().serial, 77);
}
#[test]
fn source_policy_keeps_palico_bombs_owned() {
    assert_eq!(
        source_outcome(0x030802, Owner::LocalPalico),
        Some(Source::Attack)
    );
    assert_eq!(
        source_outcome(0x000802, Owner::LocalPlayer),
        Some(Source::Object)
    );
    assert_eq!(
        source_outcome(0x010202, Owner::Unknown),
        Some(Source::Monster)
    );
    assert_eq!(source_outcome(0x000102, Owner::Unknown), None);
}
#[test]
fn kinsect_hits_resolve_to_their_hunter() {
    // main+0x4816c0 rewrites the shell hit to primary 6, keeps subtype 1 and
    // stores the owning hunter at +0x70 with secondary kind 0.
    let mut memory = Fake::scene();
    memory.bytes.insert(0x7010, 6);
    memory.region(0x7070, 4);
    memory.put(0x7070, 0x3000);
    assert_eq!(attack_owner(&memory, 0x7000), Owner::LocalPlayer);
    assert_eq!(source_outcome(0x000106, Owner::LocalPlayer), Some(Source::Attack));
    assert_eq!(source_outcome(0x000106, Owner::Unknown), None);
    assert_eq!(source_outcome(0x000206, Owner::LocalPlayer), None);
}
#[test]
fn poison_tick_publishes_the_stored_amount_on_return() {
    let mut memory = monster_scene();
    let mut state = CaptureState::new(Some(0));
    let mailbox = Mailbox::new();
    let mut frame = RawFrame::default();
    frame.r[0] = 0x9000;
    frame.r[13] = 0xcccc;
    // No tick this frame: the native function leaves work+0x5d66 at zero.
    assert!(state.enter(8, &frame, 0x8000, &memory));
    assert_eq!(state.leave(&frame, 0x8000, true, &memory, &mailbox), Some(0xcccc));
    assert!(mailbox.read(&mut Cursor::default()).is_none());
    memory.put(0x20000 + 0x5d64, 37 << 16);
    assert!(state.enter(8, &frame, 0x8000, &memory));
    assert_eq!(state.leave(&frame, 0x8000, true, &memory, &mailbox), Some(0xcccc));
    let record = only(&mailbox);
    assert_eq!((record.kind, record.monster, record.damage), (1, 0x9000, 37));
    assert_eq!(record.feedback[0].reserved, Source::Poison as u8);
    assert_eq!(record.position, Vec3 { x: 1.0, y: 2.0, z: 3.0 });
    assert_eq!(record.player, 0x3000);
}
#[test]
fn blast_and_mount_taps_read_their_native_amounts() {
    let mut memory = monster_scene();
    // FUN_00a3a078: *(monster+0x75ec)+100; blast table at +0x54, amount at +0xc.
    memory.put(0x9000 + 0x75ec, 0xc000);
    memory.region(0xc000, 0x100);
    memory.region(0xd000, 0x10);
    let mut state = CaptureState::new(Some(0));
    let mut frame = RawFrame::default();
    frame.r[0] = 0x9000;
    let mailbox = Mailbox::new();
    state.tap(9, &frame, 0, &memory, &mailbox);
    assert!(mailbox.read(&mut Cursor::default()).is_none(), "null blast table");
    memory.put(0xc000 + 100 + 0x54, 0xd000);
    memory.put(0xd00c, 120);
    state.tap(9, &frame, 0, &memory, &mailbox);
    let record = only(&mailbox);
    assert_eq!(record.damage, 120);
    assert_eq!(record.feedback[0].reserved, Source::Blast as u8);
    // Mount finisher: r4 is the amount and [sp+60] is monster+0x1428.
    let mailbox = Mailbox::new();
    memory.region(0xe000, 0x40);
    memory.put(0xe03c, 0x9000 + 0x1428);
    frame.r[4] = 350;
    state.tap(10, &frame, 0xe000, &memory, &mailbox);
    let record = only(&mailbox);
    assert_eq!((record.monster, record.damage), (0x9000, 350));
    assert_eq!(record.feedback[0].reserved, Source::Status as u8);
}
#[test]
fn remote_hits_are_published_for_accounting_but_not_for_bounces() {
    let mut memory = Fake::scene();
    // A second hunter in table slot 1 owns this direct hit.
    memory.region(0x2020, 4);
    memory.put(0x2020, 0x4000);
    memory.region(0x4000, 4);
    memory.put(0x700c, 0x4000);
    memory.region(0x5000, 12);
    let mut state = CaptureState::new(Some(0));
    let mailbox = Mailbox::new();
    let mut frame = RawFrame::default();
    frame.r[1] = 0x7000;
    frame.r[2] = 0x6000;
    frame.r[3] = 0x5000;
    assert!(state.enter(0, &frame, 0x9000, &memory));
    frame.r[0] = 0x6000;
    assert!(state.enter(1, &frame, 0x8f00, &memory));
    frame.r[0] = 55;
    state.leave(&frame, 0x8f00, true, &memory, &mailbox);
    state.leave(&frame, 0x9000, true, &memory, &mailbox);
    let record = only(&mailbox);
    assert_eq!((record.actor, record.damage), (Owner::RemotePlayer as u32, 55));
    assert_eq!(state.last_damage.serial, 0);
}
#[test]
fn status_is_always_visible() {
    let mut e = hit(1);
    e.owner = Owner::Unknown;
    e.source = Source::Status;
    assert!(visible(e, Settings::default()));
}
#[test]
fn mailbox_source_bytes_stay_fixed() {
    // capture writes `source as u8` and the consumer decodes these values.
    assert_eq!([Source::Attack as u8, Source::Monster as u8, Source::Object as u8], [0, 1, 2]);
    assert_eq!([Source::Status as u8, Source::Poison as u8, Source::Blast as u8], [4, 6, 7]);
}
#[test]
fn shared_settings_round_trip_and_reject_invalid() {
    let shared = SharedSettings::new();
    assert_eq!(shared.load(), Settings::default());
    for style in [Style::Wilds, Style::Classic, Style::Rise] {
        for preview in [Preview::Single, Preview::Burst, Preview::Multi] {
            let s = Settings { enabled: false, style, scale: 2.5, lifetime: 1.7, spread: 1.4, preview, random: true };
            assert!(shared.store(s));
            assert_eq!(shared.load(), s);
        }
    }
    let kept = shared.load();
    assert!(!shared.store(Settings { spread: 2.1, ..kept }));
    assert!(!shared.store(Settings { spread: f32::NAN, ..kept }));
    assert_eq!(shared.load(), kept);
}
#[test]
fn poison_is_gray_and_blast_uses_the_weak_point_color() {
    let mut e = hit(1);
    e.physical_hzv = 10;
    e.source = Source::Poison;
    assert_eq!(tint(e), Tint::Gray);
    e.source = Source::Blast;
    assert_eq!(tint(e), Tint::Weak);
    e.source = Source::Status;
    assert_eq!(tint(e), Tint::Weak);
    e.owner = Owner::Unknown;
    for source in [Source::Poison, Source::Blast, Source::Status] {
        e.source = source;
        assert!(visible(e, Settings::default()));
    }
}
#[test]
fn map_fired_shells_show_as_object_damage() {
    // Shell 0x8000 keeps secondary kind 2; its owner info at 0xa400 names
    // character 0xb000, the map's uStageShellOwner (type 9 at +0x1052).
    let mut memory = Fake::scene();
    memory.bytes.insert(0x7010, 2);
    memory.bytes.insert(0x706d, 8);
    memory.bytes.insert(0x706e, 2);
    memory.region(0x7070, 4);
    memory.put(0x7070, 0x8000);
    memory.region(0x8000, 0x1370);
    memory.put(0x8000 + 0x136c, 0xa400);
    memory.region(0xa400, 0x10);
    memory.put(0xa40c, 0xb000);
    memory.region(0xb000, 0x1053);
    memory.put(0xb00c, 1);
    assert_eq!(attack_owner(&memory, 0x7000), Owner::Unknown, "type 0 is not the map");
    memory.bytes.insert(0xb000 + 0x1052, 9);
    assert_eq!(attack_owner(&memory, 0x7000), Owner::Stage);
    assert_eq!(source_outcome(0x020802, Owner::Stage), Some(Source::Object));
    assert_eq!(source_outcome(0x020802, Owner::Unknown), None);
    memory.put(0xb00c, 0);
    assert_eq!(attack_owner(&memory, 0x7000), Owner::Unknown, "inactive owner");
}
// Five hits at one point: spread scales how far the later ones move, and 0 stacks them.
fn spread_offsets(spread: f32) -> Vec<Point> {
    let mut model = Model::default();
    model.reset(1);
    assert!(model.configure(Settings { spread, ..Settings::default() }));
    for serial in 1..=5 {
        assert!(model.capture(Event { position: None, ..hit(serial) }));
    }
    model.update(0.2, true);
    let view = View::screen(1280.0, 720.0).unwrap();
    let mut output = [DrawNumber::default(); 128];
    let count = layout_at(&model, &view, 0.2, &mut output, &mut Placement::default());
    assert_eq!(count, 5);
    output[..count].iter().map(|n| n.offset).collect()
}
#[test]
fn spread_scales_placement_offsets() {
    let one = spread_offsets(1.0);
    assert!(one.iter().any(|p| p.x != 0.0 || p.y != 0.0));
    assert!(spread_offsets(0.0).iter().all(|p| p.x == 0.0 && p.y == 0.0));
    let far = |v: &[Point]| v.iter().map(|p| p.x.abs() + p.y.abs()).fold(0.0, f32::max);
    assert!(far(&spread_offsets(0.5)) < far(&one));
    assert!(far(&spread_offsets(2.0)) > far(&one));
}
