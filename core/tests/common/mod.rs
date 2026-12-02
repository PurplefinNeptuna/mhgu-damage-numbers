//! Helpers the behavior, drawing and preview tests share: copied records and fake game memory.
#![allow(dead_code)]
use damage_numbers_core::{capture::*, mailbox::*, presentation::*, *};
use std::collections::BTreeMap;

pub fn hit(serial: u32) -> Event {
    Event {
        key: HitKey {
            epoch: 1,
            serial,
            target: 2,
            application: 0,
        },
        position: Some(Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.5,
        }),
        total_damage: 123,
        physical_hzv: 45,
        owner: Owner::LocalPlayer,
        captured_at: 0.1,
        ..Event::default()
    }
}
pub struct Fake {
    pub bytes: BTreeMap<u32, u8>,
}
impl Fake {
    pub fn new() -> Self {
        Self {
            bytes: BTreeMap::new(),
        }
    }
    pub fn region(&mut self, a: u32, n: usize) {
        for i in 0..n {
            self.bytes.insert(a + i as u32, 0);
        }
    }
    pub fn put(&mut self, a: u32, v: u32) {
        for (i, b) in v.to_le_bytes().iter().enumerate() {
            self.bytes.insert(a + i as u32, *b);
        }
    }
    pub fn scene() -> Self {
        let mut m = Self::new();
        m.region(0x188ca48, 4);
        m.put(0x188ca48, 0x1000);
        m.region(0x1885b58, 4);
        m.put(0x1885b58, 0x2000);
        m.region(0x1000, 0x34);
        m.region(0x2000, 0x2c);
        m.put(0x201c, 0x3000);
        m.region(0x3000, 0x3200);
        m.region(0x7000, 0xb8);
        m.put(0x700c, 0x3000);
        m.bytes.insert(0x706d, 1);
        m
    }
}
impl Memory for Fake {
    fn base(&self) -> u32 {
        0
    }
    fn tick(&self) -> u64 {
        100
    }
    fn readable(&self, a: u32, n: usize) -> bool {
        a != 0 && (0..n).all(|i| self.bytes.contains_key(&(a + i as u32)))
    }
    fn word(&self, a: u32) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|i| self.byte(a + i as u32)))
    }
    fn byte(&self, a: u32) -> u8 {
        self.bytes.get(&a).copied().unwrap_or(0)
    }
    fn copy(&self, a: u32, out: &mut [u8]) -> bool {
        if !self.readable(a, out.len()) {
            return false;
        }
        for (i, b) in out.iter_mut().enumerate() {
            *b = self.byte(a + i as u32);
        }
        true
    }
}
pub fn draw(position: Option<Vec3>, view: &View, style: Style) -> DrawNumber {
    try_draw(position, view, style).expect("one number")
}
pub fn try_draw(position: Option<Vec3>, view: &View, style: Style) -> Option<DrawNumber> {
    let mut model = Model::default();
    model.reset(1);
    model.configure(Settings {
        style,
        ..Settings::default()
    });
    assert!(model.capture(Event {
        position,
        critical: Critical::Positive,
        ..hit(1)
    }));
    model.update(0.2, true);
    let mut output = [DrawNumber::default(); 128];
    let count = layout_at(&model, view, 0.2, &mut output, &mut Placement::default());
    (count == 1).then_some(output[0])
}
pub fn layout_at(
    model: &Model,
    view: &View,
    now: f32,
    output: &mut [DrawNumber; 128],
    placement: &mut Placement,
) -> usize {
    layout(model, view, now, output, placement, |text, pixels, _| {
        let width = text.iter().take_while(|&&n| n != 0).count() as f32 * pixels * 0.55;
        Some(TextMetrics {
            advance: width,
            ink: Rect {
                left: 0.0,
                top: 0.0,
                right: width,
                bottom: pixels,
            },
        })
    })
}
// A monster at 0x9000 whose work block (+0x1428) is 0x20000, rooted at (1, 2, 3).
pub fn monster_scene() -> Fake {
    let mut m = Fake::scene();
    m.region(0x9000, 0x7600);
    m.put(0x9000 + 0x1428, 0x20000);
    m.region(0x20000, 0x5e10);
    for (i, v) in [1.0f32, 2.0, 3.0].into_iter().enumerate() {
        m.put(0x20040 + 4 * i as u32, v.to_bits());
    }
    m
}
pub fn only(mailbox: &Mailbox) -> Record {
    let mut cursor = Cursor::default();
    let record = mailbox.read(&mut cursor).expect("one record");
    assert!(mailbox.read(&mut cursor).is_none());
    record
}
