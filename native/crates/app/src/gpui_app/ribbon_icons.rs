//! Crisp vector ribbon icons rendered with `gpui::canvas` + `PathBuilder`.
//!
//! Flat multi-tone vector icons, sized to a 24x24 design grid (matching the
//! v0.3.3 32x32 look scaled to the ribbon). Named after the v0.3.3 icon set
//! (FiSaveAero, FiClipboard, FiNewGame, ...) and also keyed by ribbon item IDs
//! used by `shell_model::ribbon_groups`.

use gpui::{Div, Hsla, PathBuilder, Window, div, point, prelude::*, px};
use ui::theme::{Color, ThemeTokens};

#[derive(Clone, Copy, Debug)]
enum IconKind {
    // v0.3.3 named set
    SaveAero,
    SaveGame,
    Clipboard,
    Paste,
    NewGame,
    GameSetup,
    UndoMove,
    FlipBoard,
    InfiniteAnalysis,
    Chess960,
    ToggleKibitzers,
    EngineMatch,
    Tournament,
    EpdSuite,
    Openings,
    DeepAnalysis,
    GameReport,
    ExplainMove,
    Coach,
    CoachDashboard,
    Path2000,
    PosSetup,
    Blindfold,
    ReferenceDb,
    PasteFen,
    PastePgn,
    CopyPgn,
    OpenPgn,
    ImportPgn,
    ExportPgn,
    AnalysisBoard,
    PlayMove,
    Annotation,
    Comment,
    EditMode,
    About,
    Donate,
    SquarePawn,
    // extra v0.3.3 visuals / common ribbon needs
    BlitzGame,
    LongGame,
    Levels,
    HintBulb,
    Database,
    OpenFolder,
    Cube3D,
    EngineChip,
    Trophy,
    PlayCircle,
    Kibitzer,
    Print,
    Pdf,
    DrawEquals,
    Flag,
    Pencil,
    ClearX,
    NullMove,
    Brilliant,
    Good,
    Mistake,
    NavFirst,
    NavBack,
    NavForward,
    NavLast,
    Speaker,
    Crown,
    Piece,
    Palette,
    Eye,
    Puzzle,
    Book,
    Rook,
    Target,
    Shield,
    Sparkle,
    Chat,
    Warning,
    ArrowUpRight,
    Gear,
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
    TrendUp,
    Swords,
    Users,
    Star,
    Gauge,
    Branch,
    PlayStop,
    Board2D,
}

fn hsla(color: Color) -> Hsla {
    gpui::rgba(color.to_rgba_u32()).into()
}
fn rgb(r: u8, g: u8, b: u8) -> Hsla {
    hsla(Color::rgb(r, g, b))
}

fn icon_for_key(key: &str) -> IconKind {
    match key {
        // Explicit v0.3.3 component names
        "FiSaveAero" => IconKind::SaveAero,
        "FiClipboard" => IconKind::Clipboard,
        "FiNewGame" => IconKind::NewGame,
        "FiGameSetup" => IconKind::GameSetup,
        "FiUndoMove" => IconKind::UndoMove,
        "FiFlipBoard" => IconKind::FlipBoard,
        "FiInfiniteAnalysis" => IconKind::InfiniteAnalysis,
        "FiBlitzGame" => IconKind::BlitzGame,
        "FiLongGame" => IconKind::LongGame,
        "FiLevels" => IconKind::Levels,
        "FiHintBulb" => IconKind::HintBulb,
        "FiDatabase" => IconKind::Database,
        "FiOpeningsBook" | "FiOpenings" => IconKind::Openings,
        "FiOpenFolder" => IconKind::OpenFolder,
        "FiCube3D" => IconKind::Cube3D,
        "FiEngineChip" => IconKind::EngineChip,
        "FiTrophy" => IconKind::Trophy,
        "FiPlayCircle" => IconKind::PlayCircle,
        "FiKibitzer" | "FiToggleKibitzers" => IconKind::Kibitzer,
        "FiChess960" => IconKind::Chess960,
        "FiEngineMatch" => IconKind::EngineMatch,
        "FiTournament" => IconKind::Tournament,
        "FiEpdSuite" => IconKind::EpdSuite,
        "FiDeepAnalysis" => IconKind::DeepAnalysis,
        "FiGameReport" => IconKind::GameReport,
        "FiExplainMove" => IconKind::ExplainMove,
        "FiSaveGame" => IconKind::SaveGame,
        "FiCoach" => IconKind::Coach,
        "FiCoachDashboard" => IconKind::CoachDashboard,
        "FiPath2000" => IconKind::Path2000,
        "FiPosSetup" => IconKind::PosSetup,
        "FiBlindfold" => IconKind::Blindfold,
        "FiReferenceDb" => IconKind::ReferenceDb,
        "FiPasteFen" => IconKind::PasteFen,
        "FiPastePgn" => IconKind::PastePgn,
        "FiCopyPgn" => IconKind::CopyPgn,
        "FiOpenPgn" => IconKind::OpenPgn,
        "FiImportPgn" => IconKind::ImportPgn,
        "FiExportPgn" => IconKind::ExportPgn,
        "FiAnalysisBoard" => IconKind::AnalysisBoard,
        "FiPlayMove" => IconKind::PlayMove,
        "FiAnnotation" => IconKind::Annotation,
        "FiComment" => IconKind::Comment,
        "FiEditMode" => IconKind::EditMode,
        "FiAbout" => IconKind::About,
        "FiDonate" => IconKind::Donate,
        "FiSquarePawn" => IconKind::SquarePawn,

        // Ribbon item IDs (shell_model)
        "Workbench.CopyPGN" => IconKind::CopyPgn,
        "Workbench.CopyGame" => IconKind::Clipboard,
        "Workbench.SaveGame" => IconKind::SaveGame,
        "Workbench.SavePGN" => IconKind::SaveAero,
        "Workbench.OpenPGN" => IconKind::OpenPgn,
        "Workbench.Print" => IconKind::Print,
        "Workbench.PrintSavePDF" => IconKind::Pdf,

        "Workbench.NewGame" | "Workbench.BoardWorkspace" => IconKind::NewGame,
        "Workbench.PositionSetup" => IconKind::PosSetup,
        "Workbench.EditGameData" | "Workbench.GameSetupNotation" => IconKind::EditMode,
        "Workbench.CancelMove" => IconKind::UndoMove,
        "Workbench.OfferDraw" => IconKind::DrawEquals,
        "Workbench.Resign" | "Campaign.Open" => IconKind::Flag,
        "Workbench.FlipBoard" | "Workbench.AutoFlipBoard" => IconKind::FlipBoard,

        "Workbench.InfiniteAnalysis" => IconKind::InfiniteAnalysis,
        "Workbench.BlitzGame" | "Workbench.ThemeBlitz" => IconKind::BlitzGame,
        "Workbench.LongGame" | "Workbench.Clocks" => IconKind::LongGame,
        "Workbench.CustomTime" | "Workbench.HandicapPosition" => IconKind::Levels,

        "Workbench.First" => IconKind::NavFirst,
        "Common.Back" => IconKind::NavBack,
        "Common.Forward" => IconKind::NavForward,
        "Workbench.Last" => IconKind::NavLast,

        "Workbench.AnnotateMove" => IconKind::Annotation,
        "Workbench.ClearShapes" | "Workbench.ClearMarks" => IconKind::ClearX,
        "Workbench.InsertNullMove" => IconKind::NullMove,
        "Workbench.Brilliant" => IconKind::Brilliant,
        "Workbench.Good" => IconKind::Good,
        "Workbench.Mistake" => IconKind::Mistake,

        "Workbench.NewAnalysis" | "Workbench.EvaluationChart" => IconKind::AnalysisBoard,
        "Workbench.GameInfo" => IconKind::GameReport,
        "Workbench.About" => IconKind::About,

        "Workbench.BoardSounds" => IconKind::Speaker,
        "Workbench.AlwaysPromoteToQ" | "Gm.Title" | "Training.MateCourse" => IconKind::Crown,
        "Workbench.PieceSets2D" => IconKind::Piece,
        "Workbench.BoardColorPresets" | "Workbench.WorkbenchStyle" => IconKind::Palette,
        "Workbench.SurfacePresets3D" | "Workbench.Board3D" => IconKind::Cube3D,
        "Workbench.Board2D" => IconKind::Board2D,
        "Workbench.AnalysisBoard" => IconKind::AnalysisBoard,

        "Workbench.RatedGame" | "Workbench.Tournament" => IconKind::Tournament,
        "Workbench.Sparring" | "Workbench.EngineMatch" => IconKind::EngineMatch,
        "Workbench.FriendMode" => IconKind::Users,
        "Workbench.HandicapAndFun" | "Workbench.PlayTutor" => IconKind::Star,
        "Workbench.PlayElo" => IconKind::Gauge,
        "Training.BoardVision" | "Workbench.CoachIsWatching" | "Workbench.Spy" | "Kibitzers.Title" => IconKind::Kibitzer,
        "PathTo2000.Title" => IconKind::Path2000,
        "Home.Card.Puzzle.Title" | "Workbench.PuzzleCollections" => IconKind::Puzzle,
        "Workbench.CalculationTraining" | "Workbench.AssistedCalculation" => IconKind::Branch,
        "Workbench.OpeningTraining" | "Workbench.OpeningsBook" | "Workbench.OpeningHints" => IconKind::Openings,
        "Workbench.EndgameTraining" | "Training.EndgameLibrary" => IconKind::Rook,
        "Training.TacticalTraining" | "Workbench.AttackTraining" | "Workbench.CheckTraining" | "Workbench.Practice" | "Training.Mate15Title" | "Training.MateIn1Half" => IconKind::Target,
        "Workbench.DefenceTraining" => IconKind::Shield,
        "Training.StsTraining" | "Workbench.AnalyzeDataset" => IconKind::EvalBar,

        "Workbench.Hint" => IconKind::HintBulb,
        "Workbench.Suggestion" | "Workbench.DynamicHints" => IconKind::Sparkle,
        "Workbench.ExplainMoves" => IconKind::ExplainMove,
        "Workbench.Threat" | "Workbench.ThreatCheck" | "Workbench.ThreatenedSquares" => IconKind::Warning,
        "Workbench.ShowPlans" | "Workbench.ToggleEngineArrows" => IconKind::ArrowUpRight,
        "Workbench.Repertoires" | "Workbench.FilesBrowser" => IconKind::OpenFolder,

        "Workbench.DeepAnalysis" | "Workbench.FullAnalysis" => IconKind::DeepAnalysis,
        "Workbench.StartStopEngine" | "Workbench.GoStop" => IconKind::PlayCircle,
        "Workbench.DatabaseManager" | "Workbench.Databases" => IconKind::Database,
        "Workbench.ManageEngines" | "Workbench.Settings" => IconKind::Gear,
        "Workbench.EngineManager" => IconKind::EngineChip,
        "Workbench.EngineLogs" => IconKind::Terminal,
        "Workbench.EPDTestSuite" => IconKind::EpdSuite,

        "Workbench.UserAccounts" => IconKind::Users,
        "Workbench.MovesControls" => IconKind::FlipBoard,
        "Workbench.MaterialBalance" => IconKind::Scale,
        "Workbench.HideEvalBar" => IconKind::EvalBar,
        "Workbench.ShowLine" => IconKind::TrendUp,
        "Workbench.StatusBar" => IconKind::StatusBar,
        "Workbench.StandardLayout" => IconKind::Layout,
        "Workbench.RestoreFontSize" => IconKind::TextAa,
        "Workbench.FullScreen" => IconKind::Fullscreen,
        "Workbench.DarkTheme" => IconKind::Moon,
        "Workbench.LightTheme" => IconKind::Sun,

        "Menu.File.NewTab" | "Workbench.NewAnalysisTab" => IconKind::AnalysisBoard,
        "Menu.File.NewWindow" => IconKind::NewGame,
        "Menu.File.OpenFile" => IconKind::OpenFolder,
        "Menu.File.Save" => IconKind::SaveAero,
        "Menu.File.CloseTab" => IconKind::ClearX,
        "Menu.File.Exit" => IconKind::Flag,
        "Menu.View.Reload" => IconKind::FlipBoard,
        "Workbench.ToggleRibbon" => IconKind::Layout,

        _ => IconKind::Board2D,
    }
}

