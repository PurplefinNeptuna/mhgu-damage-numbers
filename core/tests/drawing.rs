//! Projection and placement of numbers on screen, with copied views and fake game memory.
use damage_numbers_core::{capture::*, presentation::*, *};
mod common;
use common::*;

#[test]
fn native_projection_preserves_positions_across_display_scales() {
    // Row-vector rotation/translation gives (-0.1, 0.1, 0.6, 1), then
    // perspective gives (-0.2, 0.3, 0.6, 1.6). Reversing matrix order differs.
    let view = [
        0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0.2, -0.1, 0.2, 1.,
    ];
    let projection = [
        2., 0., 0., 0., 0., 3., 0., 0., 0., 0., 1., 1., 0., 0., 0., 1.,
    ];
    for rect in [[0, 0, 1280, 720], [0, 0, 1920, 1080]] {
        for (width, height) in [(1280., 720.), (1600., 900.), (1920., 1080.), (2560., 1440.)] {
            let camera = native_camera(&view, &projection, rect, width, height).unwrap();
            let point = project(
                Vec3 {
                    x: 0.2,
                    y: 0.3,
                    z: 0.4,
                },
                &camera,
            )
            .unwrap();
            assert!((point.x / width - 0.4375).abs() < 0.00001);
            assert!((point.y / height - 0.40625).abs() < 0.00001);
        }
    }
}
#[test]
fn projection_shape_places_a_letterboxed_or_stretched_picture() {
    let identity = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    // A 20:9 perspective as main+0x7c617c builds it: [0] = [5] / aspect.
    let wide = |aspect: f32| [1. / aspect, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    let center = Vec3 { x: 0., y: 0., z: 0.5 };
    let right = Vec3 { x: 1., y: 0., z: 0.5 };
    // A 2400x1080 picture with bars inside a 2400x1350 (16:9) overlay.
    let p = wide(20. / 9.);
    let v = native_camera(&identity, &p, [0, 0, 1920, 864], 2400., 1350.).unwrap();
    assert!((v.y - 135.).abs() < 0.01 && (v.height - 1080.).abs() < 0.01 && v.x == 0. && v.width == 2400.);
    assert_eq!(project(center, &v), Some(Point { x: 1200., y: 675. }));
    // A 16:9 picture with bars at the sides of a 2400x1080 overlay.
    let p = wide(16. / 9.);
    let v = native_camera(&identity, &p, [0, 0, 1280, 720], 2400., 1080.).unwrap();
    assert!((v.x - 240.).abs() < 0.01 && (v.width - 1920.).abs() < 0.01);
    let edge = project(Vec3 { x: 16. / 9., ..right }, &v).unwrap();
    assert!((edge.x - 2160.).abs() < 0.01);
    // A window resized to 21:9: the viewport keeps its 16:9 size, the projection the window's shape.
    let p = wide(21. / 9.);
    let v = native_camera(&identity, &p, [0, 0, 1920, 1080], 2520., 1080.).unwrap();
    assert!(v.x.abs() < 0.01 && (v.width - 2520.).abs() < 0.01);
    // A shape matching neither the viewport nor the display, or a degenerate one, is refused.
    assert!(native_camera(&identity, &wide(4. / 3.), [0, 0, 1280, 720], 2400., 1080.).is_none());
    let mut flat = identity;
    flat[0] = 0.;
    assert!(native_camera(&identity, &flat, [0, 0, 1280, 720], 2400., 1080.).is_none());
    // A matching viewport keeps the whole display whatever the projection says.
    let v = native_camera(&identity, &identity, [0, 0, 1280, 720], 1920., 1080.).unwrap();
    assert!(v.x == 0. && v.y == 0. && v.width == 1920. && v.height == 1080.);
}
#[test]
fn an_upscalers_projection_jitter_does_not_move_a_number() {
    let identity = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    let mut perspective = [1.0, 0., 0., 0., 0., 1.7777778, 0., 0., 0., 0., 1., 1., 0., 0., 0., 0.];
    let point = Vec3 { x: 0.3, y: -0.2, z: 2.0 };
    let still = project(point, &native_camera(&identity, &perspective, [0, 0, 1920, 1080], 1920., 1080.).unwrap());
    // FSR's jitter: half a render pixel each way, in NDC.
    (perspective[8], perspective[9]) = (-1.0 / 1920.0, 1.0 / 1080.0);
    let jittered = project(point, &native_camera(&identity, &perspective, [0, 0, 1920, 1080], 1920., 1080.).unwrap());
    assert!(still.is_some());
    assert_eq!(still, jittered);
}
#[test]
fn applied_crop_is_checked_and_recopied_across_mode_changes() {
    let renderer = 0x1000;
    let mut memory = Fake::new();
    memory.region(renderer + 0xb0, 16);
    // Requested dimensions can differ from the crop that has actually been applied.
    memory.put(renderer + 0xb0, 9999);
    memory.put(renderer + 0xb4, 9999);
    for size in [[1280, 720], [1920, 1080], [1280, 720], [1600, 900]] {
        memory.put(renderer + 0xb8, size[0]);
        memory.put(renderer + 0xbc, size[1]);
        assert_eq!(visible_size(&memory, renderer, 1920., 1080.), Some(size.map(|n| n as f32)));
    }
    for size in [[0, 720], [1280, 0], [u32::MAX, 720], [1280, u32::MAX], [1921, 1080], [1920, 1081]] {
        memory.put(renderer + 0xb8, size[0]);
        memory.put(renderer + 0xbc, size[1]);
        assert!(visible_size(&memory, renderer, 1920., 1080.).is_none());
    }
    memory.put(renderer + 0xb8, 1280);
    memory.put(renderer + 0xbc, 720);
    for backing in [[0., 1080.], [-1., 1080.], [1920., f32::NAN], [f32::INFINITY, 1080.]] {
        assert!(visible_size(&memory, renderer, backing[0], backing[1]).is_none());
    }
    assert!(visible_size(&memory, 0, 1920., 1080.).is_none());
    assert!(visible_size(&memory, u32::MAX - 0xb8, 1920., 1080.).is_none());
    memory.bytes.remove(&(renderer + 0xbf));
    assert!(visible_size(&memory, renderer, 1920., 1080.).is_none());
}
#[test]
fn crop_drives_projection_fallback_and_all_style_geometry() {
    let renderer = 0x1000;
    let mut memory = Fake::new();
    memory.region(renderer + 0xb8, 8);
    let identity = [1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.];
    let point = Vec3 { x: 0., y: 0., z: 0.5 };
    // Reproduce the old lower-right center when the backing size is used in handheld.
    let wrong = native_camera(&identity, &identity, [0,0,1280,720], 1920., 1080.).unwrap();
    assert_eq!(project(point, &wrong), Some(Point { x: 960., y: 540. }));
    for (width, height) in [(1280,720), (1920,1080), (1600,900), (1280,720)] {
        memory.put(renderer + 0xb8, width);
        memory.put(renderer + 0xbc, height);
        let [w,h] = visible_size(&memory, renderer, 1920., 1080.).unwrap();
        let screen = View::screen(w,h).unwrap();
        for rect in [[0,0,1280,720], [0,0,1920,1080]] {
            let view = native_camera(&identity, &identity, rect, w,h).unwrap();
            assert_eq!(project(point, &view), Some(Point { x: w/2., y: h/2. }));
            for style in [Style::Wilds, Style::Rise, Style::Classic] {
                let projected = draw(Some(point), &view, style);
                let fallback = draw(None, &screen, style);
                let reference = draw(Some(point), &View { world_to_clip: identity, ..screen }, style);
                assert_eq!(projected.position, fallback.position);
                assert_eq!(projected.position, reference.position);
                assert_eq!(projected.pixels, reference.pixels);
                assert_eq!(projected.reserve, reference.reserve);
                assert_eq!(projected.slash.origin, reference.slash.origin);
                assert_eq!(projected.slash.clip, reference.slash.clip);
            }
        }
    }
}
#[test]
fn unavailable_projection_uses_screen_center_and_out_of_view_hits_stay_hidden() {
    let id = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    for (width, height) in [(1280., 720.), (1600., 900.), (1920., 1080.)] {
        let camera = native_camera(&id, &id, [0, 0, 1280, 720], width, height).unwrap();
        let no_camera = View::screen(width, height).unwrap();
        for style in [Style::Wilds, Style::Rise, Style::Classic] {
            let center = draw(None, &camera, style);
            assert!((center.position.x + center.advance * 0.5 - width * 0.5).abs() < 1.0);
            assert!((center.position.y - height * 0.5).abs() < height * 0.1);
            for position in [
                Vec3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.5,
                },
                Vec3 {
                    x: 0.0,
                    y: -2.0,
                    z: 0.5,
                },
                Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
                Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 2.0,
                },
            ] {
                assert!(try_draw(Some(position), &camera, style).is_none());
            }
            let fallback = draw(hit(1).position, &no_camera, style);
            assert_eq!(fallback.position, center.position);
            let mut invalid = camera;
            invalid.world_to_clip[0] = f32::NAN;
            assert_eq!(
                draw(hit(1).position, &invalid, style).position,
                center.position
            );
            let mut behind = camera;
            behind.world_to_clip[15] = -1.0;
            assert!(try_draw(hit(1).position, &behind, style).is_none());
        }
    }
    for (width, height) in [
        (0.0, 720.0),
        (1280.0, -1.0),
        (f32::NAN, 900.0),
        (1600.0, f32::INFINITY),
    ] {
        assert!(View::screen(width, height).is_none());
    }
    assert!(!visible(
        Event {
            position: Some(Vec3 {
                x: f32::NAN,
                y: 0.0,
                z: 0.0
            }),
            ..hit(1)
        },
        Settings::default()
    ));
}
#[test]
fn out_of_view_hit_appears_when_the_camera_turns_to_it() {
    let id = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let camera = native_camera(&id, &id, [0, 0, 1280, 720], 1280., 720.).unwrap();
    let mut model = Model::default();
    model.reset(1);
    assert!(model.capture(Event {
        position: Some(Vec3 { x: 2.0, y: 0.0, z: 0.5 }),
        ..hit(1)
    }));
    model.update(0.2, true);
    let mut output = [DrawNumber::default(); 128];
    let mut placement = Placement::default();
    assert_eq!(layout_at(&model, &camera, 0.2, &mut output, &mut placement), 0);
    // Shifting clip x by -2 brings the same world point to the screen center.
    let mut turned = camera;
    turned.world_to_clip[3] = -2.0;
    assert_eq!(layout_at(&model, &turned, 0.3, &mut output, &mut placement), 1);
    let center = draw(None, &camera, Settings::default().style);
    assert!((output[0].position.x + output[0].advance * 0.5 - 640.0).abs() < 1.0);
    assert!(output[0].position.y < center.position.y + 720.0 * 0.1);
}
