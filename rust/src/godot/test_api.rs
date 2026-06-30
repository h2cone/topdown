use ::godot::prelude::*;

use crate::core::snapshot::snapshot_lines;
use crate::core::{
    Dir, EntityTypeKind, GridPos, MoveCommand, Room, RoomCoord, TurnMachine, WALL, World,
};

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
        self.with_world(|world| world.set_tile(coord, GridPos::new(x, y), WALL))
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
                append_snapshot(machine.world(), &mut lines);
            }
            Err(error) => push_line(&mut lines, format!("error|{error}")),
        }
        lines
    }

    #[func]
    fn snapshot(&self) -> PackedStringArray {
        let mut lines = PackedStringArray::new();
        if let Some(machine) = &self.machine {
            append_snapshot(machine.world(), &mut lines);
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
    for line in snapshot_lines(world) {
        push_line(lines, line);
    }
}

fn push_line(lines: &mut PackedStringArray, line: String) {
    lines.push(line.as_str());
}
