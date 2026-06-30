use std::collections::HashSet;

use super::coord::{Dir, GridPos, RoomCoord};
use super::entity::{DoorMode, EntityId, EntityState, EntityTypeKind};
use super::room::Room;
use super::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MoveCommand {
    pub(crate) dir: Dir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlowState {
    AwaitingInput,
    ResolvingTurn,
    AnimatingStep,
    RoomTransition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntityMove {
    pub(crate) entity_id: EntityId,
    pub(crate) from_room: RoomCoord,
    pub(crate) to_room: RoomCoord,
    pub(crate) from: GridPos,
    pub(crate) to: GridPos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InventoryChange {
    pub(crate) key_id: String,
    pub(crate) delta: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RoomChange {
    pub(crate) from: RoomCoord,
    pub(crate) to: RoomCoord,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TurnOutcome {
    pub(crate) blocked: bool,
    pub(crate) moved: Vec<EntityMove>,
    pub(crate) opened: Vec<EntityId>,
    pub(crate) closed: Vec<EntityId>,
    pub(crate) collected: Vec<EntityId>,
    pub(crate) inventory_changes: Vec<InventoryChange>,
    pub(crate) room_change: Option<RoomChange>,
    pub(crate) completed: bool,
}

pub(crate) struct TurnMachine {
    world: World,
    state: FlowState,
}

impl TurnMachine {
    pub(crate) fn new(world: World) -> Self {
        Self {
            world,
            state: FlowState::AwaitingInput,
        }
    }

    pub(crate) fn world(&self) -> &World {
        &self.world
    }

    pub(crate) fn submit(&mut self, command: MoveCommand) -> Result<TurnOutcome, String> {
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

    pub(crate) fn finish_animation(&mut self) {
        if matches!(
            self.state,
            FlowState::AnimatingStep | FlowState::RoomTransition
        ) {
            self.state = FlowState::AwaitingInput;
        }
    }
}

pub(crate) fn entry_position(dir: Dir, room: &Room, from: GridPos) -> GridPos {
    match dir {
        Dir::Up => GridPos::new(from.x, room.height - 1),
        Dir::Down => GridPos::new(from.x, 0),
        Dir::Left => GridPos::new(room.width - 1, from.y),
        Dir::Right => GridPos::new(0, from.y),
    }
}

impl World {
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
        let entry = entry_position(dir, dest_room, player_pos);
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
                // No crushing rule yet; leave the door open if something stands there.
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

#[cfg(test)]
mod tests {
    use super::{MoveCommand, RoomChange, TurnMachine, TurnOutcome};
    use crate::core::{Dir, EntityTypeKind, GridPos, Room, RoomCoord, WALL, World};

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
        world.set_tile(room_coord(), pos(2, 1), WALL).unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world().player_pos(), Some(pos(1, 1)));
        assert!(!go(&mut machine, Dir::Up).blocked);
        assert_eq!(machine.world().player_pos(), Some(pos(1, 0)));
    }

    #[test]
    fn block_push_succeeds_only_into_empty_floor() {
        let mut world = world_with_room(5, 3, pos(1, 1));
        let block = world
            .spawn(room_coord(), pos(2, 1), EntityTypeKind::block())
            .unwrap();
        world.set_tile(room_coord(), pos(4, 1), WALL).unwrap();
        let mut machine = TurnMachine::new(world);

        assert!(!go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world().player_pos(), Some(pos(2, 1)));
        assert_eq!(
            machine.world().entity_pos(room_coord(), block),
            Some(pos(3, 1))
        );
        assert!(go(&mut machine, Dir::Right).blocked);
        assert_eq!(
            machine.world().entity_pos(room_coord(), block),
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
            machine.world().entity_pos(room_coord(), first),
            Some(pos(2, 1))
        );
        assert_eq!(
            machine.world().entity_pos(room_coord(), second),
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
        assert_eq!(machine.world().key_count("red"), 1);
        assert!(!go(&mut machine, Dir::Right).blocked);
        assert_eq!(machine.world().player_pos(), Some(pos(3, 1)));
        assert_eq!(machine.world().key_count("red"), 0);
        assert!(machine.world().is_door_open(room_coord(), door));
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
        assert_eq!(machine.world().player_pos(), Some(pos(1, 1)));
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
        assert!(machine.world().is_door_open(room_coord(), door));
        assert!(!go(&mut machine, Dir::Left).blocked);
        assert!(!machine.world().is_door_open(room_coord(), door));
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
        assert!(machine.world().is_door_open(room_coord(), door));
        assert!(!go(&mut machine, Dir::Left).blocked);
        assert!(machine.world().is_door_open(room_coord(), door));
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
        assert!(machine.world().is_complete());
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
        assert_eq!(machine.world().current_room_coord(), b);
        assert_eq!(machine.world().player_pos(), Some(pos(0, 1)));
    }

    #[test]
    fn missing_adjacent_room_blocks_transition() {
        let world = world_with_room(3, 3, pos(0, 1));
        let mut machine = TurnMachine::new(world);

        assert!(go(&mut machine, Dir::Left).blocked);
        assert_eq!(machine.world().current_room_coord(), room_coord());
        assert_eq!(machine.world().player_pos(), Some(pos(0, 1)));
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
        assert_eq!(machine.world().current_room_coord(), a);
        assert_eq!(machine.world().player_pos(), Some(pos(2, 1)));
    }
}
