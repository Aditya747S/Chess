//! Current v2 database move/annotation codecs and PGN parsing.
//!
//! Standard games are stored as aix LOW-compressed move streams with zstd JSON
//! annotation anchors; variant games are stored as `CHESSVPGN1\n<variant>\n<PGN
//! movetext>` pass-through blobs. This module mirrors `src-tauri/src/db/pgn.rs`
//! and `annotations.rs` at v0.3.3 (HEAD `6ec75e5`).

use std::collections::BTreeMap;
use std::io::Read;
use std::ops::ControlFlow;

use aix_chess_compression::{
    CompressionLevel, Decoder, Encode, EncodedGame, Encoder, GameEvent,
};
use chrono::{NaiveDate, TimeZone, Utc};
use pgn_reader::{Nag, RawComment, RawTag, Reader, SanPlus as PgnSanPlus, Skip, Visitor};
use serde::{Deserialize, Serialize};
use shakmaty::fen::Fen as ShakmatyFen;
use shakmaty::san::SanPlus as ShakSanPlus;
use shakmaty::{CastlingMode, Chess, Color, FromSetup, Position};

use crate::{DbError, Result};

/// Magic prefix of a stored variant game: plain PGN movetext follows
/// `variant name\n`, because the aix format only describes standard chess.
pub const VARIANT_PGN_MAGIC: &[u8] = b"CHESSVPGN1\n";

pub fn decode_variant_pgn(bytes: &[u8]) -> Option<(&str, &str)> {
    let rest = bytes.strip_prefix(VARIANT_PGN_MAGIC)?;
    let text = std::str::from_utf8(rest).ok()?;
    let (variant, movetext) = text.split_once('\n')?;
    Some((variant, movetext))
}

pub fn encode_variant_pgn(variant: &str, movetext: &str) -> Vec<u8> {
    let mut blob = VARIANT_PGN_MAGIC.to_vec();
    blob.extend_from_slice(variant.as_bytes());
    blob.push(b'\n');
    blob.extend_from_slice(movetext.trim_end().as_bytes());
    blob
}

/// Render the new format's LOW-compressed move stream. The previous-move
/// position is saved in each variation frame as well as the current position:
/// sibling variations branch from the same parent even after a nested
/// variation ends.
pub fn decode_movetext(bytes: &[u8], fen: Option<&str>) -> std::result::Result<String, String> {
    if let Some((_, movetext)) = decode_variant_pgn(bytes) {
        return Ok(movetext.to_string());
    }
    let game = EncodedGame::from_bytes(bytes).map_err(|e| e.to_string())?;
    let Decoder::Naive(mut decoder) =
        Decoder::new_with_initial_fen(&game, fen).map_err(|e| e.to_string())?
    else {
        return Err("Database move trees require LOW compression".into());
    };
    let mut position = match fen {
        Some(fen) => chess_from_fen(fen)?,
        None => Chess::new(),
    };
    let mut previous: Option<Chess> = None;
    let mut stack = Vec::new();
    let mut output = Vec::new();
    let mut first_in_line = true;
    while let Some(event) = decoder.next_event() {
        match event.map_err(|e| e.to_string())? {
            GameEvent::Move(chess_move) => {
                if position.turn().is_white() || first_in_line {
                    output.push(format!(
                        "{}{}",
                        position.fullmoves(),
                        if position.turn().is_white() {
                            "."
                        } else {
                            "..."
                        }
                    ));
                }
                output.push(ShakSanPlus::from_move(position.clone(), chess_move).to_string());
                previous = Some(position.clone());
                position.play_unchecked(chess_move);
                first_in_line = false;
            }
            GameEvent::StartVariation => {
                let branch = previous.clone().ok_or("Variation before any move")?;
                stack.push((position.clone(), previous.clone()));
                position = branch;
                decoder.set_position(position.clone());
                output.push("(".into());
                first_in_line = true;
            }
            GameEvent::EndVariation => {
                (position, previous) = stack.pop().ok_or("Unmatched variation end")?;
                decoder.set_position(position.clone());
                output.push(")".into());
                first_in_line = true;
            }
        }
    }
    if !stack.is_empty() {
        return Err("Unclosed variation in move tree".into());
    }
    Ok(output.join(" "))
}

/// Event zero is the game root. Every move and variation boundary advances the
/// event counter, so annotations in sibling variations never share an anchor.
/// The payload is rebuilt and stored together with movedata on every save.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotations {
    pub events: BTreeMap<usize, Vec<Annotation>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum Annotation {
    Comment(String),
    Nag(u8),
}

impl Annotations {
    pub fn push(&mut self, event: usize, annotation: Annotation) {
        self.events.entry(event).or_default().push(annotation);
    }

    pub fn encode(&self) -> Option<Vec<u8>> {
        if self.events.is_empty() {
            return None;
        }
        let json = serde_json::to_vec(self).expect("annotations serialize");
        Some(zstd::bulk::compress(&json, 3).expect("Failed to compress annotations"))
    }

