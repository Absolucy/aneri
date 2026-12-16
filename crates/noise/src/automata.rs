// SPDX-License-Identifier: MPL-2.0
#![allow(clippy::too_many_arguments)]
use crate::make_rng;
use meowtonin::byond_fn;
use rand::{Rng, RngExt, distr::Bernoulli};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cell {
	Wall,
	Floor,
	// fixed cells are skipped by the automaton, so rooms and prefabs survive it
	FixedWall,
	FixedFloor,
}

impl Cell {
	pub(crate) fn is_floor(self) -> bool {
		matches!(self, Self::Floor | Self::FixedFloor)
	}

	pub(crate) fn is_fixed(self) -> bool {
		matches!(self, Self::FixedWall | Self::FixedFloor)
	}
}

/// Row-major grid with a one-cell fixed border around it, so counting the
/// neighbors of an edge cell needs no bounds checks.
pub(crate) struct Grid {
	pub(crate) width: usize,
	pub(crate) height: usize,
	cells: Vec<Cell>,
	scratch: Vec<Cell>,
}

impl Grid {
	/// Every inner cell starts as a wall.
	/// The border counts as floor if `edges_alive`.
	pub(crate) fn new(width: usize, height: usize, edges_alive: bool) -> Self {
		let border = if edges_alive {
			Cell::FixedFloor
		} else {
			Cell::FixedWall
		};
		let mut cells = vec![border; (width + 2) * (height + 2)];
		for y in 0..height {
			let start = Self::index_in(width, 0, y);
			cells[start..start + width].fill(Cell::Wall);
		}
		let scratch = cells.clone();
		Self {
			width,
			height,
			cells,
			scratch,
		}
	}

	fn index_in(width: usize, x: usize, y: usize) -> usize {
		(y + 1) * (width + 2) + x + 1
	}

	pub(crate) fn get(&self, x: usize, y: usize) -> Cell {
		self.cells[Self::index_in(self.width, x, y)]
	}

	pub(crate) fn set(&mut self, x: usize, y: usize, cell: Cell) {
		self.cells[Self::index_in(self.width, x, y)] = cell;
	}

	/// Turns every non-fixed cell into a floor with chance `floor_chance` (0 to 1).
	pub(crate) fn scatter(&mut self, floor_chance: f32, rng: &mut impl Rng) {
		let dist = Bernoulli::new(f64::from(floor_chance.clamp(0.0, 1.0)))
			.expect("clamped probability is in 0..=1");
		let stride = self.width + 2;
		for y in 1..=self.height {
			let row = &mut self.cells[y * stride + 1..][..self.width];
			for cell in row {
				if !cell.is_fixed() {
					*cell = if rng.sample(dist) {
						Cell::Floor
					} else {
						Cell::Wall
					};
				}
			}
		}
	}

	/// One automaton step: a floor stays a floor with at least `survival_limit`
	/// floor neighbors (of 8), a wall becomes a floor with at least `birth_limit`.
	pub(crate) fn step(&mut self, birth_limit: u32, survival_limit: u32) {
		let stride = self.width + 2;
		for y in 1..=self.height {
			let above = &self.cells[(y - 1) * stride..][..stride];
			let cur = &self.cells[y * stride..][..stride];
			let below = &self.cells[(y + 1) * stride..][..stride];
			let dst = &mut self.scratch[y * stride + 1..][..self.width];
			for x in 1..=self.width {
				let cell = cur[x];
				let limit = match cell {
					Cell::FixedWall | Cell::FixedFloor => {
						dst[x - 1] = cell;
						continue;
					}
					Cell::Floor => survival_limit,
					Cell::Wall => birth_limit,
				};
				let neighbors = u32::from(above[x - 1].is_floor())
					+ u32::from(above[x].is_floor())
					+ u32::from(above[x + 1].is_floor())
					+ u32::from(cur[x - 1].is_floor())
					+ u32::from(cur[x + 1].is_floor())
					+ u32::from(below[x - 1].is_floor())
					+ u32::from(below[x].is_floor())
					+ u32::from(below[x + 1].is_floor());
				dst[x - 1] = if neighbors >= limit {
					Cell::Floor
				} else {
					Cell::Wall
				};
			}
		}
		std::mem::swap(&mut self.cells, &mut self.scratch);
	}

	/// Walls off every floor with no path to a fixed floor (room, corridor or open prefab).
	pub(crate) fn remove_islands(&mut self) {
		let stride = self.width + 2;
		// borders stay marked reached so flood-fill never crosses them without bounds checks
		let mut reached = vec![true; stride * (self.height + 2)];
		let mut stack = Vec::new();
		for y in 1..=self.height {
			let row_start = y * stride + 1;
			reached[row_start..row_start + self.width].fill(false);
			for idx in row_start..row_start + self.width {
				if self.cells[idx] == Cell::FixedFloor {
					reached[idx] = true;
					stack.push(idx);
				}
			}
		}
		if stack.is_empty() {
			return;
		}

		while let Some(idx) = stack.pop() {
			for next in [idx - 1, idx + 1, idx - stride, idx + stride] {
				if !reached[next] && self.cells[next].is_floor() {
					reached[next] = true;
					stack.push(next);
				}
			}
		}

		for y in 1..=self.height {
			let row_start = y * stride + 1;
			for idx in row_start..row_start + self.width {
				if !reached[idx] && self.cells[idx] == Cell::Floor {
					self.cells[idx] = Cell::Wall;
				}
			}
		}
	}

	/// 1 for floor, 0 for wall, row by row without the border.
	pub(crate) fn to_flags(&self) -> Vec<u8> {
		let stride = self.width + 2;
		let mut flags = Vec::with_capacity(self.width * self.height);
		for y in 1..=self.height {
			let row = &self.cells[y * stride + 1..][..self.width];
			flags.extend(row.iter().map(|cell| u8::from(cell.is_floor())));
		}
		flags
	}
}

/// Generates a cellular automata noise grid, which can be used in procedural generation methods.
///
/// Returns a list of 1 (alive cell) and 0 (dead cell), row by row: cell `(x, y)`,
/// counting from 1, is at index `(y - 1) * width + x`.
///
/// Arguments:
/// * width: The width of the grid.
/// * height: The height of the grid.
/// * fill_percent: The chance (0 to 100) that a cell starts alive.
/// * iterations: The amount of iterations the cellular automata simulates before returning the results.
/// * birth_limit: A dead cell with at least this many alive neighbors (of 8) is born.
/// * survival_limit: An alive cell with fewer alive neighbors than this dies.
/// * edges_alive: Whether cells outside the grid count as alive (default false).
/// * seed: The same seed always gives the same grid.
///   Random if left out.
///
/// rust-g's `cnoise_generate` used strict comparisons, so its `birth_limit`
/// needs +1 here, and its `death_limit` is this `survival_limit`.
#[byond_fn(name = "aneri_raw_noise_cellular_automata")]
pub fn noise_cellular_automata(
	width: u32,
	height: u32,
	fill_percent: f32,
	iterations: u32,
	birth_limit: u32,
	survival_limit: u32,
	edges_alive: Option<bool>,
	seed: Option<u32>,
) -> Vec<u8> {
	let mut rng = make_rng(seed);
	let mut grid = Grid::new(
		width as usize,
		height as usize,
		edges_alive.unwrap_or(false),
	);
	grid.scatter(fill_percent / 100.0, &mut rng);
	for _ in 0..iterations {
		grid.step(birth_limit, survival_limit);
	}
	grid.to_flags()
}
