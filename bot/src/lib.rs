use engine::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

const PIECE_VALUES: [i32; 6] = [100, 320, 330, 500, 900, 10_000];
const CHECKMATE_SCORE: i32 = 1_000_000;
const TIMEOUT: i32 = i32::MAX;
const MAX_DEPTH: usize = 128;
const TT_SIZE: usize = 1 << 20;

const INFINITY: i32 = CHECKMATE_SCORE + 1;
const MATE_BOUND: i32 = CHECKMATE_SCORE - 1000;
const NO_EVAL: i32 = -CHECKMATE_SCORE;
const HISTORY_MAX: i32 = 16_384;
const PIECE_TO: usize = 2 * 6 * 64;
const NO_MOVE: usize = PIECE_TO;

const PHASE_WEIGHTS: [i32; 6] = [0, 1, 1, 2, 4, 0];
const MAX_PHASE: i32 = 24;

const NOT_A_FILE: u64 = 0xFEFEFEFEFEFEFEFE;
const NOT_H_FILE: u64 = 0x7F7F7F7F7F7F7F7F;

const PASSED_MG: [i32; 8] = [0, 0, 10, 20, 35, 60, 100, 0];
const PASSED_EG: [i32; 8] = [0, 0, 20, 40, 70, 120, 200, 0];

const DOUBLED_MG: i32 = 15;
const DOUBLED_EG: i32 = 25;
const ISOLATED_MG: i32 = 15;
const ISOLATED_EG: i32 = 20;
const KING_PROX: i32 = 5;

#[rustfmt::skip]
const MG_PST: [[i32; 64]; 6] = [
    [
         0,  0,  0,  0,  0,  0,  0,  0,
         5, 10, 10,-20,-20, 10, 10,  5,
         5, -5,-10,  0,  0,-10, -5,  5,
         0,  0,  0, 20, 20,  0,  0,  0,
         5,  5, 10, 25, 25, 10,  5,  5,
        10, 10, 20, 30, 30, 20, 10, 10,
        50, 50, 50, 50, 50, 50, 50, 50,
         0,  0,  0,  0,  0,  0,  0,  0,
    ],
    [
        -50,-40,-30,-30,-30,-30,-40,-50,
        -40,-20,  0,  5,  5,  0,-20,-40,
        -30,  5, 10, 15, 15, 10,  5,-30,
        -30,  0, 15, 20, 20, 15,  0,-30,
        -30,  5, 15, 20, 20, 15,  5,-30,
        -30,  0, 10, 15, 15, 10,  0,-30,
        -40,-20,  0,  0,  0,  0,-20,-40,
        -50,-40,-30,-30,-30,-30,-40,-50,
    ],
    [
        -20,-10,-10,-10,-10,-10,-10,-20,
        -10,  5,  0,  0,  0,  0,  5,-10,
        -10, 10, 10, 10, 10, 10, 10,-10,
        -10,  0, 10, 10, 10, 10,  0,-10,
        -10,  5,  5, 10, 10,  5,  5,-10,
        -10,  0,  5, 10, 10,  5,  0,-10,
        -10,  0,  0,  0,  0,  0,  0,-10,
        -20,-10,-10,-10,-10,-10,-10,-20,
    ],
    [
         0,  0,  0,  5,  5,  0,  0,  0,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
         5, 10, 10, 10, 10, 10, 10,  5,
         0,  0,  0,  0,  0,  0,  0,  0,
    ],
    [
        -20,-10,-10, -5, -5,-10,-10,-20,
        -10,  0,  5,  0,  0,  0,  0,-10,
        -10,  5,  5,  5,  5,  5,  0,-10,
          0,  0,  5,  5,  5,  5,  0, -5,
         -5,  0,  5,  5,  5,  5,  0, -5,
        -10,  0,  5,  5,  5,  5,  0,-10,
        -10,  0,  0,  0,  0,  0,  0,-10,
        -20,-10,-10, -5, -5,-10,-10,-20,
    ],
    [
         20, 30, 10,  0,  0, 10, 30, 20,
         20, 20,  0,  0,  0,  0, 20, 20,
        -10,-20,-20,-20,-20,-20,-20,-10,
        -20,-30,-30,-40,-40,-30,-30,-20,
        -30,-40,-40,-50,-50,-40,-40,-30,
        -30,-40,-40,-50,-50,-40,-40,-30,
        -30,-40,-40,-50,-50,-40,-40,-30,
        -30,-40,-40,-50,-50,-40,-40,-30,
    ],
];

