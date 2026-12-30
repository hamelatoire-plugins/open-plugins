//! One size of large partition, whose work is spread evenly over time (Open Convolution Reverb
//! ADR 0003).
//!
//! A [`Level`] convolves the part of a response from `2 * block` samples on, in partitions of
//! `block` samples. A block of input that has just filled is worked on while the next one fills,
//! and its output is played while the one after that does. So the output comes two blocks late, which
//! is why the part starts two blocks in.
//!
//! No FFT here runs in one go. The transform of a real signal is taken at the odd frequencies, as
//! one complex FFT of `block` points: `x[n] - i x[n + block]`, turned by half a bin. That FFT is
//! done as a matrix, columns and then rows, each a small FFT. It leaves the bins out of order, which
//! doesn't matter: the response's are in the same order, and all they do is multiply. A wrapped
//! sample comes back with its sign turned, in the half of the output that's thrown away.
//!
//! Everything is allocated in `new`, and nothing allocates after it.

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::f64::consts::PI;
use std::sync::Arc;

/// The FFT of one partition size, as `rows` FFTs of `columns` points and `columns` of `rows`.
struct Transform {
    rows: usize,
    columns: usize,
    row_fft: Arc<dyn Fft<f32>>,
    row_ifft: Arc<dyn Fft<f32>>,
    column_fft: Arc<dyn Fft<f32>>,
    column_ifft: Arc<dyn Fft<f32>>,
    /// The half-bin turn of each input sample, a row at a time.
    turns: Box<[Complex32]>,
    /// The turn between the columns' FFTs and the rows', a row at a time.
    twiddles: Box<[Complex32]>,
}

/// The unit vector at `turn` of a full circle, clockwise.
fn unit(turn: f64) -> Complex32 {
    let (sin, cos) = (-2.0 * PI * turn).sin_cos();
    Complex32::new(cos as f32, sin as f32)
}

impl Transform {
    fn new(block: usize) -> Self {
        let rows = 1usize << (block.ilog2() / 2);
        let columns = block / rows;
        let mut planner = FftPlanner::new();
        Self {
            rows,
            columns,
            row_fft: planner.plan_fft_forward(columns),
            row_ifft: planner.plan_fft_inverse(columns),
            column_fft: planner.plan_fft_forward(rows),
            column_ifft: planner.plan_fft_inverse(rows),
            turns: (0..block).map(|n| unit(n as f64 / (4 * block) as f64)).collect(),
            twiddles: (0..block).map(|i| unit(((i / columns) * (i % columns)) as f64 / block as f64)).collect(),
        }
    }

    fn scratch_len(&self) -> usize {
        [&self.row_fft, &self.row_ifft, &self.column_fft, &self.column_ifft].iter().map(|f| f.get_inplace_scratch_len()).max().unwrap_or(0)
    }

    /// Column `c` of the forward transform of `first` and then `second`, into `matrix`.
    fn forward_column(&self, c: usize, first: &[f32], second: &[f32], matrix: &mut [Complex32], work: &mut Work) {
        for (r, v) in work.column.iter_mut().enumerate() {
            let n = r * self.columns + c;
            *v = Complex32::new(first[n], -second[n]) * self.turns[n];
        }
        self.column_fft.process_with_scratch(&mut work.column, &mut work.scratch);
        for (r, v) in work.column.iter().enumerate() {
            let n = r * self.columns + c;
            matrix[n] = v * self.twiddles[n];
        }
    }

    /// Finishes a row of the forward transform in place, once every column is done.
    fn forward_row(&self, row: &mut [Complex32], work: &mut Work) {
        self.row_fft.process_with_scratch(row, &mut work.scratch);
    }

    /// Row `r` of the inverse transform, in place.
    fn inverse_row(&self, r: usize, row: &mut [Complex32], work: &mut Work) {
        self.row_ifft.process_with_scratch(row, &mut work.scratch);
        for (v, t) in row.iter_mut().zip(&self.twiddles[r * self.columns..]) {
            *v *= t.conj();
        }
    }

