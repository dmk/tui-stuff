use crate::state::GameState;

#[derive(Clone, Debug)]
pub enum Effect {
    Dispatch(crate::action::Action),
    Save(Box<GameState>),
    Load,
    Exit,
}