#[rustfmt::skip]
const EG_PST: [[i32; 64]; 6] = [
    [
         0,  0,  0,  0,  0,  0,  0,  0,
         5,  5,  5,  5,  5,  5,  5,  5,
        10, 10, 10, 10, 10, 10, 10, 10,
        20, 20, 20, 20, 20, 20, 20, 20,
        30, 30, 30, 30, 30, 30, 30, 30,
        50, 50, 50, 50, 50, 50, 50, 50,
        80, 80, 80, 80, 80, 80, 80, 80,
         0,  0,  0,  0,  0,  0,  0,  0,
    ],
    [
        -50,-40,-30,-30,-30,-30,-40,-50,
        -40,-20,  0,  5,  5,  0,-20,-40,
        -30,  5, 10, 15, 15, 10,  5,-30,
        -30,  0, 15, 20, 20, 15,  0,-30,
        -30,  5, 15, 20, 20, 15,  5,-30,
        -30,  0, 10, 15, 15, 10,  0,-30,
        -40,-20,  0,  0,  0,  0,-20,-40,
        -50,-40,-30,-30,-30,-30,-40,-50,
    ],
    [
        -20,-10,-10,-10,-10,-10,-10,-20,
        -10,  5,  0,  0,  0,  0,  5,-10,
        -10, 10, 10, 10, 10, 10, 10,-10,
        -10,  0, 10, 10, 10, 10,  0,-10,
        -10,  5,  5, 10, 10,  5,  5,-10,
        -10,  0,  5, 10, 10,  5,  0,-10,
        -10,  0,  0,  0,  0,  0,  0,-10,
        -20,-10,-10,-10,-10,-10,-10,-20,
    ],
    [
         0,  0,  0,  5,  5,  0,  0,  0,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
         5, 10, 10, 10, 10, 10, 10,  5,
         0,  0,  0,  0,  0,  0,  0,  0,
    ],
    [
        -20,-10,-10, -5, -5,-10,-10,-20,
        -10,  0,  5,  0,  0,  0,  0,-10,
        -10,  5,  5,  5,  5,  5,  0,-10,
          0,  0,  5,  5,  5,  5,  0, -5,
         -5,  0,  5,  5,  5,  5,  0, -5,
        -10,  0,  5,  5,  5,  5,  0,-10,
        -10,  0,  0,  0,  0,  0,  0,-10,
        -20,-10,-10, -5, -5,-10,-10,-20,
    ],
    [
        -50,-30,-30,-30,-30,-30,-30,-50,
        -30,-30,  0,  0,  0,  0,-30,-30,
        -30,-10, 20, 30, 30, 20,-10,-30,
        -30,-10, 30, 40, 40, 30,-10,-30,
        -30,-10, 30, 40, 40, 30,-10,-30,
        -30,-10, 20, 30, 30, 20,-10,-30,
        -30,-20,-10,  0,  0,-10,-20,-30,
        -50,-40,-30,-20,-20,-30,-40,-50,
    ],
];

#[derive(Clone, Copy)]
enum TTFlag {
    Exact,
    LowerBound,
    UpperBound,
}

#[derive(Clone, Copy)]
struct TTEntry {
    hash: u64,
    depth: u32,
    score: i32,
    flag: TTFlag,
    best_move: Option<Move>,
}

impl Default for TTEntry {
    fn default() -> Self {
        TTEntry {
            hash: 0,
            depth: 0,
            score: 0,
            flag: TTFlag::Exact,
            best_move: None,
        }
    }
}

fn game_phase(pos: &Position) -> i32 {
    let mut phase = 0i32;
    for (piece, &weight) in PHASE_WEIGHTS.iter().enumerate() {
        let w = pos.bitboards.pieces[Color::White as usize][piece].count_ones() as i32;
        let b = pos.bitboards.pieces[Color::Black as usize][piece].count_ones() as i32;
        phase += (w + b) * weight;
    }
    phase.min(MAX_PHASE)
}

