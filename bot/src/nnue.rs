use engine::*;

const HIDDEN: usize = 128;
const SCALE: i32 = 400;
const QA: i32 = 255;
const QB: i32 = 64;

static NET: &[u8; (768 + 3) * HIDDEN * 2 + 4] = include_bytes!("net.bin");

pub struct Nnue {
    weights: Vec<[i16; HIDDEN]>,
    output: [[i16; HIDDEN]; 2],
    output_bias: i32,
    pieces: [[u64; 6]; 2],
    hidden: [[i16; HIDDEN]; 2],
}

impl Nnue {
    pub fn new() -> Self {
        let (shorts, bias) = NET.split_at(NET.len() - 4);
        let mut rows = shorts.chunks_exact(HIDDEN * 2).map(|row| {
            let mut values = [0i16; HIDDEN];
            for (value, bytes) in values.iter_mut().zip(row.chunks_exact(2)) {
                *value = i16::from_le_bytes([bytes[0], bytes[1]]);
            }
            values
        });

        Nnue {
            weights: rows.by_ref().take(768).collect(),
            pieces: [[0; 6]; 2],
            hidden: [rows.next().unwrap(); 2],
            output: [rows.next().unwrap(), rows.next().unwrap()],
            output_bias: i32::from_le_bytes(bias.try_into().unwrap()),
        }
    }

    pub fn evaluate(&mut self, pos: &Position) -> i32 {
        self.update(&pos.bitboards.pieces);

        let us = pos.side_to_move as usize;
        let mut sum = 0i32;
        for (hidden, output) in [us, 1 - us].into_iter().zip(&self.output) {
            for (&h, &w) in self.hidden[hidden].iter().zip(output) {
                let h = h.clamp(0, QA as i16);
                sum += h.wrapping_mul(w) as i32 * h as i32;
            }
        }

        (sum / QA + self.output_bias) * SCALE / (QA * QB)
    }

    fn update(&mut self, pieces: &[[u64; 6]; 2]) {
        for color in 0..2 {
            for piece in 0..6 {
                let now = pieces[color][piece];
                let mut changed = now ^ self.pieces[color][piece];
                while changed != 0 {
                    let sq = changed.trailing_zeros() as usize;
                    changed &= changed - 1;
                    let added = now >> sq & 1 == 1;

                    for side in 0..2 {
                        let plane = if color == side { piece } else { piece + 6 };
                        let row = &self.weights[plane * 64 + (sq ^ (56 * side))];
                        for (h, &w) in self.hidden[side].iter_mut().zip(row) {
                            *h = if added {
                                h.wrapping_add(w)
                            } else {
                                h.wrapping_sub(w)
                            };
                        }
                    }
                }
            }
        }
        self.pieces = *pieces;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_match_a_fresh_net() {
        let mut rng = Rng::new(7);
        let mut nnue = Nnue::new();
        for _ in 0..20 {
            let mut pos = Position::new();
            for _ in 0..80 {
                let moves = pos.get_legal_moves();
                if moves.is_empty() {
                    break;
                }
                pos.make_move(moves[rng.next_u32() as usize % moves.len()]);
                assert_eq!(nnue.evaluate(&pos), Nnue::new().evaluate(&pos));
            }
        }
    }

    #[test]
    fn both_colors_see_the_same_position() {
        let mut nnue = Nnue::new();
        let white = Position::from_fen("4k3/8/8/8/8/8/4P3/Q3K3 w - - 0 1");
        let black = Position::from_fen("q3k3/4p3/8/8/8/8/8/4K3 b - - 0 1");
        assert_eq!(nnue.evaluate(&white), nnue.evaluate(&black));
        assert!(nnue.evaluate(&white) > 300);
    }
}
