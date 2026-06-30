use std::collections::HashMap;

use ::godot::classes::{FileAccess, INode2D, InputEvent, InputEventKey, Label, Node2D};
use ::godot::prelude::*;

use crate::core::{
    EntityId, EntityState, GridPos, MoveCommand, RoomCoord, TurnMachine, TurnOutcome, World,
};

use super::drawing::{
    ANIMATION_SECONDS, CELL, DrawEntity, EntityAnim, board_origin, color, direction_for_key,
    draw_order,
};

const WORLD_PATH: &str = "res://pipeline/ldtk/tilemap.ldtk";

#[derive(GodotClass)]
#[class(base = Node2D)]
pub(super) struct TopdownRoot {
    machine: Option<TurnMachine>,
    pub(super) animations: HashMap<EntityId, EntityAnim>,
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
        let current_room = machine.world().current_room_coord();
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
                .is_none_or(|machine| machine.world().is_complete())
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
        let world = self.machine.as_ref()?.world();
        let room = world.room(world.current_room_coord())?;
        let (width, height) = room.size();
        let room_size = Vector2i::new(width, height);
        let mut walls = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let pos = GridPos::new(x, y);
                if room.terrain_blocks(pos, world.tile_defs()) {
                    walls.push(pos);
                }
            }
        }

        let mut entities = Vec::new();
        for (id, entity) in room.entities() {
            let kind = world.entity_types()[entity.type_id()].kind().clone();
            let state = entity.state();
            if matches!(state, EntityState::Key { collected: true }) {
                continue;
            }
            entities.push(DrawEntity {
                id,
                kind,
                state,
                pos: entity.pos(),
            });
        }
        entities.sort_by_key(|entity| draw_order(&entity.kind));

        Some((room_size, walls, entities))
    }

    fn update_hud(&mut self) {
        let mut text = "Room 0,0".to_owned();
        if let Some(machine) = &self.machine {
            let world = machine.world();
            let current_room = world.current_room_coord();
            text = format!("Room {},{}", current_room.x, current_room.y);
            let mut keys: Vec<_> = world.inventory().iter().collect();
            keys.sort_by_key(|(key, _)| *key);
            if !keys.is_empty() {
                let key_bits: Vec<_> = keys
                    .into_iter()
                    .map(|(key, count)| format!("{key}:{count}"))
                    .collect();
                text.push_str("  Keys ");
                text.push_str(&key_bits.join(", "));
            }
            if world.is_complete() {
                text.push_str("  Complete");
            } else if !self.message.is_empty() {
                text.push_str("  ");
                text.push_str(&self.message);
            }
        }
        let mut hud = self.base().get_node_as::<Label>("HUD/Status");
        hud.set_text(text.as_str());
    }
}