/// Renders a crisp vector icon for a ribbon item key or a v0.3.3 icon name.
/// Maps ribbon label keys to the exact v0.3.3 `RibbonIcons.tsx` SVG assets
/// extracted into `public/ribbon-icons/`.
fn v3_svg_asset(label_key: &str) -> Option<&'static str> {
    match label_key {
        // Exact v0.3.3 RibbonIcons.tsx SVGs (19)
        "Workbench.CopyPGN" | "Workbench.CopyGame" => Some("ribbon-icons/clipboard.svg"),
        "Workbench.SaveGame" | "Workbench.SavePGN" => Some("ribbon-icons/save-aero.svg"),
        "Workbench.OpenPGN" | "Workbench.FilesBrowser" | "Workbench.PuzzleCollections" => {
            Some("ribbon-icons/open-folder.svg")
        }
        "Workbench.NewGame" => Some("ribbon-icons/new-game.svg"),
        "Workbench.PositionSetup" | "Workbench.BoardWorkspace" => {
            Some("ribbon-icons/game-setup.svg")
        }
        "Workbench.CancelMove" => Some("ribbon-icons/undo-move.svg"),
        "Workbench.FlipBoard" => Some("ribbon-icons/flip-board.svg"),
        "Workbench.InfiniteAnalysis" | "Workbench.NewAnalysis" => {
            Some("ribbon-icons/infinite-analysis.svg")
        }
        "Workbench.BlitzGame" => Some("ribbon-icons/blitz-game.svg"),
        "Workbench.LongGame" => Some("ribbon-icons/long-game.svg"),
        "Workbench.CustomTime" => Some("ribbon-icons/levels.svg"),
        "Workbench.Hint" | "Workbench.ExplainMoves" => Some("ribbon-icons/hint-bulb.svg"),
        "Workbench.Databases" | "Workbench.DatabaseManager" | "Workbench.AnalyzeDataset" => {
            Some("ribbon-icons/database.svg")
        }
        "Workbench.OpeningsBook" | "Workbench.OpeningTraining" | "Workbench.Practice" => {
            Some("ribbon-icons/openings-book.svg")
        }
        "Workbench.Board3D" | "Workbench.SurfacePresets3D" => Some("ribbon-icons/cube3-d.svg"),
        "Workbench.EngineManager" | "Workbench.ManageEngines" => {
            Some("ribbon-icons/engine-chip.svg")
        }
        "Workbench.Tournament" | "Workbench.PlayTutor" | "Workbench.Sparring" => {
            Some("ribbon-icons/trophy.svg")
        }
        "Workbench.GoStop" | "Workbench.FullAnalysis" | "Workbench.StartStopEngine" => {
            Some("ribbon-icons/play-circle.svg")
        }
        // Remaining ribbon icons matching v0.3.3 screenshots (50)
        "Campaign.Open" => Some("ribbon-icons/campaign.svg"),
        "Gm.Title" => Some("ribbon-icons/play-gm.svg"),
        "Workbench.PlayElo" => Some("ribbon-icons/play-elo.svg"),
        "Training.BoardVision" => Some("ribbon-icons/board-vision.svg"),
        "PathTo2000.Title" => Some("ribbon-icons/path-to-2000.svg"),
        "Workbench.CalculationTraining" => Some("ribbon-icons/calculation.svg"),
        "Workbench.ThemeBlitz" => Some("ribbon-icons/theme-blitz.svg"),
        "Workbench.AttackTraining" => Some("ribbon-icons/attack.svg"),
        "Workbench.DefenceTraining" => Some("ribbon-icons/defence.svg"),
        "Workbench.CheckTraining" => Some("ribbon-icons/check.svg"),
        "Training.StsTraining" => Some("ribbon-icons/sts.svg"),
        "Training.Mate15Title" => Some("ribbon-icons/mate-15.svg"),
        "Training.EndgameLibrary" | "Workbench.EndgameTraining" => Some("ribbon-icons/endgame.svg"),
        "Workbench.RatedGame" => Some("ribbon-icons/rated-game.svg"),
        "Workbench.FriendMode" => Some("ribbon-icons/friend-mode.svg"),
        "Workbench.HandicapAndFun" => Some("ribbon-icons/handicap.svg"),
        "Workbench.HandicapPosition" => Some("ribbon-icons/handicap-pos.svg"),
        "Workbench.Suggestion" => Some("ribbon-icons/suggestion.svg"),
        "Workbench.AssistedCalculation" => Some("ribbon-icons/assisted-calc.svg"),
        "Workbench.Threat" => Some("ribbon-icons/threat.svg"),
        "Workbench.Repertoires" => Some("ribbon-icons/repertoires.svg"),
        "Workbench.DeepAnalysis" => Some("ribbon-icons/deep-analysis.svg"),
        "Workbench.ThreatCheck" => Some("ribbon-icons/threat-check.svg"),
        "Workbench.ToggleEngineArrows" => Some("ribbon-icons/engine-arrows.svg"),
        "Workbench.EngineMatch" => Some("ribbon-icons/engine-match.svg"),
        "Workbench.EPDTestSuite" => Some("ribbon-icons/epd-suite.svg"),
        "Workbench.First" | "Workbench.FirstMove" => Some("ribbon-icons/first.svg"),
        "Common.Back" => Some("ribbon-icons/back.svg"),
        "Common.Forward" | "Workbench.NextMove" => Some("ribbon-icons/forward.svg"),
        "Workbench.Last" | "Workbench.LastMove" => Some("ribbon-icons/last.svg"),
        "Workbench.AnnotateMove" => Some("ribbon-icons/annotate-move.svg"),
        "Workbench.ClearShapes" | "Workbench.ClearMarks" => Some("ribbon-icons/clear-shapes.svg"),
        "Workbench.InsertNullMove" => Some("ribbon-icons/null-move.svg"),
        "Workbench.Brilliant" => Some("ribbon-icons/brilliant.svg"),
        "Workbench.Good" => Some("ribbon-icons/good.svg"),
        "Workbench.Mistake" => Some("ribbon-icons/mistake.svg"),
        "Workbench.GameInfo" => Some("ribbon-icons/game-info.svg"),
        "Workbench.Resign" => Some("ribbon-icons/resign.svg"),
        "Workbench.OfferDraw" => Some("ribbon-icons/offer-draw.svg"),
        "Workbench.EngineLogs" => Some("ribbon-icons/engine-logs.svg"),
        "Workbench.Board2D" => Some("ribbon-icons/color-presets.svg"),
        "Workbench.StandardLayout" => Some("ribbon-icons/standard-layout.svg"),
        "Workbench.RestoreFontSize" => Some("ribbon-icons/restore-font.svg"),
        "Workbench.FullScreen" => Some("ribbon-icons/full-screen.svg"),
        "Workbench.LightTheme" | "Workbench.DarkTheme" => Some("ribbon-icons/theme-toggle.svg"),
        "Workbench.UserAccounts" => Some("ribbon-icons/user-accounts.svg"),
        "Workbench.Settings" => Some("ribbon-icons/settings.svg"),
        "Workbench.About" => Some("ribbon-icons/about.svg"),
        "Workbench.GameSetup" => Some("ribbon-icons/settings.svg"),
        "Workbench.Coordinates" | "Workbench.BoardCoordinates" => {
            Some("ribbon-icons/color-presets.svg")
        }
        "Workbench.ColorPresets" | "Workbench.BoardColorPresets" => {
            Some("ribbon-icons/color-presets.svg")
        }
        "Workbench.CustomColors" | "Workbench.CustomTexture" | "Workbench.TableBackground" => {
            Some("ribbon-icons/style-presets.svg")
        }
        "Workbench.Pieces" | "Workbench.PieceSets2D" | "Workbench.PieceSets3D" => {
            Some("ribbon-icons/piece-sets.svg")
        }
        "Settings.Appearance.AccentColor" | "Workbench.Accent" | "Workbench.Presets"
        | "Workbench.WorkbenchStyle" => Some("ribbon-icons/style-presets.svg"),
        "Workbench.ClockStyle" => Some("ribbon-icons/long-game.svg"),
        "Gm.Open" => Some("ribbon-icons/play-gm.svg"),
        "Workbench.HideThreat" => Some("ribbon-icons/threat.svg"),
        "Coach.Threshold" => Some("ribbon-icons/mistake.svg"),
        "Workbench.HideEvalBar" | "Workbench.ShowEvalBar" => {
            Some("ribbon-icons/engine-arrows.svg")
        }
        "Workbench.EditGameData" => Some("ribbon-icons/game-info.svg"),
        "Kibitzers.Title" => Some("ribbon-icons/kibitzer.svg"),
        _ => None,
    }
}

