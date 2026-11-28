use crate::core::Registry;

pub struct CommandContext<'a> {
    pub registry: &'a Registry,
}