fn evaluate(pos: &Position) -> i32 {
    let phase = game_phase(pos);
    let mut mg = 0i32;
    let mut eg = 0i32;

    for piece in 0..6 {
        let value = PIECE_VALUES[piece];

        let mut wb = pos.bitboards.pieces[Color::White as usize][piece];
        while wb != 0 {
            let sq = wb.trailing_zeros() as usize;
            wb &= wb - 1;
            mg += value + MG_PST[piece][sq];
            eg += value + EG_PST[piece][sq];
        }

        let mut bb = pos.bitboards.pieces[Color::Black as usize][piece];
        while bb != 0 {
            let sq = bb.trailing_zeros() as usize;
            bb &= bb - 1;
            let mirrored = sq ^ 56;
            mg -= value + MG_PST[piece][mirrored];
            eg -= value + EG_PST[piece][mirrored];
        }
    }

    let wp = pos.bitboards.pieces[Color::White as usize][Piece::Pawn as usize];
    let bp = pos.bitboards.pieces[Color::Black as usize][Piece::Pawn as usize];

    let mut tmp = bp | ((bp & NOT_H_FILE) << 1) | ((bp & NOT_A_FILE) >> 1);

    tmp |= tmp >> 8;
    tmp |= tmp >> 16;
    tmp |= tmp >> 32;

    let w_passed = wp & !tmp;

    let mut tmp = wp | ((wp & NOT_H_FILE) << 1) | ((wp & NOT_A_FILE) >> 1);

    tmp |= tmp << 8;
    tmp |= tmp << 16;
    tmp |= tmp << 32;

    let b_passed = bp & !tmp;

    let mut wpp = w_passed;
    while wpp != 0 {
        let sq = wpp.trailing_zeros() as usize;
        wpp &= wpp - 1;
        let rank = sq / 8;
        mg += PASSED_MG[rank];
        eg += PASSED_EG[rank];
    }

    let mut bpp = b_passed;
    while bpp != 0 {
        let sq = bpp.trailing_zeros() as usize;
        bpp &= bpp - 1;
        let rank = (sq ^ 56) / 8;
        mg -= PASSED_MG[rank];
        eg -= PASSED_EG[rank];
    }

    let mut w_doubled = 0i32;
    let mut b_doubled = 0i32;

    for file in 0..8 {
        let mask = 0x0101010101010101u64 << file;

        let wn = ((wp & mask) >> file).count_ones() as i32;
        if wn > 1 {
            w_doubled += wn - 1;
        }

        let bn = ((bp & mask) >> file).count_ones() as i32;
        if bn > 1 {
            b_doubled += bn - 1;
        }
    }

    let mut w_isolated = 0i32;
    let mut b_isolated = 0i32;

    for file in 0..8usize {
        let file_mask = 0x0101010101010101u64 << file;

        let left = if file > 0 {
            0x0101010101010101u64 << (file - 1)
        } else {
            0
        };
        let right = if file < 7 {
            0x0101010101010101u64 << (file + 1)
        } else {
            0
        };

        if wp & file_mask != 0 && (wp & (left | right)) == 0 {
            w_isolated += (wp & file_mask).count_ones() as i32;
        }

        if bp & file_mask != 0 && (bp & (left | right)) == 0 {
            b_isolated += (bp & file_mask).count_ones() as i32;
        }
    }

    mg += (b_doubled - w_doubled) * DOUBLED_MG;
    eg += (b_doubled - w_doubled) * DOUBLED_EG;
    mg += (b_isolated - w_isolated) * ISOLATED_MG;
    eg += (b_isolated - w_isolated) * ISOLATED_EG;

    let wk =
        pos.bitboards.pieces[Color::White as usize][Piece::King as usize].trailing_zeros() as usize;
    let bk =
        pos.bitboards.pieces[Color::Black as usize][Piece::King as usize].trailing_zeros() as usize;

    let chebyshev = |a: usize, b: usize| -> i32 {
        let dr = ((a / 8) as i32 - (b / 8) as i32).abs();
        let df = ((a % 8) as i32 - (b % 8) as i32).abs();
        dr.max(df)
    };

    let mut wpp = w_passed;
    while wpp != 0 {
        let sq = wpp.trailing_zeros() as usize;
        wpp &= wpp - 1;
        let advancement = (sq / 8) as i32;
        eg += (chebyshev(bk, sq) - chebyshev(wk, sq)) * KING_PROX * advancement;
    }

    let mut bpp = b_passed;
    while bpp != 0 {
        let sq = bpp.trailing_zeros() as usize;
        bpp &= bpp - 1;
        let advancement = (7 - sq / 8) as i32;
        eg -= (chebyshev(wk, sq) - chebyshev(bk, sq)) * KING_PROX * advancement;
    }

    let score = (mg * phase + eg * (MAX_PHASE - phase)) / MAX_PHASE;

    if pos.side_to_move == Color::White {
        score
    } else {
        -score
    }
}