    /// Column `c` of the second half of the inverse transform's output, once every row is done.
    fn inverse_column(&self, c: usize, matrix: &[Complex32], out: &mut [f32], work: &mut Work) {
        for (r, v) in work.column.iter_mut().enumerate() {
            *v = matrix[r * self.columns + c];
        }
        self.column_ifft.process_with_scratch(&mut work.column, &mut work.scratch);
        for (r, v) in work.column.iter().enumerate() {
            let n = r * self.columns + c;
            out[n] = -(v * self.turns[n].conj()).im;
        }
    }
}

/// Room for one small FFT.
struct Work {
    column: Box<[Complex32]>,
    scratch: Box<[Complex32]>,
}

impl Work {
    fn new(transform: &Transform) -> Self {
        let zeros = |n| vec![Complex32::default(); n].into_boxed_slice();
        Self { column: zeros(transform.rows), scratch: zeros(transform.scratch_len()) }
    }
}

/// The spectra of a response's partitions of one size, shared between channels.
pub(crate) struct Level {
    block: usize,
    partitions: usize,
    transform: Transform,
    /// By row, then partition, then column, so each row's sum reads straight through. Scaled by
    /// `1 / block`, since the inverse FFT isn't.
    spectra: Box<[Complex32]>,
}

impl Level {
    /// Prepares `part`, which starts `2 * block` samples into the response. Not for the audio thread.
    pub fn new(part: &[f32], block: usize) -> Self {
        let transform = Transform::new(block);
        let (rows, columns) = (transform.rows, transform.columns);
        let partitions = part.len().div_ceil(block);
        let mut spectra = vec![Complex32::default(); partitions * block].into_boxed_slice();
        let mut work = Work::new(&transform);
        let mut matrix = vec![Complex32::default(); block];
        let silence = vec![0.0; block];
        let mut padded = vec![0.0; block];
        for (p, chunk) in part.chunks(block).enumerate() {
            padded.fill(0.0);
            for (to, h) in padded.iter_mut().zip(chunk) {
                *to = h / block as f32;
            }
            for c in 0..columns {
                transform.forward_column(c, &padded, &silence, &mut matrix, &mut work);
            }
            for (r, row) in matrix.chunks_mut(columns).enumerate() {
                transform.forward_row(row, &mut work);
                spectra[(r * partitions + p) * columns..][..columns].copy_from_slice(row);
            }
        }
        debug_assert_eq!(rows * columns, block);
        Self { block, partitions, transform, spectra }
    }

    /// The small pieces one block's work is cut into, in order: the forward columns, then for each
    /// row its forward FFT, one multiplication per partition and its inverse FFT, then the inverse
    /// columns. Gives the piece at `at` and its cost, or `None` after the last.
    fn piece(&self, at: usize) -> Option<(Piece, usize)> {
        let (rows, columns, partitions) = (self.transform.rows, self.transform.columns, self.partitions);
        // In multiplications of a bin, as measured.
        let row_cost = columns * (2 + columns.ilog2() as usize) / 2;
        let column_cost = rows * (8 + rows.ilog2() as usize) / 2;
        let per_row = partitions + 2;
        if at < columns {
            return Some((Piece::ForwardColumn(at), column_cost));
        }
        let at = at - columns;
        if at < rows * per_row {
            let r = at / per_row;
            return Some(match at % per_row {
                0 => (Piece::ForwardRow(r), row_cost),
                p if p <= partitions => (Piece::Multiply(r, p - 1), columns),
                _ => (Piece::InverseRow(r), row_cost),
            });
        }
        let c = at - rows * per_row;
        (c < columns).then_some((Piece::InverseColumn(c), column_cost))
    }

    /// The cost of every piece together.
    fn cost(&self) -> usize {
        (0..).map_while(|at| self.piece(at)).map(|(_, cost)| cost).sum()
    }
}

/// A piece of a block's work: one small FFT, or one partition's product with one row.
enum Piece {
    ForwardColumn(usize),
    ForwardRow(usize),
    Multiply(usize, usize),
    InverseRow(usize),
    InverseColumn(usize),
}

