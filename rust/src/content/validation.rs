use std::collections::HashSet;

use crate::core::turn::entry_position;
use crate::core::{Dir, DoorMode, EntityTypeKind, GridPos, Room, World};

impl World {
    pub(crate) fn validate(&self) -> Result<(), String> {
        validate_world(self)
    }
}

pub(crate) fn validate_world(world: &World) -> Result<(), String> {
    let mut player_count = 0;
    let mut key_types = HashSet::new();
    for (coord, room) in world.rooms() {
        for tile in room.terrain_cells() {
            if world.tile_defs().get(tile).is_none() {
                return Err(format!("unknown terrain tile {tile} in room {coord:?}"));
            }
        }
        for (_, entity) in room.entities() {
            match world.entity_types()[entity.type_id()].kind() {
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

    for (coord, room) in world.rooms() {
        let mut buttons = HashSet::new();
        let mut pressure_doors = HashSet::new();
        for (id, entity) in room.entities() {
            if !room.in_bounds(entity.pos()) {
                return Err(format!("entity {id} outside room {coord:?}"));
            }
            match world.entity_types()[entity.type_id()].kind() {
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

    for (coord, room) in world.rooms() {
        for dir in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
            let dest_coord = coord.step(dir);
            let Some(dest) = world.room(dest_coord) else {
                continue;
            };
            if room.size() != dest.size() {
                return Err(format!(
                    "adjacent rooms differ in size: {coord:?} -> {dest_coord:?}"
                ));
            }
            for exit in exit_edge(dir, room) {
                if room.terrain_blocks(exit, world.tile_defs()) || room.blocking_at(exit).is_some()
                {
                    continue;
                }
                let entry = entry_position(dir, dest, exit);
                if dest.terrain_blocks(entry, world.tile_defs())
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

fn exit_edge(dir: Dir, room: &Room) -> Vec<GridPos> {
    let (width, height) = room.size();
    match dir {
        Dir::Up => (0..width).map(|x| GridPos::new(x, 0)).collect(),
        Dir::Down => (0..width).map(|x| GridPos::new(x, height - 1)).collect(),
        Dir::Left => (0..height).map(|y| GridPos::new(0, y)).collect(),
        Dir::Right => (0..height).map(|y| GridPos::new(width - 1, y)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use crate::core::{EntityTypeKind, GridPos, Room, RoomCoord, World};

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
}