fn see(pos: &Position, mv: Move) -> i32 {
    fn find_lva(pos: &Position, sq: usize, side: Color, occ: u64) -> Option<(usize, i32)> {
        let idx = side as usize;

        let pawns = PAWN_ATTACKS[side.opposite() as usize][sq]
            & pos.bitboards.pieces[idx][Piece::Pawn as usize]
            & occ;
        if pawns != 0 {
            return Some((pawns.trailing_zeros() as usize, PIECE_VALUES[0]));
        }

        let knights = KNIGHT_ATTACKS[sq] & pos.bitboards.pieces[idx][Piece::Knight as usize] & occ;
        if knights != 0 {
            return Some((knights.trailing_zeros() as usize, PIECE_VALUES[1]));
        }

        let diag = get_bishop_attacks(sq, occ);
        let bishops = diag & pos.bitboards.pieces[idx][Piece::Bishop as usize];
        if bishops != 0 {
            return Some((bishops.trailing_zeros() as usize, PIECE_VALUES[2]));
        }

        let straight = get_rook_attacks(sq, occ);
        let rooks = straight & pos.bitboards.pieces[idx][Piece::Rook as usize];
        if rooks != 0 {
            return Some((rooks.trailing_zeros() as usize, PIECE_VALUES[3]));
        }

        let queens = (diag | straight) & pos.bitboards.pieces[idx][Piece::Queen as usize];
        if queens != 0 {
            return Some((queens.trailing_zeros() as usize, PIECE_VALUES[4]));
        }

        let kings = KING_ATTACKS[sq] & pos.bitboards.pieces[idx][Piece::King as usize] & occ;
        if kings != 0 {
            return Some((kings.trailing_zeros() as usize, PIECE_VALUES[5]));
        }
        None
    }

    if mv.flag == MoveFlag::EnPassant {
        return 0;
    }

    let to = mv.to as usize;
    let from = mv.from as usize;

    let Some((_, cap_p)) = pos.bitboards.mailbox[to] else {
        return 0;
    };

    let Some((_, mov_p)) = pos.bitboards.mailbox[from] else {
        return 0;
    };

    let mut targets = [0i32; 32];
    targets[0] = PIECE_VALUES[cap_p as usize];
    let mut n = 0;

    let mut piece_on_sq = mv
        .promotion
        .map_or(PIECE_VALUES[mov_p as usize], |p| PIECE_VALUES[p as usize]);

    let mut occ = {
        let mut o = 0u64;
        for c in 0..2 {
            for p in 0..6 {
                o |= pos.bitboards.pieces[c][p];
            }
        }
        o ^ (1u64 << from)
    };

    let mut side = pos.side_to_move.opposite();

    while n < 31 {
        let Some((lva_sq, lva_val)) = find_lva(pos, to, side, occ) else {
            break;
        };
        n += 1;
        targets[n] = piece_on_sq;
        piece_on_sq = lva_val;
        occ ^= 1u64 << lva_sq;
        side = side.opposite();
    }

    let mut gain = targets[n];
    for i in (0..n).rev() {
        gain = targets[i] - gain.max(0);
    }

    gain
}

fn build_lmr_table() -> Box<[[u32; 64]; 64]> {
    let mut t = Box::new([[0; 64]; 64]);

    for depth in 1..64 {
        for moves in 1..64 {
            let r = (depth as f64).ln() * (moves as f64).ln() / 2.0;
            t[depth][moves] = (r as u32).max(1);
        }
    }

    t
}

struct OpeningBook {
    positions: HashMap<String, Vec<(String, u32)>>,
    rng: Rng,
}

impl OpeningBook {
    fn new(data: &str) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos();

        #[cfg(target_arch = "wasm32")]
        let seed = js_sys::Date::now() as u32;

        let mut positions = HashMap::new();

        for entry in data.trim().split("pos ").skip(1) {
            let mut lines = entry.lines();
            let fen = match lines.next() {
                Some(l) => l.trim().to_string(),
                None => continue,
            };

            let moves: Vec<(String, u32)> = lines
                .filter_map(|line| {
                    let mut parts = line.split_whitespace();
                    let mv = parts.next()?.to_string();
                    let count = parts.next()?.parse().ok()?;
                    Some((mv, count))
                })
                .collect();

            if !moves.is_empty() {
                positions.insert(fen, moves);
            }
        }

        OpeningBook {
            positions,
            rng: Rng::new(seed),
        }
    }

    fn get_move(&mut self, pos: &mut Position) -> Option<Move> {
        let fen = pos.to_fen();
        let key = fen.splitn(5, ' ').take(4).collect::<Vec<_>>().join(" ");

        let book_moves = self.positions.get(&key)?;

        let weights: Vec<f64> = book_moves.iter().map(|(_, n)| (*n as f64).sqrt()).collect();
        let total: f64 = weights.iter().sum();
        let roll = (self.rng.next_u64() as f64 / u64::MAX as f64) * total;

        let mut cumul = 0.0;
        let mut chosen = &book_moves[0].0;
        for (i, w) in weights.iter().enumerate() {
            cumul += w;
            if roll <= cumul {
                chosen = &book_moves[i].0;
                break;
            }
        }

        let b = chosen.as_bytes();
        if b.len() < 4 {
            return None;
        }

        let from = (b[1] - b'1') * 8 + (b[0] - b'a');
        let to = (b[3] - b'1') * 8 + (b[2] - b'a');
        let promo = if b.len() > 4 {
            match b[4] {
                b'q' => Some(Piece::Queen),
                b'r' => Some(Piece::Rook),
                b'b' => Some(Piece::Bishop),
                b'n' => Some(Piece::Knight),
                _ => None,
            }
        } else {
            None
        };

        pos.get_legal_moves()
            .into_iter()
            .find(|mv| mv.from == from && mv.to == to && mv.promotion == promo)
    }
}