    pub fn decode(data: &[u8]) -> std::result::Result<Self, String> {
        decode_annotations(data)
    }
}

pub fn decode_annotations(data: &[u8]) -> std::result::Result<Annotations, String> {
    let decoder = zstd::stream::read::Decoder::new(data).map_err(|e| e.to_string())?;
    serde_json::from_reader(std::io::BufReader::new(decoder)).map_err(|e| e.to_string())
}

/// Aix returns annotation-free PGN with whitespace-delimited move numbers and
/// SAN, and parentheses for variations. Reinsert annotations without touching
/// those move numbers (including custom starting positions).
pub fn restore_movetext(
    moves: &str,
    data: Option<&[u8]>,
) -> std::result::Result<String, String> {
    let Some(data) = data else {
        return Ok(moves.to_owned());
    };
    let annotations = decode_annotations(data)?;
    let mut output = String::new();
    let mut event = 0;
    append_annotations(&mut output, annotations.events.get(&event));
    let separated = moves.replace('(', " ( ").replace(')', " ) ");
    for token in separated.split_whitespace() {
        output.push_str(token);
        output.push(' ');
        if token == "(" || token == ")" || !token.ends_with('.') {
            event += 1;
            append_annotations(&mut output, annotations.events.get(&event));
        }
    }
    if annotations.events.keys().any(|anchor| *anchor > event) {
        return Err("Annotation anchor exceeds the encoded move tree".into());
    }
    Ok(output.trim().to_owned())
}

fn append_annotations(output: &mut String, annotations: Option<&Vec<Annotation>>) {
    for annotation in annotations.into_iter().flatten() {
        match annotation {
            Annotation::Comment(text) => {
                output.push('{');
                output.push_str(text);
                output.push_str("} ");
            }
            Annotation::Nag(nag) => output.push_str(&format!("${nag} ")),
        }
    }
}

pub fn write_tags(tags: &BTreeMap<String, String>) -> String {
    let mut output = String::new();
    // Keep the Seven Tag Roster first, then all optional tags.
    const ROSTER: [&str; 7] = ["Event", "Site", "Date", "Round", "White", "Black", "Result"];
    for name in ROSTER {
        if let Some(value) = tags.get(name) {
            write_tag(&mut output, name, value);
        }
    }
    for (name, value) in tags {
        if !ROSTER.contains(&name.as_str()) {
            write_tag(&mut output, name, value);
        }
    }
    output
}

