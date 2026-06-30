use std::collections::HashMap;

use super::coord::{GridPos, RoomCoord};
use super::entity::{
    EntityId, EntityInstance, EntityState, EntityType, EntityTypeId, EntityTypeKind,
};
use super::grid::{TileDef, TileId, default_tile_defs};
use super::room::Room;

#[derive(Debug, Clone)]
pub(crate) struct World {
    pub(super) tile_defs: Vec<TileDef>,
    pub(super) rooms: HashMap<RoomCoord, Room>,
    pub(super) current_room: RoomCoord,
    pub(super) inventory: HashMap<String, u32>,
    pub(super) complete: bool,
    pub(super) next_entity_id: EntityId,
    pub(super) entity_types: Vec<EntityType>,
    pub(super) player_id: Option<EntityId>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub(crate) fn new() -> Self {
        Self {
            tile_defs: default_tile_defs(),
            rooms: HashMap::new(),
            current_room: RoomCoord::new(0, 0),
            inventory: HashMap::new(),
            complete: false,
            next_entity_id: 1,
            entity_types: Vec::new(),
            player_id: None,
        }
    }

    pub(crate) fn add_room(&mut self, coord: RoomCoord, room: Room) -> Result<(), String> {
        if self.rooms.insert(coord, room).is_some() {
            return Err(format!("duplicate room at {coord:?}"));
        }
        Ok(())
    }

    pub(crate) fn define_type(&mut self, kind: EntityTypeKind) -> EntityTypeId {
        let id = self.entity_types.len();
        self.entity_types.push(EntityType { kind });
        id
    }

    pub(crate) fn spawn(
        &mut self,
        room_coord: RoomCoord,
        pos: GridPos,
        kind: EntityTypeKind,
    ) -> Result<EntityId, String> {
        let type_id = self.define_type(kind);
        self.spawn_type(room_coord, pos, type_id)
    }

    pub(crate) fn spawn_type(
        &mut self,
        room_coord: RoomCoord,
        pos: GridPos,
        type_id: EntityTypeId,
    ) -> Result<EntityId, String> {
        let kind = self
            .entity_types
            .get(type_id)
            .ok_or_else(|| format!("missing entity type {type_id}"))?
            .kind
            .clone();
        if matches!(kind, EntityTypeKind::Player) && self.player_id.is_some() {
            return Err("duplicate player start".to_owned());
        }
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        let entity = EntityInstance {
            type_id,
            pos,
            state: EntityState::for_type(&kind),
        };
        self.rooms
            .get_mut(&room_coord)
            .ok_or_else(|| format!("missing room {room_coord:?}"))?
            .add_entity(id, entity, &self.entity_types)?;
        if matches!(kind, EntityTypeKind::Player) {
            self.player_id = Some(id);
            self.current_room = room_coord;
        }
        Ok(id)
    }

    pub(crate) fn current_room_coord(&self) -> RoomCoord {
        self.current_room
    }

    pub(crate) fn player_pos(&self) -> Option<GridPos> {
        self.player_id
            .and_then(|id| self.rooms.get(&self.current_room)?.entities.get(&id))
            .map(|entity| entity.pos)
    }

    #[cfg(test)]
    pub(crate) fn entity_pos(&self, room: RoomCoord, id: EntityId) -> Option<GridPos> {
        self.rooms
            .get(&room)?
            .entities
            .get(&id)
            .map(|entity| entity.pos)
    }

    pub(crate) fn key_count(&self, key_id: &str) -> u32 {
        self.inventory.get(key_id).copied().unwrap_or(0)
    }

    pub(crate) fn is_complete(&self) -> bool {
        self.complete
    }

    #[cfg(test)]
    pub(crate) fn is_door_open(&self, room: RoomCoord, id: EntityId) -> bool {
        matches!(
            self.rooms
                .get(&room)
                .and_then(|room| room.entities.get(&id))
                .map(|entity| entity.state),
            Some(EntityState::Door { open: true })
        )
    }
    pub(crate) fn rooms(&self) -> impl Iterator<Item = (RoomCoord, &Room)> + '_ {
        self.rooms.iter().map(|(&coord, room)| (coord, room))
    }

    pub(crate) fn room(&self, coord: RoomCoord) -> Option<&Room> {
        self.rooms.get(&coord)
    }

    #[cfg(test)]
    pub(crate) fn room_count(&self) -> usize {
        self.rooms.len()
    }

    pub(crate) fn set_tile(
        &mut self,
        room_coord: RoomCoord,
        pos: GridPos,
        tile: TileId,
    ) -> Result<(), String> {
        self.rooms
            .get_mut(&room_coord)
            .ok_or_else(|| format!("missing room {room_coord:?}"))?
            .set_tile(pos, tile)
    }

    pub(crate) fn tile_defs(&self) -> &[TileDef] {
        &self.tile_defs
    }

    pub(crate) fn entity_types(&self) -> &[EntityType] {
        &self.entity_types
    }

    pub(crate) fn inventory(&self) -> &HashMap<String, u32> {
        &self.inventory
    }
}
