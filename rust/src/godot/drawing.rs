use ::godot::global::Key;
use ::godot::prelude::*;

use crate::core::{Dir, DoorMode, EntityId, EntityState, EntityTypeKind, GridPos};

use super::root::TopdownRoot;

pub(super) const CELL: f32 = 48.0;
pub(super) const ENTITY_SIZE: f32 = CELL * 0.68;
pub(super) const STATUS_STRIP: f32 = 32.0;
pub(super) const ANIMATION_SECONDS: f32 = 0.12;

#[derive(Clone, Copy)]
pub(super) struct EntityAnim {
    pub(super) from: GridPos,
    pub(super) to: GridPos,
    pub(super) elapsed: f32,
}

pub(super) struct DrawEntity {
    pub(super) id: EntityId,
    pub(super) kind: EntityTypeKind,
    pub(super) state: EntityState,
    pub(super) pos: GridPos,
}

impl TopdownRoot {
    pub(super) fn draw_entity(&mut self, entity: &DrawEntity, origin: Vector2) {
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

    pub(super) fn draw_rect(&mut self, position: Vector2, size: Vector2, color: Color) {
        self.base_mut().draw_rect(Rect2::new(position, size), color);
    }
}

pub(super) fn direction_for_key(key: Key) -> Option<Dir> {
    match key {
        Key::UP | Key::W => Some(Dir::Up),
        Key::DOWN | Key::S => Some(Dir::Down),
        Key::LEFT | Key::A => Some(Dir::Left),
        Key::RIGHT | Key::D => Some(Dir::Right),
        _ => None,
    }
}

pub(super) fn board_origin(viewport_size: Vector2, room_size: Vector2i) -> Vector2 {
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

pub(super) fn draw_order(kind: &EntityTypeKind) -> i32 {
    match kind {
        EntityTypeKind::Button { .. } | EntityTypeKind::ExitMarker | EntityTypeKind::Key { .. } => {
            1
        }
        EntityTypeKind::Door { .. } => 2,
        EntityTypeKind::Block { .. } => 3,
        EntityTypeKind::Player => 4,
    }
}

pub(super) fn color(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}
