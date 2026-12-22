use engine::*;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};

const MIN_PLY: usize = 8;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, pgn, out] = &args[..] else {
        eprintln!("usage: nnue_data games.pgn out.bin");
        std::process::exit(1);
    };

    let mut reader = BufReader::with_capacity(1 << 20, File::open(pgn)?);
    let mut writer = BufWriter::with_capacity(1 << 20, File::create(out)?);
    let mut line = Vec::new();
    let mut result = None;
    let (mut games, mut records) = (0u64, 0u64);

    while reader.read_until(b'\n', &mut line)? > 0 {
        let text = String::from_utf8_lossy(&line);
        if let Some(tag) = text.strip_prefix("[Result \"") {
            result = match tag.split('"').next() {
                Some("1-0") => Some(2u8),
                Some("0-1") => Some(0),
                Some("1/2-1/2") => Some(1),
                _ => None,
            };
        } else if text.starts_with("1. ")
            && text.contains("%eval")
            && let Some(result) = result
        {
            let validation = games % 20 == 0;
            for record in game_records(&text, result, validation) {
                writer.write_all(&record)?;
                records += 1;
            }
            games += 1;
            if games.is_multiple_of(50_000) {
                eprintln!("{games} games, {records} positions");
            }
        }
        line.clear();
    }

    writer.flush()?;
    println!("{games} games, {records} positions");
    Ok(())
}

fn game_records(movetext: &str, white_result: u8, validation: bool) -> Vec<[u8; 36]> {
    let mut pos = Position::new();
    let mut records = Vec::new();
    let mut ply = 0;
    let mut pending: Option<[u8; 36]> = None;
    let mut tokens = movetext.split_whitespace();

    while let Some(token) = tokens.next() {
        if token == "[%eval" {
            let eval = tokens
                .next()
                .and_then(|t| t.trim_end_matches(']').parse::<f32>().ok());
            pending = eval
                .filter(|_| ply >= MIN_PLY && !pos.is_in_check(pos.side_to_move))
                .map(|e| encode(&pos, (e * 100.0) as i32, white_result, validation));
            continue;
        }
        if !token.starts_with(|c: char| "abcdefghNBRQKO".contains(c)) {
            continue;
        }
        let Some(mv) = parse_san(&mut pos, token) else {
            break;
        };
        let quiet = !matches!(
            mv.flag,
            MoveFlag::Capture
                | MoveFlag::EnPassant
                | MoveFlag::Promotion
                | MoveFlag::PromotionCapture
        );
        records.extend(pending.take().filter(|_| quiet));
        pos.make_move(mv);
        ply += 1;
    }
    records
}

fn encode(pos: &Position, white_eval: i32, white_result: u8, validation: bool) -> [u8; 36] {
    let black = pos.side_to_move == Color::Black;
    let mut record = [0u8; 36];
    for sq in 0..64u8 {
        if let Some((color, piece)) = pos.piece_on(sq) {
            let theirs = color != pos.side_to_move;
            let code = piece as u8 + 1 + if theirs { 6 } else { 0 };
            let sq = if black { sq ^ 56 } else { sq } as usize;
            record[sq / 2] |= code << (4 * (sq % 2));
        }
    }
    let eval = if black { -white_eval } else { white_eval }.clamp(-3000, 3000) as i16;
    record[32..34].copy_from_slice(&eval.to_le_bytes());
    record[34] = if black {
        2 - white_result
    } else {
        white_result
    };
    record[35] = validation as u8;
    record
}

fn parse_san(pos: &mut Position, san: &str) -> Option<Move> {
    let san = san.trim_end_matches(['+', '#', '?', '!']);
    let legal = pos.get_legal_moves();

    if san.starts_with('O') {
        let flag = if san == "O-O" {
            MoveFlag::KingCastle
        } else {
            MoveFlag::QueenCastle
        };
        return legal.into_iter().find(|m| m.flag == flag);
    }

    let piece_of = |c| match c {
        'N' => Piece::Knight,
        'B' => Piece::Bishop,
        'R' => Piece::Rook,
        'Q' => Piece::Queen,
        'K' => Piece::King,
        _ => Piece::Pawn,
    };
    let (san, promotion) = match san.split_once('=') {
        Some((rest, p)) => (rest, p.chars().next().map(piece_of)),
        None => (san, None),
    };
    let piece = piece_of(san.chars().next()?);
    let squares = san
        .trim_start_matches(['N', 'B', 'R', 'Q', 'K'])
        .replace('x', "");
    let (from, to) = squares.split_at_checked(squares.len().checked_sub(2)?)?;
    let to = to.as_bytes();
    let to = to[1].checked_sub(b'1')? * 8 + to[0].checked_sub(b'a')?;

    let mut matches = legal.into_iter().filter(|m| {
        m.to == to
            && m.promotion == promotion
            && pos.piece_on(m.from).is_some_and(|(_, p)| p == piece)
            && from.bytes().all(|c| match c {
                b'a'..=b'h' => m.from % 8 == c - b'a',
                _ => m.from / 8 == c.wrapping_sub(b'1'),
            })
    });
    let mv = matches.next()?;
    matches.next().is_none().then_some(mv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_san_and_flips_for_black() {
        let mut pos = Position::from_fen("r3k3/1P6/8/3pP3/8/8/8/R3K2R w KQ d6 0 1");
        for (san, from, to) in [
            ("O-O", 4, 6),
            ("O-O-O", 4, 2),
            ("exd6", 36, 43),
            ("bxa8=N+", 49, 56),
            ("Rad1", 0, 3),
        ] {
            let mv = parse_san(&mut pos, san).unwrap();
            assert_eq!((mv.from, mv.to), (from, to), "{san}");
        }

        let pos = Position::from_fen("4k3/8/8/8/8/8/8/Q3K3 b - - 0 1");
        let r = encode(&pos, 900, 2, false);
        assert_eq!(r[28] & 15, 11);
        assert_eq!(i16::from_le_bytes([r[32], r[33]]), -900);
        assert_eq!(r[34], 0);
    }
}
