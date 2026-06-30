use super::coord::GridPos;

pub(crate) const FLOOR: TileId = 0;
pub(crate) const WALL: TileId = 1;
pub(crate) type TileId = usize;

#[derive(Debug, Clone)]
pub(crate) struct TileDef {
    pub(super) blocks: bool,
}

pub(super) fn default_tile_defs() -> Vec<TileDef> {
    vec![TileDef { blocks: false }, TileDef { blocks: true }]
}

#[derive(Debug, Clone)]
pub(super) struct Grid {
    width: i32,
    height: i32,
    cells: Vec<TileId>,
}

impl Grid {
    pub(super) fn new(width: i32, height: i32, fill: TileId) -> Self {
        assert!(width > 0 && height > 0);
        Self {
            width,
            height,
            cells: vec![fill; (width * height) as usize],
        }
    }

    pub(super) fn in_bounds(&self, pos: GridPos) -> bool {
        pos.x >= 0 && pos.y >= 0 && pos.x < self.width && pos.y < self.height
    }

    pub(super) fn set(&mut self, pos: GridPos, tile: TileId) -> Result<(), String> {
        let i = self.index(pos)?;
        self.cells[i] = tile;
        Ok(())
    }

    pub(super) fn tile(&self, pos: GridPos) -> Option<TileId> {
        self.index(pos).ok().map(|i| self.cells[i])
    }

    pub(super) fn cells(&self) -> &[TileId] {
        &self.cells
    }

    fn index(&self, pos: GridPos) -> Result<usize, String> {
        if self.in_bounds(pos) {
            Ok((pos.y * self.width + pos.x) as usize)
        } else {
            Err(format!("position out of bounds: {pos:?}"))
        }
    }
}
