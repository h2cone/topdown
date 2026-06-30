use serde_json::Value;

use crate::core::{EntityTypeKind, GridPos, Room, RoomCoord, WALL, World};

impl World {
    pub(crate) fn from_ldtk_json(text: &str) -> Result<Self, String> {
        load_world(text)
    }
}

pub(crate) fn load_world(text: &str) -> Result<World, String> {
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
            1 => world.set_tile(
                coord,
                GridPos::new(i as i32 % width, i as i32 / width),
                WALL,
            )?,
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

#[cfg(test)]
mod tests {
    use crate::core::{GridPos, RoomCoord, World};

    fn pos(x: i32, y: i32) -> GridPos {
        GridPos::new(x, y)
    }

    #[test]
    fn ldtk_json_loads_playable_slice() {
        let world = World::from_ldtk_json(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../godot/pipeline/ldtk/tilemap.ldtk"
        )))
        .unwrap();

        assert_eq!(world.current_room_coord(), RoomCoord::new(0, 0));
        assert_eq!(world.player_pos(), Some(pos(1, 2)));
        assert_eq!(world.room_count(), 4);
    }
}