/// One channel's running state for a [`Level`].
pub(crate) struct Running {
    block: usize,
    /// Three blocks of input: the one being filled, and the last two.
    input: [Box<[f32]>; 3],
    /// Which of `input` is being filled. The next is the oldest.
    filling: usize,
    /// How much of it is filled.
    fill: usize,
    /// The output being played, and the one being worked out.
    playing: Box<[f32]>,
    next: Box<[f32]>,
    /// The input spectra of the last `partitions` blocks, a ring that `slot` points into, laid out
    /// as the response's.
    delay_line: Box<[Complex32]>,
    slot: usize,
    /// How many of them hold input. The others are silent, whatever is in them, so that a reset
    /// doesn't have to clear them all.
    filled: usize,
    matrix: Box<[Complex32]>,
    work: Work,
    /// The next piece of the block's work, and the cost of those done, of `cost` in all.
    piece: usize,
    done: usize,
    cost: usize,
}

impl Running {
    /// Empty state for one channel of `level`. Not for the audio thread.
    pub fn new(level: &Level) -> Self {
        let block = level.block;
        let zeros = || vec![0.0f32; block].into_boxed_slice();
        let complex = |n| vec![Complex32::default(); n].into_boxed_slice();
        Self {
            block,
            input: [zeros(), zeros(), zeros()],
            filling: 0,
            fill: 0,
            playing: zeros(),
            next: zeros(),
            delay_line: complex(level.partitions * block),
            slot: 0,
            filled: 0,
            matrix: complex(block),
            work: Work::new(&level.transform),
            piece: 0,
            done: 0,
            cost: level.cost(),
        }
    }

    /// Clears the state, as if the input had always been silent.
    pub fn reset(&mut self) {
        for b in self.input.iter_mut().chain([&mut self.playing, &mut self.next]) {
            b.fill(0.0);
        }
        (self.filling, self.fill, self.slot, self.filled, self.piece, self.done) = (0, 0, 0, 0, 0, 0);
    }

    /// Takes a slice of input, does its share of the work, and adds the output that goes with the
    /// slice after it to `out`. Slices are all the same length, a fraction of a block.
    pub fn advance(&mut self, level: &Level, input: &[f32], out: &mut [f32]) {
        debug_assert_eq!(self.block, level.block);
        let slice = input.len();
        self.input[self.filling][self.fill..self.fill + slice].copy_from_slice(input);
        self.fill += slice;
        // As many slices in, as many shares done. The last one always finishes the block.
        let due = self.cost * self.fill / self.block;
        while self.done < due {
            let Some((piece, cost)) = level.piece(self.piece) else { break };
            self.run(level, piece);
            self.piece += 1;
            self.done += cost;
        }
        if self.fill == self.block {
            self.fill = 0;
            self.filling = (self.filling + 1) % 3;
            std::mem::swap(&mut self.playing, &mut self.next);
            self.slot = (self.slot + 1) % level.partitions;
            self.filled = (self.filled + 1).min(level.partitions - 1);
            (self.piece, self.done) = (0, 0);
        }
        for (o, v) in out.iter_mut().zip(&self.playing[self.fill..]) {
            *o += v;
        }
    }

    fn run(&mut self, level: &Level, piece: Piece) {
        let (columns, partitions) = (level.transform.columns, level.partitions);
        let transform = &level.transform;
        match piece {
            Piece::ForwardColumn(c) => {
                let older = &self.input[(self.filling + 1) % 3];
                let newer = &self.input[(self.filling + 2) % 3];
                transform.forward_column(c, older, newer, &mut self.matrix, &mut self.work);
            }
            Piece::ForwardRow(r) => {
                let row = &mut self.matrix[r * columns..][..columns];
                transform.forward_row(row, &mut self.work);
                self.delay_line[(r * partitions + self.slot) * columns..][..columns].copy_from_slice(row);
                // The products add up here from now on.
                row.fill(Complex32::default());
            }
            Piece::Multiply(r, p) => {
                if p > self.filled {
                    return;
                }
                let slot = (self.slot + partitions - p) % partitions;
                let x = &self.delay_line[(r * partitions + slot) * columns..][..columns];
                let h = &level.spectra[(r * partitions + p) * columns..][..columns];
                let sum = &mut self.matrix[r * columns..][..columns];
                for ((s, x), h) in sum.iter_mut().zip(x).zip(h) {
                    *s += x * h;
                }
            }
            Piece::InverseRow(r) => transform.inverse_row(r, &mut self.matrix[r * columns..][..columns], &mut self.work),
            Piece::InverseColumn(c) => transform.inverse_column(c, &self.matrix, &mut self.next, &mut self.work),
        }
    }
}
