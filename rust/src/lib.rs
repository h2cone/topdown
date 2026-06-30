use std::collections::{HashMap, HashSet};

use godot::classes::{FileAccess, INode2D, InputEvent, InputEventKey, Label, Node2D};
use godot::global::Key;
use godot::prelude::*;
use serde_json::Value;

struct MyExtension;

#[gdextension]
unsafe impl ExtensionLibrary for MyExtension {}

const WORLD_PATH: &str = "res://pipeline/ldtk/tilemap.ldtk";
const CELL: f32 = 48.0;
const ENTITY_SIZE: f32 = CELL * 0.68;
const STATUS_STRIP: f32 = 32.0;
const ANIMATION_SECONDS: f32 = 0.12;

pub const FLOOR: TileId = 0;
pub const WALL: TileId = 1;
pub type TileId = usize;
pub type EntityId = usize;
pub type EntityTypeId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GridPos {
    pub x: i32,
    pub y: i32,
}

impl GridPos {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn step(self, dir: Dir) -> Self {
        match dir {
            Dir::Up => Self::new(self.x, self.y - 1),
            Dir::Down => Self::new(self.x, self.y + 1),
            Dir::Left => Self::new(self.x - 1, self.y),
            Dir::Right => Self::new(self.x + 1, self.y),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RoomCoord {
    pub x: i32,
    pub y: i32,
}

impl RoomCoord {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn step(self, dir: Dir) -> Self {
        match dir {
            Dir::Up => Self::new(self.x, self.y - 1),
            Dir::Down => Self::new(self.x, self.y + 1),
            Dir::Left => Self::new(self.x - 1, self.y),
            Dir::Right => Self::new(self.x + 1, self.y),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    fn entry_pos(self, room: &Room, from: GridPos) -> GridPos {
        match self {
            Dir::Up => GridPos::new(from.x, room.height - 1),
            Dir::Down => GridPos::new(from.x, 0),
            Dir::Left => GridPos::new(room.width - 1, from.y),
            Dir::Right => GridPos::new(0, from.y),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveCommand {
    pub dir: Dir,
}

#[derive(Debug, Clone)]
pub struct TileDef {
    pub blocks: bool,
}

fn default_tile_defs() -> Vec<TileDef> {
    vec![TileDef { blocks: false }, TileDef { blocks: true }]
}

#[derive(Debug, Clone)]
pub struct Grid {
    width: i32,
    height: i32,
    cells: Vec<TileId>,
}

impl Grid {
    pub fn new(width: i32, height: i32, fill: TileId) -> Self {
        assert!(width > 0 && height > 0);
        Self {
            width,
            height,
            cells: vec![fill; (width * height) as usize],
        }
    }

    pub fn in_bounds(&self, pos: GridPos) -> bool {
        pos.x >= 0 && pos.y >= 0 && pos.x < self.width && pos.y < self.height
    }

    pub fn set(&mut self, pos: GridPos, tile: TileId) -> Result<(), String> {
        let i = self.index(pos)?;
        self.cells[i] = tile;
        Ok(())
    }

    pub fn tile(&self, pos: GridPos) -> Option<TileId> {
        self.index(pos).ok().map(|i| self.cells[i])
    }

    fn index(&self, pos: GridPos) -> Result<usize, String> {
        if self.in_bounds(pos) {
            Ok((pos.y * self.width + pos.x) as usize)
        } else {
            Err(format!("position out of bounds: {pos:?}"))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoorMode {
    Permanent { key_id: String },
    PressureHeld { link_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityTypeKind {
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
    pub fn block() -> Self {
        Self::Block { pushable: true }
    }

    pub fn key(key_id: &str) -> Self {
        Self::Key {
            key_id: key_id.to_owned(),
        }
    }

    pub fn permanent_door(key_id: &str) -> Self {
        Self::Door {
            mode: DoorMode::Permanent {
                key_id: key_id.to_owned(),
            },
            initially_open: false,
        }
    }

    pub fn pressure_door(link_id: &str) -> Self {
        Self::Door {
            mode: DoorMode::PressureHeld {
                link_id: link_id.to_owned(),
            },
            initially_open: false,
        }
    }

    pub fn button(link_id: &str) -> Self {
        Self::Button {
            link_id: link_id.to_owned(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EntityType {
    pub kind: EntityTypeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityState {
    Player,
    Block,
    Key { collected: bool },
    Door { open: bool },
    Button { pressed: bool },
    ExitMarker,
}

impl EntityState {
    fn for_type(kind: &EntityTypeKind) -> Self {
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
pub struct EntityInstance {
    pub type_id: EntityTypeId,
    pub pos: GridPos,
    pub state: EntityState,
}

impl EntityInstance {
    fn blocks(&self, types: &[EntityType]) -> bool {
        match (&types[self.type_id].kind, self.state) {
            (EntityTypeKind::Player, _) | (EntityTypeKind::Block { .. }, _) => true,
            (EntityTypeKind::Door { .. }, EntityState::Door { open }) => !open,
            _ => false,
        }
    }

    fn overlays(&self, types: &[EntityType]) -> bool {
        match (&types[self.type_id].kind, self.state) {
            (EntityTypeKind::Button { .. }, _) | (EntityTypeKind::ExitMarker, _) => true,
            (EntityTypeKind::Key { .. }, EntityState::Key { collected }) => !collected,
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Room {
    pub width: i32,
    pub height: i32,
    terrain: Grid,
    entities: HashMap<EntityId, EntityInstance>,
    blocking: HashMap<GridPos, EntityId>,
    overlays: HashMap<GridPos, Vec<EntityId>>,
}

impl Room {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            terrain: Grid::new(width, height, FLOOR),
            entities: HashMap::new(),
            blocking: HashMap::new(),
            overlays: HashMap::new(),
        }
    }

    pub fn set_tile(&mut self, pos: GridPos, tile: TileId) -> Result<(), String> {
        self.terrain.set(pos, tile)
    }

    pub fn terrain_blocks(&self, pos: GridPos, tile_defs: &[TileDef]) -> bool {
        self.terrain
            .tile(pos)
            .and_then(|tile| tile_defs.get(tile))
            .map(|def| def.blocks)
            .unwrap_or(true)
    }

    pub fn blocking_at(&self, pos: GridPos) -> Option<EntityId> {
        self.blocking.get(&pos).copied()
    }

    pub fn overlays_at(&self, pos: GridPos) -> Vec<EntityId> {
        self.overlays.get(&pos).cloned().unwrap_or_default()
    }

    fn add_entity(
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

    fn remove_entity(&mut self, id: EntityId, types: &[EntityType]) -> Option<EntityInstance> {
        let entity = self.entities.remove(&id)?;
        let _ = self.rebuild_indices(types);
        Some(entity)
    }

    fn rebuild_indices(&mut self, types: &[EntityType]) -> Result<(), String> {
        self.blocking.clear();
        self.overlays.clear();
        for (&id, entity) in &self.entities {
            if !self.terrain.in_bounds(entity.pos) {
                return Err(format!("entity {id} outside room at {:?}", entity.pos));
            }
            if entity.blocks(types) {
                if let Some(other) = self.blocking.insert(entity.pos, id) {
                    return Err(format!(
                        "multiple blocking entities at {:?}: {other} and {id}",
                        entity.pos
                    ));
                }
            }
            if entity.overlays(types) {
                self.overlays.entry(entity.pos).or_default().push(id);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowState {
    AwaitingInput,
    ResolvingTurn,
    AnimatingStep,
    RoomTransition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityMove {
    pub entity_id: EntityId,
    pub from_room: RoomCoord,
    pub to_room: RoomCoord,
    pub from: GridPos,
    pub to: GridPos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryChange {
    pub key_id: String,
    pub delta: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomChange {
    pub from: RoomCoord,
    pub to: RoomCoord,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurnOutcome {
    pub blocked: bool,
    pub moved: Vec<EntityMove>,
    pub opened: Vec<EntityId>,
    pub closed: Vec<EntityId>,
    pub collected: Vec<EntityId>,
    pub inventory_changes: Vec<InventoryChange>,
    pub room_change: Option<RoomChange>,
    pub completed: bool,
}

pub struct TurnMachine {
    pub world: World,
    state: FlowState,
}

impl TurnMachine {
    pub fn new(world: World) -> Self {
        Self {
            world,
            state: FlowState::AwaitingInput,
        }
    }

    pub fn state(&self) -> FlowState {
        self.state
    }

    pub fn submit(&mut self, command: MoveCommand) -> Result<TurnOutcome, String> {
        if self.state != FlowState::AwaitingInput {
            return Err("turn machine is not awaiting input".to_owned());
        }
        self.state = FlowState::ResolvingTurn;
        let outcome = self.world.resolve_move(command)?;
        self.state = if outcome.blocked {
            FlowState::AwaitingInput
        } else if outcome.room_change.is_some() {
            FlowState::RoomTransition
        } else {
            FlowState::AnimatingStep
        };
        Ok(outcome)
    }

    pub fn finish_animation(&mut self) {
        if matches!(
            self.state,
            FlowState::AnimatingStep | FlowState::RoomTransition
        ) {
            self.state = FlowState::AwaitingInput;
        }
    }
}

#[derive(Debug, Clone)]
pub struct World {
    tile_defs: Vec<TileDef>,
    rooms: HashMap<RoomCoord, Room>,
    current_room: RoomCoord,
    inventory: HashMap<String, u32>,
    complete: bool,
    next_entity_id: EntityId,
    entity_types: Vec<EntityType>,
    player_id: Option<EntityId>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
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

    pub fn add_room(&mut self, coord: RoomCoord, room: Room) -> Result<(), String> {
        if self.rooms.insert(coord, room).is_some() {
            return Err(format!("duplicate room at {coord:?}"));
        }
        Ok(())
    }

    pub fn define_type(&mut self, kind: EntityTypeKind) -> EntityTypeId {
        let id = self.entity_types.len();
        self.entity_types.push(EntityType { kind });
        id
    }

    pub fn spawn(
        &mut self,
        room_coord: RoomCoord,
        pos: GridPos,
        kind: EntityTypeKind,
    ) -> Result<EntityId, String> {
        let type_id = self.define_type(kind);
        self.spawn_type(room_coord, pos, type_id)
    }

    pub fn spawn_type(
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

    pub fn current_room_coord(&self) -> RoomCoord {
        self.current_room
    }

    pub fn player_pos(&self) -> Option<GridPos> {
        self.player_id
            .and_then(|id| self.rooms.get(&self.current_room)?.entities.get(&id))
            .map(|entity| entity.pos)
    }

    pub fn entity_pos(&self, room: RoomCoord, id: EntityId) -> Option<GridPos> {
        self.rooms
            .get(&room)?
            .entities
            .get(&id)
            .map(|entity| entity.pos)
    }

    pub fn key_count(&self, key_id: &str) -> u32 {
        self.inventory.get(key_id).copied().unwrap_or(0)
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn is_door_open(&self, room: RoomCoord, id: EntityId) -> bool {
        matches!(
            self.rooms
                .get(&room)
                .and_then(|room| room.entities.get(&id))
                .map(|entity| entity.state),
            Some(EntityState::Door { open: true })
        )
    }

    pub fn from_ldtk_json(text: &str) -> Result<Self, String> {
        let data: Value =
            serde_json::from_str(text).map_err(|error| format!("could not parse LDtk: {error}"))?;
        let grid_size = json_i32(&data, "defaultGridSize")?;
        if grid_size <= 0 {
            return Err("LDtk defaultGridSize must be positive".to_owned());
        }

        let mut world = World::new();
        for level in json_array(&data, "levels")? {
            let px_wid = json_i32(level, "pxWid")?;
            let px_hei = json_i32(level, "pxHei")?;
            if px_wid <= 0 || px_hei <= 0 || px_wid % grid_size != 0 || px_hei % grid_size != 0 {
                return Err("LDtk level size must be a positive multiple of grid size".to_owned());
            }

            let coord = RoomCoord::new(
                (json_i32(level, "worldX")? as f64 / px_wid as f64).round() as i32,
                (json_i32(level, "worldY")? as f64 / px_hei as f64).round() as i32,
            );
            let width = px_wid / grid_size;
            let height = px_hei / grid_size;
            world.add_room(coord, Room::new(width, height))?;

            let mut saw_terrain = false;
            let mut saw_entities = false;
            for layer in json_array(level, "layerInstances")? {
                match json_str(layer, "__identifier")? {
                    "Terrain" => {
                        saw_terrain = true;
                        load_ldtk_terrain(&mut world, coord, width, layer)?;
                    }
                    "Entities" => {
                        saw_entities = true;
                        load_ldtk_entities(&mut world, coord, layer)?;
                    }
                    _ => {}
                }
            }
            if !saw_terrain || !saw_entities {
                return Err(format!(
                    "LDtk room {coord:?} is missing Terrain or Entities"
                ));
            }
        }

        world.validate()?;
        Ok(world)
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut player_count = 0;
        let mut key_types = HashSet::new();
        for (coord, room) in &self.rooms {
            for &tile in &room.terrain.cells {
                if self.tile_defs.get(tile).is_none() {
                    return Err(format!("unknown terrain tile {tile} in room {coord:?}"));
                }
            }
            for entity in room.entities.values() {
                match &self.entity_types[entity.type_id].kind {
                    EntityTypeKind::Player => player_count += 1,
                    EntityTypeKind::Key { key_id } => {
                        key_types.insert(key_id.clone());
                    }
                    _ => {}
                }
            }
        }
        if player_count != 1 {
            return Err(format!(
                "expected exactly one player start, got {player_count}"
            ));
        }

        for (coord, room) in &self.rooms {
            let mut buttons = HashSet::new();
            let mut pressure_doors = HashSet::new();
            for (&id, entity) in &room.entities {
                if !room.terrain.in_bounds(entity.pos) {
                    return Err(format!("entity {id} outside room {coord:?}"));
                }
                match &self.entity_types[entity.type_id].kind {
                    EntityTypeKind::Button { link_id } => {
                        buttons.insert(link_id.clone());
                    }
                    EntityTypeKind::Door { mode, .. } => match mode {
                        DoorMode::Permanent { key_id } if !key_types.contains(key_id) => {
                            return Err(format!("door {id} requires missing key type {key_id}"));
                        }
                        DoorMode::PressureHeld { link_id } => {
                            pressure_doors.insert(link_id.clone());
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            for link_id in &pressure_doors {
                if !buttons.contains(link_id) {
                    return Err(format!(
                        "pressure door in room {coord:?} has no button link {link_id}"
                    ));
                }
            }
            for link_id in &buttons {
                if !pressure_doors.contains(link_id) {
                    return Err(format!(
                        "button in room {coord:?} has no pressure door link {link_id}"
                    ));
                }
            }
        }

        for (&coord, room) in &self.rooms {
            for dir in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
                let dest_coord = coord.step(dir);
                let Some(dest) = self.rooms.get(&dest_coord) else {
                    continue;
                };
                if room.width != dest.width || room.height != dest.height {
                    return Err(format!(
                        "adjacent rooms differ in size: {coord:?} -> {dest_coord:?}"
                    ));
                }
                for exit in exit_edge(dir, room) {
                    if room.terrain_blocks(exit, &self.tile_defs)
                        || room.blocking_at(exit).is_some()
                    {
                        continue;
                    }
                    let entry = dir.entry_pos(dest, exit);
                    if dest.terrain_blocks(entry, &self.tile_defs)
                        || dest.blocking_at(entry).is_some()
                    {
                        return Err(format!(
                            "blocked adjacent entry {entry:?} in room {dest_coord:?}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn resolve_move(&mut self, command: MoveCommand) -> Result<TurnOutcome, String> {
        let mut outcome = TurnOutcome::default();
        let room_coord = self.current_room;
        let player_id = self.player_id.ok_or_else(|| "missing player".to_owned())?;
        let player_pos = self
            .player_pos()
            .ok_or_else(|| "missing player entity".to_owned())?;
        let target = player_pos.step(command.dir);

        if !self.rooms[&room_coord].terrain.in_bounds(target) {
            return self.try_room_transition(command.dir, player_pos, outcome);
        }
        if self.rooms[&room_coord].terrain_blocks(target, &self.tile_defs) {
            outcome.blocked = true;
            return Ok(outcome);
        }

        if let Some(blocker) = self.rooms[&room_coord].blocking_at(target) {
            match self.kind(room_coord, blocker)?.clone() {
                EntityTypeKind::Block { pushable: true } => {
                    let block_target = target.step(command.dir);
                    if !self.can_enter_empty(room_coord, block_target) {
                        outcome.blocked = true;
                        return Ok(outcome);
                    }
                    self.move_entity(room_coord, blocker, block_target, &mut outcome)?;
                    self.move_entity(room_coord, player_id, target, &mut outcome)?;
                }
                EntityTypeKind::Door {
                    mode: DoorMode::Permanent { key_id },
                    ..
                } => {
                    if self.key_count(&key_id) == 0 {
                        outcome.blocked = true;
                        return Ok(outcome);
                    }
                    self.change_inventory(&key_id, -1, &mut outcome)?;
                    self.set_door_open(room_coord, blocker, true, &mut outcome)?;
                    self.move_entity(room_coord, player_id, target, &mut outcome)?;
                }
                _ => {
                    outcome.blocked = true;
                    return Ok(outcome);
                }
            }
        } else {
            self.move_entity(room_coord, player_id, target, &mut outcome)?;
        }

        self.process_player_overlays(self.current_room, &mut outcome)?;
        self.recompute_buttons(room_coord, &mut outcome)?;
        Ok(outcome)
    }

    fn try_room_transition(
        &mut self,
        dir: Dir,
        player_pos: GridPos,
        mut outcome: TurnOutcome,
    ) -> Result<TurnOutcome, String> {
        let from_room = self.current_room;
        let to_room = from_room.step(dir);
        let Some(dest_room) = self.rooms.get(&to_room) else {
            outcome.blocked = true;
            return Ok(outcome);
        };
        let entry = dir.entry_pos(dest_room, player_pos);
        if dest_room.terrain_blocks(entry, &self.tile_defs)
            || dest_room.blocking_at(entry).is_some()
        {
            outcome.blocked = true;
            return Ok(outcome);
        }

        let player_id = self.player_id.ok_or_else(|| "missing player".to_owned())?;
        let mut player = self
            .rooms
            .get_mut(&from_room)
            .expect("current room exists")
            .remove_entity(player_id, &self.entity_types)
            .ok_or_else(|| "missing player entity".to_owned())?;
        player.pos = entry;
        self.rooms
            .get_mut(&to_room)
            .expect("destination room exists")
            .add_entity(player_id, player, &self.entity_types)?;
        self.current_room = to_room;

        outcome.moved.push(EntityMove {
            entity_id: player_id,
            from_room,
            to_room,
            from: player_pos,
            to: entry,
        });
        outcome.room_change = Some(RoomChange {
            from: from_room,
            to: to_room,
        });
        self.process_player_overlays(to_room, &mut outcome)?;
        self.recompute_buttons(from_room, &mut outcome)?;
        self.recompute_buttons(to_room, &mut outcome)?;
        Ok(outcome)
    }

    fn kind(&self, room_coord: RoomCoord, id: EntityId) -> Result<&EntityTypeKind, String> {
        let entity = self
            .rooms
            .get(&room_coord)
            .and_then(|room| room.entities.get(&id))
            .ok_or_else(|| format!("missing entity {id}"))?;
        Ok(&self.entity_types[entity.type_id].kind)
    }

    fn can_enter_empty(&self, room_coord: RoomCoord, pos: GridPos) -> bool {
        let room = &self.rooms[&room_coord];
        room.terrain.in_bounds(pos)
            && !room.terrain_blocks(pos, &self.tile_defs)
            && room.blocking_at(pos).is_none()
    }

    fn move_entity(
        &mut self,
        room_coord: RoomCoord,
        id: EntityId,
        to: GridPos,
        outcome: &mut TurnOutcome,
    ) -> Result<(), String> {
        let room = self.rooms.get_mut(&room_coord).expect("room exists");
        let entity = room
            .entities
            .get_mut(&id)
            .ok_or_else(|| format!("missing entity {id}"))?;
        let from = entity.pos;
        entity.pos = to;
        room.rebuild_indices(&self.entity_types)?;
        outcome.moved.push(EntityMove {
            entity_id: id,
            from_room: room_coord,
            to_room: room_coord,
            from,
            to,
        });
        Ok(())
    }

    fn set_door_open(
        &mut self,
        room_coord: RoomCoord,
        id: EntityId,
        open: bool,
        outcome: &mut TurnOutcome,
    ) -> Result<(), String> {
        let room = self.rooms.get_mut(&room_coord).expect("room exists");
        let entity = room
            .entities
            .get_mut(&id)
            .ok_or_else(|| format!("missing door {id}"))?;
        let EntityState::Door { open: was_open } = &mut entity.state else {
            return Err(format!("entity {id} is not a door"));
        };
        if *was_open == open {
            return Ok(());
        }
        *was_open = open;
        room.rebuild_indices(&self.entity_types)?;
        if open {
            outcome.opened.push(id);
        } else {
            outcome.closed.push(id);
        }
        Ok(())
    }

    fn process_player_overlays(
        &mut self,
        room_coord: RoomCoord,
        outcome: &mut TurnOutcome,
    ) -> Result<(), String> {
        let player_pos = self
            .player_pos()
            .ok_or_else(|| "missing player entity".to_owned())?;
        let mut keys = Vec::new();
        let mut exits = Vec::new();

        for id in self.rooms[&room_coord].overlays_at(player_pos) {
            match self.kind(room_coord, id)? {
                EntityTypeKind::Key { key_id } => keys.push((id, key_id.clone())),
                EntityTypeKind::ExitMarker => exits.push(id),
                _ => {}
            }
        }

        for (id, key_id) in keys {
            let room = self.rooms.get_mut(&room_coord).expect("room exists");
            let Some(entity) = room.entities.get_mut(&id) else {
                continue;
            };
            if matches!(entity.state, EntityState::Key { collected: true }) {
                continue;
            }
            entity.state = EntityState::Key { collected: true };
            room.rebuild_indices(&self.entity_types)?;
            self.change_inventory(&key_id, 1, outcome)?;
            outcome.collected.push(id);
        }

        if !exits.is_empty() {
            self.complete = true;
            outcome.completed = true;
        }
        Ok(())
    }

    fn recompute_buttons(
        &mut self,
        room_coord: RoomCoord,
        outcome: &mut TurnOutcome,
    ) -> Result<(), String> {
        let Some(room) = self.rooms.get(&room_coord) else {
            return Ok(());
        };
        let mut button_updates = Vec::new();
        let mut pressed_links = HashSet::new();
        let mut pressure_doors = Vec::new();

        for (&id, entity) in &room.entities {
            match (&self.entity_types[entity.type_id].kind, entity.state) {
                (EntityTypeKind::Button { link_id }, EntityState::Button { pressed }) => {
                    let is_pressed = room.blocking_at(entity.pos).is_some();
                    if is_pressed {
                        pressed_links.insert(link_id.clone());
                    }
                    if pressed != is_pressed {
                        button_updates.push((id, is_pressed));
                    }
                }
                (
                    EntityTypeKind::Door {
                        mode: DoorMode::PressureHeld { link_id },
                        ..
                    },
                    EntityState::Door { open },
                ) => {
                    pressure_doors.push((id, entity.pos, link_id.clone(), open));
                }
                _ => {}
            }
        }

        let room = self.rooms.get_mut(&room_coord).expect("room exists");
        for (id, pressed) in button_updates {
            if let Some(entity) = room.entities.get_mut(&id) {
                entity.state = EntityState::Button { pressed };
            }
        }

        for (id, pos, link_id, was_open) in pressure_doors {
            let should_open = pressed_links.contains(&link_id);
            if was_open == should_open {
                continue;
            }
            if !should_open && room.blocking_at(pos).is_some_and(|other| other != id) {
                // ponytail: no crushing rule yet; leave the door open if something stands there.
                continue;
            }
            if let Some(entity) = room.entities.get_mut(&id) {
                entity.state = EntityState::Door { open: should_open };
            }
            if should_open {
                outcome.opened.push(id);
            } else {
                outcome.closed.push(id);
            }
        }

        room.rebuild_indices(&self.entity_types)
    }

    fn change_inventory(
        &mut self,
        key_id: &str,
        delta: i32,
        outcome: &mut TurnOutcome,
    ) -> Result<(), String> {
        if delta >= 0 {
            *self.inventory.entry(key_id.to_owned()).or_default() += delta as u32;
        } else {
            let count = self.inventory.entry(key_id.to_owned()).or_default();
            let consume = (-delta) as u32;
            if *count < consume {
                return Err(format!("not enough key {key_id}"));
            }
            *count -= consume;
            if *count == 0 {
                self.inventory.remove(key_id);
            }
        }
        outcome.inventory_changes.push(InventoryChange {
            key_id: key_id.to_owned(),
            delta,
        });
        Ok(())
    }
}

fn load_ldtk_terrain(
    world: &mut World,
    coord: RoomCoord,
    width: i32,
    layer: &Value,
) -> Result<(), String> {
    for (i, cell) in json_array(layer, "intGridCsv")?.iter().enumerate() {
        match cell
            .as_i64()
            .ok_or_else(|| "LDtk Terrain intGridCsv contains non-number".to_owned())?
        {
            0 => {}
            1 => world
                .rooms
                .get_mut(&coord)
                .ok_or_else(|| format!("missing room {coord:?}"))?
                .set_tile(GridPos::new(i as i32 % width, i as i32 / width), WALL)?,
            tile => return Err(format!("unknown terrain tile {tile} in room {coord:?}")),
        }
    }
    Ok(())
}

fn load_ldtk_entities(world: &mut World, coord: RoomCoord, layer: &Value) -> Result<(), String> {
    for entity in json_array(layer, "entityInstances")? {
        let grid = json_array(entity, "__grid")?;
        let pos = GridPos::new(json_index_i32(grid, 0)?, json_index_i32(grid, 1)?);
        match json_str(entity, "__identifier")? {
            "PlayerStart" => {
                world.spawn(coord, pos, EntityTypeKind::Player)?;
            }
            "Block" => {
                world.spawn(coord, pos, EntityTypeKind::block())?;
            }
            "Key" => {
                world.spawn(
                    coord,
                    pos,
                    EntityTypeKind::key(&ldtk_field(entity, "key_id", "red")),
                )?;
            }
            "Door" => {
                let door_kind = ldtk_field(entity, "door_kind", "key");
                let kind = if door_kind == "pressure" {
                    EntityTypeKind::pressure_door(&ldtk_field(entity, "link_id", "a"))
                } else {
                    EntityTypeKind::permanent_door(&ldtk_field(entity, "key_id", "red"))
                };
                world.spawn(coord, pos, kind)?;
            }
            "Button" => {
                world.spawn(
                    coord,
                    pos,
                    EntityTypeKind::button(&ldtk_field(entity, "link_id", "a")),
                )?;
            }
            "ExitMarker" => {
                world.spawn(coord, pos, EntityTypeKind::ExitMarker)?;
            }
            other => return Err(format!("unknown LDtk entity {other} in room {coord:?}")),
        }
    }
    Ok(())
}

fn ldtk_field(entity: &Value, name: &str, default: &str) -> String {
    json_array(entity, "fieldInstances")
        .ok()
        .and_then(|fields| {
            fields.iter().find_map(|field| {
                (json_str(field, "__identifier").ok()? == name)
                    .then(|| json_value_string(field.get("__value").unwrap_or(&Value::Null)))
            })
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn json_value_string(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Null => String::new(),
        value => value.to_string(),
    }
}

fn json_array<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("LDtk field {key} must be an array"))
}

fn json_i32(value: &Value, key: &str) -> Result<i32, String> {
    value
        .get(key)
        .and_then(Value::as_i64)
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| format!("LDtk field {key} must be an i32"))
}

fn json_index_i32(values: &[Value], index: usize) -> Result<i32, String> {
    values
        .get(index)
        .and_then(Value::as_i64)
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| format!("LDtk array index {index} must be an i32"))
}

fn json_str<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("LDtk field {key} must be a string"))
}

fn exit_edge(dir: Dir, room: &Room) -> Vec<GridPos> {
    match dir {
        Dir::Up => (0..room.width).map(|x| GridPos::new(x, 0)).collect(),
        Dir::Down => (0..room.width)
            .map(|x| GridPos::new(x, room.height - 1))
            .collect(),
        Dir::Left => (0..room.height).map(|y| GridPos::new(0, y)).collect(),
        Dir::Right => (0..room.height)
            .map(|y| GridPos::new(room.width - 1, y))
            .collect(),
    }
}

#[derive(Clone, Copy)]
struct EntityAnim {
    from: GridPos,
    to: GridPos,
    elapsed: f32,
}

struct DrawEntity {
    id: EntityId,
    kind: EntityTypeKind,
    state: EntityState,
    pos: GridPos,
}

#[derive(GodotClass)]
#[class(base = Node2D)]
struct TopdownRoot {
    machine: Option<TurnMachine>,
    animations: HashMap<EntityId, EntityAnim>,
    message: String,
    base: Base<Node2D>,
}

#[godot_api]
impl INode2D for TopdownRoot {
    fn init(base: Base<Node2D>) -> Self {
        Self {
            machine: None,
            animations: HashMap::new(),
            message: String::new(),
            base,
        }
    }

    fn ready(&mut self) {
        if !FileAccess::file_exists(WORLD_PATH) {
            godot_error!("Missing LDtk world: {WORLD_PATH}");
            return;
        }

        let text = FileAccess::get_file_as_string(WORLD_PATH).to_string();
        match World::from_ldtk_json(&text) {
            Ok(world) => {
                self.machine = Some(TurnMachine::new(world));
                self.update_hud();
                self.base_mut().queue_redraw();
            }
            Err(error) => godot_error!("{error}"),
        }
    }

    fn unhandled_input(&mut self, event: Gd<InputEvent>) {
        if self.input_locked() {
            return;
        }
        let Ok(key) = event.try_cast::<InputEventKey>() else {
            return;
        };
        if !key.is_pressed() || key.is_echo() {
            return;
        }
        let Some(dir) = direction_for_key(key.get_keycode()) else {
            return;
        };

        let Some(machine) = self.machine.as_mut() else {
            return;
        };
        let outcome = match machine.submit(MoveCommand { dir }) {
            Ok(outcome) => outcome,
            Err(error) => {
                godot_error!("{error}");
                return;
            }
        };
        machine.finish_animation();
        let current_room = machine.world.current_room;
        self.message.clear();
        if outcome.blocked {
            self.message = "Blocked".to_owned();
        }

        self.start_animations(&outcome, current_room);
        self.update_hud();
        self.base_mut().queue_redraw();
    }

    fn process(&mut self, delta: f64) {
        if self.animations.is_empty() {
            return;
        }

        for anim in self.animations.values_mut() {
            anim.elapsed = (anim.elapsed + delta as f32).min(ANIMATION_SECONDS);
        }
        self.animations
            .retain(|_, anim| anim.elapsed < ANIMATION_SECONDS);
        self.base_mut().queue_redraw();
    }

    fn draw(&mut self) {
        let Some((room_size, walls, entities)) = self.snapshot_for_draw() else {
            return;
        };
        let viewport = self.base().get_viewport_rect();
        let origin = board_origin(viewport.size, room_size);
        let board_size = Vector2::new(room_size.x as f32 * CELL, room_size.y as f32 * CELL);

        self.draw_rect(Vector2::ZERO, viewport.size, color(16, 21, 18));
        self.draw_rect(
            origin - Vector2::new(14.0, 14.0),
            board_size + Vector2::new(28.0, 28.0),
            color(27, 36, 29),
        );

        for y in 0..room_size.y {
            for x in 0..room_size.x {
                let floor_color = if (x + y) % 2 == 0 {
                    color(205, 189, 128)
                } else {
                    color(194, 180, 119)
                };
                self.draw_rect(
                    origin + Vector2::new(x as f32 * CELL + 1.0, y as f32 * CELL + 1.0),
                    Vector2::new(CELL - 2.0, CELL - 2.0),
                    floor_color,
                );
            }
        }

        for wall in walls {
            let pos = origin + Vector2::new(wall.x as f32 * CELL + 3.0, wall.y as f32 * CELL + 3.0);
            self.draw_rect(pos, Vector2::new(CELL - 6.0, CELL - 6.0), color(48, 75, 56));
            self.draw_rect(pos, Vector2::new(CELL - 6.0, 5.0), color(73, 104, 78));
        }

        for entity in entities {
            self.draw_entity(&entity, origin);
        }
    }
}

impl TopdownRoot {
    fn input_locked(&self) -> bool {
        !self.animations.is_empty()
            || self
                .machine
                .as_ref()
                .is_none_or(|machine| machine.world.complete)
    }

    fn start_animations(&mut self, outcome: &TurnOutcome, current_room: RoomCoord) {
        self.animations.clear();
        if outcome.blocked || outcome.room_change.is_some() {
            return;
        }
        for moved in &outcome.moved {
            if moved.from_room == current_room && moved.to_room == current_room {
                self.animations.insert(
                    moved.entity_id,
                    EntityAnim {
                        from: moved.from,
                        to: moved.to,
                        elapsed: 0.0,
                    },
                );
            }
        }
    }

    fn snapshot_for_draw(&self) -> Option<(Vector2i, Vec<GridPos>, Vec<DrawEntity>)> {
        let world = &self.machine.as_ref()?.world;
        let room = world.rooms.get(&world.current_room)?;
        let room_size = Vector2i::new(room.width, room.height);
        let mut walls = Vec::new();
        for y in 0..room.height {
            for x in 0..room.width {
                let pos = GridPos::new(x, y);
                if room.terrain_blocks(pos, &world.tile_defs) {
                    walls.push(pos);
                }
            }
        }

        let mut entities = Vec::new();
        for (&id, entity) in &room.entities {
            let kind = world.entity_types[entity.type_id].kind.clone();
            if matches!(entity.state, EntityState::Key { collected: true }) {
                continue;
            }
            entities.push(DrawEntity {
                id,
                kind,
                state: entity.state,
                pos: entity.pos,
            });
        }
        entities.sort_by_key(|entity| draw_order(&entity.kind));

        Some((room_size, walls, entities))
    }

    fn update_hud(&mut self) {
        let mut text = "Room 0,0".to_owned();
        if let Some(machine) = &self.machine {
            let world = &machine.world;
            text = format!("Room {},{}", world.current_room.x, world.current_room.y);
            let mut keys: Vec<_> = world.inventory.iter().collect();
            keys.sort_by_key(|(key, _)| *key);
            if !keys.is_empty() {
                let key_bits: Vec<_> = keys
                    .into_iter()
                    .map(|(key, count)| format!("{key}:{count}"))
                    .collect();
                text.push_str("  Keys ");
                text.push_str(&key_bits.join(", "));
            }
            if world.complete {
                text.push_str("  Complete");
            } else if !self.message.is_empty() {
                text.push_str("  ");
                text.push_str(&self.message);
            }
        }
        let mut hud = self.base().get_node_as::<Label>("HUD/Status");
        hud.set_text(text.as_str());
    }

    fn draw_entity(&mut self, entity: &DrawEntity, origin: Vector2) {
        let center = self.entity_center(entity, origin);
        match (&entity.kind, entity.state) {
            (EntityTypeKind::Button { .. }, EntityState::Button { pressed }) => {
                self.draw_regular(
                    center,
                    CELL * 0.24,
                    14,
                    if pressed {
                        color(241, 211, 105)
                    } else {
                        color(139, 116, 64)
                    },
                );
                self.draw_regular(center, CELL * 0.13, 12, color(109, 90, 49));
            }
            (EntityTypeKind::ExitMarker, _) => {
                self.draw_poly(
                    &[
                        center + Vector2::new(0.0, -CELL * 0.28),
                        center + Vector2::new(CELL * 0.28, 0.0),
                        center + Vector2::new(0.0, CELL * 0.28),
                        center + Vector2::new(-CELL * 0.28, 0.0),
                    ],
                    color(112, 184, 121),
                );
            }
            (EntityTypeKind::Key { .. }, _) => {
                self.draw_regular(
                    center + Vector2::new(-6.0, 0.0),
                    CELL * 0.15,
                    14,
                    color(215, 101, 84),
                );
                self.draw_rect(
                    center + Vector2::new(0.0, -4.0),
                    Vector2::new(17.0, 8.0),
                    color(215, 101, 84),
                );
            }
            (EntityTypeKind::Door { mode, .. }, EntityState::Door { open }) => {
                let closed = match mode {
                    DoorMode::Permanent { .. } => color(141, 60, 51),
                    DoorMode::PressureHeld { .. } => color(69, 107, 146),
                };
                self.draw_rect(
                    center - Vector2::new(ENTITY_SIZE * 0.5, ENTITY_SIZE * 0.5),
                    Vector2::new(ENTITY_SIZE, ENTITY_SIZE),
                    if open { color(111, 118, 94) } else { closed },
                );
                if open {
                    self.draw_rect(
                        center - Vector2::new(ENTITY_SIZE * 0.5, ENTITY_SIZE * 0.5)
                            + Vector2::new(8.0, 8.0),
                        Vector2::new(ENTITY_SIZE - 16.0, ENTITY_SIZE - 16.0),
                        color(205, 189, 128),
                    );
                }
            }
            (EntityTypeKind::Block { .. }, _) => {
                self.draw_rect(
                    center - Vector2::new(ENTITY_SIZE * 0.5, ENTITY_SIZE * 0.5),
                    Vector2::new(ENTITY_SIZE, ENTITY_SIZE),
                    color(144, 117, 77),
                );
                self.draw_rect(
                    center - Vector2::new(ENTITY_SIZE * 0.5, ENTITY_SIZE * 0.5)
                        + Vector2::new(7.0, 7.0),
                    Vector2::new(ENTITY_SIZE - 14.0, ENTITY_SIZE - 14.0),
                    color(171, 143, 96),
                );
            }
            (EntityTypeKind::Player, _) => {
                self.draw_regular(center, CELL * 0.27, 16, color(240, 242, 207));
                self.draw_regular(
                    center + Vector2::new(6.0, -5.0),
                    CELL * 0.08,
                    8,
                    color(57, 64, 53),
                );
            }
            _ => {}
        }
    }

    fn entity_center(&self, entity: &DrawEntity, origin: Vector2) -> Vector2 {
        if let Some(anim) = self.animations.get(&entity.id) {
            let t = (anim.elapsed / ANIMATION_SECONDS).clamp(0.0, 1.0);
            return cell_center(origin, anim.from).lerp(cell_center(origin, anim.to), t);
        }
        cell_center(origin, entity.pos)
    }

    fn draw_regular(&mut self, center: Vector2, radius: f32, points: usize, color: Color) {
        let polygon: Vec<_> = (0..points)
            .map(|i| {
                let angle = std::f32::consts::TAU * i as f32 / points as f32;
                center + Vector2::new(angle.cos(), angle.sin()) * radius
            })
            .collect();
        self.draw_poly(&polygon, color);
    }

    fn draw_poly(&mut self, points: &[Vector2], color: Color) {
        let points = PackedVector2Array::from(points);
        self.base_mut().draw_colored_polygon(&points, color);
    }

    fn draw_rect(&mut self, position: Vector2, size: Vector2, color: Color) {
        self.base_mut().draw_rect(Rect2::new(position, size), color);
    }
}

fn direction_for_key(key: Key) -> Option<Dir> {
    match key {
        Key::UP | Key::W => Some(Dir::Up),
        Key::DOWN | Key::S => Some(Dir::Down),
        Key::LEFT | Key::A => Some(Dir::Left),
        Key::RIGHT | Key::D => Some(Dir::Right),
        _ => None,
    }
}

fn board_origin(viewport_size: Vector2, room_size: Vector2i) -> Vector2 {
    let board_size = Vector2::new(room_size.x as f32 * CELL, room_size.y as f32 * CELL);
    let vertical_extra = viewport_size.y - board_size.y;
    let y = if vertical_extra >= STATUS_STRIP {
        0.0
    } else {
        (vertical_extra * 0.5).floor()
    };
    Vector2::new(((viewport_size.x - board_size.x) * 0.5).floor(), y)
}

fn cell_center(origin: Vector2, pos: GridPos) -> Vector2 {
    origin + Vector2::new(pos.x as f32 + 0.5, pos.y as f32 + 0.5) * CELL
}

fn draw_order(kind: &EntityTypeKind) -> i32 {
    match kind {
        EntityTypeKind::Button { .. } | EntityTypeKind::ExitMarker | EntityTypeKind::Key { .. } => {
            1
        }
        EntityTypeKind::Door { .. } => 2,
        EntityTypeKind::Block { .. } => 3,
        EntityTypeKind::Player => 4,
    }
}

fn color(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

#[derive(GodotClass)]
#[class(init)]
struct TopdownGame {
    world: Option<World>,
    machine: Option<TurnMachine>,
}

#[godot_api]
impl TopdownGame {
    #[func]
    fn reset(&mut self) {
        self.world = Some(World::new());
        self.machine = None;
    }

    #[func]
    fn load_ldtk_text(&mut self, text: GString) -> GString {
        match World::from_ldtk_json(&text.to_string()) {
            Ok(world) => {
                self.world = None;
                self.machine = Some(TurnMachine::new(world));
                GString::new()
            }
            Err(error) => GString::from(error.as_str()),
        }
    }

    #[func]
    fn add_room(&mut self, room_x: i32, room_y: i32, width: i32, height: i32) -> GString {
        self.with_world(|world| {
            world.add_room(RoomCoord::new(room_x, room_y), Room::new(width, height))
        })
    }

    #[func]
    fn set_wall(&mut self, room_x: i32, room_y: i32, x: i32, y: i32) -> GString {
        let coord = RoomCoord::new(room_x, room_y);
        self.with_world(|world| {
            world
                .rooms
                .get_mut(&coord)
                .ok_or_else(|| format!("missing room {coord:?}"))?
                .set_tile(GridPos::new(x, y), WALL)
        })
    }

    #[func]
    fn spawn_player(&mut self, room_x: i32, room_y: i32, x: i32, y: i32) -> GString {
        self.spawn(room_x, room_y, x, y, EntityTypeKind::Player)
    }

    #[func]
    fn spawn_block(&mut self, room_x: i32, room_y: i32, x: i32, y: i32) -> GString {
        self.spawn(room_x, room_y, x, y, EntityTypeKind::block())
    }

    #[func]
    fn spawn_key(&mut self, room_x: i32, room_y: i32, x: i32, y: i32, key_id: GString) -> GString {
        self.spawn(
            room_x,
            room_y,
            x,
            y,
            EntityTypeKind::key(&key_id.to_string()),
        )
    }

    #[func]
    fn spawn_permanent_door(
        &mut self,
        room_x: i32,
        room_y: i32,
        x: i32,
        y: i32,
        key_id: GString,
    ) -> GString {
        self.spawn(
            room_x,
            room_y,
            x,
            y,
            EntityTypeKind::permanent_door(&key_id.to_string()),
        )
    }

    #[func]
    fn spawn_pressure_door(
        &mut self,
        room_x: i32,
        room_y: i32,
        x: i32,
        y: i32,
        link_id: GString,
    ) -> GString {
        self.spawn(
            room_x,
            room_y,
            x,
            y,
            EntityTypeKind::pressure_door(&link_id.to_string()),
        )
    }

    #[func]
    fn spawn_button(
        &mut self,
        room_x: i32,
        room_y: i32,
        x: i32,
        y: i32,
        link_id: GString,
    ) -> GString {
        self.spawn(
            room_x,
            room_y,
            x,
            y,
            EntityTypeKind::button(&link_id.to_string()),
        )
    }

    #[func]
    fn spawn_exit(&mut self, room_x: i32, room_y: i32, x: i32, y: i32) -> GString {
        self.spawn(room_x, room_y, x, y, EntityTypeKind::ExitMarker)
    }

    #[func]
    fn start(&mut self) -> GString {
        let Some(world) = self.world.take() else {
            return GString::from("world not reset");
        };
        if let Err(error) = world.validate() {
            self.world = Some(world);
            return GString::from(error.as_str());
        }
        self.machine = Some(TurnMachine::new(world));
        GString::new()
    }

    #[func]
    fn step(&mut self, dir: GString) -> PackedStringArray {
        let mut lines = PackedStringArray::new();
        let Some(command_dir) = parse_dir(&dir.to_string()) else {
            lines.push("error|unknown direction");
            return lines;
        };
        let Some(machine) = self.machine.as_mut() else {
            lines.push("error|game not started");
            return lines;
        };
        match machine.submit(MoveCommand { dir: command_dir }) {
            Ok(outcome) => {
                push_line(
                    &mut lines,
                    format!(
                        "outcome|{}|{}|{}",
                        outcome.blocked as i32,
                        outcome.completed as i32,
                        outcome.room_change.is_some() as i32
                    ),
                );
                machine.finish_animation();
                append_snapshot(&machine.world, &mut lines);
            }
            Err(error) => push_line(&mut lines, format!("error|{error}")),
        }
        lines
    }

    #[func]
    fn snapshot(&self) -> PackedStringArray {
        let mut lines = PackedStringArray::new();
        if let Some(machine) = &self.machine {
            append_snapshot(&machine.world, &mut lines);
        } else if let Some(world) = &self.world {
            append_snapshot(world, &mut lines);
        }
        lines
    }

    fn spawn(&mut self, room_x: i32, room_y: i32, x: i32, y: i32, kind: EntityTypeKind) -> GString {
        self.with_world(|world| {
            world
                .spawn(RoomCoord::new(room_x, room_y), GridPos::new(x, y), kind)
                .map(|_| ())
        })
    }

    fn with_world(&mut self, f: impl FnOnce(&mut World) -> Result<(), String>) -> GString {
        let Some(world) = self.world.as_mut() else {
            return GString::from("world not reset");
        };
        match f(world) {
            Ok(()) => GString::new(),
            Err(error) => GString::from(error.as_str()),
        }
    }
}

fn parse_dir(dir: &str) -> Option<Dir> {
    match dir {
        "up" => Some(Dir::Up),
        "down" => Some(Dir::Down),
        "left" => Some(Dir::Left),
        "right" => Some(Dir::Right),
        _ => None,
    }
}

fn append_snapshot(world: &World, lines: &mut PackedStringArray) {
    let coord = world.current_room;
    let Some(room) = world.rooms.get(&coord) else {
        return;
    };
    push_line(lines, format!("room|{}|{}", coord.x, coord.y));
    push_line(lines, format!("room_size|{}|{}", room.width, room.height));
    push_line(lines, format!("complete|{}", world.complete as i32));
    for (key, count) in &world.inventory {
        push_line(lines, format!("inventory|{key}|{count}"));
    }
    for y in 0..room.height {
        for x in 0..room.width {
            let pos = GridPos::new(x, y);
            if room.terrain_blocks(pos, &world.tile_defs) {
                push_line(lines, format!("tile|{x}|{y}|wall"));
            }
        }
    }

    let mut entities: Vec<_> = room.entities.iter().collect();
    entities.sort_by_key(|(id, _)| **id);
    for (id, entity) in entities {
        let (kind, state, tag) = match (&world.entity_types[entity.type_id].kind, entity.state) {
            (EntityTypeKind::Player, _) => ("player", "", ""),
            (EntityTypeKind::Block { .. }, _) => ("block", "", ""),
            (EntityTypeKind::Key { key_id }, EntityState::Key { collected }) => {
                if collected {
                    continue;
                }
                ("key", "", key_id.as_str())
            }
            (EntityTypeKind::Door { mode, .. }, EntityState::Door { open }) => match mode {
                DoorMode::Permanent { key_id } => (
                    "door_key",
                    if open { "open" } else { "closed" },
                    key_id.as_str(),
                ),
                DoorMode::PressureHeld { link_id } => (
                    "door_pressure",
                    if open { "open" } else { "closed" },
                    link_id.as_str(),
                ),
            },
            (EntityTypeKind::Button { link_id }, EntityState::Button { pressed }) => (
                "button",
                if pressed { "pressed" } else { "" },
                link_id.as_str(),
            ),
            (EntityTypeKind::ExitMarker, _) => ("exit", "", ""),
            _ => continue,
        };
        push_line(
            lines,
            format!(
                "entity|{id}|{kind}|{}|{}|{state}|{tag}",
                entity.pos.x, entity.pos.y
            ),
        );
    }
}

fn push_line(lines: &mut PackedStringArray, line: String) {
    lines.push(line.as_str());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room_coord() -> RoomCoord {
        RoomCoord::new(0, 0)
    }

    fn pos(x: i32, y: i32) -> GridPos {
        GridPos::new(x, y)
    }

    fn world_with_room(width: i32, height: i32, player: GridPos) -> World {
        let mut world = World::new();
        world
            .add_room(room_coord(), Room::new(width, height))
            .unwrap();
        world
            .spawn(room_coord(), player, EntityTypeKind::Player)
            .unwrap();
        world
    }

    fn go(machine: &mut TurnMachine, dir: Dir) -> TurnOutcome {
        let outcome = machine.submit(MoveCommand { dir }).unwrap();
        machine.finish_animation();
        outcome
    }

    #[test]
    fn player_moves_on_floor_and_not_through_walls() {
        let mut world = world_with_room(3, 3, pos(1, 1));
        world
            .rooms
            .get_mut(&room_coord())
            .unwrap()
            .set_tile(pos(2, 1), WALL)
            .unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world.player_pos(), Some(pos(1, 1)));
        assert!(!go(&mut machine, Dir::Up).blocked);
        assert_eq!(machine.world.player_pos(), Some(pos(1, 0)));
    }

    #[test]
    fn block_push_succeeds_only_into_empty_floor() {
        let mut world = world_with_room(5, 3, pos(1, 1));
        let block = world
            .spawn(room_coord(), pos(2, 1), EntityTypeKind::block())
            .unwrap();
        world
            .rooms
            .get_mut(&room_coord())
            .unwrap()
            .set_tile(pos(4, 1), WALL)
            .unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(!go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world.player_pos(), Some(pos(2, 1)));
        assert_eq!(
            machine.world.entity_pos(room_coord(), block),
            Some(pos(3, 1))
        );
        assert!(go(&mut machine, Dir::Right).blocked);
        assert_eq!(
            machine.world.entity_pos(room_coord(), block),
            Some(pos(3, 1))
        );
    }

    #[test]
    fn block_push_fails_into_occupied_cell_no_chain_push() {
        let mut world = world_with_room(5, 3, pos(1, 1));
        let first = world
            .spawn(room_coord(), pos(2, 1), EntityTypeKind::block())
            .unwrap();
        let second = world
            .spawn(room_coord(), pos(3, 1), EntityTypeKind::block())
            .unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(go(&mut machine, Dir::Right).blocked);
        assert_eq!(
            machine.world.entity_pos(room_coord(), first),
            Some(pos(2, 1))
        );
        assert_eq!(
            machine.world.entity_pos(room_coord(), second),
            Some(pos(3, 1))
        );
    }

    #[test]
    fn key_opens_matching_permanent_door_and_is_consumed() {
        let mut world = world_with_room(5, 3, pos(1, 1));
        world
            .spawn(room_coord(), pos(2, 1), EntityTypeKind::key("red"))
            .unwrap();
        let door = world
            .spawn(
                room_coord(),
                pos(3, 1),
                EntityTypeKind::permanent_door("red"),
            )
            .unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(!go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world.key_count("red"), 1);
        assert!(!go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world.player_pos(), Some(pos(3, 1)));
        assert_eq!(machine.world.key_count("red"), 0);
        assert!(machine.world.is_door_open(room_coord(), door));
    }

    #[test]
    fn permanent_door_without_key_blocks() {
        let mut world = world_with_room(3, 3, pos(1, 1));
        world
            .spawn(
                room_coord(),
                pos(2, 1),
                EntityTypeKind::permanent_door("red"),
            )
            .unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world.player_pos(), Some(pos(1, 1)));
    }

    #[test]
    fn button_opens_and_releases_pressure_door() {
        let mut world = world_with_room(5, 3, pos(1, 1));
        world
            .spawn(room_coord(), pos(2, 1), EntityTypeKind::button("a"))
            .unwrap();
        let door = world
            .spawn(room_coord(), pos(4, 1), EntityTypeKind::pressure_door("a"))
            .unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(!go(&mut machine, Dir::Right).blocked);
        assert!(machine.world.is_door_open(room_coord(), door));
        assert!(!go(&mut machine, Dir::Left).blocked);
        assert!(!machine.world.is_door_open(room_coord(), door));
    }

    #[test]
    fn block_on_button_holds_pressure_door_open() {
        let mut world = world_with_room(6, 3, pos(1, 1));
        world
            .spawn(room_coord(), pos(2, 1), EntityTypeKind::block())
            .unwrap();
        world
            .spawn(room_coord(), pos(3, 1), EntityTypeKind::button("a"))
            .unwrap();
        let door = world
            .spawn(room_coord(), pos(5, 1), EntityTypeKind::pressure_door("a"))
            .unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(!go(&mut machine, Dir::Right).blocked);
        assert!(machine.world.is_door_open(room_coord(), door));
        assert!(!go(&mut machine, Dir::Left).blocked);
        assert!(machine.world.is_door_open(room_coord(), door));
    }

    #[test]
    fn exit_marker_completes_slice() {
        let mut world = world_with_room(3, 3, pos(1, 1));
        world
            .spawn(room_coord(), pos(2, 1), EntityTypeKind::ExitMarker)
            .unwrap();
        let mut machine = TurnMachine::new(world);

        let outcome = go(&mut machine, Dir::Right);
        assert!(outcome.completed);
        assert!(machine.world.is_complete());
    }

    #[test]
    fn room_edge_transition_wraps_to_adjacent_room() {
        let mut world = World::new();
        let a = RoomCoord::new(0, 0);
        let b = RoomCoord::new(1, 0);
        world.add_room(a, Room::new(3, 3)).unwrap();
        world.add_room(b, Room::new(3, 3)).unwrap();
        world.spawn(a, pos(2, 1), EntityTypeKind::Player).unwrap();
        let mut machine = TurnMachine::new(world);

        let outcome = go(&mut machine, Dir::Right);
        assert_eq!(outcome.room_change, Some(RoomChange { from: a, to: b }));
        assert_eq!(machine.world.current_room_coord(), b);
        assert_eq!(machine.world.player_pos(), Some(pos(0, 1)));
    }

    #[test]
    fn missing_adjacent_room_blocks_transition() {
        let world = world_with_room(3, 3, pos(0, 1));
        let mut machine = TurnMachine::new(world);

        assert!(go(&mut machine, Dir::Left).blocked);
        assert_eq!(machine.world.current_room_coord(), room_coord());
        assert_eq!(machine.world.player_pos(), Some(pos(0, 1)));
    }

    #[test]
    fn blocked_adjacent_room_entry_blocks_transition() {
        let mut world = World::new();
        let a = RoomCoord::new(0, 0);
        let b = RoomCoord::new(1, 0);
        world.add_room(a, Room::new(3, 3)).unwrap();
        world.add_room(b, Room::new(3, 3)).unwrap();
        world.spawn(a, pos(2, 1), EntityTypeKind::Player).unwrap();
        world.spawn(b, pos(0, 1), EntityTypeKind::block()).unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world.current_room_coord(), a);
        assert_eq!(machine.world.player_pos(), Some(pos(2, 1)));
    }

    #[test]
    fn validate_catches_bad_content_links() {
        let mut world = world_with_room(3, 3, pos(1, 1));
        world
            .spawn(
                room_coord(),
                pos(0, 0),
                EntityTypeKind::pressure_door("missing"),
            )
            .unwrap();

        assert!(world.validate().unwrap_err().contains("no button link"));
    }

    #[test]
    fn ldtk_json_loads_playable_slice() {
        let world =
            World::from_ldtk_json(include_str!("../../godot/pipeline/ldtk/tilemap.ldtk")).unwrap();

        assert_eq!(world.current_room_coord(), RoomCoord::new(0, 0));
        assert_eq!(world.player_pos(), Some(pos(1, 2)));
        assert_eq!(world.rooms.len(), 4);
    }
}
