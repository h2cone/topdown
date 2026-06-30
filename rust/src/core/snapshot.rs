use super::coord::GridPos;
use super::entity::{DoorMode, EntityState, EntityTypeKind};
use super::world::World;

pub(crate) fn snapshot_lines(world: &World) -> Vec<String> {
    let mut lines = Vec::new();
    let coord = world.current_room_coord();
    let Some(room) = world.room(coord) else {
        return lines;
    };
    let (width, height) = room.size();

    lines.push(format!("room|{}|{}", coord.x, coord.y));
    lines.push(format!("room_size|{}|{}", width, height));
    lines.push(format!("complete|{}", world.is_complete() as i32));
    for (key, count) in world.inventory() {
        lines.push(format!("inventory|{key}|{count}"));
    }
    for y in 0..height {
        for x in 0..width {
            let pos = GridPos::new(x, y);
            if room.terrain_blocks(pos, world.tile_defs()) {
                lines.push(format!("tile|{x}|{y}|wall"));
            }
        }
    }

    let mut entities: Vec<_> = room.entities().collect();
    entities.sort_by_key(|(id, _)| *id);
    for (id, entity) in entities {
        let (kind, state, tag) = match (
            world.entity_types()[entity.type_id()].kind(),
            entity.state(),
        ) {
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
        lines.push(format!(
            "entity|{id}|{kind}|{}|{}|{state}|{tag}",
            entity.pos().x,
            entity.pos().y
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::snapshot_lines;
    use crate::core::{
        Dir, EntityTypeKind, GridPos, MoveCommand, Room, RoomCoord, TurnMachine, WALL, World,
    };

    fn pos(x: i32, y: i32) -> GridPos {
        GridPos::new(x, y)
    }

    #[test]
    fn snapshot_lines_are_pure_and_omit_collected_keys() {
        let coord = RoomCoord::new(0, 0);
        let mut world = World::new();
        world.add_room(coord, Room::new(3, 3)).unwrap();
        world.set_tile(coord, pos(0, 0), WALL).unwrap();
        world
            .spawn(coord, pos(1, 1), EntityTypeKind::Player)
            .unwrap();
        world
            .spawn(coord, pos(2, 1), EntityTypeKind::key("red"))
            .unwrap();
        let mut machine = TurnMachine::new(world);

        let outcome = machine.submit(MoveCommand { dir: Dir::Right }).unwrap();
        machine.finish_animation();

        assert!(!outcome.blocked);
        let lines = snapshot_lines(machine.world());
        assert!(lines.contains(&"room|0|0".to_owned()));
        assert!(lines.contains(&"room_size|3|3".to_owned()));
        assert!(lines.contains(&"inventory|red|1".to_owned()));
        assert!(lines.contains(&"tile|0|0|wall".to_owned()));
        assert!(!lines.iter().any(|line| line.contains("|key|")));
    }
}