fn write_tag(output: &mut String, name: &str, value: &str) {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    output.push_str(&format!("[{name} \"{escaped}\"]\n"));
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Headers {
    pub event: Option<String>,
    pub site: Option<String>,
    pub round: Option<String>,
    pub fen: Option<String>,

    pub white: Option<String>,
    pub black: Option<String>,
    pub white_rating: Option<i16>,
    pub black_rating: Option<i16>,
    pub white_title: Option<String>,
    pub black_title: Option<String>,

    pub result: Option<String>,
    pub time_control: Option<String>,
    pub variant: Option<String>,
    pub date: Option<String>,
    pub utc_date: Option<String>,
    pub time: Option<String>,
    pub utc_time: Option<String>,
    /// All other PGN tags (ECO, Opening, FIDE IDs, teams, ...), kept as-is.
    pub other: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredGame {
    pub headers: Headers,
    pub movedata: Vec<u8>,
    pub ply_count: u16,
    pub annotations: Option<Vec<u8>>,
}

impl Headers {
    /// Extra tags stored in `games.other`, including the `Variant` header.
    pub fn other_tags(&self) -> BTreeMap<String, String> {
        let mut other = self.other.clone();
        if let Some(variant) = self.variant.as_deref() {
            other.insert("Variant".to_owned(), variant.to_owned());
        }
        other
    }
}

impl StoredGame {
    pub fn timestamp(&self) -> Option<i64> {
        build_utc_timestamp(
            self.headers
                .utc_date
                .as_deref()
                .or(self.headers.date.as_deref()),
            self.headers
                .utc_time
                .as_deref()
                .or(self.headers.time.as_deref()),
        )
    }

    pub fn variant_name(&self) -> Option<&str> {
        decode_variant_pgn(&self.movedata).map(|(name, _)| name)
    }
}

pub fn parse_single_game(pgn: &str) -> std::result::Result<StoredGame, String> {
    Reader::new(pgn.as_bytes())
        .read_game(&mut SingleGameProcessor)
        .map_err(|err| format!("failed to parse PGN: {err}"))?
        .ok_or_else(|| "no game found in PGN".to_owned())?
}

struct SingleGameProcessor;

impl Visitor for SingleGameProcessor {
    type Tags = Headers;
    type Movetext = GameInProcessing<'static>;
    type Output = std::result::Result<StoredGame, String>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(Headers::default())
    }

    fn begin_movetext(&mut self, tags: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        match GameInProcessing::new(tags, CompressionLevel::Low) {
            Ok(game) => ControlFlow::Continue(game),
            Err(error) => ControlFlow::Break(Err(error)),
        }
    }

    fn san(
        &mut self,
        movetext: &mut Self::Movetext,
        san_plus: PgnSanPlus,
    ) -> ControlFlow<Self::Output> {
        if let Err(err) = movetext.play_san(&san_plus) {
            let error_msg = format!("{err} in game with headers {:?}", movetext.headers);
            return ControlFlow::Break(Err(error_msg));
        }
        ControlFlow::Continue(())
    }

    fn begin_variation(
        &mut self,
        movetext: &mut Self::Movetext,
    ) -> ControlFlow<Self::Output, Skip> {
        if movetext.begin_variation() {
            ControlFlow::Continue(Skip(false))
        } else {
            ControlFlow::Continue(Skip(true))
        }
    }

    fn end_variation(&mut self, movetext: &mut Self::Movetext) -> ControlFlow<Self::Output> {
        movetext.end_variation();
        ControlFlow::Continue(())
    }

    fn tag(
        &mut self,
        tags: &mut Self::Tags,
        key: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output> {
        apply_tag(tags, key, value);
        ControlFlow::Continue(())
    }

    fn outcome(
        &mut self,
        movetext: &mut Self::Movetext,
        outcome: shakmaty::Outcome,
    ) -> ControlFlow<Self::Output> {
        movetext.headers.result = Some(outcome.to_string());
        ControlFlow::Continue(())
    }

    fn nag(&mut self, movetext: &mut Self::Movetext, nag: Nag) -> ControlFlow<Self::Output> {
        if let Some(pgn) = movetext.variant_pgn.as_mut() {
            pgn.push_str(&format!("${} ", nag.0));
        } else {
            movetext
                .annotations
                .push(movetext.event, Annotation::Nag(nag.0));
        }
        ControlFlow::Continue(())
    }

    fn partial_comment(
        &mut self,
        movetext: &mut Self::Movetext,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        movetext
            .pending_comment
            .push_str(&String::from_utf8_lossy(comment.as_bytes()));
        ControlFlow::Continue(())
    }

    fn comment(
        &mut self,
        movetext: &mut Self::Movetext,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        apply_comment(movetext, comment);
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, movetext: Self::Movetext) -> Self::Output {
        Ok(movetext.finish())
    }
}

pub struct GameInProcessing<'a> {
    headers: Headers,
    encoder: Encoder<'a>,
    annotations: Annotations,
    event: usize,
    pending_comment: String,
    pos: Chess,
    ply: u16,
    /// Turn of the initial FEN, for move numbers in a variant PGN.
    start_ply: u16,
    /// Some while storing a variant game as plain PGN movetext.
    variant_pgn: Option<String>,
    /// Ply at each open variation of the variant PGN.
    variant_ply_stack: Vec<u16>,
    /// Saved state for each variation, including the branch point for siblings.
    position_stack: Vec<VariationState>,
    /// The position before the last move was played, needed to branch variations.
    pos_before_last_move: Option<Chess>,
    /// The ply before the last move, for restoring ply in variations.
    ply_before_last_move: u16,
    /// Whether this encoder supports variations (only Low compression).
    supports_variations: bool,
}

struct VariationState {
    pos: Chess,
    ply: u16,
    pos_before_last_move: Option<Chess>,
    ply_before_last_move: u16,
}

impl GameInProcessing<'_> {
    fn new(headers: Headers, level: CompressionLevel) -> std::result::Result<Self, String> {
        let initial_fen = headers.fen.clone();
        let variant = headers
            .variant
            .as_deref()
            .filter(|name| !is_standard_variant_name(name))
            .map(str::to_owned);
        let mut start_ply = 0;
        let pos = match initial_fen.as_deref() {
            Some(fen) if variant.is_none() => chess_from_fen(fen)
                .map_err(|e| format!("invalid initial FEN '{fen}' in PGN tags: {e}"))?,
            Some(fen) => {
                // The aix encoder cannot describe variant positions; only
                // check that the FEN is well formed.
                let parsed = ShakmatyFen::from_ascii(fen.as_bytes())
                    .map_err(|e| format!("invalid initial FEN '{fen}' in PGN tags: {e}"))?;
                if parsed.as_setup().turn == Color::Black {
                    start_ply = 1;
                }
                Chess::new()
            }
            None => Chess::new(),
        };
        // Variant games keep their moves as text, so the encoder starts from
        // the standard position and is never asked to encode a variant move.
        let encoder_fen = if variant.is_some() {
            None
        } else {
            initial_fen.as_deref()
        };

        Ok(GameInProcessing {
            headers,
            encoder: Encoder::new_with_initial_fen(level, encoder_fen)
                .map_err(|e| format!("failed to initialize encoder with initial FEN: {e}"))?,
            annotations: Annotations::default(),
            event: 0,
            pending_comment: String::new(),
            pos: pos.clone(),
            ply: 0,
            start_ply,
            variant_pgn: variant.map(|_| String::new()),
            variant_ply_stack: vec![],
            position_stack: vec![],
            pos_before_last_move: None,
            ply_before_last_move: 0,
            supports_variations: level == CompressionLevel::Low,
        })
    }

    fn finish(mut self) -> StoredGame {
        self.close_variations();
        let ply_count = self.ply;
        let movedata = if let Some(mut pgn) = self.variant_pgn.take() {
            if let Some(result) = self
                .headers
                .result
                .as_deref()
                .filter(|result| !result.is_empty() && *result != "*")
            {
                if !pgn.trim_end().ends_with(result) {
                    pgn.push_str(result);
                    pgn.push(' ');
                }
            }
            let variant = self.headers.variant.clone().unwrap_or_default();
            encode_variant_pgn(&variant, &pgn)
        } else {
            self.encoder.finish().into_bytes()
        };
        StoredGame {
            annotations: self.annotations.encode(),
            headers: self.headers,
            movedata,
            ply_count,
        }
    }

    fn play_san(&mut self, san_plus: &PgnSanPlus) -> std::result::Result<(), String> {
        if let Some(pgn) = self.variant_pgn.as_mut() {
            let absolute = u32::from(self.start_ply) + u32::from(self.ply);
            let number = absolute / 2 + 1;
            pgn.push_str(&format!(
                "{number}{} ",
                if absolute % 2 == 0 { "." } else { "..." }
            ));
            pgn.push_str(&san_plus.to_string());
            pgn.push(' ');
            self.ply += 1;
            self.event += 1;
            return Ok(());
        }

        let chess_move = san_plus
            .san
            .to_move(&self.pos)
            .map_err(|_| format!("invalid move '{}' at ply {}", san_plus.san, self.ply + 1))?;

        self.pos_before_last_move = Some(self.pos.clone());
        self.ply_before_last_move = self.ply;
        self.pos.play_unchecked(chess_move);
        self.encoder
            .encode_move(chess_move)
            .map_err(|err| format!("failed to encode move: {err}"))?;
        self.ply += 1;
        self.event += 1;

        Ok(())
    }

    fn begin_variation(&mut self) -> bool {
        if !self.supports_variations {
            return false;
        }

        if let Some(pgn) = self.variant_pgn.as_mut() {
            self.variant_ply_stack.push(self.ply);
            self.ply = self.ply.saturating_sub(1);
            pgn.push_str("( ");
            return true;
        }

        self.encoder.encode_start_variation();
        self.event += 1;
        self.position_stack.push(VariationState {
            pos: self.pos.clone(),
            ply: self.ply,
            pos_before_last_move: self.pos_before_last_move.clone(),
            ply_before_last_move: self.ply_before_last_move,
        });

        if let Some(ref saved_pos) = self.pos_before_last_move {
            self.pos = saved_pos.clone();
            self.ply = self.ply_before_last_move;
        }

        true
    }

    fn end_variation(&mut self) {
        if let Some(pgn) = self.variant_pgn.as_mut() {
            if let Some(ply) = self.variant_ply_stack.pop() {
                self.ply = ply;
                pgn.push_str(") ");
            }
            return;
        }
        if let Some(saved) = self.position_stack.pop() {
            self.encoder.encode_end_variation();
            self.event += 1;
            self.pos = saved.pos;
            self.ply = saved.ply;
            self.pos_before_last_move = saved.pos_before_last_move;
            self.ply_before_last_move = saved.ply_before_last_move;
        }
    }

    fn close_variations(&mut self) {
        // Keep a retained prefix decodable by closing every variation before
        // storing it if import stopped on an invalid move inside a variation.
        while !self.position_stack.is_empty() || !self.variant_ply_stack.is_empty() {
            self.end_variation();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PgnParseOptions {
    /// Skip games that start illegally and retain the valid prefix of a game
    /// with a later illegal move, like `convert_pgn` at v0.3.3.
    pub continue_on_invalid_move: bool,
    /// Skip games whose parsed timestamp is at or before this Unix-seconds
    /// cutoff (inclusive), matching the current import command behavior.
    pub timestamp_cutoff: Option<i32>,
}

impl Default for PgnParseOptions {
    fn default() -> Self {
        Self {
            continue_on_invalid_move: true,
            timestamp_cutoff: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PgnBatchStats {
    pub read: usize,
    pub stored: usize,
    pub skipped: usize,
    pub done: bool,
}

#[derive(Debug)]
pub struct PgnBatchOutcome {
    pub stats: PgnBatchStats,
    pub error: Option<DbError>,
}

pub struct GameVisitor<F> {
    sink: F,
    options: PgnParseOptions,
    stats: PgnBatchStats,
}

impl<F> GameVisitor<F>
where
    F: FnMut(StoredGame) -> Result<()>,
{
    fn new(sink: F, options: PgnParseOptions) -> Self {
        Self {
            sink,
            options,
            stats: PgnBatchStats::default(),
        }
    }

    fn end_game_inner(
        &mut self,
        movetext: GameInProcessing<'static>,
    ) -> Result<()> {
        let game = movetext.finish();
        if let (Some(cutoff), Some(timestamp)) = (self.options.timestamp_cutoff, game.timestamp())
        {
            if timestamp <= i64::from(cutoff) * 1_000_000 {
                self.stats.skipped += 1;
                return Ok(());
            }
        }
        (self.sink)(game)?;
        self.stats.stored += 1;
        Ok(())
    }
}

impl<F> Visitor for GameVisitor<F>
where
    F: FnMut(StoredGame) -> Result<()>,
{
    type Tags = Headers;
    type Movetext = GameInProcessing<'static>;
    type Output = Result<()>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(Headers::default())
    }

    fn begin_movetext(&mut self, tags: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        match GameInProcessing::new(tags, CompressionLevel::Low) {
            Ok(game) => ControlFlow::Continue(game),
            Err(_error) if self.options.continue_on_invalid_move => {
                self.stats.skipped += 1;
                ControlFlow::Break(Ok(()))
            }
            Err(error) => ControlFlow::Break(Err(invalid_pgn(error))),
        }
    }

    fn san(
        &mut self,
        movetext: &mut Self::Movetext,
        san_plus: PgnSanPlus,
    ) -> ControlFlow<Self::Output> {
        if let Err(err) = movetext.play_san(&san_plus) {
            let error_msg = format!("{err} in game with headers {:?}", movetext.headers);
            if self.options.continue_on_invalid_move {
                let mut swap = match GameInProcessing::new(Headers::default(), CompressionLevel::Low)
                {
                    Ok(game) => game,
                    Err(error) => return ControlFlow::Break(Err(invalid_pgn(error))),
                };
                std::mem::swap(&mut swap, movetext);
                return ControlFlow::Break(self.end_game_inner(swap));
            } else {
                return ControlFlow::Break(Err(invalid_pgn(error_msg)));
            }
        }
        ControlFlow::Continue(())
    }

    fn begin_variation(
        &mut self,
        movetext: &mut Self::Movetext,
    ) -> ControlFlow<Self::Output, Skip> {
        if movetext.begin_variation() {
            ControlFlow::Continue(Skip(false))
        } else {
            ControlFlow::Continue(Skip(true))
        }
    }

    fn end_variation(&mut self, movetext: &mut Self::Movetext) -> ControlFlow<Self::Output> {
        movetext.end_variation();
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, movetext: Self::Movetext) -> Self::Output {
        self.end_game_inner(movetext)
    }

    fn tag(
        &mut self,
        tags: &mut Self::Tags,
        key: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output> {
        apply_tag(tags, key, value);
        ControlFlow::Continue(())
    }

    fn outcome(
        &mut self,
        movetext: &mut Self::Movetext,
        outcome: shakmaty::Outcome,
    ) -> ControlFlow<Self::Output> {
        movetext.headers.result = Some(outcome.to_string());
        ControlFlow::Continue(())
    }

    fn nag(&mut self, movetext: &mut Self::Movetext, nag: Nag) -> ControlFlow<Self::Output> {
        if let Some(pgn) = movetext.variant_pgn.as_mut() {
            pgn.push_str(&format!("${} ", nag.0));
        } else {
            movetext
                .annotations
                .push(movetext.event, Annotation::Nag(nag.0));
        }
        ControlFlow::Continue(())
    }

    fn partial_comment(
        &mut self,
        movetext: &mut Self::Movetext,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        movetext
            .pending_comment
            .push_str(&String::from_utf8_lossy(comment.as_bytes()));
        ControlFlow::Continue(())
    }

    fn comment(
        &mut self,
        movetext: &mut Self::Movetext,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        apply_comment(movetext, comment);
        ControlFlow::Continue(())
    }
}

/// Parse up to `limit` games from a streaming PGN reader, invoking `sink` for
/// each stored game. The reader retains its stream position between batches.
/// Errors are returned inside [`PgnBatchOutcome`] with counts for games
/// already accepted in this batch.
pub fn read_pgn_batch<R: Read, F>(
    reader: &mut Reader<R>,
    options: &PgnParseOptions,
    limit: usize,
    sink: F,
) -> PgnBatchOutcome
where
    F: FnMut(StoredGame) -> Result<()>,
{
    let limit = limit.clamp(1, 100_000);
    let mut visitor = GameVisitor::new(sink, *options);
    let mut done = false;
    let mut error = None;
    for _ in 0..limit {
        match reader.read_game(&mut visitor) {
            Ok(Some(result)) => {
                visitor.stats.read += 1;
                if let Err(err) = result {
                    error = Some(err);
                    break;
                }
            }
            Ok(None) => {
                done = true;
                break;
            }
            Err(err) => {
                error = Some(DbError::InvalidData(format!(
                    "failed to parse PGN: {err}"
                )));
                break;
            }
        }
    }
    let mut stats = visitor.stats;
    stats.done = done;
    PgnBatchOutcome { stats, error }
}

fn invalid_pgn(message: String) -> DbError {
    DbError::InvalidData(message)
}

/// Parses a rating tag, normalizing every unusable value to the "unrated"
/// sentinel `0`.
fn parse_rating(value: RawTag<'_>) -> i16 {
    value
        .decode_utf8_lossy()
        .trim()
        .parse::<i16>()
        .map_or(0, |rating| rating.max(0))
}

fn apply_tag(tags: &mut Headers, key: &[u8], value: RawTag<'_>) {
    match key {
        b"White" => tags.white = Some(value.decode_utf8_lossy().into_owned()),
        b"Black" => tags.black = Some(value.decode_utf8_lossy().into_owned()),
        b"Round" => tags.round = Some(value.decode_utf8_lossy().into_owned()),
        b"WhiteElo" => tags.white_rating = Some(parse_rating(value)),
        b"BlackElo" => tags.black_rating = Some(parse_rating(value)),
        b"Result" => tags.result = Some(value.decode_utf8_lossy().into_owned()),
        b"TimeControl" => tags.time_control = Some(value.decode_utf8_lossy().into_owned()),
        b"Variant" => tags.variant = Some(value.decode_utf8_lossy().into_owned()),
        b"Site" => tags.site = Some(value.decode_utf8_lossy().into_owned()),
        b"WhiteTitle" => tags.white_title = Some(value.decode_utf8_lossy().into_owned()),
        b"BlackTitle" => tags.black_title = Some(value.decode_utf8_lossy().into_owned()),
        b"Event" => tags.event = Some(value.decode_utf8_lossy().into_owned()),
        b"Date" => tags.date = Some(value.decode_utf8_lossy().into_owned()),
        b"Time" => tags.time = Some(value.decode_utf8_lossy().into_owned()),
        b"UTCDate" => tags.utc_date = Some(value.decode_utf8_lossy().into_owned()),
        b"UTCTime" => tags.utc_time = Some(value.decode_utf8_lossy().into_owned()),
        b"FEN" => tags.fen = Some(value.decode_utf8_lossy().into_owned()),
        // Derived from the moves, position and encoded move tree, so they are
        // written back on export instead of stored as stale metadata.
        b"PlyCount" | b"SetUp" => {}
        _ => {
            tags.other.insert(
                String::from_utf8_lossy(key).into_owned(),
                value.decode_utf8_lossy().into_owned(),
            );
        }
    };
}

fn apply_comment(movetext: &mut GameInProcessing<'_>, comment: RawComment<'_>) {
    let mut text = std::mem::take(&mut movetext.pending_comment);
    text.push_str(&String::from_utf8_lossy(comment.as_bytes()));
    if let Some(pgn) = movetext.variant_pgn.as_mut() {
        pgn.push('{');
        pgn.push_str(&text.replace('}', "]"));
        pgn.push_str("} ");
    } else {
        movetext
            .annotations
            .push(movetext.event, Annotation::Comment(text));
    }
}

/// Standard games keep the compressed aix format; everything else is stored
/// as PGN text so pockets, horde, checks and variant rules survive.
fn is_standard_variant_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "" | "standard" | "chess" | "from position"
    )
}

pub fn chess_from_fen(fen: &str) -> std::result::Result<Chess, String> {
    let parsed = ShakmatyFen::from_ascii(fen.as_bytes()).map_err(|e| e.to_string())?;
    let setup = parsed.as_setup();
    let castling_mode = CastlingMode::detect(setup);
    Chess::from_setup(setup.clone(), castling_mode).map_err(|_| "invalid FEN setup".to_owned())
}

fn build_utc_timestamp(date: Option<&str>, time: Option<&str>) -> Option<i64> {
    let dt = parse_pgn_datetime(date?, time)?;
    Some(Utc.from_utc_datetime(&dt).timestamp_micros())
}

fn parse_pgn_datetime(date: &str, time: Option<&str>) -> Option<chrono::NaiveDateTime> {
    let (year, month, day) = split_three(date, '.').or_else(|| split_three(date, '-'))?;
    let year = parse_component(year, None)? as i32;
    let month = parse_component(month, Some(1))?;
    let day = parse_component(day, Some(1))?;
    let date = NaiveDate::from_ymd_opt(year, month, day)?;

    let (hour, minute, second) = match time {
        Some(time) => {
            let (hour, minute, second) = split_three(time, ':')?;
            (
                parse_component(hour, Some(0))?,
                parse_component(minute, Some(0))?,
                parse_component(second, Some(0))?,
            )
        }
        None => (0, 0, 0),
    };

    date.and_hms_opt(hour, minute, second)
}

fn split_three(input: &str, delimiter: char) -> Option<(&str, &str, &str)> {
    let (first, remainder) = input.split_once(delimiter)?;
    let (second, third) = remainder.split_once(delimiter)?;
    if third.contains(delimiter) {
        return None;
    }
    Some((first, second, third))
}

fn parse_component(component: &str, unknown_default: Option<u32>) -> Option<u32> {
    if component.is_empty() || component.chars().all(|ch| ch == '?') {
        return unknown_default;
    }
    component
        .chars()
        .all(|ch| ch.is_ascii_digit())
        .then(|| component.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANNOTATED: &str = r#"[Event "Annotation test"]
[Site "Lisboa"]
[Date "2026.??.??"]
[Round "1"]
[White "Original"]
[Black "Opponent"]
[Result "*"]
[WhiteElo "2100"]
[WhiteTitle "IM"]
[BlackTitle "GM"]
[TimeControl "300+3"]
[ECO "C20"]
[Annotator "Ana \"Quoted\" \\ Name"]

{Root comentário} 1. e4 $1 $255 {First} {Second [%eval 0.25,18] [%clk 0:04:59.125] [%emt 0:00:00.875] [%cal Ge2e4] [%csl Re4] [%custom keep]}
( {Variation introduction} 1. d4 $2 {Sibling} d5 (1... Nf6 {Nested [%eval #-3,22]}) 2. c4 )
(1. c4 {Other sibling}) 1... e5 2. Nf3 *"#;

    #[test]
    fn annotations_round_trip_with_zstd_json() {
        let mut annotations = Annotations::default();
        annotations.push(0, Annotation::Comment("root".into()));
        annotations.push(1, Annotation::Nag(1));
        let bytes = annotations.encode().unwrap();
        assert_eq!(decode_annotations(&bytes).unwrap(), annotations);
        assert!(Annotations::default().encode().is_none());
        assert!(decode_annotations(b"not zstd").is_err());
    }

    #[test]
    fn variant_blob_round_trips_with_magic() {
        let blob = encode_variant_pgn("Crazyhouse", "1. Q@d4 1... e6 1-0 ");
        assert_eq!(
            decode_variant_pgn(&blob),
            Some(("Crazyhouse", "1. Q@d4 1... e6 1-0"))
        );
        assert_eq!(decode_variant_pgn(b"plain"), None);
    }

    #[test]
    fn writes_roster_tags_first_and_escapes_values() {
        let mut tags = BTreeMap::new();
        tags.insert("White".into(), "A".into());
        tags.insert("Event".into(), "Club".into());
        tags.insert("Annotator".into(), "Ana \"Q\" \\ N".into());
        tags.insert("Result".into(), "1-0".into());
        let text = write_tags(&tags);
        let event = text.find("[Event").unwrap();
        let white = text.find("[White").unwrap();
        let result = text.find("[Result").unwrap();
        let other = text.find("[Annotator").unwrap();
        assert!(event < white && white < result && result < other);
        assert!(text.contains(r#"[Annotator "Ana \"Q\" \\ N"]"#));
    }

    #[test]
    fn parses_variations_comments_nags_and_other_headers() {
        let game = parse_single_game(ANNOTATED).unwrap();
        assert_eq!(game.headers.white.as_deref(), Some("Original"));
        assert_eq!(game.headers.white_rating, Some(2100));
        assert_eq!(game.headers.white_title.as_deref(), Some("IM"));
        assert_eq!(game.headers.black_title.as_deref(), Some("GM"));
        assert_eq!(game.headers.other.get("ECO").map(String::as_str), Some("C20"));
        assert_eq!(
            game.headers.other.get("Annotator").map(String::as_str),
            Some("Ana \"Quoted\" \\ Name")
        );
        assert_eq!(game.ply_count, 3);
        let bare = decode_movetext(&game.movedata, None).unwrap();
        let restored = restore_movetext(&bare, game.annotations.as_deref()).unwrap();
        for text in [
            "Root comentário",
            "$1",
            "$255",
            "First",
            "Variation introduction",
            "Sibling",
            "Nested [%eval #-3,22]",
            "Other sibling",
        ] {
            assert!(restored.contains(text), "missing {text}: {restored}");
        }
    }

    #[test]
    fn unusable_rating_tags_become_unrated_and_numeric_parse() {
        for (value, expected) in [
            ("?", Some(0)),
            ("-", Some(0)),
            ("-5", Some(0)),
            ("999999", Some(0)),
            ("2100", Some(2100)),
            ("02300", Some(2300)),
            ("+2100", Some(2100)),
            (" 2100 ", Some(2100)),
        ] {
            let pgn = format!("[WhiteElo \"{value}\"]\n[BlackElo \"{value}\"]\n\n1. e4 *");
            let game = parse_single_game(&pgn).unwrap();
            assert_eq!(game.headers.white_rating, expected, "value {value:?}");
        }
        let game = parse_single_game("1. e4 *").unwrap();
        assert_eq!(game.headers.white_rating, None);
    }

    #[test]
    fn variant_games_round_trip_as_pgn_text() {
        let pgn = "[Variant \"Crazyhouse\"]\n[FEN \"4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1\"]\n[Result \"1-0\"]\n\n1. Q@d4 e6 1-0";
        let game = parse_single_game(pgn).expect("variant PGN should parse");
        assert_eq!(game.headers.variant.as_deref(), Some("Crazyhouse"));
        let (variant, movetext) = decode_variant_pgn(&game.movedata).expect("variant blob");
        assert_eq!(variant, "Crazyhouse");
        assert_eq!(movetext, "1. Q@d4 1... e6 1-0");
        assert_eq!(game.variant_name(), Some("Crazyhouse"));
    }

    #[test]
    fn chess960_and_custom_start_round_trip() {
        for input in [
            "[Variant \"Chess960\"]\n[FEN \"bqnbrkrn/pppppppp/8/8/8/8/PPPPPPPP/BQNBRKRN w KQkq - 0 1\"]\n\n1. Ng3 Ng6 2. O-O O-O *",
            "[SetUp \"1\"]\n[FEN \"8/8/8/8/8/8/4K3/7k b - - 0 40\"]\n\n{Initial} 40... Kg2 $255 {[%eval #-2]} *",
        ] {
            let game = parse_single_game(input).unwrap();
            let bare = decode_movetext(&game.movedata, game.headers.fen.as_deref()).unwrap();
            let restored = restore_movetext(&bare, game.annotations.as_deref()).unwrap();
            assert!(!restored.is_empty());
            if input.contains("Kg2") {
                assert!(restored.contains("40... Kg2"));
                assert!(restored.contains("[%eval #-2]"));
            } else {
                assert!(restored.contains("Ng3"));
            }
        }
    }

    #[test]
    fn timestamp_uses_utc_then_local_and_unknown_components() {
        let game =
            parse_single_game("[Date \"2020.??.??\"]\n[UTCDate \"2026.10.15\"]\n[UTCTime \"12:34:56\"]\n\n1. e4 *")
                .unwrap();
        assert_eq!(game.timestamp(), Some(1_792_067_696_000_000));
        let game = parse_single_game("[Date \"2020.01.02\"]\n\n1. e4 *").unwrap();
        assert!(game.timestamp().is_some());
        let game = parse_single_game("[Date \"????.??.??\"]\n\n1. e4 *").unwrap();
        assert_eq!(game.timestamp(), None);
    }

    #[test]
    fn streaming_batch_skips_invalid_games_and_preserves_prefix() {
        let pgn = "[White \"A\"]\n\n1. e4 e5 1-0\n\n\
            [SetUp \"1\"]\n[FEN \"rnbqkbnr/pppppppp/8/8/8/8/QQQQQQQQ/QQQQKQQQ w kq - 0 1\"]\n\n1. Qxb7 1-0\n\n\
            [White \"B\"]\n\n1. d4 Qh4 *\n";
        let mut reader = Reader::new(pgn.as_bytes());
        let mut stored = Vec::new();
        let outcome = read_pgn_batch(
            &mut reader,
            &PgnParseOptions::default(),
            10,
            |game| {
                stored.push(game);
                Ok(())
            },
        );
        assert!(outcome.error.is_none());
        assert_eq!(outcome.stats.read, 3);
        assert_eq!(outcome.stats.stored, 2);
        assert_eq!(outcome.stats.skipped, 1);
        assert_eq!(stored[0].headers.white.as_deref(), Some("A"));
        // Invalid tail move retains the legal prefix (1. d4) in the second game.
        assert_eq!(stored[1].headers.white.as_deref(), Some("B"));
        assert_eq!(stored[1].ply_count, 1);
    }

    #[test]
    fn timestamp_cutoff_skips_old_games() {
        let pgn = "[UTCDate \"2020.01.01\"]\n\n1. e4 *";
        let mut reader = Reader::new(pgn.as_bytes());
        let mut count = 0;
        let options = PgnParseOptions {
            timestamp_cutoff: Some(1_600_000_000),
            ..Default::default()
        };
        let outcome = read_pgn_batch(&mut reader, &options, 10, |_| {
            count += 1;
            Ok(())
        });
        assert!(outcome.error.is_none());
        assert_eq!(count, 0);
        assert_eq!(outcome.stats.skipped, 1);
    }
}
