//! Crisp vector ribbon icons rendered with `gpui::canvas` + `PathBuilder`.
//!
//! Uses only geometric vector paths (fills and strokes) — zero emoji or rare
//! Unicode glyphs — so every icon renders sharply and consistently across
//! Linux, Windows, and macOS with zero missing-glyph boxes.

use gpui::{Div, Hsla, PathBuilder, Window, div, point, prelude::*, px};
use ui::theme::{Color, ThemeTokens};

#[derive(Clone, Copy, Debug)]
enum IconKind {
    Clipboard,
    CopyDocs,
    Save,
    OpenFolder,
    Print,
    Pdf,
    Board2D,
    Board3D,
    PositionSetup,
    EditDoc,
    UndoArrow,
    DrawEquals,
    Flag,
    Flip,
    Infinity,
    Lightning,
    Clock,
    Sliders,
    NavFirst,
    NavBack,
    NavForward,
    NavLast,
    Pencil,
    ClearX,
    NullMove,
    Brilliant,
    Good,
    Mistake,
    AnalysisChart,
    Info,
    Speaker,
    Crown,
    Piece,
    Palette,
    Trophy,
    Swords,
    Users,
    Star,
    Gauge,
    Eye,
    TrendUp,
    Puzzle,
    Branch,
    Book,
    Rook,
    Target,
    Shield,
    Lightbulb,
    Sparkle,
    Chat,
    Warning,
    PlayStop,
    ArrowUpRight,
    Database,
    Gear,
    Chip,
    Terminal,
    Checklist,
    Scale,
    EvalBar,
    StatusBar,
    Layout,
    TextAa,
    Fullscreen,
    Moon,
    Sun,
}

fn hsla(color: Color) -> Hsla {
    gpui::rgba(color.to_rgba_u32()).into()
}

fn rgb(r: u8, g: u8, b: u8) -> Hsla {
    hsla(Color::rgb(r, g, b))
}

fn icon_for_key(key: &str) -> IconKind {
    match key {
        // Home — Clipboard
        "Workbench.CopyPGN" => IconKind::Clipboard,
        "Workbench.CopyGame" => IconKind::CopyDocs,
        "Workbench.SaveGame" | "Workbench.SavePGN" => IconKind::Save,
        "Workbench.OpenPGN" => IconKind::OpenFolder,
        "Workbench.Print" => IconKind::Print,
        "Workbench.PrintSavePDF" => IconKind::Pdf,

        // Home — Game
        "Workbench.NewGame" | "Workbench.BoardWorkspace" => IconKind::Board2D,
        "Workbench.PositionSetup" => IconKind::PositionSetup,
        "Workbench.EditGameData" | "Workbench.GameSetupNotation" => IconKind::EditDoc,
        "Workbench.CancelMove" => IconKind::UndoArrow,
        "Workbench.OfferDraw" => IconKind::DrawEquals,
        "Workbench.Resign" | "Campaign.Open" => IconKind::Flag,
        "Workbench.FlipBoard" | "Workbench.AutoFlipBoard" => IconKind::Flip,

        // Home — Time
        "Workbench.InfiniteAnalysis" => IconKind::Infinity,
        "Workbench.BlitzGame" | "Workbench.ThemeBlitz" => IconKind::Lightning,
        "Workbench.LongGame" | "Workbench.Clocks" => IconKind::Clock,
        "Workbench.CustomTime" | "Workbench.HandicapPosition" => IconKind::Sliders,

        // Insert — Moves
        "Workbench.First" => IconKind::NavFirst,
        "Common.Back" => IconKind::NavBack,
        "Common.Forward" => IconKind::NavForward,
        "Workbench.Last" => IconKind::NavLast,

        // Insert — Annotations
        "Workbench.AnnotateMove" => IconKind::Pencil,
        "Workbench.ClearShapes" | "Workbench.ClearMarks" => IconKind::ClearX,
        "Workbench.InsertNullMove" => IconKind::NullMove,
        "Workbench.Brilliant" => IconKind::Brilliant,
        "Workbench.Good" => IconKind::Good,
        "Workbench.Mistake" => IconKind::Mistake,

        // Insert — Library
        "Workbench.NewAnalysis" | "Workbench.EvaluationChart" => IconKind::AnalysisChart,
        "Workbench.GameInfo" | "Workbench.About" => IconKind::Info,

        // Board
        "Workbench.BoardSounds" => IconKind::Speaker,
        "Workbench.AlwaysPromoteToQ" | "Gm.Title" | "Training.MateCourse" => IconKind::Crown,
        "Workbench.PieceSets2D" => IconKind::Piece,
        "Workbench.BoardColorPresets" | "Workbench.WorkbenchStyle" => IconKind::Palette,
        "Workbench.SurfacePresets3D" | "Workbench.Board3D" => IconKind::Board3D,
        "Workbench.Board2D" | "Workbench.AnalysisBoard" => IconKind::Board2D,

        // Training
        "Workbench.RatedGame" | "Workbench.Tournament" => IconKind::Trophy,
        "Workbench.Sparring" | "Workbench.EngineMatch" => IconKind::Swords,
        "Workbench.FriendMode" => IconKind::Users,
        "Workbench.HandicapAndFun" | "Workbench.PlayTutor" => IconKind::Star,
        "Workbench.PlayElo" => IconKind::Gauge,
        "Training.BoardVision" | "Workbench.CoachIsWatching" | "Workbench.Spy" | "Kibitzers.Title" => {
            IconKind::Eye
        }
        "PathTo2000.Title" => IconKind::TrendUp,
        "Home.Card.Puzzle.Title" | "Workbench.PuzzleCollections" => IconKind::Puzzle,
        "Workbench.CalculationTraining" | "Workbench.AssistedCalculation" => IconKind::Branch,
        "Workbench.OpeningTraining" | "Workbench.OpeningsBook" | "Workbench.OpeningHints" => {
            IconKind::Book
        }
        "Workbench.EndgameTraining" | "Training.EndgameLibrary" => IconKind::Rook,
        "Training.TacticalTraining"
        | "Workbench.AttackTraining"
        | "Workbench.CheckTraining"
        | "Workbench.Practice"
        | "Training.Mate15Title"
        | "Training.MateIn1Half" => IconKind::Target,
        "Workbench.DefenceTraining" => IconKind::Shield,
        "Training.StsTraining" | "Workbench.AnalyzeDataset" => IconKind::EvalBar,

        // Coach
        "Workbench.Hint" => IconKind::Lightbulb,
        "Workbench.Suggestion" | "Workbench.DynamicHints" => IconKind::Sparkle,
        "Workbench.ExplainMoves" => IconKind::Chat,
        "Workbench.Threat" | "Workbench.ThreatCheck" | "Workbench.ThreatenedSquares" => {
            IconKind::Warning
        }
        "Workbench.ShowPlans" | "Workbench.ToggleEngineArrows" => IconKind::ArrowUpRight,
        "Workbench.Repertoires" | "Workbench.FilesBrowser" => IconKind::OpenFolder,

        // Analysis & Engine
        "Workbench.DeepAnalysis" | "Workbench.FullAnalysis" => IconKind::AnalysisChart,
        "Workbench.StartStopEngine" | "Workbench.GoStop" => IconKind::PlayStop,
        "Workbench.DatabaseManager" | "Workbench.Databases" => IconKind::Database,
        "Workbench.ManageEngines" | "Workbench.Settings" => IconKind::Gear,
        "Workbench.EngineManager" => IconKind::Chip,
        "Workbench.EngineLogs" => IconKind::Terminal,
        "Workbench.EPDTestSuite" => IconKind::Checklist,

        // Users
        "Workbench.UserAccounts" => IconKind::Users,

        // View
        "Workbench.MovesControls" => IconKind::Flip,
        "Workbench.MaterialBalance" => IconKind::Scale,
        "Workbench.HideEvalBar" => IconKind::EvalBar,
        "Workbench.ShowLine" => IconKind::TrendUp,
        "Workbench.StatusBar" => IconKind::StatusBar,
        "Workbench.StandardLayout" => IconKind::Layout,
        "Workbench.RestoreFontSize" => IconKind::TextAa,
        "Workbench.FullScreen" => IconKind::Fullscreen,
        "Workbench.DarkTheme" => IconKind::Moon,
        "Workbench.LightTheme" => IconKind::Sun,

        // Menu/shell parity actions
        "Menu.File.NewTab" | "Workbench.NewAnalysisTab" => IconKind::AnalysisChart,
        "Menu.File.NewWindow" => IconKind::Board2D,
        "Menu.File.OpenFile" => IconKind::OpenFolder,
        "Menu.File.Save" => IconKind::Save,
        "Menu.File.CloseTab" => IconKind::ClearX,
        "Menu.File.Exit" => IconKind::Flag,
        "Menu.View.Reload" => IconKind::Flip,
        "Workbench.ToggleRibbon" => IconKind::Layout,

        _ => IconKind::Board2D,
    }
}

