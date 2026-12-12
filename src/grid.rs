//! A two-dimensional array sized at run time, indexed `grid[x][y]` like the original's fixed arrays.
use std::ops::{Index, IndexMut};

#[derive(Clone)]
pub struct Grid<T> { w: usize, h: usize, data: Vec<T> }

impl<T: Copy> Grid<T> {
    pub fn new(w: usize, h: usize, value: T) -> Self { Grid { w, h, data: vec![value; w * h] } }
    pub fn width(&self) -> usize { self.w }
    pub fn height(&self) -> usize { self.h }
    pub fn fill(&mut self, value: T) { self.data.fill(value); }
}

impl<T> Index<usize> for Grid<T> {
    type Output = [T];
    #[inline]
    fn index(&self, x: usize) -> &[T] { &self.data[x * self.h..(x + 1) * self.h] }
}

impl<T> IndexMut<usize> for Grid<T> {
    #[inline]
    fn index_mut(&mut self, x: usize) -> &mut [T] { &mut self.data[x * self.h..(x + 1) * self.h] }
}