pub fn render_ribbon_icon(label_key: &str, size: f32, tokens: &ThemeTokens) -> Div {
    let side = size.max(12.0);
    if let Some(asset) = v3_svg_asset(label_key) {
        return div()
            .flex_none()
            .w(px(side))
            .h(px(side))
            .flex()
            .items_center()
            .justify_center()
            .child(
                gpui::img(gpui::SharedString::from(asset))
                    .w(px(side))
                    .h(px(side))
                    .object_fit(gpui::ObjectFit::Contain),
            );
    }
    let kind = icon_for_key(label_key);
    let ink = hsla(tokens.ink);
    let outline = hsla(tokens.ink.mix(tokens.surface, 0.24));
    let muted = hsla(tokens.ink_muted);
    let accent = hsla(tokens.accent);
    let success = hsla(tokens.success);
    let warning = hsla(tokens.warning);
    let danger = hsla(tokens.danger);
    let surface = hsla(tokens.surface);
    let soft = hsla(tokens.accent_soft);

    let canvas = gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let p = Painter {
                x0: f32::from(bounds.origin.x),
                y0: f32::from(bounds.origin.y),
                s: f32::from(bounds.size.width).min(f32::from(bounds.size.height)).max(1.0) / 24.0,
            };
            let c = Palette {
                ink,
                outline,
                muted,
                accent,
                success,
                warning,
                danger,
                surface,
                soft,
                amber: rgb(217, 132, 34),
                blue: rgb(56, 118, 194),
                teal: rgb(20, 152, 140),
                purple: rgb(134, 82, 232),
                white: rgb(255, 255, 255),
                dark: rgb(40, 55, 75),
                light: rgb(248, 250, 252),
                green: rgb(47, 133, 90),
                red: rgb(197, 48, 48),
                gold: rgb(236, 201, 75),
            };
            paint_icon(kind, &p, &c, window);
        },
    )
    .size(px(side));

    div().flex_none().size(px(side)).flex().items_center().justify_center().child(canvas)
}

struct Palette {
    ink: Hsla,
    outline: Hsla,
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
    dark: Hsla,
    light: Hsla,
    green: Hsla,
    red: Hsla,
    gold: Hsla,
}

struct Painter { x0: f32, y0: f32, s: f32 }