/// Renders a crisp vector icon for any ribbon item in `shell_model.rs`.
pub fn render_ribbon_icon(label_key: &str, size: f32, tokens: &ThemeTokens) -> Div {
    let kind = icon_for_key(label_key);
    let ink = hsla(tokens.ink);
    let muted = hsla(tokens.ink_muted);
    let accent = hsla(tokens.accent);
    let success = hsla(tokens.success);
    let warning = hsla(tokens.warning);
    let danger = hsla(tokens.danger);
    let surface = hsla(tokens.surface);
    let soft = hsla(tokens.accent_soft);
    let side = size.max(18.0);

    let canvas = gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let p = Painter {
                x0: f32::from(bounds.origin.x),
                y0: f32::from(bounds.origin.y),
                s: f32::from(bounds.size.width)
                    .min(f32::from(bounds.size.height))
                    .max(1.0)
                    / 24.0,
            };
            let palette = Palette {
                ink,
                muted,
                accent,
                success,
                warning,
                danger,
                surface,
                soft,
                amber: rgb(217, 119, 6),
                blue: rgb(43, 108, 176),
                teal: rgb(13, 148, 136),
                purple: rgb(124, 58, 237),
                white: rgb(255, 255, 255),
            };
            paint_icon(kind, &p, &palette, window);
        },
    )
    .size(px(side));

    div()
        .flex_none()
        .size(px(side))
        .flex()
        .items_center()
        .justify_center()
        .child(canvas)
}

struct Palette {
    ink: Hsla,
    muted: Hsla,
    accent: Hsla,
    success: Hsla,
    warning: Hsla,
    danger: Hsla,
    surface: Hsla,
    soft: Hsla,
    amber: Hsla,
    blue: Hsla,
    teal: Hsla,
    purple: Hsla,
    white: Hsla,
}

struct Painter {
    x0: f32,
    y0: f32,
    s: f32,
}

impl Painter {
    fn pt(&self, x: f32, y: f32) -> gpui::Point<gpui::Pixels> {
        point(px(self.x0 + x * self.s), px(self.y0 + y * self.s))
    }

    fn stroke_w(&self, w: f32) -> gpui::Pixels {
        px((w * self.s).max(1.0))
    }

    fn line(&self, window: &mut Window, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, color: Hsla) {
        let mut b = PathBuilder::stroke(self.stroke_w(w));
        b.move_to(self.pt(x1, y1));
        b.line_to(self.pt(x2, y2));
        if let Ok(path) = b.build() {
            window.paint_path(path, color);
        }
    }