fn is_quiet(mv: Move) -> bool {
    matches!(
        mv.flag,
        MoveFlag::Quiet | MoveFlag::DoublePawnPush | MoveFlag::KingCastle | MoveFlag::QueenCastle
    )
}

fn piece_to(pos: &Position, mv: Move) -> usize {
    let (color, piece) = pos.bitboards.mailbox[mv.from as usize].unwrap_or((0, 0));
    (color as usize * 6 + piece as usize) * 64 + mv.to as usize
}

fn pick_move(moves: &mut [(i32, Move)], i: usize) -> (i32, Move) {
    let mut best = i;
    for j in i + 1..moves.len() {
        if moves[j].0 > moves[best].0 {
            best = j;
        }
    }
    moves.swap(i, best);
    moves[i]
}

fn draw_score(pos: &Position) -> i32 {
    -50 * evaluate(pos).signum()
}

fn score_to_tt(score: i32, ply: usize) -> i32 {
    if score > MATE_BOUND {
        score + ply as i32
    } else if score < -MATE_BOUND {
        score - ply as i32
    } else {
        score
    }
}

fn score_from_tt(score: i32, ply: usize) -> i32 {
    if score > MATE_BOUND {
        score - ply as i32
    } else if score < -MATE_BOUND {
        score + ply as i32
    } else {
        score
    }
}

fn add_history(entry: &mut i16, bonus: i32) {
    *entry += (bonus - *entry as i32 * bonus.abs() / HISTORY_MAX) as i16;
}

pub struct Bot {
    pub depth: u32,
    pub max_time: Option<Duration>,
    killers: [[Option<Move>; 2]; MAX_DEPTH],
    history: [i16; PIECE_TO],
    cont_history: Box<[[i16; PIECE_TO]]>,
    played: [usize; MAX_DEPTH + 2],
    hashes: Vec<u64>,
    root_idx: usize,
    root_depth: i32,
    tt: Box<[TTEntry]>,
    static_evals: [i32; MAX_DEPTH],
    lmr_table: Box<[[u32; 64]; 64]>,
    book: Option<OpeningBook>,
    stop: Arc<AtomicBool>,
    deadline: Instant,
    nodes: u64,
    timed_out: bool,
}

