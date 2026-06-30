use std::collections::HashMap;

use super::coord::GridPos;
use super::entity::{EntityId, EntityInstance, EntityType};
use super::grid::{FLOOR, Grid, TileDef, TileId};

#[derive(Debug, Clone)]
pub(crate) struct Room {
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) terrain: Grid,
    pub(super) entities: HashMap<EntityId, EntityInstance>,
    pub(super) blocking: HashMap<GridPos, EntityId>,
    pub(super) overlays: HashMap<GridPos, Vec<EntityId>>,
}

impl Room {
    pub(crate) fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            terrain: Grid::new(width, height, FLOOR),
            entities: HashMap::new(),
            blocking: HashMap::new(),
            overlays: HashMap::new(),
        }
    }

    pub(crate) fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    pub(crate) fn in_bounds(&self, pos: GridPos) -> bool {
        self.terrain.in_bounds(pos)
    }

    pub(crate) fn entities(&self) -> impl Iterator<Item = (EntityId, &EntityInstance)> + '_ {
        self.entities.iter().map(|(&id, entity)| (id, entity))
    }

    pub(crate) fn terrain_cells(&self) -> impl Iterator<Item = TileId> + '_ {
        self.terrain.cells().iter().copied()
    }

    pub(crate) fn set_tile(&mut self, pos: GridPos, tile: TileId) -> Result<(), String> {
        self.terrain.set(pos, tile)
    }

    pub(crate) fn terrain_blocks(&self, pos: GridPos, tile_defs: &[TileDef]) -> bool {
        self.terrain
            .tile(pos)
            .and_then(|tile| tile_defs.get(tile))
            .map(|def| def.blocks)
            .unwrap_or(true)
    }

    pub(crate) fn blocking_at(&self, pos: GridPos) -> Option<EntityId> {
        self.blocking.get(&pos).copied()
    }

    pub(crate) fn overlays_at(&self, pos: GridPos) -> Vec<EntityId> {
        self.overlays.get(&pos).cloned().unwrap_or_default()
    }

    pub(super) fn add_entity(
        &mut self,
        id: EntityId,
        entity: EntityInstance,
        types: &[EntityType],
    ) -> Result<(), String> {
        if !self.terrain.in_bounds(entity.pos) {
            return Err(format!("entity {id} outside room at {:?}", entity.pos));
        }
        if self.entities.insert(id, entity).is_some() {
            return Err(format!("duplicate entity id {id}"));
        }
        if let Err(error) = self.rebuild_indices(types) {
            self.entities.remove(&id);
            let _ = self.rebuild_indices(types);
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn remove_entity(
        &mut self,
        id: EntityId,
        types: &[EntityType],
    ) -> Option<EntityInstance> {
        let entity = self.entities.remove(&id)?;
        let _ = self.rebuild_indices(types);
        Some(entity)
    }

    pub(super) fn rebuild_indices(&mut self, types: &[EntityType]) -> Result<(), String> {
        self.blocking.clear();
        self.overlays.clear();
        for (&id, entity) in &self.entities {
            if !self.terrain.in_bounds(entity.pos) {
                return Err(format!("entity {id} outside room at {:?}", entity.pos));
            }
            if entity.blocks(types)
                && let Some(other) = self.blocking.insert(entity.pos, id)
            {
                return Err(format!(
                    "multiple blocking entities at {:?}: {other} and {id}",
                    entity.pos
                ));
            }
            if entity.overlays(types) {
                self.overlays.entry(entity.pos).or_default().push(id);
            }
        }
        Ok(())
    }
}
