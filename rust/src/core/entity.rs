use super::coord::GridPos;

pub(crate) type EntityId = usize;
pub(crate) type EntityTypeId = usize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DoorMode {
    Permanent { key_id: String },
    PressureHeld { link_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EntityTypeKind {
    Player,
    Block {
        pushable: bool,
    },
    Key {
        key_id: String,
    },
    Door {
        mode: DoorMode,
        initially_open: bool,
    },
    Button {
        link_id: String,
    },
    ExitMarker,
}

impl EntityTypeKind {
    pub(crate) fn block() -> Self {
        Self::Block { pushable: true }
    }

    pub(crate) fn key(key_id: &str) -> Self {
        Self::Key {
            key_id: key_id.to_owned(),
        }
    }

    pub(crate) fn permanent_door(key_id: &str) -> Self {
        Self::Door {
            mode: DoorMode::Permanent {
                key_id: key_id.to_owned(),
            },
            initially_open: false,
        }
    }

    pub(crate) fn pressure_door(link_id: &str) -> Self {
        Self::Door {
            mode: DoorMode::PressureHeld {
                link_id: link_id.to_owned(),
            },
            initially_open: false,
        }
    }

    pub(crate) fn button(link_id: &str) -> Self {
        Self::Button {
            link_id: link_id.to_owned(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct EntityType {
    pub(super) kind: EntityTypeKind,
}

impl EntityType {
    pub(crate) fn kind(&self) -> &EntityTypeKind {
        &self.kind
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntityState {
    Player,
    Block,
    Key { collected: bool },
    Door { open: bool },
    Button { pressed: bool },
    ExitMarker,
}

impl EntityState {
    pub(super) fn for_type(kind: &EntityTypeKind) -> Self {
        match kind {
            EntityTypeKind::Player => Self::Player,
            EntityTypeKind::Block { .. } => Self::Block,
            EntityTypeKind::Key { .. } => Self::Key { collected: false },
            EntityTypeKind::Door { initially_open, .. } => Self::Door {
                open: *initially_open,
            },
            EntityTypeKind::Button { .. } => Self::Button { pressed: false },
            EntityTypeKind::ExitMarker => Self::ExitMarker,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct EntityInstance {
    pub(super) type_id: EntityTypeId,
    pub(super) pos: GridPos,
    pub(super) state: EntityState,
}

impl EntityInstance {
    pub(crate) fn type_id(&self) -> EntityTypeId {
        self.type_id
    }

    pub(crate) fn pos(&self) -> GridPos {
        self.pos
    }

    pub(crate) fn state(&self) -> EntityState {
        self.state
    }

    pub(super) fn blocks(&self, types: &[EntityType]) -> bool {
        match (&types[self.type_id].kind, self.state) {
            (EntityTypeKind::Player, _) | (EntityTypeKind::Block { .. }, _) => true,
            (EntityTypeKind::Door { .. }, EntityState::Door { open }) => !open,
            _ => false,
        }
    }

    pub(super) fn overlays(&self, types: &[EntityType]) -> bool {
        match (&types[self.type_id].kind, self.state) {
            (EntityTypeKind::Button { .. }, _) | (EntityTypeKind::ExitMarker, _) => true,
            (EntityTypeKind::Key { .. }, EntityState::Key { collected }) => !collected,
            _ => false,
        }
    }
}
