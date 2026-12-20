//! 40464 game_script_util functors. Update and PostUpdate read the entity
//! at +20 and +18. HandleEvent's inner _Do_call also has a vtable now.
pub const UPDATE_ENTITY: usize = 0x20;
pub const POST_UPDATE_ENTITY: usize = 0x18;
pub const EVENT_ENTITY: usize = 0x28;
pub const EVENT_SEED: usize = 0x30;