impl Bot {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Bot {
            depth: u32::MAX,
            max_time: Some(Duration::from_millis(500)),
            killers: [[None; 2]; MAX_DEPTH],
            history: [0; PIECE_TO],
            cont_history: vec![[0; PIECE_TO]; PIECE_TO + 1].into_boxed_slice(),
            played: [NO_MOVE; MAX_DEPTH + 2],
            hashes: Vec::new(),
            root_idx: 0,
            root_depth: 0,
            tt: vec![TTEntry::default(); TT_SIZE].into_boxed_slice(),
            static_evals: [NO_EVAL; MAX_DEPTH],
            lmr_table: build_lmr_table(),
            book: Some(OpeningBook::new(include_str!("book.txt"))),
            stop: Arc::new(AtomicBool::new(false)),
            deadline: Instant::now(),
            nodes: 0,
            timed_out: false,
        }
    }

    pub fn with_depth(depth: u32) -> Self {
        Bot {
            depth,
            ..Bot::new()
        }
    }

    pub fn with_time(max_time: Duration) -> Self {
        Bot {
            max_time: Some(max_time),
            ..Bot::new()
        }
    }

    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    fn out_of_time(&mut self) -> bool {
        self.nodes += 1;
        if self.stop.load(Ordering::Relaxed)
            || (self.nodes & 1023 == 0 && Instant::now() >= self.deadline)
        {
            self.timed_out = true;
        }
        self.timed_out
    }

    fn is_repetition(&self, pos: &Position) -> bool {
        let current = self.hashes.len() - 1;
        let limit = (pos.halfmove_clock() as usize).min(current);
        (4..=limit)
            .step_by(2)
            .any(|back| self.hashes[current - back] == self.hashes[current])
    }

    fn quiet_history(&self, ply: usize, pt: usize) -> i32 {
        self.history[pt] as i32
            + self.cont_history[self.played[ply + 1]][pt] as i32
            + self.cont_history[self.played[ply]][pt] as i32
    }

    fn update_quiet_history(&mut self, ply: usize, pt: usize, bonus: i32) {
        add_history(&mut self.history[pt], bonus);
        add_history(&mut self.cont_history[self.played[ply + 1]][pt], bonus);
        add_history(&mut self.cont_history[self.played[ply]][pt], bonus);
    }

    fn score_move(&self, pos: &Position, mv: Move, ply: usize) -> i32 {
        let promo_bonus = mv.promotion.map_or(0, |p| PIECE_VALUES[p as usize]);

        match mv.flag {
            MoveFlag::Capture | MoveFlag::PromotionCapture => {
                let see_val = see(pos, mv);
                if see_val >= 0 {
                    1_000_000 + see_val + promo_bonus
                } else {
                    -1_000_000 + see_val + promo_bonus
                }
            }

            MoveFlag::EnPassant => 1_000_000,

            MoveFlag::Promotion => 950_000 + promo_bonus,

            _ => {
                let k = self.killers[ply];
                if k[0] == Some(mv) {
                    return 900_000;
                } else if k[1] == Some(mv) {
                    return 800_000;
                }

                let pt = piece_to(pos, mv);
                let penalty = if pos.is_attacked_by_pawn(mv.to, pos.side_to_move.opposite()) {
                    PIECE_VALUES[(pt / 64) % 6]
                } else {
                    0
                };

                self.quiet_history(ply, pt) - penalty
            }
        }
    }

    fn score_moves(
        &self,
        pos: &Position,
        moves: Vec<Move>,
        ply: usize,
        tt_move: Option<Move>,
    ) -> Vec<(i32, Move)> {
        moves
            .into_iter()
            .map(|mv| {
                let score = if Some(mv) == tt_move {
                    i32::MAX
                } else {
                    self.score_move(pos, mv, ply)
                };
                (score, mv)
            })
            .collect()
    }

    fn quiescence(&mut self, pos: &mut Position, ply: usize, mut alpha: i32, beta: i32) -> i32 {
        if self.out_of_time() {
            return TIMEOUT;
        }

        if ply >= MAX_DEPTH - 1 {
            return evaluate(pos);
        }

        let side = pos.side_to_move;
        let in_check = pos.is_in_check(side);

        let mut best = -CHECKMATE_SCORE + ply as i32;

        if !in_check {
            best = evaluate(pos);
            if best >= beta {
                return best;
            }
            alpha = alpha.max(best);
        }

        let moves = if in_check {
            pos.get_pseudo_legal_moves()
        } else {
            pos.get_pseudo_legal_captures()
        };
        let mut moves = self.score_moves(pos, moves, ply, None);

        for i in 0..moves.len() {
            let (order, mv) = pick_move(&mut moves, i);
            if !in_check && order < 0 {
                break;
            }

            self.played[ply + 2] = piece_to(pos, mv);
            let undo = pos.make_move(mv);
            if pos.is_in_check(side) {
                pos.undo_move(mv, undo);
                continue;
            }
            let raw = self.quiescence(pos, ply + 1, -beta, -alpha);
            pos.undo_move(mv, undo);

            if raw == TIMEOUT {
                return TIMEOUT;
            }

            let score = -raw;
            best = best.max(score);
            alpha = alpha.max(score);

            if alpha >= beta {
                break;
            }
        }

        best
    }

    fn negamax(
        &mut self,
        pos: &mut Position,
        mut depth: i32,
        ply: usize,
        mut alpha: i32,
        beta: i32,
        excluded: Option<Move>,
    ) -> i32 {
        if self.out_of_time() {
            return TIMEOUT;
        }

        if ply >= MAX_DEPTH - 1 {
            return evaluate(pos);
        }

        let side = pos.side_to_move;
        let in_check = pos.is_in_check(side);
        let hash = pos.zobrist_hash();

        self.hashes.truncate(self.root_idx + ply);
        self.hashes.push(hash);

        if self.is_repetition(pos) || (pos.halfmove_clock() >= 100 && !in_check) {
            return draw_score(pos);
        }

        let can_extend = excluded.is_none() && ply < 2 * self.root_depth as usize;
        if in_check && can_extend {
            depth += 1;
        }

        if depth <= 0 {
            return self.quiescence(pos, ply, alpha, beta);
        }

        let is_pv = beta - alpha > 1;
        let tt_idx = (hash as usize) & (TT_SIZE - 1);
        let tt_entry = Some(self.tt[tt_idx]).filter(|e| e.hash == hash);
        let tt_move = tt_entry.and_then(|e| e.best_move);

        if let Some(entry) = tt_entry
            && !is_pv
            && excluded.is_none()
            && entry.depth as i32 >= depth
        {
            let score = score_from_tt(entry.score, ply);
            let usable = match entry.flag {
                TTFlag::Exact => true,
                TTFlag::LowerBound => score >= beta,
                TTFlag::UpperBound => score <= alpha,
            };
            if usable {
                return score;
            }
        }

        let eval = if in_check { NO_EVAL } else { evaluate(pos) };
        self.static_evals[ply] = eval;

        let improving = !in_check
            && ply >= 2
            && self.static_evals[ply - 2] != NO_EVAL
            && eval > self.static_evals[ply - 2];

        if !is_pv && !in_check && excluded.is_none() && beta.abs() < MATE_BOUND {
            if depth <= 6 && eval - 80 * (depth - improving as i32) >= beta {
                return eval;
            }

            let has_pieces = (1..=4).any(|p| pos.bitboards.pieces[side as usize][p] != 0);

            if depth >= 3 && eval >= beta && has_pieces && self.played[ply + 1] != NO_MOVE {
                let r = 3 + depth / 4;

                self.played[ply + 2] = NO_MOVE;
                let null_undo = pos.make_null_move();
                let raw = self.negamax(pos, depth - 1 - r, ply + 1, -beta, -beta + 1, None);
                pos.undo_null_move(null_undo);

                if raw == TIMEOUT {
                    return TIMEOUT;
                }

                if -raw >= beta {
                    return beta;
                }
            }
        }

        let mut singular = 0;
        if let Some(entry) = tt_entry
            && let Some(tm) = tt_move
            && can_extend
            && depth >= 8
            && entry.depth as i32 >= depth - 3
            && !matches!(entry.flag, TTFlag::UpperBound)
            && entry.score.abs() < MATE_BOUND
        {
            let singular_beta = entry.score - 2 * depth;
            let score = self.negamax(
                pos,
                (depth - 1) / 2,
                ply,
                singular_beta - 1,
                singular_beta,
                Some(tm),
            );

            if score == TIMEOUT {
                return TIMEOUT;
            }

            if score < singular_beta {
                singular = 1;
            } else if !is_pv && singular_beta >= beta {
                return singular_beta;
            }
        }

        let mut moves = self.score_moves(pos, pos.get_pseudo_legal_moves(), ply, tt_move);

        let original_alpha = alpha;
        let mut best_score = -INFINITY;
        let mut best_move = None;
        let mut searched = 0;
        let mut quiets = [0usize; 64];
        let mut n_quiets = 0;

        for i in 0..moves.len() {
            let (_, mv) = pick_move(&mut moves, i);
            if Some(mv) == excluded {
                continue;
            }

            let quiet = is_quiet(mv);
            let pt = piece_to(pos, mv);

            if quiet && !is_pv && !in_check && depth <= 6 && best_score > -MATE_BOUND {
                let max_quiets = (3 + depth * depth) / if improving { 1 } else { 2 };
                if n_quiets as i32 >= max_quiets || eval + 100 + 100 * depth <= alpha {
                    continue;
                }
            }

            let history = if quiet {
                self.quiet_history(ply, pt)
            } else {
                0
            };

            self.played[ply + 2] = pt;
            let undo = pos.make_move(mv);
            if pos.is_in_check(side) {
                pos.undo_move(mv, undo);
                continue;
            }
            searched += 1;

            let gives_check = pos.is_in_check(pos.side_to_move);
            let new_depth = depth - 1 + if Some(mv) == tt_move { singular } else { 0 };

            let raw = if searched == 1 {
                self.negamax(pos, new_depth, ply + 1, -beta, -alpha, None)
            } else {
                let reduction = if searched > 3 && depth >= 3 && quiet && !in_check && !gives_check
                {
                    let r = self.lmr_table[(depth as usize).min(63)][searched.min(63)] as i32
                        - is_pv as i32
                        - improving as i32
                        - (history / 8192).clamp(-2, 2);
                    r.clamp(0, depth - 2)
                } else {
                    0
                };

                let mut zw = self.negamax(
                    pos,
                    new_depth - reduction,
                    ply + 1,
                    -alpha - 1,
                    -alpha,
                    None,
                );

                if zw != TIMEOUT && reduction > 0 && -zw > alpha {
                    zw = self.negamax(pos, new_depth, ply + 1, -alpha - 1, -alpha, None);
                }

                if zw != TIMEOUT && -zw > alpha && -zw < beta {
                    zw = self.negamax(pos, new_depth, ply + 1, -beta, -alpha, None);
                }

                zw
            };

            pos.undo_move(mv, undo);

            if raw == TIMEOUT {
                return TIMEOUT;
            }

            let score = -raw;
            best_score = best_score.max(score);

            if score > alpha {
                alpha = score;
                best_move = Some(mv);
            }

            if alpha >= beta {
                if quiet {
                    let k = &mut self.killers[ply];
                    if k[0] != Some(mv) {
                        k[1] = k[0];
                        k[0] = Some(mv);
                    }

                    let bonus = (16 * depth * depth).min(1600);
                    self.update_quiet_history(ply, pt, bonus);
                    for &other in &quiets[..n_quiets] {
                        self.update_quiet_history(ply, other, -bonus);
                    }
                }
                break;
            }

            if quiet && n_quiets < quiets.len() {
                quiets[n_quiets] = pt;
                n_quiets += 1;
            }
        }

        if searched == 0 {
            return if excluded.is_some() {
                alpha
            } else if in_check {
                -CHECKMATE_SCORE + ply as i32
            } else {
                0
            };
        }

        if excluded.is_none() {
            self.tt[tt_idx] = TTEntry {
                hash,
                depth: depth as u32,
                score: score_to_tt(best_score, ply),
                flag: if best_score >= beta {
                    TTFlag::LowerBound
                } else if best_score > original_alpha {
                    TTFlag::Exact
                } else {
                    TTFlag::UpperBound
                },
                best_move: best_move.or(tt_move),
            };
        }

        best_score
    }

    pub fn best_move(&mut self, gs: &mut GameState) -> Option<Move> {
        if let Some(book) = &mut self.book
            && let Some(mv) = book.get_move(&mut gs.position)
        {
            return Some(mv);
        }

        self.deadline = Instant::now() + self.max_time.unwrap_or(Duration::from_millis(500));
        self.timed_out = false;
        self.killers = [[None; 2]; MAX_DEPTH];
        self.played = [NO_MOVE; MAX_DEPTH + 2];
        self.hashes = gs.past_hashes().collect();
        self.root_idx = self.hashes.len();
        self.hashes.push(gs.position.zobrist_hash());
        self.static_evals[0] = if gs.position.is_in_check(gs.position.side_to_move) {
            NO_EVAL
        } else {
            evaluate(&gs.position)
        };

        let legal = gs.position.get_legal_moves();
        let mut moves = self.score_moves(&gs.position, legal, 0, None);
        moves.sort_by_key(|&(order, _)| -order);

        let mut best_move = moves.first()?.1;
        let mut prev_score = 0;

        for depth in 1..=self.depth.min(MAX_DEPTH as u32 - 1) as i32 {
            if Instant::now() >= self.deadline {
                break;
            }
            self.root_depth = depth;

            let mut delta = 50;
            let (mut alpha, mut beta) = if depth < 3 {
                (-INFINITY, INFINITY)
            } else {
                (
                    (prev_score - delta).max(-INFINITY),
                    (prev_score + delta).min(INFINITY),
                )
            };

            loop {
                let mut best_score = -INFINITY;
                let mut raised = alpha;

                for i in 0..moves.len() {
                    let mv = moves[i].1;
                    self.played[2] = piece_to(&gs.position, mv);
                    let pos = &mut gs.position;
                    let undo = pos.make_move(mv);

                    let mut raw = TIMEOUT;
                    if i > 0 {
                        raw = self.negamax(pos, depth - 1, 1, -raised - 1, -raised, None);
                    }
                    if i == 0 || (raw != TIMEOUT && -raw > raised) {
                        raw = self.negamax(pos, depth - 1, 1, -beta, -raised, None);
                    }

                    gs.position.undo_move(mv, undo);

                    if raw == TIMEOUT {
                        return Some(best_move);
                    }

                    let score = -raw;
                    best_score = best_score.max(score);

                    if score > raised {
                        raised = score;
                        best_move = mv;
                        moves[..=i].rotate_right(1);
                    }

                    if score >= beta {
                        break;
                    }
                }

                if best_score <= alpha {
                    alpha = (best_score - delta).max(-INFINITY);
                } else if best_score >= beta {
                    beta = (best_score + delta).min(INFINITY);
                } else {
                    prev_score = best_score;
                    break;
                }
                delta *= 2;
            }
        }

        Some(best_move)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_rooks_mate_without_repeating() {
        let mut gs = GameState::from_fen("8/8/8/4k3/8/8/8/KRR5 w - - 0 1");
        let mut bot = Bot::with_depth(6);
        bot.max_time = Some(Duration::from_secs(60));
        while gs.result == GameResult::Ongoing {
            let mv = bot.best_move(&mut gs).unwrap();
            gs.make_move(mv).unwrap();
        }
        assert_eq!(gs.result, GameResult::Checkmate(Color::White));
    }

    #[test]
    fn sees_repetitions_from_the_game() {
        let mut gs = GameState::from_fen("6k1/8/8/8/8/8/8/KQ6 w - - 0 1");
        for (from, to) in [(1, 2), (62, 63), (2, 1), (63, 62)] {
            let mv = gs
                .position
                .get_legal_moves()
                .into_iter()
                .find(|m| m.from == from && m.to == to)
                .unwrap();
            gs.make_move(mv).unwrap();
        }

        let mut bot = Bot::new();
        bot.hashes = gs.past_hashes().collect();
        bot.hashes.push(gs.position.zobrist_hash());
        assert!(bot.is_repetition(&gs.position));
        bot.hashes[0] = 0;
        assert!(!bot.is_repetition(&gs.position));
    }

    #[test]
    fn stop_flag_ends_the_search() {
        let mut bot = Bot::with_time(Duration::from_secs(3600));
        bot.stop_flag().store(true, Ordering::Relaxed);
        let mut gs = GameState::from_fen("6k1/8/8/8/8/8/8/KQ6 w - - 0 1");
        assert!(bot.best_move(&mut gs).is_some());
    }
}