    fn poly_stroke(&self, window: &mut Window, pts: &[(f32, f32)], closed: bool, w: f32, color: Hsla) {
        if pts.len() < 2 {
            return;
        }
        let mut b = PathBuilder::stroke(self.stroke_w(w));
        b.move_to(self.pt(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            b.line_to(self.pt(x, y));
        }
        if closed {
            b.close();
        }
        if let Ok(path) = b.build() {
            window.paint_path(path, color);
        }
    }

    fn poly_fill(&self, window: &mut Window, pts: &[(f32, f32)], color: Hsla) {
        if pts.len() < 3 {
            return;
        }
        let mut b = PathBuilder::fill();
        b.move_to(self.pt(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            b.line_to(self.pt(x, y));
        }
        b.close();
        if let Ok(path) = b.build() {
            window.paint_path(path, color);
        }
    }

    fn rect_fill(&self, window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: Hsla) {
        self.poly_fill(
            window,
            &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
            color,
        );
    }

    fn rect_stroke(&self, window: &mut Window, x: f32, y: f32, w: f32, h: f32, sw: f32, color: Hsla) {
        self.poly_stroke(
            window,
            &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
            true,
            sw,
            color,
        );
    }

    fn circle_pts(cx: f32, cy: f32, r: f32, steps: usize) -> Vec<(f32, f32)> {
        (0..steps)
            .map(|i| {
                let a = std::f32::consts::TAU * (i as f32) / (steps as f32);
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    }

    fn circle_fill(&self, window: &mut Window, cx: f32, cy: f32, r: f32, color: Hsla) {
        let pts = Self::circle_pts(cx, cy, r, 16);
        self.poly_fill(window, &pts, color);
    }

    fn circle_stroke(&self, window: &mut Window, cx: f32, cy: f32, r: f32, sw: f32, color: Hsla) {
        let pts = Self::circle_pts(cx, cy, r, 18);
        self.poly_stroke(window, &pts, true, sw, color);
    }
}

fn paint_icon(kind: IconKind, p: &Painter, c: &Palette, w: &mut Window) {
    match kind {
        IconKind::Clipboard => {
            p.rect_fill(w, 4.5, 4.5, 15.0, 16.5, c.amber);
            p.rect_stroke(w, 4.5, 4.5, 15.0, 16.5, 1.3, c.ink);
            p.rect_fill(w, 7.0, 7.0, 10.0, 11.5, c.surface);
            p.rect_fill(w, 8.5, 2.5, 7.0, 3.6, c.muted);
            p.line(w, 9.0, 10.5, 15.0, 10.5, 1.2, c.blue);
            p.line(w, 9.0, 13.5, 15.0, 13.5, 1.2, c.blue);
            p.line(w, 9.0, 16.5, 13.0, 16.5, 1.2, c.danger);
        }
        IconKind::CopyDocs => {
            p.rect_fill(w, 4.0, 3.5, 11.0, 13.0, c.soft);
            p.rect_stroke(w, 4.0, 3.5, 11.0, 13.0, 1.3, c.muted);
            p.rect_fill(w, 8.5, 7.0, 11.5, 13.5, c.surface);
            p.rect_stroke(w, 8.5, 7.0, 11.5, 13.5, 1.3, c.blue);
            p.line(w, 11.0, 11.0, 17.5, 11.0, 1.2, c.blue);
            p.line(w, 11.0, 14.0, 17.5, 14.0, 1.2, c.blue);
            p.line(w, 11.0, 17.0, 15.0, 17.0, 1.2, c.muted);
        }
        IconKind::Save => {
            p.poly_fill(
                w,
                &[(4.0, 3.5), (16.5, 3.5), (20.0, 7.0), (20.0, 20.5), (4.0, 20.5)],
                c.blue,
            );
            p.poly_stroke(
                w,
                &[(4.0, 3.5), (16.5, 3.5), (20.0, 7.0), (20.0, 20.5), (4.0, 20.5)],
                true,
                1.3,
                c.ink,
            );
            p.rect_fill(w, 7.0, 4.0, 8.5, 5.5, c.surface);
            p.rect_fill(w, 10.5, 5.0, 2.8, 3.2, c.blue);
            p.rect_fill(w, 6.5, 12.5, 11.0, 7.5, c.surface);
            p.line(w, 8.5, 15.5, 15.5, 15.5, 1.2, c.blue);
            p.line(w, 8.5, 18.0, 13.5, 18.0, 1.2, c.muted);
        }
        IconKind::OpenFolder => {
            p.poly_fill(
                w,
                &[(3.0, 6.0), (9.5, 6.0), (11.5, 8.5), (20.5, 8.5), (20.5, 19.0), (3.0, 19.0)],
                c.amber,
            );
            p.poly_stroke(
                w,
                &[(3.0, 6.0), (9.5, 6.0), (11.5, 8.5), (20.5, 8.5), (20.5, 19.0), (3.0, 19.0)],
                true,
                1.3,
                c.ink,
            );
            p.poly_fill(
                w,
                &[(5.0, 11.5), (21.5, 11.5), (19.5, 19.0), (3.0, 19.0)],
                c.warning,
            );
            p.poly_stroke(
                w,
                &[(5.0, 11.5), (21.5, 11.5), (19.5, 19.0), (3.0, 19.0)],
                true,
                1.2,
                c.ink,
            );
        }
        IconKind::Print => {
            p.rect_fill(w, 6.5, 3.5, 11.0, 5.5, c.surface);
            p.rect_stroke(w, 6.5, 3.5, 11.0, 5.5, 1.2, c.ink);
            p.rect_fill(w, 3.5, 8.5, 17.0, 7.5, c.muted);
            p.rect_stroke(w, 3.5, 8.5, 17.0, 7.5, 1.2, c.ink);
            p.rect_fill(w, 6.5, 13.0, 11.0, 7.5, c.surface);
            p.rect_stroke(w, 6.5, 13.0, 11.0, 7.5, 1.2, c.ink);
            p.line(w, 8.5, 15.5, 15.5, 15.5, 1.1, c.blue);
            p.line(w, 8.5, 18.0, 14.0, 18.0, 1.1, c.muted);
        }
        IconKind::Pdf => {
            p.rect_fill(w, 5.0, 3.0, 14.0, 18.0, c.surface);
            p.rect_stroke(w, 5.0, 3.0, 14.0, 18.0, 1.3, c.ink);
            p.rect_fill(w, 5.0, 12.5, 14.0, 6.0, c.danger);
            p.line(w, 8.0, 7.0, 16.0, 7.0, 1.2, c.muted);
            p.line(w, 8.0, 9.8, 13.5, 9.8, 1.2, c.muted);
            p.line(w, 8.5, 15.5, 15.5, 15.5, 1.6, c.white);
        }
        IconKind::Board2D => {
            let x = 3.5;
            let y = 3.5;
            let cell = 4.25;
            p.rect_fill(w, x, y, 17.0, 17.0, c.surface);
            for r in 0..4 {
                for col in 0..4 {
                    if (r + col) % 2 == 1 {
                        p.rect_fill(w, x + col as f32 * cell, y + r as f32 * cell, cell, cell, c.blue);
                    }
                }
            }
            p.rect_stroke(w, x, y, 17.0, 17.0, 1.3, c.ink);
        }
        IconKind::Board3D => {
            p.poly_fill(w, &[(12.0, 3.0), (20.5, 7.5), (12.0, 12.0), (3.5, 7.5)], c.soft);
            p.poly_fill(w, &[(3.5, 7.5), (12.0, 12.0), (12.0, 21.0), (3.5, 16.5)], c.blue);
            p.poly_fill(w, &[(20.5, 7.5), (12.0, 12.0), (12.0, 21.0), (20.5, 16.5)], c.teal);
            p.poly_stroke(w, &[(12.0, 3.0), (20.5, 7.5), (20.5, 16.5), (12.0, 21.0), (3.5, 16.5), (3.5, 7.5)], true, 1.3, c.ink);
            p.line(w, 3.5, 7.5, 12.0, 12.0, 1.1, c.ink);
            p.line(w, 20.5, 7.5, 12.0, 12.0, 1.1, c.ink);
            p.line(w, 12.0, 12.0, 12.0, 21.0, 1.1, c.ink);
        }
        IconKind::PositionSetup => {
            p.rect_fill(w, 3.5, 3.5, 17.0, 17.0, c.surface);
            p.rect_fill(w, 3.5, 3.5, 8.5, 8.5, c.soft);
            p.rect_fill(w, 12.0, 12.0, 8.5, 8.5, c.soft);
            p.rect_stroke(w, 3.5, 3.5, 17.0, 17.0, 1.3, c.ink);
            p.circle_fill(w, 12.0, 12.0, 3.2, c.accent);
            p.line(w, 12.0, 5.5, 12.0, 18.5, 1.3, c.accent);
            p.line(w, 5.5, 12.0, 18.5, 12.0, 1.3, c.accent);
        }
        IconKind::EditDoc => {
            p.rect_fill(w, 4.5, 3.5, 13.0, 17.0, c.surface);
            p.rect_stroke(w, 4.5, 3.5, 13.0, 17.0, 1.3, c.ink);
            p.line(w, 7.0, 8.0, 14.5, 8.0, 1.2, c.muted);
            p.line(w, 7.0, 11.5, 13.5, 11.5, 1.2, c.muted);
            p.line(w, 7.0, 15.0, 12.0, 15.0, 1.2, c.muted);
            p.line(w, 12.0, 18.0, 20.0, 10.0, 2.8, c.amber);
            p.line(w, 12.0, 18.0, 20.0, 10.0, 1.2, c.ink);
        }
        IconKind::UndoArrow => {
            p.poly_stroke(w, &[(9.0, 6.0), (4.5, 10.5), (9.0, 15.0)], false, 2.0, c.accent);
            p.poly_stroke(w, &[(5.0, 10.5), (15.5, 10.5), (19.0, 14.0), (19.0, 17.5), (15.5, 19.0), (11.5, 19.0)], false, 2.0, c.accent);
        }
        IconKind::DrawEquals => {
            p.circle_fill(w, 12.0, 12.0, 9.0, c.soft);
            p.circle_stroke(w, 12.0, 12.0, 9.0, 1.3, c.blue);
            p.line(w, 7.5, 9.8, 16.5, 9.8, 2.2, c.blue);
            p.line(w, 7.5, 14.2, 16.5, 14.2, 2.2, c.blue);
        }
        IconKind::Flag => {
            p.line(w, 6.5, 3.5, 6.5, 21.0, 1.8, c.ink);
            p.poly_fill(w, &[(7.0, 4.5), (19.5, 7.5), (7.0, 12.5)], c.danger);
            p.poly_stroke(w, &[(7.0, 4.5), (19.5, 7.5), (7.0, 12.5)], true, 1.2, c.ink);
        }
        IconKind::Flip => {
            p.line(w, 8.0, 19.0, 8.0, 5.5, 1.9, c.blue);
            p.poly_stroke(w, &[(4.5, 9.0), (8.0, 5.0), (11.5, 9.0)], false, 1.9, c.blue);
            p.line(w, 16.0, 5.0, 16.0, 18.5, 1.9, c.teal);
            p.poly_stroke(w, &[(12.5, 15.0), (16.0, 19.0), (19.5, 15.0)], false, 1.9, c.teal);
        }
        IconKind::Infinity => {
            p.circle_stroke(w, 7.6, 12.0, 4.2, 2.1, c.accent);
            p.circle_stroke(w, 16.4, 12.0, 4.2, 2.1, c.accent);
        }
        IconKind::Lightning => {
            p.poly_fill(
                w,
                &[(13.5, 2.5), (5.5, 13.0), (11.5, 13.0), (10.0, 21.5), (18.5, 10.5), (12.5, 10.5)],
                c.warning,
            );
            p.poly_stroke(
                w,
                &[(13.5, 2.5), (5.5, 13.0), (11.5, 13.0), (10.0, 21.5), (18.5, 10.5), (12.5, 10.5)],
                true,
                1.2,
                c.ink,
            );
        }
        IconKind::Clock => {
            p.circle_fill(w, 12.0, 12.0, 8.8, c.surface);
            p.circle_stroke(w, 12.0, 12.0, 8.8, 1.5, c.blue);
            p.line(w, 12.0, 12.0, 12.0, 6.8, 1.8, c.ink);
            p.line(w, 12.0, 12.0, 16.2, 14.0, 1.6, c.danger);
            p.circle_fill(w, 12.0, 12.0, 1.2, c.ink);
        }
        IconKind::Sliders => {
            p.line(w, 4.0, 7.0, 20.0, 7.0, 1.6, c.muted);
            p.circle_fill(w, 9.0, 7.0, 2.3, c.accent);
            p.line(w, 4.0, 12.5, 20.0, 12.5, 1.6, c.muted);
            p.circle_fill(w, 15.5, 12.5, 2.3, c.teal);
            p.line(w, 4.0, 18.0, 20.0, 18.0, 1.6, c.muted);
            p.circle_fill(w, 11.0, 18.0, 2.3, c.amber);
        }
        IconKind::NavFirst => {
            p.line(w, 6.0, 5.5, 6.0, 18.5, 2.2, c.ink);
            p.poly_fill(w, &[(18.5, 5.5), (8.5, 12.0), (18.5, 18.5)], c.blue);
        }
        IconKind::NavBack => {
            p.poly_fill(w, &[(17.0, 5.0), (6.5, 12.0), (17.0, 19.0)], c.blue);
        }
        IconKind::NavForward => {
            p.poly_fill(w, &[(7.0, 5.0), (17.5, 12.0), (7.0, 19.0)], c.blue);
        }
        IconKind::NavLast => {
            p.poly_fill(w, &[(5.5, 5.5), (15.5, 12.0), (5.5, 18.5)], c.blue);
            p.line(w, 18.0, 5.5, 18.0, 18.5, 2.2, c.ink);
        }
        IconKind::Pencil => {
            p.poly_fill(w, &[(5.0, 16.0), (16.5, 4.5), (19.5, 7.5), (8.0, 19.0), (4.0, 20.0)], c.warning);
            p.poly_stroke(w, &[(5.0, 16.0), (16.5, 4.5), (19.5, 7.5), (8.0, 19.0), (4.0, 20.0)], true, 1.3, c.ink);
            p.line(w, 14.5, 6.5, 17.5, 9.5, 1.2, c.ink);
        }
        IconKind::ClearX => {
            p.circle_fill(w, 12.0, 12.0, 8.8, c.soft);
            p.circle_stroke(w, 12.0, 12.0, 8.8, 1.3, c.danger);
            p.line(w, 8.0, 8.0, 16.0, 16.0, 2.0, c.danger);
            p.line(w, 16.0, 8.0, 8.0, 16.0, 2.0, c.danger);
        }
        IconKind::NullMove => {
            p.line(w, 4.0, 12.0, 8.0, 12.0, 2.0, c.muted);
            p.line(w, 10.5, 12.0, 14.0, 12.0, 2.0, c.muted);
            p.poly_stroke(w, &[(15.0, 7.5), (19.5, 12.0), (15.0, 16.5)], false, 2.0, c.accent);
        }
        IconKind::Brilliant => {
            p.circle_fill(w, 12.0, 12.0, 9.2, c.teal);
            p.line(w, 9.2, 6.5, 9.2, 13.8, 2.2, c.white);
            p.circle_fill(w, 9.2, 16.8, 1.25, c.white);
            p.line(w, 14.8, 6.5, 14.8, 13.8, 2.2, c.white);
            p.circle_fill(w, 14.8, 16.8, 1.25, c.white);
        }
        IconKind::Good => {
            p.circle_fill(w, 12.0, 12.0, 9.2, c.success);
            p.line(w, 12.0, 6.2, 12.0, 14.0, 2.5, c.white);
            p.circle_fill(w, 12.0, 17.0, 1.35, c.white);
        }
        IconKind::Mistake => {
            p.circle_fill(w, 12.0, 12.0, 9.2, c.danger);
            p.poly_stroke(w, &[(9.0, 9.0), (10.5, 6.5), (13.8, 6.5), (15.2, 8.8), (12.0, 12.2), (12.0, 14.0)], false, 2.1, c.white);
            p.circle_fill(w, 12.0, 17.2, 1.3, c.white);
        }
        IconKind::AnalysisChart => {
            p.rect_fill(w, 3.5, 4.0, 17.0, 16.0, c.surface);
            p.rect_stroke(w, 3.5, 4.0, 17.0, 16.0, 1.3, c.ink);
            p.poly_stroke(w, &[(5.5, 15.5), (9.5, 11.0), (13.0, 13.5), (18.0, 7.0)], false, 2.0, c.accent);
            p.circle_fill(w, 18.0, 7.0, 1.8, c.danger);
        }
        IconKind::Info => {
            p.circle_fill(w, 12.0, 12.0, 9.0, c.blue);
            p.circle_fill(w, 12.0, 7.6, 1.3, c.white);
            p.line(w, 12.0, 11.0, 12.0, 17.2, 2.2, c.white);
        }
        IconKind::Speaker => {
            p.poly_fill(w, &[(4.5, 9.5), (8.5, 9.5), (13.0, 5.5), (13.0, 18.5), (8.5, 14.5), (4.5, 14.5)], c.blue);
            p.poly_stroke(w, &[(15.8, 9.0), (17.5, 12.0), (15.8, 15.0)], false, 1.6, c.teal);
            p.poly_stroke(w, &[(18.2, 6.8), (20.8, 12.0), (18.2, 17.2)], false, 1.6, c.teal);
        }
        IconKind::Crown => {
            p.poly_fill(
                w,
                &[(3.5, 17.5), (4.5, 7.5), (9.0, 12.0), (12.0, 5.5), (15.0, 12.0), (19.5, 7.5), (20.5, 17.5)],
                c.warning,
            );
            p.poly_stroke(
                w,
                &[(3.5, 17.5), (4.5, 7.5), (9.0, 12.0), (12.0, 5.5), (15.0, 12.0), (19.5, 7.5), (20.5, 17.5)],
                true,
                1.3,
                c.ink,
            );
            p.rect_fill(w, 4.0, 18.0, 16.0, 2.2, c.amber);
        }
        IconKind::Piece => {
            p.circle_fill(w, 12.0, 6.8, 3.3, c.ink);
            p.poly_fill(w, &[(9.0, 10.5), (15.0, 10.5), (17.5, 18.5), (6.5, 18.5)], c.blue);
            p.rect_fill(w, 5.0, 18.5, 14.0, 2.5, c.ink);
        }
        IconKind::Palette => {
            p.circle_fill(w, 12.0, 12.0, 8.8, c.soft);
            p.circle_stroke(w, 12.0, 12.0, 8.8, 1.3, c.ink);
            p.circle_fill(w, 8.5, 9.5, 2.0, c.danger);
            p.circle_fill(w, 13.5, 7.8, 2.0, c.warning);
            p.circle_fill(w, 16.0, 12.5, 2.0, c.success);
            p.circle_fill(w, 10.5, 15.8, 2.0, c.blue);
        }
        IconKind::Trophy => {
            p.poly_fill(w, &[(7.0, 4.0), (17.0, 4.0), (15.5, 12.5), (8.5, 12.5)], c.warning);
            p.poly_stroke(w, &[(7.0, 4.0), (17.0, 4.0), (15.5, 12.5), (8.5, 12.5)], true, 1.3, c.ink);
            p.line(w, 12.0, 12.5, 12.0, 17.5, 2.0, c.amber);
            p.rect_fill(w, 7.5, 17.5, 9.0, 3.0, c.amber);
            p.rect_stroke(w, 7.5, 17.5, 9.0, 3.0, 1.1, c.ink);
        }
        IconKind::Swords => {
            p.line(w, 4.5, 19.5, 19.0, 5.0, 2.2, c.blue);
            p.line(w, 19.5, 19.5, 5.0, 5.0, 2.2, c.danger);
            p.line(w, 5.0, 15.0, 9.0, 19.0, 1.8, c.ink);
            p.line(w, 19.0, 15.0, 15.0, 19.0, 1.8, c.ink);
        }
        IconKind::Users => {
            p.circle_fill(w, 9.2, 8.2, 3.1, c.blue);
            p.poly_fill(w, &[(3.5, 19.5), (4.8, 13.5), (13.6, 13.5), (14.9, 19.5)], c.blue);
            p.circle_fill(w, 15.8, 9.2, 2.4, c.teal);
            p.poly_fill(w, &[(13.5, 19.5), (14.3, 14.5), (20.0, 14.5), (20.8, 19.5)], c.teal);
        }
        IconKind::Star => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (i as f32) / 10.0;
                let r = if i % 2 == 0 { 9.0 } else { 3.9 };
                pts.push((12.0 + r * a.cos(), 12.2 + r * a.sin()));
            }
            p.poly_fill(w, &pts, c.warning);
            p.poly_stroke(w, &pts, true, 1.2, c.ink);
        }
        IconKind::Gauge => {
            p.circle_fill(w, 12.0, 13.0, 8.5, c.soft);
            p.circle_stroke(w, 12.0, 13.0, 8.5, 1.4, c.blue);
            p.line(w, 12.0, 13.0, 17.0, 8.0, 2.1, c.danger);
            p.circle_fill(w, 12.0, 13.0, 1.8, c.ink);
        }
        IconKind::Eye => {
            p.poly_fill(
                w,
                &[(2.5, 12.0), (7.5, 6.5), (16.5, 6.5), (21.5, 12.0), (16.5, 17.5), (7.5, 17.5)],
                c.surface,
            );
            p.poly_stroke(
                w,
                &[(2.5, 12.0), (7.5, 6.5), (16.5, 6.5), (21.5, 12.0), (16.5, 17.5), (7.5, 17.5)],
                true,
                1.4,
                c.ink,
            );
            p.circle_fill(w, 12.0, 12.0, 3.8, c.blue);
            p.circle_fill(w, 12.0, 12.0, 1.8, c.ink);
        }
        IconKind::TrendUp => {
            p.line(w, 4.0, 19.0, 20.0, 19.0, 1.4, c.muted);
            p.poly_stroke(w, &[(4.5, 16.0), (9.5, 11.5), (13.0, 13.5), (19.0, 6.0)], false, 2.2, c.success);
            p.poly_stroke(w, &[(14.5, 6.0), (19.2, 6.0), (19.2, 10.5)], false, 2.0, c.success);
        }
        IconKind::Puzzle => {
            p.rect_fill(w, 4.5, 7.0, 13.0, 13.0, c.purple);
            p.circle_fill(w, 11.0, 6.5, 2.8, c.purple);
            p.circle_fill(w, 18.0, 13.5, 2.8, c.purple);
            p.rect_stroke(w, 4.5, 7.0, 13.0, 13.0, 1.2, c.ink);
        }
        IconKind::Branch => {
            p.line(w, 6.0, 4.5, 6.0, 19.5, 1.8, c.ink);
            p.poly_stroke(w, &[(6.0, 11.5), (12.5, 11.5), (17.5, 7.5)], false, 1.8, c.accent);
            p.poly_stroke(w, &[(6.0, 14.5), (12.5, 14.5), (17.5, 17.5)], false, 1.8, c.teal);
            p.circle_fill(w, 18.0, 7.0, 2.2, c.accent);
            p.circle_fill(w, 18.0, 17.5, 2.2, c.teal);
        }
        IconKind::Book => {
            p.poly_fill(w, &[(3.5, 5.5), (12.0, 7.5), (12.0, 19.5), (3.5, 17.5)], c.blue);
            p.poly_fill(w, &[(20.5, 5.5), (12.0, 7.5), (12.0, 19.5), (20.5, 17.5)], c.soft);
            p.poly_stroke(w, &[(3.5, 5.5), (12.0, 7.5), (20.5, 5.5), (20.5, 17.5), (12.0, 19.5), (3.5, 17.5)], true, 1.3, c.ink);
            p.line(w, 12.0, 7.5, 12.0, 19.5, 1.2, c.ink);
        }
        IconKind::Rook => {
            p.rect_fill(w, 6.0, 4.0, 3.0, 4.0, c.ink);
            p.rect_fill(w, 10.5, 4.0, 3.0, 4.0, c.ink);
            p.rect_fill(w, 15.0, 4.0, 3.0, 4.0, c.ink);
            p.rect_fill(w, 6.0, 7.0, 12.0, 3.0, c.ink);
            p.rect_fill(w, 7.5, 10.0, 9.0, 8.0, c.muted);
            p.rect_fill(w, 5.0, 18.0, 14.0, 2.8, c.ink);
        }
        IconKind::Target => {
            p.circle_fill(w, 12.0, 12.0, 9.0, c.danger);
            p.circle_fill(w, 12.0, 12.0, 6.0, c.white);
            p.circle_fill(w, 12.0, 12.0, 3.0, c.danger);
        }
        IconKind::Shield => {
            p.poly_fill(
                w,
                &[(12.0, 3.0), (19.5, 6.0), (18.5, 14.5), (12.0, 21.0), (5.5, 14.5), (4.5, 6.0)],
                c.teal,
            );
            p.poly_stroke(
                w,
                &[(12.0, 3.0), (19.5, 6.0), (18.5, 14.5), (12.0, 21.0), (5.5, 14.5), (4.5, 6.0)],
                true,
                1.3,
                c.ink,
            );
            p.line(w, 12.0, 5.0, 12.0, 19.0, 1.3, c.white);
        }
        IconKind::Lightbulb => {
            p.circle_fill(w, 12.0, 9.5, 6.2, c.warning);
            p.circle_stroke(w, 12.0, 9.5, 6.2, 1.3, c.ink);
            p.rect_fill(w, 9.0, 15.8, 6.0, 3.5, c.muted);
            p.rect_stroke(w, 9.0, 15.8, 6.0, 3.5, 1.1, c.ink);
        }
        IconKind::Sparkle => {
            p.poly_fill(
                w,
                &[(12.0, 2.5), (14.3, 9.7), (21.5, 12.0), (14.3, 14.3), (12.0, 21.5), (9.7, 14.3), (2.5, 12.0), (9.7, 9.7)],
                c.purple,
            );
            p.circle_fill(w, 12.0, 12.0, 2.0, c.warning);
        }
        IconKind::Chat => {
            p.poly_fill(
                w,
                &[(3.5, 4.5), (20.5, 4.5), (20.5, 16.0), (11.0, 16.0), (6.5, 20.5), (7.5, 16.0), (3.5, 16.0)],
                c.soft,
            );
            p.poly_stroke(
                w,
                &[(3.5, 4.5), (20.5, 4.5), (20.5, 16.0), (11.0, 16.0), (6.5, 20.5), (7.5, 16.0), (3.5, 16.0)],
                true,
                1.3,
                c.blue,
            );
            p.line(w, 7.0, 8.8, 17.0, 8.8, 1.3, c.blue);
            p.line(w, 7.0, 12.2, 13.5, 12.2, 1.3, c.blue);
        }
        IconKind::Warning => {
            p.poly_fill(w, &[(12.0, 3.5), (21.0, 19.5), (3.0, 19.5)], c.warning);
            p.poly_stroke(w, &[(12.0, 3.5), (21.0, 19.5), (3.0, 19.5)], true, 1.3, c.ink);
            p.line(w, 12.0, 9.0, 12.0, 14.2, 2.1, c.ink);
            p.circle_fill(w, 12.0, 17.0, 1.2, c.ink);
        }
        IconKind::PlayStop => {
            p.poly_fill(w, &[(4.5, 5.5), (12.5, 12.0), (4.5, 18.5)], c.success);
            p.rect_fill(w, 14.0, 6.5, 6.0, 11.0, c.danger);
        }
        IconKind::ArrowUpRight => {
            p.line(w, 5.5, 18.5, 18.0, 6.0, 2.4, c.success);
            p.poly_stroke(w, &[(10.0, 6.0), (18.2, 6.0), (18.2, 14.2)], false, 2.2, c.success);
        }
        IconKind::Database => {
            p.rect_fill(w, 4.5, 6.0, 15.0, 12.0, c.blue);
            p.rect_stroke(w, 4.5, 6.0, 15.0, 12.0, 1.3, c.ink);
            p.line(w, 4.5, 10.2, 19.5, 10.2, 1.3, c.white);
            p.line(w, 4.5, 14.4, 19.5, 14.4, 1.3, c.white);
            p.rect_fill(w, 4.5, 4.0, 15.0, 3.2, c.soft);
            p.rect_stroke(w, 4.5, 4.0, 15.0, 3.2, 1.1, c.ink);
        }
        IconKind::Gear => {
            p.circle_fill(w, 12.0, 12.0, 6.5, c.muted);
            for i in 0..8 {
                let a = std::f32::consts::TAU * (i as f32) / 8.0;
                p.line(w, 12.0 + 5.8 * a.cos(), 12.0 + 5.8 * a.sin(), 12.0 + 9.2 * a.cos(), 12.0 + 9.2 * a.sin(), 2.8, c.muted);
            }
            p.circle_stroke(w, 12.0, 12.0, 6.5, 1.2, c.ink);
            p.circle_fill(w, 12.0, 12.0, 2.8, c.surface);
            p.circle_stroke(w, 12.0, 12.0, 2.8, 1.2, c.ink);
        }
        IconKind::Chip => {
            p.rect_fill(w, 6.5, 6.5, 11.0, 11.0, c.teal);
            p.rect_stroke(w, 6.5, 6.5, 11.0, 11.0, 1.3, c.ink);
            p.rect_fill(w, 9.5, 9.5, 5.0, 5.0, c.surface);
            for pos in [9.0, 12.0, 15.0] {
                p.line(w, pos, 3.5, pos, 6.5, 1.3, c.ink);
                p.line(w, pos, 17.5, pos, 20.5, 1.3, c.ink);
                p.line(w, 3.5, pos, 6.5, pos, 1.3, c.ink);
                p.line(w, 17.5, pos, 20.5, pos, 1.3, c.ink);
            }
        }
        IconKind::Terminal => {
            p.rect_fill(w, 3.5, 4.5, 17.0, 15.0, c.ink);
            p.poly_stroke(w, &[(6.5, 8.5), (10.0, 12.0), (6.5, 15.5)], false, 1.7, c.success);
            p.line(w, 11.5, 15.5, 17.0, 15.5, 1.7, c.white);
        }
        IconKind::Checklist => {
            p.rect_fill(w, 4.5, 3.5, 15.0, 17.0, c.surface);
            p.rect_stroke(w, 4.5, 3.5, 15.0, 17.0, 1.3, c.ink);
            for y in [8.0, 12.5, 17.0] {
                p.line(w, 7.0, y, 8.5, y + 1.2, 1.4, c.success);
                p.line(w, 8.5, y + 1.2, 10.5, y - 1.5, 1.4, c.success);
                p.line(w, 12.2, y, 17.2, y, 1.3, c.muted);
            }
        }
        IconKind::Scale => {
            p.line(w, 12.0, 4.5, 12.0, 19.5, 1.6, c.ink);
            p.line(w, 5.0, 7.5, 19.0, 7.5, 1.7, c.ink);
            p.poly_fill(w, &[(3.5, 14.0), (8.5, 14.0), (6.0, 17.0)], c.blue);
            p.poly_fill(w, &[(15.5, 14.0), (20.5, 14.0), (18.0, 17.0)], c.warning);
            p.line(w, 6.0, 7.5, 6.0, 14.0, 1.1, c.muted);
            p.line(w, 18.0, 7.5, 18.0, 14.0, 1.1, c.muted);
            p.line(w, 8.0, 19.5, 16.0, 19.5, 1.8, c.ink);
        }
        IconKind::EvalBar => {
            p.rect_fill(w, 4.5, 11.0, 4.0, 9.0, c.blue);
            p.rect_fill(w, 10.0, 5.0, 4.0, 15.0, c.success);
            p.rect_fill(w, 15.5, 8.5, 4.0, 11.5, c.warning);
            p.line(w, 3.0, 20.0, 21.0, 20.0, 1.3, c.ink);
        }
        IconKind::StatusBar => {
            p.rect_fill(w, 3.5, 4.0, 17.0, 16.0, c.surface);
            p.rect_fill(w, 3.5, 15.0, 17.0, 5.0, c.blue);
            p.rect_stroke(w, 3.5, 4.0, 17.0, 16.0, 1.3, c.ink);
        }
        IconKind::Layout => {
            p.rect_fill(w, 3.5, 4.0, 17.0, 16.0, c.surface);
            p.rect_fill(w, 3.5, 4.0, 9.5, 16.0, c.soft);
            p.rect_stroke(w, 3.5, 4.0, 17.0, 16.0, 1.3, c.ink);
            p.line(w, 13.0, 4.0, 13.0, 20.0, 1.2, c.ink);
            p.line(w, 13.0, 12.0, 20.5, 12.0, 1.2, c.ink);
        }
        IconKind::TextAa => {
            p.poly_stroke(w, &[(4.0, 18.0), (8.5, 6.0), (13.0, 18.0)], false, 2.0, c.ink);
            p.line(w, 5.8, 14.0, 11.2, 14.0, 1.6, c.ink);
            p.circle_stroke(w, 17.2, 14.8, 3.2, 1.8, c.accent);
            p.line(w, 20.4, 11.6, 20.4, 18.0, 1.8, c.accent);
        }
        IconKind::Fullscreen => {
            p.poly_stroke(w, &[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)], false, 2.0, c.accent);
            p.poly_stroke(w, &[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)], false, 2.0, c.accent);
            p.poly_stroke(w, &[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)], false, 2.0, c.accent);
            p.poly_stroke(w, &[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)], false, 2.0, c.accent);
        }
        IconKind::Moon => {
            p.circle_fill(w, 12.0, 12.0, 8.2, c.purple);
            p.circle_fill(w, 15.5, 9.5, 6.2, c.surface);
            p.circle_stroke(w, 12.0, 12.0, 8.2, 1.2, c.ink);
        }
        IconKind::Sun => {
            p.circle_fill(w, 12.0, 12.0, 4.8, c.warning);
            p.circle_stroke(w, 12.0, 12.0, 4.8, 1.1, c.ink);
            for i in 0..8 {
                let a = std::f32::consts::TAU * (i as f32) / 8.0;
                p.line(
                    w,
                    12.0 + 6.6 * a.cos(),
                    12.0 + 6.6 * a.sin(),
                    12.0 + 9.4 * a.cos(),
                    12.0 + 9.4 * a.sin(),
                    1.6,
                    c.amber,
                );
            }
        }
    }
}
