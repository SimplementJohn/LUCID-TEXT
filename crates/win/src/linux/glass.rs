//! Only Windows has HyperGlass.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glass {
    pub frost: u8,
    pub tint: u8,
    pub refraction: u8,
    pub saturation: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    Starting,
    Running,
    Failed,
}

pub fn state(_: isize) -> State {
    State::Off
}

pub fn attach(_: isize, _: bool, _: Glass) {}

pub fn detach(_: isize) {}