impl Painter {
    fn pt(&self, x: f32, y: f32) -> gpui::Point<gpui::Pixels> {
        point(px(self.x0 + x * self.s), px(self.y0 + y * self.s))
    }
    fn stroke_w(&self, w: f32) -> gpui::Pixels { px((w * self.s * 0.92).max(1.0)) }
    fn line(&self, window: &mut Window, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, color: Hsla) {
        let mut b = PathBuilder::stroke(self.stroke_w(w));
        b.move_to(self.pt(x1, y1)); b.line_to(self.pt(x2, y2));
        if let Ok(path) = b.build() { window.paint_path(path, color); }
    }
    fn poly_stroke(&self, window: &mut Window, pts: &[(f32, f32)], closed: bool, w: f32, color: Hsla) {
        if pts.len() < 2 { return; }
        let mut b = PathBuilder::stroke(self.stroke_w(w));
        b.move_to(self.pt(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] { b.line_to(self.pt(x, y)); }
        if closed { b.close(); }
        if let Ok(path) = b.build() { window.paint_path(path, color); }
    }
    fn poly_fill(&self, window: &mut Window, pts: &[(f32, f32)], color: Hsla) {
        if pts.len() < 3 { return; }
        let mut b = PathBuilder::fill();
        b.move_to(self.pt(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] { b.line_to(self.pt(x, y)); }
        b.close();
        if let Ok(path) = b.build() { window.paint_path(path, color); }
    }
    fn rect_fill(&self, window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: Hsla) {
        self.poly_fill(window, &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], color);
    }
    fn rect_stroke(&self, window: &mut Window, x: f32, y: f32, w: f32, h: f32, sw: f32, color: Hsla) {
        self.poly_stroke(window, &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true, sw, color);
    }
    fn circle_pts(cx: f32, cy: f32, r: f32, steps: usize) -> Vec<(f32, f32)> {
        (0..steps).map(|i| { let a = std::f32::consts::TAU * (i as f32) / (steps as f32); (cx + r * a.cos(), cy + r * a.sin()) }).collect()
    }
    fn circle_fill(&self, window: &mut Window, cx: f32, cy: f32, r: f32, color: Hsla) {
        let pts = Self::circle_pts(cx, cy, r, 20); self.poly_fill(window, &pts, color);
    }
    fn circle_stroke(&self, window: &mut Window, cx: f32, cy: f32, r: f32, sw: f32, color: Hsla) {
        let pts = Self::circle_pts(cx, cy, r, 24); self.poly_stroke(window, &pts, true, sw, color);
    }
    fn rounded_rect_fill(&self, window: &mut Window, x: f32, y: f32, w: f32, h: f32, r: f32, color: Hsla) {
        // simple rounded rect approximation via polygon
        let r = r.min(w / 2.0).min(h / 2.0);
        let mut pts: Vec<(f32, f32)> = Vec::new();
        let corners = [(x + w - r, y + r, 0.0f32), (x + w - r, y + h - r, 90.0), (x + r, y + h - r, 180.0), (x + r, y + r, 270.0)];
        for (cx, cy, start) in corners {
            for i in 0..=5 {
                let a = (start + (i as f32) * 18.0).to_radians();
                pts.push((cx + r * a.cos(), cy + r * a.sin()));
            }
        }
        self.poly_fill(window, &pts, color);
    }
    fn rounded_rect_stroke(&self, window: &mut Window, x: f32, y: f32, w: f32, h: f32, r: f32, sw: f32, color: Hsla) {
        let r = r.min(w / 2.0).min(h / 2.0);
        let mut pts: Vec<(f32, f32)> = Vec::new();
        let corners = [(x + w - r, y + r, 0.0f32), (x + w - r, y + h - r, 90.0), (x + r, y + h - r, 180.0), (x + r, y + r, 270.0)];
        for (cx, cy, start) in corners {
            for i in 0..=5 {
                let a = (start + (i as f32) * 18.0).to_radians();
                pts.push((cx + r * a.cos(), cy + r * a.sin()));
            }
        }
        self.poly_stroke(window, &pts, true, sw, color);
    }
}

fn paint_icon(kind: IconKind, p: &Painter, c: &Palette, w: &mut Window) {
    // helper scale note: v0.3.3 uses 32x32; we draw in 24x24 grid (same proportions)
    match kind {
        IconKind::SaveAero | IconKind::SaveGame => {
            // floppy like v0.3.3 FiSaveAero
            p.rounded_rect_fill(w, 3.8, 3.0, 16.4, 18.0, 1.5, c.blue);
            p.rounded_rect_stroke(w, 3.8, 3.0, 16.4, 18.0, 1.5, 1.2, rgb(27, 67, 112));
            p.rect_fill(w, 7.1, 3.4, 8.6, 5.6, c.light);
            p.rect_stroke(w, 7.1, 3.4, 8.6, 5.6, 0.9, rgb(72, 101, 129));
            p.rounded_rect_fill(w, 9.9, 4.5, 2.8, 3.2, 0.4, rgb(43, 76, 115));
            p.rounded_rect_fill(w, 6.2, 12.4, 11.7, 8.1, 0.9, rgb(253, 251, 246));
            p.rounded_rect_stroke(w, 6.2, 12.4, 11.7, 8.1, 0.9, 0.9, rgb(98, 125, 152));
            p.line(w, 8.2, 15.0, 15.8, 15.0, 1.1, rgb(59, 130, 196));
            p.line(w, 8.2, 17.2, 13.5, 17.2, 1.1, rgb(59, 130, 196));
            if matches!(kind, IconKind::SaveGame) {
                // small green badge to distinguish SaveGame
                p.circle_fill(w, 18.0, 18.0, 3.2, c.green);
                p.circle_stroke(w, 18.0, 18.0, 3.2, 1.0, rgb(30, 86, 59));
                p.line(w, 18.0, 16.2, 18.0, 19.8, 1.4, c.white);
                p.line(w, 16.2, 18.0, 19.8, 18.0, 1.4, c.white);
            }
        }
        IconKind::Clipboard | IconKind::Paste => {
            p.rounded_rect_fill(w, 4.5, 4.1, 15.0, 17.2, 1.8, rgb(183, 121, 31));
            p.rounded_rect_stroke(w, 4.5, 4.1, 15.0, 17.2, 1.8, 1.1, rgb(116, 66, 16));
            p.rounded_rect_fill(w, 6.8, 6.4, 10.5, 12.8, 0.8, c.light);
            p.rounded_rect_stroke(w, 6.8, 6.4, 10.5, 12.8, 0.8, 0.9, rgb(100, 116, 139));
            p.line(w, 9.0, 9.8, 15.0, 9.8, 1.1, rgb(43, 108, 176));
            p.line(w, 9.0, 12.4, 15.0, 12.4, 1.1, rgb(43, 108, 176));
            p.line(w, 9.0, 15.0, 13.1, 15.0, 1.1, c.red);
            p.rounded_rect_fill(w, 8.2, 2.2, 7.5, 3.8, 1.1, rgb(203, 213, 225));
            p.rounded_rect_stroke(w, 8.2, 2.2, 7.5, 3.8, 1.1, 1.0, rgb(71, 85, 105));
        }
        IconKind::NewGame => {
            let dark = [1usize, 3, 4, 6, 9, 11, 12, 14];
            p.rounded_rect_fill(w, 3.0, 3.0, 16.5, 16.5, 1.8, c.light);
            p.rounded_rect_stroke(w, 3.0, 3.0, 16.5, 16.5, 1.8, 1.1, rgb(51, 78, 104));
            for cell in dark {
                let col = (cell % 4) as f32;
                let row = (cell / 4) as f32;
                p.rect_fill(w, 4.5 + col * 3.375, 4.5 + row * 3.375, 3.375, 3.375, rgb(72, 107, 153));
            }
            p.circle_fill(w, 18.0, 18.0, 4.3, c.green);
            p.circle_stroke(w, 18.0, 18.0, 4.3, 1.1, rgb(30, 86, 59));
            p.line(w, 18.0, 15.8, 18.0, 20.2, 1.6, c.white);
            p.line(w, 15.8, 18.0, 20.2, 18.0, 1.6, c.white);
        }
        IconKind::GameSetup | IconKind::PosSetup => {
            p.rounded_rect_fill(w, 3.0, 4.1, 18.0, 15.8, 1.8, c.light);
            p.rounded_rect_stroke(w, 3.0, 4.1, 18.0, 15.8, 1.8, 1.1, rgb(51, 78, 104));
            p.rect_fill(w, 3.0, 4.1, 18.0, 3.8, c.blue);
            p.line(w, 3.0, 7.9, 21.0, 7.9, 0.9, rgb(30, 78, 140));
            p.line(w, 6.4, 11.6, 17.6, 11.6, 1.6, rgb(148, 163, 184));
            p.line(w, 6.4, 15.8, 17.6, 15.8, 1.6, rgb(148, 163, 184));
            p.circle_fill(w, 9.8, 11.6, 2.1, c.amber);
            p.circle_stroke(w, 9.8, 11.6, 2.1, 0.9, rgb(146, 64, 14));
            p.circle_fill(w, 14.6, 15.8, 2.1, c.green);
            p.circle_stroke(w, 14.6, 15.8, 2.1, 0.9, rgb(30, 86, 59));
            if matches!(kind, IconKind::PosSetup) {
                p.line(w, 17.5, 3.2, 17.5, 8.0, 1.2, c.white);
                p.line(w, 15.2, 5.6, 19.8, 5.6, 1.2, c.white);
            }
        }
        IconKind::UndoMove => {
            p.poly_fill(w, &[(3.8, 10.5), (10.5, 4.9), (10.5, 8.3), (12.8, 8.3), (17.0, 9.2), (19.5, 12.2), (20.2, 16.0), (18.2, 14.0), (15.0, 12.8), (10.5, 12.8), (10.5, 16.0)], c.amber);
            p.poly_stroke(w, &[(3.8, 10.5), (10.5, 4.9), (10.5, 8.3), (12.8, 8.3), (17.0, 9.2), (19.5, 12.2), (20.2, 16.0), (18.2, 14.0), (15.0, 12.8), (10.5, 12.8), (10.5, 16.0)], true, 1.1, rgb(156, 66, 33));
        }
        IconKind::FlipBoard => {
            // two curved arrows around mini board (v0.3.3 FiFlipBoard)
            p.poly_stroke(w, &[(6.5, 10.5), (5.0, 8.0), (7.8, 6.2)], false, 1.8, c.blue);
            p.line(w, 5.2, 8.2, 10.5, 6.0, 1.8, c.blue);
            p.line(w, 10.5, 6.0, 17.2, 8.0, 1.8, c.blue);
            p.poly_stroke(w, &[(17.5, 13.8), (19.0, 16.3), (16.2, 18.1)], false, 1.8, rgb(214, 158, 46));
            p.line(w, 18.8, 16.1, 13.5, 18.3, 1.8, rgb(214, 158, 46));
            p.line(w, 13.5, 18.3, 6.8, 16.3, 1.8, rgb(214, 158, 46));
            p.rounded_rect_fill(w, 7.8, 7.8, 8.4, 8.4, 1.2, c.light);
            p.rounded_rect_stroke(w, 7.8, 7.8, 8.4, 8.4, 1.2, 1.0, rgb(51, 78, 104));
            p.rect_fill(w, 8.8, 8.8, 3.2, 3.2, rgb(72, 107, 153));
            p.rect_fill(w, 12.0, 12.0, 3.2, 3.2, rgb(72, 107, 153));
        }
        IconKind::InfiniteAnalysis => {
            // infinity symbol (v0.3.3)
            let left = Painter::circle_pts(8.2, 12.0, 4.8, 28);
            let right = Painter::circle_pts(15.8, 12.0, 4.8, 28);
            p.poly_stroke(w, &left, true, 2.6, c.blue);
            p.poly_stroke(w, &right, true, 2.6, c.teal);
        }
        IconKind::BlitzGame => {
            p.circle_fill(w, 12.0, 13.6, 7.6, rgb(197, 48, 48));
            p.circle_stroke(w, 12.0, 13.6, 7.6, 1.1, rgb(130, 39, 39));
            p.circle_fill(w, 12.0, 13.6, 5.8, c.light);
            p.circle_stroke(w, 12.0, 13.6, 5.8, 0.8, rgb(100, 116, 139));
            p.rect_fill(w, 9.8, 2.2, 4.5, 1.8, rgb(203, 213, 225));
            p.line(w, 12.0, 4.0, 12.0, 6.0, 1.6, rgb(71, 85, 105));
            p.poly_fill(w, &[(13.4, 8.6), (9.8, 14.0), (12.5, 14.0), (11.8, 18.4), (15.4, 12.7), (12.7, 12.7)], c.gold);
            p.poly_stroke(w, &[(13.4, 8.6), (9.8, 14.0), (12.5, 14.0), (11.8, 18.4), (15.4, 12.7), (12.7, 12.7)], true, 0.8, rgb(151, 90, 22));
        }
        IconKind::LongGame => {
            p.circle_fill(w, 12.0, 13.6, 7.6, c.blue);
            p.circle_stroke(w, 12.0, 13.6, 7.6, 1.1, rgb(30, 78, 140));
            p.circle_fill(w, 12.0, 13.6, 5.8, c.light);
            p.circle_stroke(w, 12.0, 13.6, 5.8, 0.8, rgb(100, 116, 139));
            p.rect_fill(w, 9.8, 2.2, 4.5, 1.8, rgb(203, 213, 225));
            p.line(w, 12.0, 4.0, 12.0, 6.0, 1.6, rgb(71, 85, 105));
            p.line(w, 12.0, 9.9, 12.0, 13.6, 1.6, rgb(30, 78, 140));
            p.line(w, 12.0, 13.6, 14.8, 15.1, 1.6, rgb(30, 78, 140));
            p.circle_fill(w, 12.0, 13.6, 1.1, rgb(214, 158, 46));
        }
        IconKind::Levels => {
            p.rounded_rect_fill(w, 3.4, 12.8, 4.9, 7.9, 0.9, rgb(49, 130, 206));
            p.rounded_rect_stroke(w, 3.4, 12.8, 4.9, 7.9, 0.9, 1.0, rgb(30, 78, 140));
            p.rounded_rect_fill(w, 9.6, 8.6, 4.9, 12.1, 0.9, c.green);
            p.rounded_rect_stroke(w, 9.6, 8.6, 4.9, 12.1, 0.9, 1.0, rgb(30, 86, 59));
            p.rounded_rect_fill(w, 15.8, 4.5, 4.9, 16.2, 0.9, rgb(214, 158, 46));
            p.rounded_rect_stroke(w, 15.8, 4.5, 4.9, 16.2, 0.9, 1.0, rgb(151, 90, 22));
        }
        IconKind::HintBulb => {
            p.line(w, 4.1, 6.0, 5.3, 7.1, 1.1, rgb(214, 158, 46));
            p.line(w, 19.9, 6.0, 18.7, 7.1, 1.1, rgb(214, 158, 46));
            p.line(w, 2.8, 10.9, 4.5, 10.9, 1.1, rgb(214, 158, 46));
            p.line(w, 19.5, 10.9, 21.2, 10.9, 1.1, rgb(214, 158, 46));
            p.circle_fill(w, 12.0, 9.6, 6.2, rgb(246, 224, 94));
            p.circle_stroke(w, 12.0, 9.6, 6.2, 1.1, rgb(183, 121, 31));
            p.line(w, 12.0, 9.6, 12.0, 13.2, 0.9, rgb(183, 121, 31));
            p.line(w, 10.4, 11.0, 13.6, 11.0, 0.9, rgb(183, 121, 31));
            p.rounded_rect_fill(w, 9.0, 16.5, 6.0, 2.0, 0.7, rgb(203, 213, 225));
            p.rounded_rect_stroke(w, 9.0, 16.5, 6.0, 2.0, 0.7, 0.9, rgb(71, 85, 105));
            p.rounded_rect_fill(w, 9.8, 18.6, 4.5, 1.8, 0.7, rgb(148, 163, 184));
            p.rounded_rect_stroke(w, 9.8, 18.6, 4.5, 1.8, 0.7, 0.9, rgb(71, 85, 105));
        }
        IconKind::Database | IconKind::ReferenceDb => {
            // three stacked cylinders (v0.3.3 FiDatabase)
            for (y, top, body, stroke) in [(5.6f32, rgb(99, 179, 237), rgb(43, 108, 176), rgb(30, 78, 140)), (9.2, rgb(79, 209, 197), rgb(44, 122, 123), rgb(29, 64, 68)), (12.8, rgb(92, 124, 250), rgb(59, 91, 219), rgb(30, 58, 138))] {
                p.rect_fill(w, 4.5, y, 15.0, 3.6, body);
                let top_pts = p_ellipse(12.0, y, 7.5, 2.4, 24);
                p.poly_fill(w, &top_pts, top);
                p.poly_stroke(w, &top_pts, true, 1.0, stroke);
                p.line(w, 4.5, y, 4.5, y + 3.6, 1.0, stroke);
                p.line(w, 19.5, y, 19.5, y + 3.6, 1.0, stroke);
                let bot = p_ellipse(12.0, y + 3.6, 7.5, 2.4, 24);
                p.poly_stroke(w, &bot[..13], false, 1.0, stroke);
            }
            if matches!(kind, IconKind::ReferenceDb) {
                p.circle_fill(w, 17.5, 17.5, 3.0, c.gold);
                p.circle_stroke(w, 17.5, 17.5, 3.0, 0.9, rgb(151, 90, 22));
                p.line(w, 17.5, 16.0, 17.5, 19.0, 1.0, rgb(116, 66, 16));
                p.line(w, 16.0, 17.5, 19.0, 17.5, 1.0, rgb(116, 66, 16));
            }
        }
        IconKind::Openings | IconKind::Book => {
            // open book (v0.3.3 FiOpeningsBook)
            p.poly_fill(w, &[(3.0, 6.0), (12.0, 6.3), (21.0, 6.0), (21.0, 17.8), (12.0, 18.2), (3.0, 17.8)], rgb(43, 108, 176));
            p.poly_stroke(w, &[(3.0, 6.0), (12.0, 6.3), (21.0, 6.0), (21.0, 17.8), (12.0, 18.2), (3.0, 17.8)], true, 1.1, rgb(30, 78, 140));
            p.poly_fill(w, &[(4.9, 6.2), (12.0, 7.0), (12.0, 16.8), (4.9, 16.2)], rgb(253, 251, 246));
            p.poly_fill(w, &[(19.1, 6.2), (12.0, 7.0), (12.0, 16.8), (19.1, 16.2)], rgb(241, 245, 249));
            p.line(w, 7.0, 9.4, 10.3, 9.7, 0.9, rgb(72, 107, 153));
            p.line(w, 7.0, 11.7, 10.3, 12.0, 0.9, rgb(72, 107, 153));
            p.line(w, 13.6, 9.7, 16.9, 9.4, 0.9, rgb(72, 107, 153));
            p.line(w, 13.6, 12.0, 16.9, 11.7, 0.9, rgb(72, 107, 153));
            // bookmark
            p.poly_fill(w, &[(15.2, 3.9), (17.2, 3.9), (17.2, 9.9), (16.2, 9.0), (15.2, 9.9)], c.red);
        }
        IconKind::OpenFolder | IconKind::OpenPgn => {
            p.poly_fill(w, &[(3.0, 6.2), (7.1, 4.5), (10.1, 6.5), (21.0, 6.5), (21.0, 18.4), (3.0, 18.4)], rgb(214, 158, 46));
            p.poly_stroke(w, &[(3.0, 6.2), (7.1, 4.5), (10.1, 6.5), (21.0, 6.5), (21.0, 18.4), (3.0, 18.4)], true, 1.1, rgb(151, 90, 22));
            p.poly_fill(w, &[(3.8, 9.4), (20.2, 9.4), (18.8, 18.4), (2.4, 18.4)], rgb(236, 201, 75));
            p.poly_stroke(w, &[(3.8, 9.4), (20.2, 9.4), (18.8, 18.4), (2.4, 18.4)], true, 1.0, rgb(151, 90, 22));
            if matches!(kind, IconKind::OpenPgn) {
                p.rect_fill(w, 12.5, 3.2, 7.0, 5.5, c.light);
                p.rect_stroke(w, 12.5, 3.2, 7.0, 5.5, 0.8, rgb(100, 116, 139));
                p.line(w, 13.8, 5.0, 18.2, 5.0, 0.8, c.blue);
                p.line(w, 13.8, 6.8, 17.0, 6.8, 0.8, c.muted);
            }
        }
        IconKind::Cube3D => {
            p.poly_fill(w, &[(12.0, 3.2), (20.1, 7.5), (12.0, 11.8), (3.9, 7.5)], rgb(144, 205, 244));
            p.poly_fill(w, &[(3.9, 7.5), (12.0, 11.8), (12.0, 19.6), (3.9, 15.4)], rgb(49, 130, 206));
            p.poly_fill(w, &[(20.1, 7.5), (12.0, 11.8), (12.0, 19.6), (20.1, 15.4)], rgb(43, 85, 140));
            p.poly_stroke(w, &[(12.0, 3.2), (20.1, 7.5), (20.1, 15.4), (12.0, 19.6), (3.9, 15.4), (3.9, 7.5)], true, 1.1, rgb(30, 78, 140));
            p.line(w, 3.9, 7.5, 12.0, 11.8, 0.9, rgb(30, 78, 140));
            p.line(w, 20.1, 7.5, 12.0, 11.8, 0.9, rgb(30, 78, 140));
            p.line(w, 12.0, 11.8, 12.0, 19.6, 0.9, rgb(30, 78, 140));
        }
        IconKind::EngineChip => {
            for (x, y, x2, y2) in [(7.1f32,2.6f32,7.1f32,5.2f32),(12.0,2.6,12.0,5.2),(16.9,2.6,16.9,5.2),(7.1,18.8,7.1,21.4),(12.0,18.8,12.0,21.4),(16.9,18.8,16.9,21.4),(2.6,7.1,5.2,7.1),(2.6,12.0,5.2,12.0),(2.6,16.9,5.2,16.9),(18.8,7.1,21.4,7.1),(18.8,12.0,21.4,12.0),(18.8,16.9,21.4,16.9)] {
                p.line(w, x, y, x2, y2, 1.6, rgb(183, 121, 31));
            }
            p.rounded_rect_fill(w, 4.9, 4.9, 14.2, 14.2, 1.8, rgb(43, 76, 115));
            p.rounded_rect_stroke(w, 4.9, 4.9, 14.2, 14.2, 1.8, 1.1, rgb(22, 45, 71));
            p.rounded_rect_fill(w, 7.6, 7.6, 8.8, 8.8, 1.1, rgb(59, 130, 196));
            p.rounded_rect_stroke(w, 7.6, 7.6, 8.8, 8.8, 1.1, 0.9, rgb(144, 205, 244));
            p.circle_fill(w, 12.0, 12.0, 1.4, c.gold);
        }
        IconKind::Trophy | IconKind::Tournament => {
            p.line(w, 6.8, 6.6, 4.9, 6.6, 1.5, rgb(183, 121, 31));
            p.line(w, 17.2, 6.6, 19.1, 6.6, 1.5, rgb(183, 121, 31));
            p.poly_fill(w, &[(6.2,4.2),(17.8,4.2),(17.8,8.5),(16.5,12.2),(14.0,14.2),(10.0,14.2),(7.5,12.2),(6.2,8.5)], c.gold);
            p.poly_stroke(w, &[(6.2,4.2),(17.8,4.2),(17.8,8.5),(16.5,12.2),(14.0,14.2),(10.0,14.2),(7.5,12.2),(6.2,8.5)], true, 1.1, rgb(151, 90, 22));
            p.rect_fill(w, 5.2, 3.3, 13.6, 2.1, rgb(246, 224, 94));
            p.rect_fill(w, 10.9, 14.2, 2.2, 3.3, rgb(214, 158, 46));
            p.rounded_rect_fill(w, 7.5, 17.6, 9.0, 2.6, 0.9, rgb(43, 85, 140));
            p.rounded_rect_stroke(w, 7.5, 17.6, 9.0, 2.6, 0.9, 1.0, rgb(22, 45, 71));
        }
        IconKind::PlayCircle | IconKind::PlayMove | IconKind::PlayStop => {
            p.circle_fill(w, 12.0, 12.0, 8.4, c.blue);
            p.circle_stroke(w, 12.0, 12.0, 8.4, 1.2, rgb(30, 78, 140));
            if matches!(kind, IconKind::PlayStop) {
                p.rect_fill(w, 9.0, 9.0, 6.0, 6.0, c.white);
            } else {
                p.poly_fill(w, &[(9.8, 8.0), (16.8, 12.0), (9.8, 16.0)], c.white);
            }
        }
        IconKind::Kibitzer | IconKind::ToggleKibitzers => {
            // binoculars/eyes like v0.3.3 FiKibitzer
            p.rounded_rect_fill(w, 3.5, 6.6, 6.8, 10.5, 3.1, c.blue);
            p.rounded_rect_stroke(w, 3.5, 6.6, 6.8, 10.5, 3.1, 1.0, rgb(30, 78, 140));
            p.rounded_rect_fill(w, 13.8, 6.6, 6.8, 10.5, 3.1, c.blue);
            p.rounded_rect_stroke(w, 13.8, 6.6, 6.8, 10.5, 3.1, 1.0, rgb(30, 78, 140));
            p.rounded_rect_fill(w, 9.9, 8.4, 4.2, 4.5, 1.2, rgb(43, 76, 115));
            p.circle_fill(w, 6.8, 16.0, 2.6, rgb(79, 209, 197));
            p.circle_stroke(w, 6.8, 16.0, 2.6, 0.9, rgb(29, 64, 68));
            p.circle_fill(w, 17.2, 16.0, 2.6, rgb(79, 209, 197));
            p.circle_stroke(w, 17.2, 16.0, 2.6, 0.9, rgb(29, 64, 68));
            p.circle_fill(w, 6.0, 15.2, 0.8, c.white);
            p.circle_fill(w, 16.4, 15.2, 0.8, c.white);
            // sparkle
            p.line(w, 12.0, 1.0, 12.0, 4.8, 0.9, c.gold);
            p.line(w, 10.1, 2.9, 13.9, 2.9, 0.9, c.gold);
        }
        IconKind::Chess960 => {
            // dice + board hint
            p.rounded_rect_fill(w, 3.0, 7.0, 11.0, 11.0, 1.8, c.light);
            p.rounded_rect_stroke(w, 3.0, 7.0, 11.0, 11.0, 1.8, 1.1, rgb(51, 78, 104));
            for (dx, dy) in [(5.2,9.2),(8.5,12.5),(11.8,15.8),(5.2,15.8),(11.8,9.2)] {
                p.circle_fill(w, dx, dy, 0.9, rgb(51, 78, 104));
            }
            p.rounded_rect_fill(w, 13.5, 3.5, 7.5, 7.5, 1.2, c.blue);
            p.rounded_rect_stroke(w, 13.5, 3.5, 7.5, 7.5, 1.2, 0.9, rgb(30, 78, 140));
            p.line(w, 16.2, 5.2, 18.8, 5.2, 0.9, c.white);
            p.line(w, 16.2, 7.2, 18.8, 7.2, 0.9, c.white);
            p.line(w, 16.2, 9.2, 18.0, 9.2, 0.9, c.white);
        }
        IconKind::EngineMatch | IconKind::Swords => {
            // crossed swords
            p.line(w, 5.0, 19.0, 17.0, 7.0, 1.8, rgb(72, 101, 129));
            p.line(w, 19.0, 19.0, 7.0, 7.0, 1.8, rgb(72, 101, 129));
            p.poly_fill(w, &[(16.0,5.5),(19.5,4.5),(18.5,8.0)], c.blue);
            p.poly_fill(w, &[(8.0,5.5),(4.5,4.5),(5.5,8.0)], c.red);
            p.line(w, 6.5, 16.5, 9.0, 19.0, 1.8, rgb(183, 121, 31));
            p.line(w, 17.5, 16.5, 15.0, 19.0, 1.8, rgb(183, 121, 31));
        }
        IconKind::EpdSuite | IconKind::Checklist => {
            p.rounded_rect_fill(w, 4.5, 3.0, 15.0, 18.0, 1.4, c.light);
            p.rounded_rect_stroke(w, 4.5, 3.0, 15.0, 18.0, 1.4, 1.1, rgb(100, 116, 139));
            for (y, ok) in [(7.5f32,true),(11.5,false),(15.5,true)] {
                p.rect_stroke(w, 6.5, y, 2.8, 2.8, 0.9, rgb(100, 116, 139));
                if ok { p.line(w, 7.0, y+1.5, 7.9, y+2.3, 1.0, c.green); p.line(w, 7.9, y+2.3, 9.2, y+0.6, 1.0, c.green); }
                p.line(w, 10.8, y+1.4, 17.0, y+1.4, 1.0, c.muted);
            }
        }
        IconKind::DeepAnalysis => {
            p.rounded_rect_fill(w, 3.0, 3.5, 18.0, 15.0, 1.2, c.light);
            p.rounded_rect_stroke(w, 3.0, 3.5, 18.0, 15.0, 1.2, 1.0, rgb(100, 116, 139));
            p.line(w, 5.5, 15.5, 18.5, 15.5, 1.0, rgb(148, 163, 184));
            p.line(w, 5.5, 6.0, 5.5, 15.5, 1.0, rgb(148, 163, 184));
            p.poly_stroke(w, &[(5.5,14.0),(8.5,11.0),(11.0,12.5),(14.0,8.0),(17.5,6.5)], false, 1.6, c.blue);
            p.circle_fill(w, 17.5, 6.5, 1.2, c.red);
        }
        IconKind::GameReport => {
            p.rounded_rect_fill(w, 4.5, 3.0, 13.0, 18.0, 1.2, c.light);
            p.rounded_rect_stroke(w, 4.5, 3.0, 13.0, 18.0, 1.2, 1.0, rgb(100, 116, 139));
            p.rect_fill(w, 4.5, 3.0, 13.0, 3.2, c.blue);
            p.line(w, 7.0, 9.0, 15.0, 9.0, 1.0, c.muted);
            p.line(w, 7.0, 11.8, 15.0, 11.8, 1.0, c.muted);
            p.line(w, 7.0, 14.6, 12.0, 14.6, 1.0, c.muted);
            p.circle_fill(w, 15.5, 16.0, 3.2, c.green);
            p.poly_stroke(w, &[(14.0,16.0),(15.1,17.2),(17.2,14.8)], false, 1.1, c.white);
        }
        IconKind::ExplainMove | IconKind::Chat | IconKind::Comment => {
            p.rounded_rect_fill(w, 3.0, 4.0, 18.0, 12.5, 2.0, c.light);
            p.rounded_rect_stroke(w, 3.0, 4.0, 18.0, 12.5, 2.0, 1.1, rgb(72, 101, 129));
            p.poly_fill(w, &[(7.0,16.5),(9.5,20.0),(12.0,16.5)], c.light);
            p.poly_stroke(w, &[(7.0,16.5),(9.5,20.0),(12.0,16.5)], false, 1.1, rgb(72, 101, 129));
            p.line(w, 6.5, 8.2, 17.5, 8.2, 1.1, c.blue);
            p.line(w, 6.5, 11.2, 15.0, 11.2, 1.1, c.muted);
            if matches!(kind, IconKind::ExplainMove) {
                p.circle_fill(w, 17.0, 15.5, 3.0, c.gold);
                p.line(w, 17.0, 14.0, 17.0, 16.2, 1.0, rgb(116,66,16));
                p.circle_fill(w, 17.0, 17.2, 0.4, rgb(116,66,16));
            }
        }
        IconKind::Coach | IconKind::CoachDashboard => {
            p.circle_fill(w, 12.0, 8.0, 3.6, rgb(253, 230, 138));
            p.circle_stroke(w, 12.0, 8.0, 3.6, 1.0, rgb(180, 120, 60));
            p.poly_fill(w, &[(6.0,20.0),(8.0,14.0),(12.0,12.8),(16.0,14.0),(18.0,20.0)], c.blue);
            p.poly_stroke(w, &[(6.0,20.0),(8.0,14.0),(12.0,12.8),(16.0,14.0),(18.0,20.0)], true, 1.0, rgb(30, 78, 140));
            if matches!(kind, IconKind::CoachDashboard) {
                p.rect_fill(w, 15.0, 4.0, 6.5, 5.0, c.light);
                p.rect_stroke(w, 15.0, 4.0, 6.5, 5.0, 0.8, rgb(100,116,139));
                p.line(w, 16.2, 7.5, 17.2, 6.2, 0.8, c.green);
                p.line(w, 17.2, 6.2, 18.2, 6.8, 0.8, c.green);
                p.line(w, 18.2, 6.8, 20.2, 5.2, 0.8, c.green);
            } else {
                // whistle
                p.circle_fill(w, 16.8, 11.2, 1.8, c.gold);
                p.line(w, 15.0, 11.2, 13.0, 10.5, 1.0, c.gold);
            }
        }
        IconKind::Path2000 | IconKind::TrendUp => {
            p.poly_stroke(w, &[(4.0,18.0),(9.0,12.0),(13.0,14.0),(19.0,6.0)], false, 1.8, c.green);
            p.poly_fill(w, &[(16.0,5.5),(20.0,4.5),(19.2,8.8)], c.green);
            p.line(w, 4.0, 20.0, 20.0, 20.0, 1.0, rgb(148,163,184));
            if matches!(kind, IconKind::Path2000) {
                p.rounded_rect_fill(w, 3.0, 3.0, 7.0, 3.8, 0.8, c.blue);
                p.line(w, 4.2, 4.9, 8.8, 4.9, 0.9, c.white);
            }
        }
        IconKind::Blindfold => {
            // board with blindfold band
            p.rounded_rect_fill(w, 3.0, 5.0, 18.0, 14.0, 1.4, c.light);
            p.rounded_rect_stroke(w, 3.0, 5.0, 18.0, 14.0, 1.4, 1.0, rgb(100,116,139));
            for r in 0..2 { for col in 0..4 { if (r+col)%2==0 { p.rect_fill(w, 3.0 + col as f32*4.5, 12.0 + r as f32*3.5, 4.5, 3.5, rgb(148,163,184)); } } }
            p.rect_fill(w, 2.0, 8.0, 20.0, 4.2, rgb(51, 65, 85));
            p.circle_stroke(w, 8.5, 10.1, 1.4, 0.9, rgb(148,163,184));
            p.circle_stroke(w, 15.5, 10.1, 1.4, 0.9, rgb(148,163,184));
        }
        IconKind::PasteFen => {
            p.rounded_rect_fill(w, 4.0, 3.0, 14.0, 16.0, 1.2, c.light);
            p.rounded_rect_stroke(w, 4.0, 3.0, 14.0, 16.0, 1.2, 1.0, rgb(100,116,139));
            p.line(w, 6.5, 7.0, 15.5, 7.0, 1.0, c.blue);
            p.line(w, 6.5, 9.5, 15.5, 9.5, 1.0, c.muted);
            p.line(w, 6.5, 12.0, 13.0, 12.0, 1.0, c.muted);
            p.rounded_rect_fill(w, 12.0, 12.5, 9.0, 7.0, 1.0, rgb(255, 251, 235));
            p.rounded_rect_stroke(w, 12.0, 12.5, 9.0, 7.0, 1.0, 1.0, rgb(183,121,31));
            p.line(w, 14.0, 15.0, 19.0, 15.0, 0.9, rgb(183,121,31));
            p.line(w, 14.0, 17.2, 17.5, 17.2, 0.9, rgb(183,121,31));
        }
        IconKind::PastePgn | IconKind::ImportPgn => {
            p.rounded_rect_fill(w, 4.0, 3.0, 14.0, 16.0, 1.2, c.light);
            p.rounded_rect_stroke(w, 4.0, 3.0, 14.0, 16.0, 1.2, 1.0, rgb(100,116,139));
            p.line(w, 6.5, 7.0, 15.5, 7.0, 1.0, c.blue);
            p.line(w, 6.5, 9.8, 14.0, 9.8, 1.0, c.muted);
            p.line(w, 6.5, 12.6, 12.5, 12.6, 1.0, c.muted);
            p.circle_fill(w, 16.5, 16.5, 4.0, c.green);
            p.circle_stroke(w, 16.5, 16.5, 4.0, 1.0, rgb(30,86,59));
            p.line(w, 16.5, 14.2, 16.5, 18.8, 1.3, c.white);
            p.line(w, 14.5, 16.2, 16.5, 18.8, 1.3, c.white);
            p.line(w, 18.5, 16.2, 16.5, 18.8, 1.3, c.white);
        }
        IconKind::CopyPgn => {
            p.rounded_rect_fill(w, 5.0, 3.0, 11.0, 14.0, 1.2, c.soft);
            p.rounded_rect_stroke(w, 5.0, 3.0, 11.0, 14.0, 1.0, 1.0, rgb(100,116,139));
            p.rounded_rect_fill(w, 8.0, 6.0, 11.0, 14.0, 1.2, c.light);
            p.rounded_rect_stroke(w, 8.0, 6.0, 11.0, 14.0, 1.0, 1.0, c.blue);
            p.line(w, 10.2, 9.8, 16.8, 9.8, 1.0, c.blue);
            p.line(w, 10.2, 12.6, 16.8, 12.6, 1.0, c.blue);
            p.line(w, 10.2, 15.4, 14.5, 15.4, 1.0, c.muted);
        }
        IconKind::ExportPgn => {
            p.rounded_rect_fill(w, 4.0, 3.0, 14.0, 16.0, 1.2, c.light);
            p.rounded_rect_stroke(w, 4.0, 3.0, 14.0, 16.0, 1.2, 1.0, rgb(100,116,139));
            p.line(w, 6.5, 7.0, 15.5, 7.0, 1.0, c.blue);
            p.line(w, 6.5, 9.8, 14.0, 9.8, 1.0, c.muted);
            p.circle_fill(w, 16.5, 16.5, 4.0, c.amber);
            p.circle_stroke(w, 16.5, 16.5, 4.0, 1.0, rgb(146,64,14));
            p.line(w, 16.5, 18.8, 16.5, 14.2, 1.3, c.white);
            p.line(w, 14.5, 16.8, 16.5, 14.2, 1.3, c.white);
            p.line(w, 18.5, 16.8, 16.5, 14.2, 1.3, c.white);
        }
        IconKind::AnalysisBoard | IconKind::Board2D => {
            // board with magnifier / analysis feel
            let x = 3.0; let y = 3.0; let cell = 3.8;
            p.rect_fill(w, x, y, 15.2, 15.2, c.light);
            for r in 0..4 { for col in 0..4 { if (r+col)%2==1 { p.rect_fill(w, x + col as f32 * cell, y + r as f32 * cell, cell, cell, rgb(72, 107, 153)); } } }
            p.rect_stroke(w, x, y, 15.2, 15.2, 1.0, rgb(51, 78, 104));
            if matches!(kind, IconKind::AnalysisBoard) {
                p.circle_fill(w, 16.5, 16.5, 4.0, c.light);
                p.circle_stroke(w, 16.5, 16.5, 4.0, 1.2, c.blue);
                p.line(w, 19.2, 19.2, 21.5, 21.5, 1.6, c.blue);
            }
        }
        IconKind::Annotation | IconKind::Pencil => {
            p.rounded_rect_fill(w, 4.0, 4.0, 12.5, 16.0, 1.2, c.light);
            p.rect_stroke(w, 4.0, 4.0, 12.5, 16.0, 1.0, rgb(100,116,139));
            p.line(w, 6.5, 8.0, 13.5, 8.0, 1.0, c.muted);
            p.line(w, 6.5, 11.0, 12.5, 11.0, 1.0, c.muted);
            p.line(w, 6.5, 14.0, 10.5, 14.0, 1.0, c.muted);
            p.line(w, 11.5, 18.5, 19.5, 10.5, 2.4, c.amber);
            p.line(w, 11.5, 18.5, 19.5, 10.5, 1.0, rgb(116,66,16));
            p.poly_fill(w, &[(10.5,19.5),(11.5,18.5),(12.5,19.5),(10.5,20.5)], rgb(72,52,30));
        }
        IconKind::EditMode => {
            p.rect_fill(w, 4.0, 4.0, 10.0, 10.0, c.soft);
            p.rect_stroke(w, 4.0, 4.0, 10.0, 10.0, 1.0, c.blue);
            p.line(w, 9.0, 4.0, 9.0, 14.0, 0.8, c.blue);
            p.line(w, 4.0, 9.0, 14.0, 9.0, 0.8, c.blue);
            p.line(w, 12.0, 18.5, 20.0, 10.5, 2.4, c.amber);
            p.line(w, 12.0, 18.5, 20.0, 10.5, 1.0, rgb(116,66,16));
        }
        IconKind::About => {
            p.circle_fill(w, 12.0, 12.0, 8.5, c.blue);
            p.circle_stroke(w, 12.0, 12.0, 8.5, 1.2, rgb(30,78,140));
            p.line(w, 12.0, 11.0, 12.0, 16.5, 1.8, c.white);
            p.circle_fill(w, 12.0, 8.0, 1.1, c.white);
        }
        IconKind::Donate => {
            p.poly_fill(w, &[(12.0,19.5),(4.8,12.8),(4.2,9.5),(6.0,7.0),(9.0,6.5),(12.0,9.0),(15.0,6.5),(18.0,7.0),(19.8,9.5),(19.2,12.8)], c.red);
            p.poly_stroke(w, &[(12.0,19.5),(4.8,12.8),(4.2,9.5),(6.0,7.0),(9.0,6.5),(12.0,9.0),(15.0,6.5),(18.0,7.0),(19.8,9.5),(19.2,12.8)], true, 1.0, rgb(130,39,39));
        }
        IconKind::SquarePawn => {
            // pawn on a square
            p.rect_fill(w, 4.5, 4.5, 15.0, 15.0, c.light);
            p.rect_stroke(w, 4.5, 4.5, 15.0, 15.0, 1.0, rgb(100,116,139));
            p.rect_fill(w, 12.0, 12.0, 7.5, 7.5, rgb(72,107,153));
            p.circle_fill(w, 12.0, 9.0, 2.0, c.dark);
            p.poly_fill(w, &[(10.0,11.0),(14.0,11.0),(15.2,17.0),(8.8,17.0)], c.dark);
        }

        // remaining support icons (kept simple / consistent style)
        IconKind::Print => {
            p.rect_fill(w, 6.5, 3.5, 11.0, 5.5, c.surface);
            p.rect_stroke(w, 6.5, 3.5, 11.0, 5.5, 1.0, c.ink);
            p.rect_fill(w, 3.5, 8.5, 17.0, 7.5, c.muted);
            p.rect_fill(w, 6.5, 13.0, 11.0, 7.5, c.surface);
            p.rect_stroke(w, 6.5, 13.0, 11.0, 7.5, 1.0, c.ink);
            p.line(w, 8.5, 15.5, 15.5, 15.5, 1.0, c.blue);
        }
        IconKind::Pdf => {
            p.rect_fill(w, 5.0, 3.0, 14.0, 18.0, c.surface);
            p.rect_stroke(w, 5.0, 3.0, 14.0, 18.0, 1.1, c.ink);
            p.rect_fill(w, 5.0, 12.5, 14.0, 6.0, c.red);
            p.line(w, 8.0, 7.0, 16.0, 7.0, 1.0, c.muted);
            p.line(w, 8.5, 15.8, 15.5, 15.8, 1.3, c.white);
        }
        IconKind::DrawEquals => {
            p.circle_fill(w, 12.0, 12.0, 8.5, c.soft);
            p.circle_stroke(w, 12.0, 12.0, 8.5, 1.1, c.blue);
            p.line(w, 7.5, 9.8, 16.5, 9.8, 1.8, c.blue);
            p.line(w, 7.5, 14.2, 16.5, 14.2, 1.8, c.blue);
        }
        IconKind::Flag => {
            p.line(w, 6.5, 3.5, 6.5, 21.0, 1.6, c.dark);
            p.poly_fill(w, &[(7.0, 4.5), (19.5, 7.5), (7.0, 12.5)], c.red);
            p.poly_stroke(w, &[(7.0, 4.5), (19.5, 7.5), (7.0, 12.5)], true, 1.0, c.dark);
        }
        IconKind::ClearX => {
            p.circle_fill(w, 12.0, 12.0, 8.0, c.soft);
            p.circle_stroke(w, 12.0, 12.0, 8.0, 1.1, c.red);
            p.line(w, 8.5, 8.5, 15.5, 15.5, 1.6, c.red);
            p.line(w, 15.5, 8.5, 8.5, 15.5, 1.6, c.red);
        }
        IconKind::NullMove => {
            p.circle_fill(w, 12.0, 12.0, 8.0, c.soft);
            p.circle_stroke(w, 12.0, 12.0, 8.0, 1.1, c.muted);
            p.line(w, 7.0, 17.0, 17.0, 7.0, 1.6, c.muted);
        }
        IconKind::Brilliant => { p.circle_fill(w, 12.0, 12.0, 7.0, c.teal); p.line(w, 12.0, 7.0, 12.0, 17.0, 1.6, c.white); p.line(w, 7.0, 12.0, 17.0, 12.0, 1.6, c.white); }
        IconKind::Good => { p.circle_fill(w, 12.0, 12.0, 7.0, c.green); p.poly_stroke(w, &[(8.5,12.0),(11.0,14.5),(15.8,9.5)], false, 1.6, c.white); }
        IconKind::Mistake => { p.circle_fill(w, 12.0, 12.0, 7.0, c.amber); p.line(w, 12.0, 8.0, 12.0, 13.0, 1.6, c.white); p.circle_fill(w, 12.0, 15.5, 0.8, c.white); }
        IconKind::NavFirst => { p.line(w, 7.0, 6.0, 7.0, 18.0, 1.6, c.blue); p.poly_fill(w, &[(18.0,6.0),(10.0,12.0),(18.0,18.0)], c.blue); }
        IconKind::NavBack => { p.poly_fill(w, &[(16.5,6.0),(8.0,12.0),(16.5,18.0)], c.blue); }
        IconKind::NavForward => { p.poly_fill(w, &[(7.5,6.0),(16.0,12.0),(7.5,18.0)], c.blue); }
        IconKind::NavLast => { p.line(w, 17.0, 6.0, 17.0, 18.0, 1.6, c.blue); p.poly_fill(w, &[(6.0,6.0),(14.0,12.0),(6.0,18.0)], c.blue); }
        IconKind::Speaker => { p.poly_fill(w, &[(4.0,9.0),(8.0,9.0),(12.0,5.5),(12.0,18.5),(8.0,15.0),(4.0,15.0)], c.blue); p.line(w, 15.0, 9.0, 17.5, 7.0, 1.2, c.muted); p.line(w, 15.0, 15.0, 17.5, 17.0, 1.2, c.muted); p.line(w, 16.0, 12.0, 19.0, 12.0, 1.2, c.muted); }
        IconKind::Crown => { p.poly_fill(w, &[(4.5,17.0),(5.5,8.0),(9.0,12.0),(12.0,6.0),(15.0,12.0),(18.5,8.0),(19.5,17.0)], c.gold); p.poly_stroke(w, &[(4.5,17.0),(5.5,8.0),(9.0,12.0),(12.0,6.0),(15.0,12.0),(18.5,8.0),(19.5,17.0)], true, 1.0, rgb(151,90,22)); }
        IconKind::Piece => { p.circle_fill(w, 12.0, 7.0, 2.5, c.dark); p.poly_fill(w, &[(9.5,9.5),(14.5,9.5),(16.0,18.0),(8.0,18.0)], c.dark); p.rect_fill(w, 7.0, 18.0, 10.0, 2.0, c.dark); }
        IconKind::Palette => { p.circle_fill(w, 12.0, 12.0, 8.5, c.soft); p.circle_stroke(w, 12.0, 12.0, 8.5, 1.0, c.muted); p.circle_fill(w, 9.0, 8.5, 1.5, c.red); p.circle_fill(w, 14.5, 8.0, 1.5, c.blue); p.circle_fill(w, 16.5, 12.5, 1.5, c.green); p.circle_fill(w, 8.0, 13.5, 1.5, c.gold); }
        IconKind::Eye => { p.poly_fill(w, &[(2.5,12.0),(7.0,7.5),(12.0,6.0),(17.0,7.5),(21.5,12.0),(17.0,16.5),(12.0,18.0),(7.0,16.5)], c.soft); p.poly_stroke(w, &[(2.5,12.0),(7.0,7.5),(12.0,6.0),(17.0,7.5),(21.5,12.0),(17.0,16.5),(12.0,18.0),(7.0,16.5)], true, 1.0, c.blue); p.circle_fill(w, 12.0, 12.0, 3.0, c.blue); p.circle_fill(w, 12.0, 12.0, 1.4, c.dark); }
        IconKind::Puzzle => { p.rounded_rect_fill(w, 5.0, 5.0, 14.0, 14.0, 1.5, c.green); p.circle_fill(w, 12.0, 5.0, 2.0, c.green); p.circle_fill(w, 19.0, 12.0, 2.0, c.surface); p.circle_fill(w, 12.0, 19.0, 2.0, c.surface); }
        IconKind::Rook => { p.rect_fill(w, 7.0, 5.0, 10.0, 3.0, c.dark); for i in 0..3 { p.rect_fill(w, 7.0 + i as f32 * 3.8, 3.5, 2.4, 2.0, c.dark); } p.poly_fill(w, &[(8.0,8.0),(16.0,8.0),(15.0,16.0),(9.0,16.0)], c.dark); p.rect_fill(w, 7.0, 16.0, 10.0, 3.0, c.dark); }
        IconKind::Target => { p.circle_stroke(w, 12.0, 12.0, 8.0, 1.2, c.red); p.circle_stroke(w, 12.0, 12.0, 5.0, 1.2, c.red); p.circle_fill(w, 12.0, 12.0, 2.0, c.red); }
        IconKind::Shield => { p.poly_fill(w, &[(12.0,3.5),(19.0,6.5),(19.0,12.0),(16.0,17.0),(12.0,20.0),(8.0,17.0),(5.0,12.0),(5.0,6.5)], c.blue); p.poly_stroke(w, &[(12.0,3.5),(19.0,6.5),(19.0,12.0),(16.0,17.0),(12.0,20.0),(8.0,17.0),(5.0,12.0),(5.0,6.5)], true, 1.0, rgb(30,78,140)); }
        IconKind::Sparkle => { star(p, w, 12.0, 12.0, 7.0, 3.0, c.gold); star(p, w, 18.0, 6.0, 2.5, 1.0, c.amber); }
        IconKind::Warning => { p.poly_fill(w, &[(12.0,3.5),(21.0,19.5),(3.0,19.5)], c.gold); p.poly_stroke(w, &[(12.0,3.5),(21.0,19.5),(3.0,19.5)], true, 1.1, rgb(151,90,22)); p.line(w, 12.0, 8.5, 12.0, 13.5, 1.6, rgb(116,66,16)); p.circle_fill(w, 12.0, 16.2, 0.9, rgb(116,66,16)); }
        IconKind::ArrowUpRight => { p.line(w, 6.0, 18.0, 18.0, 6.0, 1.8, c.blue); p.poly_fill(w, &[(11.0,5.5),(18.5,5.5),(18.5,13.0)], c.blue); }
        IconKind::Gear => { p.circle_fill(w, 12.0, 12.0, 4.0, c.muted); p.circle_stroke(w, 12.0, 12.0, 4.0, 1.2, c.dark); for i in 0..8 { let a = (i as f32) * std::f32::consts::TAU / 8.0; p.line(w, 12.0 + 5.0*a.cos(), 12.0 + 5.0*a.sin(), 12.0 + 7.8*a.cos(), 12.0 + 7.8*a.sin(), 2.2, c.muted); } p.circle_fill(w, 12.0, 12.0, 1.8, c.light); }
        IconKind::Terminal => { p.rounded_rect_fill(w, 3.0, 4.0, 18.0, 16.0, 1.5, rgb(30,41,59)); p.poly_stroke(w, &[(6.5,8.5),(9.5,11.0),(6.5,13.5)], false, 1.3, c.green); p.line(w, 11.0, 14.0, 16.0, 14.0, 1.3, c.green); }
        IconKind::Scale => { p.line(w, 12.0, 4.0, 12.0, 19.0, 1.4, c.dark); p.line(w, 6.0, 7.0, 18.0, 7.0, 1.4, c.dark); p.poly_stroke(w, &[(6.0,7.0),(3.5,13.0),(8.5,13.0)], true, 1.0, c.blue); p.poly_stroke(w, &[(18.0,7.0),(15.5,13.0),(20.5,13.0)], true, 1.0, c.blue); p.line(w, 8.0, 19.0, 16.0, 19.0, 1.4, c.dark); }
        IconKind::EvalBar => { p.rect_fill(w, 6.0, 3.5, 5.0, 17.0, c.light); p.rect_stroke(w, 6.0, 3.5, 5.0, 17.0, 1.0, c.dark); p.rect_fill(w, 6.0, 12.0, 5.0, 8.5, c.dark); p.line(w, 14.0, 6.0, 20.0, 6.0, 1.0, c.muted); p.line(w, 14.0, 10.0, 18.0, 10.0, 1.0, c.muted); p.line(w, 14.0, 14.0, 19.0, 14.0, 1.0, c.muted); }
        IconKind::StatusBar => { p.rounded_rect_stroke(w, 3.0, 4.0, 18.0, 16.0, 1.5, 1.0, c.muted); p.rect_fill(w, 3.0, 16.0, 18.0, 4.0, c.blue); }
        IconKind::Layout => { p.rect_stroke(w, 3.0, 4.0, 18.0, 16.0, 1.0, c.muted); p.line(w, 9.0, 4.0, 9.0, 20.0, 1.0, c.muted); p.line(w, 9.0, 12.0, 21.0, 12.0, 1.0, c.muted); }
        IconKind::TextAa => { p.line(w, 4.0, 18.0, 8.5, 6.0, 1.6, c.dark); p.line(w, 8.5, 6.0, 13.0, 18.0, 1.6, c.dark); p.line(w, 6.0, 14.0, 11.0, 14.0, 1.2, c.dark); p.line(w, 14.0, 18.0, 16.5, 10.0, 1.2, c.blue); p.line(w, 16.5, 10.0, 19.0, 18.0, 1.2, c.blue); p.line(w, 15.0, 15.0, 18.0, 15.0, 1.0, c.blue); }
        IconKind::Fullscreen => { p.poly_stroke(w, &[(8.0,4.0),(4.0,4.0),(4.0,8.0)], false, 1.4, c.blue); p.poly_stroke(w, &[(16.0,4.0),(20.0,4.0),(20.0,8.0)], false, 1.4, c.blue); p.poly_stroke(w, &[(4.0,16.0),(4.0,20.0),(8.0,20.0)], false, 1.4, c.blue); p.poly_stroke(w, &[(20.0,16.0),(20.0,20.0),(16.0,20.0)], false, 1.4, c.blue); }
        IconKind::Moon => { p.circle_fill(w, 12.0, 12.0, 7.5, rgb(99, 102, 241)); p.circle_fill(w, 15.0, 9.5, 5.5, c.surface); }
        IconKind::Sun => { p.circle_fill(w, 12.0, 12.0, 4.5, c.gold); for i in 0..8 { let a = (i as f32) * std::f32::consts::TAU / 8.0; p.line(w, 12.0 + 6.0*a.cos(), 12.0 + 6.0*a.sin(), 12.0 + 8.8*a.cos(), 12.0 + 8.8*a.sin(), 1.4, c.gold); } }
        IconKind::Users => { p.circle_fill(w, 9.0, 9.0, 3.0, c.blue); p.poly_fill(w, &[(4.0,20.0),(5.5,14.5),(9.0,13.0),(12.5,14.5),(14.0,20.0)], c.blue); p.circle_fill(w, 16.0, 10.0, 2.4, c.teal); p.poly_fill(w, &[(12.5,20.0),(13.8,15.8),(16.0,14.8),(18.2,15.8),(20.0,20.0)], c.teal); }
        IconKind::Star => { star(p, w, 12.0, 12.0, 8.0, 3.5, c.gold); }
        IconKind::Gauge => { p.poly_stroke(w, &p_arc(12.0, 14.0, 7.5, 200.0, 340.0, 20), false, 1.8, c.blue); p.line(w, 12.0, 14.0, 16.5, 9.0, 1.6, c.red); p.circle_fill(w, 12.0, 14.0, 1.4, c.dark); }
        IconKind::Branch => { p.circle_fill(w, 7.0, 6.0, 2.0, c.blue); p.circle_fill(w, 17.0, 8.0, 2.0, c.green); p.circle_fill(w, 12.0, 18.0, 2.0, c.amber); p.line(w, 7.0, 8.0, 11.0, 16.0, 1.4, c.muted); p.line(w, 17.0, 10.0, 13.0, 16.0, 1.4, c.muted); p.line(w, 7.0, 6.0, 15.0, 7.5, 1.2, c.muted); }
    }
}

fn p_ellipse(cx: f32, cy: f32, rx: f32, ry: f32, steps: usize) -> Vec<(f32, f32)> {
    (0..steps).map(|i| { let a = std::f32::consts::TAU * (i as f32) / (steps as f32); (cx + rx * a.cos(), cy + ry * a.sin()) }).collect()
}
fn p_arc(cx: f32, cy: f32, r: f32, start_deg: f32, end_deg: f32, steps: usize) -> Vec<(f32, f32)> {
    (0..=steps).map(|i| { let t = i as f32 / steps as f32; let a = (start_deg + (end_deg-start_deg)*t).to_radians(); (cx + r * a.cos(), cy + r * a.sin()) }).collect()
}
fn star(p: &Painter, w: &mut Window, cx: f32, cy: f32, ro: f32, ri: f32, color: Hsla) {
    let mut pts = Vec::new();
    for i in 0..10 { let a = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::TAU / 10.0; let r = if i % 2 == 0 { ro } else { ri }; pts.push((cx + r * a.cos(), cy + r * a.sin())); }
    p.poly_fill(w, &pts, color);
}
