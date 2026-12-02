//! The saved register frame, the published record and the memory reads the adapters share.
use super::*;

/// gateway.S saves all general and VFP registers before calling Rust. Keep these offsets exact.
// Offsets are bytes from the saved frame pointer: scratch 0..8, CPSR 8,
// FPSCR 12, d16..d31 at 16, d0..d15 at 144, and GPRs at 272.
// r[0..13] holds r0..r12; r[13] holds LR, not the native SP register.
// The native entry SP is frame address + 328; stack arguments start there.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawFrame {
    pub target: u32,
    pub spare: u32,
    pub cpsr: u32,
    pub fpscr: u32,
    pub high_d: [u64; 16],
    pub low_d: [u64; 16],
    pub r: [u32; 14],
}
impl Default for RawFrame {
    fn default() -> Self {
        Self {
            target: 0,
            spare: 0,
            cpsr: 0,
            fpscr: 0,
            high_d: [0; 16],
            low_d: [0; 16],
            r: [0; 14],
        }
    }
}
const _: () = assert!(core::mem::size_of::<RawFrame>() == 328);
const _: () = assert!(core::mem::offset_of!(RawFrame, r) == 272);
const _: () = assert!(core::mem::offset_of!(RawFrame, low_d) == 144);
// Snapshot of one of the player's two attack-feedback entries. Capture copies
// both entries because bounce matching must select the single active one.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Feedback {
    pub attack: u32,
    pub flags: u32,
    pub active: u8,
    pub effect: u8,
    pub critical: u8,
    pub reserved: u8,
}
/// Integer identities are copied evidence only; the consumer never follows their addresses.
// The mailbox payload is tagged by kind: 1 damage, 2 bounce feedback,
// 3 camera. Each variant uses the same numeric-only storage; unused fields
// stay zero. Interpret overloaded fields only inside the matching kind arm.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Record {
    pub kind: u32,
    pub serial: u32,
    pub actor: u32,
    pub attack: u32,
    pub monster: u32,
    pub flags: u32,
    pub damage_type: u32,
    pub part: u32,
    pub critical: u32,
    pub effect: u32,
    pub damage: i32,
    pub hzv: i32,
    pub position: Vec3,
    pub view: [f32; 16],
    pub projection: [f32; 16],
    pub rect: [i32; 4],
    pub feedback: [Feedback; 2],
    pub attack_counter: u32,
    pub source_tags: u32,
    pub player: u32,
    pub tick: u64,
}
const _: () = assert!(core::mem::size_of::<Record>() == 248);
const _: () = assert!(core::mem::offset_of!(Record, tick) == 240);
const _: () = assert!(core::mem::offset_of!(Record, position) == 48);
const _: () = assert!(core::mem::offset_of!(Record, feedback) == 204);
/// The integration must check mappings and copy values, never return a reference into game memory.
pub trait Memory {
    fn base(&self) -> u32;
    fn readable(&self, address: u32, bytes: usize) -> bool;
    fn word(&self, address: u32) -> u32;
    fn byte(&self, address: u32) -> u8;
    fn copy(&self, address: u32, out: &mut [u8]) -> bool;
    fn tick(&self) -> u64;
    // Offsets are relative to main .text, not absolute emulator addresses.
    // A cell contains a game pointer; it must be checked again before dereferencing.
    fn cell(&self, offset: u32) -> u32 {
        let address = self.base().wrapping_add(offset);
        if self.readable(address, 4) {
            self.word(address)
        } else {
            0
        }
    }
    // The session's +0x30 slot index selects one of four hunter pointers at
    // player_table +0x1c. Missing globals or an index outside 0..4 mean no player.
    fn local_player(&self) -> u32 {
        let session = self.cell(0x188ca48);
        let table = self.cell(0x1885b58);
        if !self.readable(session, 0x34) || !self.readable(table, 0x2c) {
            return 0;
        }
        let index = self.word(session + 0x30);
        if index >= 4 {
            return 0;
        }
        let player = self.word(table + 0x1c + 4 * index);
        if self.readable(player, 4) { player } else { 0 }
    }
}
