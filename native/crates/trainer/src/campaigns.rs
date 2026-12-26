//! Long-term training campaigns: pure builders for the Map, Transsiberian
//! Railway, Everest and Washing Machine campaigns, plus progress helpers.

use serde::{Deserialize, Serialize};

use crate::formats::{
    EverestTour, MateSeed, OpeningLine, parse_endings_ini, parse_everest_str, parse_fns,
    parse_mate_list as parse_mate_seeds, parse_opening_lines,
};
use crate::lines::{legal_line, play_uci, resolve_alternatives, solution_to_uci};
use crate::progress::{TaskProgressMap, WashItem, WashQueue, record_task_attempt, task_done};

pub const FEN_START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
pub const TRAINING_DATA_ROOT: &str = "/training";
pub const WASH_CYCLES_REQUIRED: u32 = 2;
pub const ENGINE_FOLLOW_TOLERANCE_CP: i32 = 25;
pub const ENGINE_FOLLOW_TRIES: u32 = 3;
pub const CAMPAIGN_PROGRESS_STORAGE_KEY: &str = "campaign-progress-v1";
pub const CAMPAIGN_WASH_QUEUE_STORAGE_KEY: &str = "campaign-wash-queue-v1";

pub type TaskSeed = MateSeed;
pub type CampaignProgress = TaskProgressMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CampaignId {
    Map,
    Railway,
    Everest,
    Washer,
}

impl CampaignId {
    pub const ALL: [CampaignId; 4] = [
        CampaignId::Map,
        CampaignId::Railway,
        CampaignId::Everest,
        CampaignId::Washer,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            CampaignId::Map => "map",
            CampaignId::Railway => "railway",
            CampaignId::Everest => "everest",
            CampaignId::Washer => "washer",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            CampaignId::Map => "Training on a map",
            CampaignId::Railway => "Transsiberian Railway",
            CampaignId::Everest => "Expeditions to the Everest",
            CampaignId::Washer => "The Washing Machine",
        }
    }
}

pub const TACTIC_FILES: [&str; 4] = [
    "Pin_0.fns",
    "Decoy_0.fns",
    "Deflection_0.fns",
    "Interference_0.fns",
];

pub const EVEREST_FILES: [&str; 3] = ["fide_openings.str", "gm_openings.str", "tourneys.str"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CampaignTaskKind {
    Puzzle,
    Ending,
    Opening,
    EngineFollow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CampaignTask {
    pub id: String,
    pub kind: CampaignTaskKind,
    pub fen: String,
    pub solution: Vec<String>,
    pub label: String,
    #[serde(default)]
    pub hint: Option<String>,
    #[serde(default)]
    pub tolerance_cp: Option<i32>,
    #[serde(default)]
    pub max_tries: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignNode {
    pub id: String,
    pub campaign: CampaignId,
    pub task: CampaignTask,
    pub prerequisites: Vec<String>,
    pub stage: usize,
    #[serde(default)]
    pub row: Option<usize>,
    #[serde(default)]
    pub col: Option<usize>,
    #[serde(default)]
    pub caption: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Campaign {
    pub id: CampaignId,
    pub title: String,
    pub nodes: Vec<CampaignNode>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignSource {
    pub mate_texts: Vec<String>,
    pub ending_texts: Vec<String>,
    pub tactic_texts: Vec<String>,
    pub opening_text: String,
    #[serde(default)]
    pub everest_texts: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignSet {
    pub map: Campaign,
    pub railway: Campaign,
    pub everest: Campaign,
    pub washer: Campaign,
}

// ------------------------------------------------------------------ readers

pub fn parse_mate_list(text: &str, limit: usize) -> Vec<TaskSeed> {
    parse_mate_seeds(text, limit)
}

pub fn parse_ending_tasks(text: &str, limit: usize) -> Vec<TaskSeed> {
    let mut out = Vec::new();
    for entry in parse_endings_ini(text) {
        if out.len() >= limit {
            break;
        }
        if entry.moves.is_empty() {
            continue;
        }
        let solution = resolve_alternatives(&entry.fen, &entry.moves);
        if solution.is_empty() {
            continue;
        }
        let label = if entry.label.is_empty() {
            entry.section
        } else {
            entry.label
        };
        out.push(TaskSeed {
            fen: entry.fen,
            solution,
            label: Some(label),
        });
    }
    out
}

pub fn parse_puzzle_tasks(text: &str, limit: usize) -> Vec<TaskSeed> {
    let mut out = Vec::new();
    for entry in parse_fns(text) {
        if out.len() >= limit {
            break;
        }
        let solution = solution_to_uci(&entry.fen, &entry.solution);
        if solution.is_empty() {
            continue;
        }
        out.push(TaskSeed {
            fen: entry.fen,
            solution,
            label: Some(entry.label),
        });
    }
    out
}

// ------------------------------------------------------------------ builders

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapCountry {
    pub id: &'static str,
    pub name: &'static str,
}

pub const MAP_COUNTRIES: [MapCountry; 12] = [
    MapCountry { id: "norway", name: "Norway" },
    MapCountry { id: "scotland", name: "Scotland" },
    MapCountry { id: "france", name: "France" },
    MapCountry { id: "spain", name: "Spain" },
    MapCountry { id: "italy", name: "Italy" },
    MapCountry { id: "greece", name: "Greece" },
    MapCountry { id: "egypt", name: "Egypt" },
    MapCountry { id: "india", name: "India" },
    MapCountry { id: "china", name: "China" },
    MapCountry { id: "japan", name: "Japan" },
    MapCountry { id: "brazil", name: "Brazil" },
    MapCountry { id: "argentina", name: "Argentina" },
];

pub const RAILWAY_STATIONS: [&str; 5] = [
    "Moscow",
    "Kazan",
    "Yekaterinburg",
    "Novosibirsk",
    "Vladivostok",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EverestSegment {
    pub id: &'static str,
    pub name: &'static str,
    pub altitude: u32,
}

pub const EVEREST_SEGMENTS: [EverestSegment; 12] = [
    EverestSegment { id: "base", name: "Base Camp", altitude: 5364 },
    EverestSegment { id: "khumbu", name: "Khumbu Icefall", altitude: 5943 },
    EverestSegment { id: "camp1", name: "Camp I", altitude: 6065 },
    EverestSegment { id: "camp2", name: "Camp II", altitude: 6400 },
    EverestSegment { id: "lhotse", name: "Lhotse Face", altitude: 6700 },
    EverestSegment { id: "camp3", name: "Camp III", altitude: 7300 },
    EverestSegment { id: "yellow", name: "Yellow Band", altitude: 7500 },
    EverestSegment { id: "camp4", name: "Camp IV", altitude: 7900 },
    EverestSegment { id: "balcony", name: "The Balcony", altitude: 8400 },
    EverestSegment { id: "south", name: "South Summit", altitude: 8690 },
    EverestSegment { id: "summit", name: "Summit", altitude: 8849 },
    EverestSegment { id: "descent", name: "Descent", altitude: 6500 },
];

fn pick<'a, T>(items: &'a [T], index: usize) -> Option<&'a T> {
    if items.is_empty() {
        None
    } else {
        items.get(index % items.len())
    }
}

fn make_node(
    campaign: CampaignId,
    stage: usize,
    seed: &TaskSeed,
    kind: CampaignTaskKind,
    prerequisites: Vec<String>,
    caption: Option<String>,
) -> CampaignNode {
    let id = format!("{}-{stage}", campaign.key());
    CampaignNode {
        id: id.clone(),
        campaign,
        prerequisites,
        stage,
        caption,
        row: None,
        col: None,
        task: CampaignTask {
            id,
            kind,
            fen: seed.fen.clone(),
            solution: seed.solution.clone(),
            label: seed
                .label
                .clone()
                .unwrap_or_else(|| format!("{} {}", campaign.title(), stage + 1)),
            hint: seed.solution.first().cloned(),
            tolerance_cp: None,
            max_tries: None,
        },
    }
}

/// A 4x3 country grid. Each country unlocks from its left neighbour, and the
/// first country of a row unlocks from the first country of the row above.
pub fn build_map_campaign(mates: &[TaskSeed], endings: &[TaskSeed]) -> Campaign {
    let mut pool: Vec<(&TaskSeed, CampaignTaskKind)> = Vec::new();
    let total = mates.len().max(endings.len());
    for i in 0..total {
        if let Some(mate) = mates.get(i) {
            pool.push((mate, CampaignTaskKind::Puzzle));
        }
        if let Some(ending) = endings.get(i) {
            pool.push((ending, CampaignTaskKind::Ending));
        }
    }
    let cols = 4usize;
    let mut nodes = Vec::new();
    for (i, (seed, kind)) in pool.iter().take(MAP_COUNTRIES.len()).enumerate() {
        let row = i / cols;
        let col = i % cols;
        let mut prerequisites = Vec::new();
        if col > 0 {
            prerequisites.push(format!("map-{}", i - 1));
        } else if row > 0 {
            prerequisites.push(format!("map-{}", (row - 1) * cols));
        }
        let mut country_seed = TaskSeed::clone(*seed);
        country_seed.label = Some(MAP_COUNTRIES[i].name.to_owned());
        let mut node = make_node(
            CampaignId::Map,
            i,
            &country_seed,
            *kind,
            prerequisites,
            None,
        );
        node.row = Some(row);
        node.col = Some(col);
        nodes.push(node);
    }
    Campaign {
        id: CampaignId::Map,
        title: CampaignId::Map.title().to_owned(),
        nodes,
    }
}

fn legal_line_start(moves: &[String]) -> String {
    let line = legal_line(FEN_START, moves);
    let prefix = if line.is_empty() {
        &[][..]
    } else {
        &line[..line.len() - 1]
    };
    let mut fen = FEN_START.to_owned();
    for uci in prefix {
        if let Some(next) = play_uci(&fen, uci) {
            fen = next;
        } else {
            break;
        }
    }
    fen
}

fn legal_line_from_start(moves: &[String]) -> Vec<String> {
    let line = legal_line(FEN_START, moves);
    line.last().cloned().into_iter().collect()
}

/// Five stations alternating tactic, ending and opening tasks.
pub fn build_railway_campaign(
    tactics: &[TaskSeed],
    endings: &[TaskSeed],
    openings: &[OpeningLine],
) -> Campaign {
    let mut opening_seeds = Vec::new();
    for (index, line) in openings.iter().enumerate() {
        let solution = legal_line_from_start(&line.moves);
        if solution.is_empty() {
            continue;
        }
        opening_seeds.push(TaskSeed {
            fen: legal_line_start(&line.moves),
            solution,
            label: Some(format!("Opening line {}", index + 1)),
        });
    }
    let order = [
        CampaignTaskKind::Puzzle,
        CampaignTaskKind::Ending,
        CampaignTaskKind::Opening,
        CampaignTaskKind::Puzzle,
        CampaignTaskKind::Ending,
    ];
    let mut nodes = Vec::new();
    let mut last_id: Option<String> = None;
    for (i, station) in RAILWAY_STATIONS.iter().enumerate() {
        let kind = order[i];
        let seed = match kind {
            CampaignTaskKind::Puzzle => pick(tactics, i),
            CampaignTaskKind::Ending => pick(endings, i),
            CampaignTaskKind::Opening => pick(&opening_seeds, i),
            CampaignTaskKind::EngineFollow => None,
        };
        let Some(seed) = seed else {
            continue;
        };
        let mut station_seed = TaskSeed::clone(seed);
        station_seed.label = Some((*station).to_owned());
        let prerequisites = last_id.iter().cloned().collect();
        let node = make_node(CampaignId::Railway, i, &station_seed, kind, prerequisites, None);
        last_id = Some(node.id.clone());
        nodes.push(node);
    }
    Campaign {
        id: CampaignId::Railway,
        title: CampaignId::Railway.title().to_owned(),
        nodes,
    }
}

/// Twelve altitude segments using opening lines / real Everest games.
pub fn build_everest_campaign(
    openings: &[OpeningLine],
    gm_endings: &[TaskSeed],
    tours: &[EverestTour],
) -> Campaign {
    let mut opening_seeds = Vec::new();
    for line in openings {
        let legal = legal_line(FEN_START, &line.moves);
        if legal.len() < 4 {
            continue;
        }
        let cut = 4usize.min(legal.len() - 2);
        let mut fen = FEN_START.to_owned();
        for uci in &legal[..cut] {
            fen = play_uci(&fen, uci).unwrap_or(fen);
        }
        opening_seeds.push(TaskSeed {
            fen,
            solution: legal[cut..].to_vec(),
            label: Some(format!("Opening line {}", line.level)),
        });
    }
    let mut tour_seeds = Vec::new();
    for tour in tours {
        for game in &tour.games {
            let start = game.fen.clone().unwrap_or_else(|| FEN_START.to_owned());
            let legal = legal_line(&start, &game.moves);
            if legal.len() < 4 {
                continue;
            }
            let cut = 4usize.min(legal.len() - 2);
            let mut fen = start.clone();
            for uci in &legal[..cut] {
                fen = play_uci(&fen, uci).unwrap_or(fen);
            }
            let players: Vec<&str> = ["White", "Black"]
                .iter()
                .filter_map(|key| game.labels.get(*key))
                .map(String::as_str)
                .filter(|name| !name.is_empty())
                .collect();
            let players = players.join(" - ");
            let label = [tour.name.as_str(), players.as_str()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(": ");
            tour_seeds.push(TaskSeed {
                fen,
                solution: legal[cut..].to_vec(),
                label: (!label.is_empty()).then_some(label),
            });
        }
    }
    let opening_pool: &[TaskSeed] = if tour_seeds.is_empty() {
        &opening_seeds
    } else {
        &tour_seeds
    };
    let ending_pool: &[TaskSeed] = if gm_endings.is_empty() {
        &tour_seeds
    } else {
        gm_endings
    };
    let mut nodes = Vec::new();
    let mut last_id: Option<String> = None;
    for (i, segment) in EVEREST_SEGMENTS.iter().enumerate() {
        let seed = if i % 2 == 0 {
            pick(opening_pool, i / 2)
        } else {
            pick(ending_pool, (i - 1) / 2)
        };
        let Some(seed) = seed else {
            continue;
        };
        let mut segment_seed = TaskSeed::clone(seed);
        segment_seed.label = Some(segment.name.to_owned());
        let prerequisites = last_id.iter().cloned().collect();
        let mut node = make_node(
            CampaignId::Everest,
            i,
            &segment_seed,
            CampaignTaskKind::EngineFollow,
            prerequisites,
            Some(format!("{} m", segment.altitude)),
        );
        node.task.tolerance_cp = Some(ENGINE_FOLLOW_TOLERANCE_CP);
        node.task.max_tries = Some(ENGINE_FOLLOW_TRIES);
        last_id = Some(node.id.clone());
        nodes.push(node);
    }
    Campaign {
        id: CampaignId::Everest,
        title: CampaignId::Everest.title().to_owned(),
        nodes,
    }
}

/// Washing machine: a mixed cycle of mate, tactic and ending tasks.
pub fn build_washer_campaign(
    mates: &[TaskSeed],
    tactics: &[TaskSeed],
    endings: &[TaskSeed],
) -> Campaign {
    let mut pool: Vec<(&TaskSeed, CampaignTaskKind)> = Vec::new();
    let total = mates.len().max(tactics.len()).max(endings.len());
    for i in 0..total {
        if let Some(mate) = mates.get(i) {
            pool.push((mate, CampaignTaskKind::Puzzle));
        }
        if let Some(tactic) = tactics.get(i) {
            pool.push((tactic, CampaignTaskKind::Puzzle));
        }
        if let Some(ending) = endings.get(i) {
            pool.push((ending, CampaignTaskKind::Ending));
        }
    }
    let mut nodes = Vec::new();
    let mut last_id: Option<String> = None;
    for (i, (seed, kind)) in pool.iter().enumerate() {
        let mut cycle_seed = TaskSeed::clone(*seed);
        if cycle_seed.label.is_none() {
            cycle_seed.label = Some(format!("Cycle {}", i + 1));
        }
        let prerequisites = last_id.iter().cloned().collect();
        let node = make_node(CampaignId::Washer, i, &cycle_seed, *kind, prerequisites, None);
        last_id = Some(node.id.clone());
        nodes.push(node);
    }
    Campaign {
        id: CampaignId::Washer,
        title: CampaignId::Washer.title().to_owned(),
        nodes,
    }
}

/// Builds every campaign from already-loaded native training text.
pub fn build_campaigns(source: &CampaignSource) -> CampaignSet {
    let mates: Vec<TaskSeed> = source
        .mate_texts
        .iter()
        .flat_map(|text| parse_mate_list(text, 24))
        .collect();
    let endings: Vec<TaskSeed> = source
        .ending_texts
        .iter()
        .flat_map(|text| parse_ending_tasks(text, 24))
        .collect();
    let tactics: Vec<TaskSeed> = source
        .tactic_texts
        .iter()
        .flat_map(|text| parse_puzzle_tasks(text, 12))
        .collect();
    let openings = parse_opening_lines(&source.opening_text);
    let tours: Vec<EverestTour> = source
        .everest_texts
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .flat_map(|text| parse_everest_str(text))
        .collect();
    CampaignSet {
        map: build_map_campaign(&mates, &endings),
        railway: build_railway_campaign(&tactics, &endings, &openings),
        everest: build_everest_campaign(&openings, &endings, &tours),
        washer: build_washer_campaign(
            &mates[..mates.len().min(12)],
            &tactics,
            &endings[..endings.len().min(12)],
        ),
    }
}

/// Pure loader matching `loadCampaigns` with a host text reader callback.
pub fn load_campaigns_with(
    mut read_text: impl FnMut(&str) -> Option<String>,
) -> CampaignSet {
    let mate_texts: Vec<String> = ["mate1.lst", "mate2.lst", "mate3.lst", "mate4.lst"]
        .iter()
        .filter_map(|name| read_text(&format!("{TRAINING_DATA_ROOT}/mate/{name}")))
        .collect();
    let ending_texts: Vec<String> = ["endings0.ini", "endings1.ini", "endingsM.ini"]
        .iter()
        .filter_map(|name| read_text(&format!("{TRAINING_DATA_ROOT}/{name}")))
        .collect();
    let tactic_texts: Vec<String> = TACTIC_FILES
        .iter()
        .filter_map(|name| read_text(&format!("{TRAINING_DATA_ROOT}/tactics/{name}")))
        .collect();
    let opening_text =
        read_text("/training/path-to-2000/list_level_openings.txt").unwrap_or_default();
    let everest_texts: Vec<String> = EVEREST_FILES
        .iter()
        .map(|name| {
            read_text(&format!(
                "{TRAINING_DATA_ROOT}/library/IntFiles/Everest/{name}"
            ))
            .unwrap_or_default()
        })
        .collect();
    build_campaigns(&CampaignSource {
        mate_texts,
        ending_texts,
        tactic_texts,
        opening_text,
        everest_texts: Some(everest_texts),
    })
}

pub fn campaign_list(campaigns: &CampaignSet) -> [&Campaign; 4] {
    [&campaigns.map, &campaigns.railway, &campaigns.everest, &campaigns.washer]
}

pub fn find_campaign_node<'a>(
    campaigns: &'a CampaignSet,
    node_id: &str,
) -> Option<(&'a Campaign, &'a CampaignNode)> {
    for campaign in campaign_list(campaigns) {
        if let Some(node) = campaign.nodes.iter().find(|entry| entry.id == node_id) {
            return Some((campaign, node));
        }
    }
    None
}

// ------------------------------------------------------------------ progress

pub fn is_node_unlocked(node: &CampaignNode, progress: &CampaignProgress) -> bool {
    node.prerequisites
        .iter()
        .all(|id| progress.get(id).is_some_and(|entry| entry.done))
}

pub fn is_node_complete(node: &CampaignNode, progress: &CampaignProgress) -> bool {
    progress.get(&node.id).is_some_and(|entry| entry.done)
}

pub fn campaign_done_count(campaign: &Campaign, progress: &CampaignProgress) -> usize {
    campaign
        .nodes
        .iter()
        .filter(|node| is_node_complete(node, progress))
        .count()
}

pub fn campaign_completion(campaign: &Campaign, progress: &CampaignProgress) -> u32 {
    if campaign.nodes.is_empty() {
        return 0;
    }
    ((campaign_done_count(campaign, progress) as f64 / campaign.nodes.len() as f64) * 100.0)
        .round() as u32
}

pub fn is_campaign_complete(campaign: &Campaign, progress: &CampaignProgress) -> bool {
    !campaign.nodes.is_empty()
        && campaign_done_count(campaign, progress) == campaign.nodes.len()
}

pub fn next_campaign_node<'a>(
    campaign: &'a Campaign,
    progress: &CampaignProgress,
) -> Option<&'a CampaignNode> {
    campaign
        .nodes
        .iter()
        .find(|node| is_node_unlocked(node, progress) && !is_node_complete(node, progress))
}

pub fn record_campaign_attempt(
    progress: &CampaignProgress,
    node_id: &str,
    correct: bool,
    errors: u32,
) -> CampaignProgress {
    let mut next = progress.clone();
    record_task_attempt(&mut next, node_id, correct, errors);
    next
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CampaignRunState {
    pub fen: String,
    pub index: usize,
    pub last_move: Option<String>,
    pub errors: u32,
    pub solved: bool,
    pub failed: bool,
    pub busy: bool,
    pub hint: Option<String>,
    pub message: Option<String>,
    pub tries_left: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampaignMoveOutcome {
    Ignored,
    Wrong,
    Accepted,
    Solved,
    Failed,
}

pub fn create_campaign_run(task: &CampaignTask) -> CampaignRunState {
    CampaignRunState {
        fen: task.fen.clone(),
        index: 0,
        last_move: None,
        errors: 0,
        solved: false,
        failed: false,
        busy: false,
        hint: None,
        message: None,
        tries_left: task.max_tries.unwrap_or(0),
    }
}

pub fn campaign_can_user_move(task: &CampaignTask, run: &CampaignRunState) -> bool {
    !run.solved
        && !run.failed
        && !run.busy
        && (task.kind == CampaignTaskKind::EngineFollow
            || (run.index % 2 == 0 && run.index < task.solution.len()))
}

pub fn campaign_show_hint(task: &CampaignTask, run: &mut CampaignRunState) -> Option<String> {
    if run.solved {
        return None;
    }
    let hint = task
        .solution
        .get(run.index)
        .or_else(|| task.solution.first())
        .cloned();
    run.hint = hint.clone();
    hint
}

pub fn campaign_retry(task: &CampaignTask, run: &mut CampaignRunState) {
    *run = create_campaign_run(task);
}

/// Non-engine campaign move: validates, advances the user ply and leaves the
/// next opponent reply to `advance_campaign_reply` (the UI delay hook).
pub fn campaign_play_move(
    task: &CampaignTask,
    run: &mut CampaignRunState,
    uci: &str,
) -> CampaignMoveOutcome {
    if task.kind == CampaignTaskKind::EngineFollow || !campaign_can_user_move(task, run) {
        return CampaignMoveOutcome::Ignored;
    }
    let expected = task.solution.get(run.index);
    if expected.is_some_and(|expected| expected != uci) {
        run.errors = run.errors.saturating_add(1);
        run.message = Some("Campaign.WrongMove".to_owned());
        if run.errors >= 2 {
            run.hint = expected.cloned();
        }
        return CampaignMoveOutcome::Wrong;
    }
    let Some(next) = play_uci(&run.fen, uci) else {
        return CampaignMoveOutcome::Ignored;
    };
    run.message_reset();
    run.last_move = Some(uci.to_owned());
    run.fen = next;
    run.index += 1;
    if run.index >= task.solution.len() {
        run.solved = true;
        run.message = Some("Campaign.Solved".to_owned());
        return CampaignMoveOutcome::Solved;
    }
    CampaignMoveOutcome::Accepted
}

/// Plays the queued opponent solution reply at the current index.
pub fn advance_campaign_reply(
    task: &CampaignTask,
    run: &mut CampaignRunState,
) -> CampaignMoveOutcome {
    if run.solved || run.failed {
        return CampaignMoveOutcome::Ignored;
    }
    let Some(reply) = task.solution.get(run.index).cloned() else {
        run.solved = true;
        run.message = Some("Campaign.Solved".to_owned());
        return CampaignMoveOutcome::Solved;
    };
    let Some(next) = play_uci(&run.fen, &reply) else {
        return CampaignMoveOutcome::Ignored;
    };
    run.fen = next;
    run.index += 1;
    run.last_move = Some(reply);
    if run.index >= task.solution.len() {
        run.solved = true;
        run.message = Some("Campaign.Solved".to_owned());
        return CampaignMoveOutcome::Solved;
    }
    CampaignMoveOutcome::Accepted
}

/// Engine-follow move; `accepted` is the caller's engine verdict (`None`
/// falls back to comparing with the stored solution move).
pub fn campaign_engine_follow_move(
    task: &CampaignTask,
    run: &mut CampaignRunState,
    uci: &str,
    accepted: Option<bool>,
) -> CampaignMoveOutcome {
    if task.kind != CampaignTaskKind::EngineFollow
        || run.solved
        || run.failed
        || run.busy
    {
        return CampaignMoveOutcome::Ignored;
    }
    let accepted = accepted.unwrap_or_else(|| {
        task.solution.get(run.index).is_some_and(|expected| expected == uci)
    });
    if !accepted {
        run.errors = run.errors.saturating_add(1);
        run.tries_left = run.tries_left.saturating_sub(1);
        run.fen = task.fen.clone();
        run.index = 0;
        run.last_move = None;
        run.message = Some("Campaign.WrongTry".to_owned());
        if run.tries_left == 0 {
            run.failed = true;
            run.message = Some("Campaign.OutOfTries".to_owned());
            return CampaignMoveOutcome::Failed;
        }
        return CampaignMoveOutcome::Wrong;
    }
    let Some(next) = play_uci(&run.fen, uci) else {
        return CampaignMoveOutcome::Ignored;
    };
    run.hint = None;
    run.message = None;
    run.fen = next;
    run.last_move = Some(uci.to_owned());
    run.index += 1;
    if run.index >= task.solution.len() {
        run.solved = true;
        run.message = Some("Campaign.Solved".to_owned());
        return CampaignMoveOutcome::Solved;
    }
    CampaignMoveOutcome::Accepted
}

impl CampaignRunState {
    fn message_reset(&mut self) {
        self.hint = None;
        self.message = None;
        self.busy = false;
    }
}

pub fn next_campaign_after_node(
    campaign: &Campaign,
    progress: &CampaignProgress,
    current_node_id: &str,
) -> Option<String> {
    next_campaign_node(campaign, progress)
        .filter(|node| node.id != current_node_id)
        .map(|node| node.id.clone())
}

pub fn load_campaign_progress(json: &str) -> CampaignProgress {
    serde_json::from_str::<CampaignProgress>(json).unwrap_or_default()
}

pub fn save_campaign_progress(progress: &CampaignProgress) -> String {
    serde_json::to_string(progress).unwrap_or_else(|_| "{}".to_owned())
}

pub fn load_wash_queue(json: &str) -> WashQueue {
    serde_json::from_str::<WashQueue>(json).unwrap_or_default()
}

pub fn save_wash_queue(queue: &WashQueue) -> String {
    serde_json::to_string(queue).unwrap_or_else(|_| "[]".to_owned())
}

/// Resolves the node a campaign tab should open: an explicit id, otherwise
/// the first wash-queue item for the washer, otherwise the Continue node.
pub fn resolve_campaign_start_node(
    campaign: &Campaign,
    progress: &CampaignProgress,
    wash: &WashQueue,
    requested_node_id: Option<&str>,
) -> Option<String> {
    if let Some(node_id) = requested_node_id {
        return Some(node_id.to_owned());
    }
    if campaign.id == CampaignId::Washer
        && let Some(first) = wash.items.first()
    {
        return Some(first.node_id.clone());
    }
    next_campaign_node(campaign, progress).map(|node| node.id.clone())
}

// ---------------------------------------------------------------- wash queue

/// Pure persistent form of `enqueueWash` (duplicate keeps existing cycles).
pub fn enqueue_wash(queue: &WashQueue, item: WashItem) -> WashQueue {
    let mut next = queue.clone();
    next.enqueue(item);
    next
}

pub fn record_wash_cycle(queue: &WashQueue, node_id: &str, clean: bool) -> WashQueue {
    let mut next = queue.clone();
    next.record_cycle(node_id, clean);
    next
}

pub fn wash_remaining(queue: &WashQueue) -> u32 {
    queue.remaining()
}

/// True when a node id exists in one of the campaigns.
pub fn campaign_contains_node(campaigns: &CampaignSet, node_id: &str) -> bool {
    find_campaign_node(campaigns, node_id).is_some()
}

/// Convenience wrapper matching the campaign progress contract.
pub fn node_done(progress: &CampaignProgress, node_id: &str) -> bool {
    task_done(progress, node_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATE_FEN: &str = "6k1/5ppp/8/8/8/8/8/R6K w - - 0 1";

    #[test]
    fn readers_parse_native_formats_and_limits() {
        let seeds = parse_mate_list(
            "6k1/5ppp/8/8/8/8/8/R6K,a1a8|4k3/8/8/8/8/8/1p6/4K3,b2b1q",
            10,
        );
        assert_eq!(seeds.len(), 2);
        assert_eq!(seeds[1].fen.split(' ').nth(1), Some("b"));
        assert_eq!(
            parse_mate_list("6k1/5ppp/8/8/8/8/8/R6K,a1a8|6k1/5ppp/8/8/8/8/8/R6K,a1a8", 1).len(),
            1
        );
        let endings = parse_ending_tasks(
            &format!("[M3]\n{MATE_FEN}|Blackpool|a1a8\n{MATE_FEN}|Alt|a1a8-a1a7\n{MATE_FEN}|No moves\n"),
            10,
        );
        assert_eq!(endings.len(), 2);
        assert_eq!(endings[0].label.as_deref(), Some("Blackpool"));
        assert_eq!(endings[1].solution, vec!["a1a8"]);
        let puzzles = parse_puzzle_tasks(&format!("{MATE_FEN}|Back rank|1. Ra8#|mate"), 10);
        assert_eq!(puzzles.len(), 1);
        assert_eq!(puzzles[0].solution, vec!["a1a8"]);
        assert!(parse_puzzle_tasks("garbage", 10).is_empty());
    }

    #[test]
    fn map_railway_everest_and_washer_builders() {
        let mates = parse_mate_list(
            &vec![format!("{MATE_FEN},a1a8"); 12].join("|"),
            100,
        );
        let endings = parse_ending_tasks(
            &vec![format!("{MATE_FEN}|Line|a1a8"); 12].join("\n"),
            100,
        );
        let map = build_map_campaign(&mates, &endings);
        assert_eq!(map.nodes.len(), MAP_COUNTRIES.len());
        assert!(map.nodes[0].prerequisites.is_empty());
        assert_eq!(map.nodes[1].prerequisites, vec!["map-0"]);
        assert_eq!(map.nodes[4].prerequisites, vec!["map-0"]);
        assert!(!is_node_unlocked(&map.nodes[1], &CampaignProgress::new()));
        let mut progress = CampaignProgress::new();
        record_task_attempt(&mut progress, "map-0", true, 0);
        assert!(is_node_unlocked(&map.nodes[1], &progress));
        assert_eq!(map.nodes[0].task.kind, CampaignTaskKind::Puzzle);
        assert_eq!(map.nodes[1].task.kind, CampaignTaskKind::Ending);
        assert_eq!(map.nodes[1].task.kind, CampaignTaskKind::Ending);

        let railway = build_railway_campaign(
            &[TaskSeed { fen: MATE_FEN.into(), solution: vec!["a1a8".into()], label: None }],
            &[TaskSeed { fen: MATE_FEN.into(), solution: vec!["a1a8".into()], label: None }],
            &[OpeningLine { level: 1, moves: vec!["e2e4".into(), "e7e5".into(), "g1f3".into(), "b8c6".into()] }],
        );
        assert_eq!(railway.nodes.len(), RAILWAY_STATIONS.len());
        assert_eq!(
            railway.nodes.iter().map(|n| n.task.kind).collect::<Vec<_>>(),
            vec![
                CampaignTaskKind::Puzzle,
                CampaignTaskKind::Ending,
                CampaignTaskKind::Opening,
                CampaignTaskKind::Puzzle,
                CampaignTaskKind::Ending
            ]
        );
        assert_eq!(railway.nodes[1].prerequisites, vec!["railway-0"]);
        assert_eq!(railway.nodes[2].task.solution, vec!["b8c6"]);

        let gapped = build_railway_campaign(
            &[TaskSeed { fen: MATE_FEN.into(), solution: vec!["a1a8".into()], label: None }],
            &[],
            &[OpeningLine { level: 1, moves: vec!["e2e4".into(), "e7e5".into(), "g1f3".into()] }],
        );
        assert!(gapped.nodes.len() > 1);
        for node in &gapped.nodes[1..] {
            let prereq = node.prerequisites.first().unwrap();
            assert!(gapped.nodes.iter().any(|entry| &entry.id == prereq));
        }

        let long_line = OpeningLine {
            level: 1,
            moves: vec![
                "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6", "e1g1",
                "f8e7",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        };
        let everest = build_everest_campaign(&[long_line], &endings, &[]);
        assert_eq!(everest.nodes.len(), EVEREST_SEGMENTS.len());
        for node in &everest.nodes {
            assert_eq!(node.task.kind, CampaignTaskKind::EngineFollow);
            assert_eq!(node.task.tolerance_cp, Some(ENGINE_FOLLOW_TOLERANCE_CP));
            assert_eq!(node.task.max_tries, Some(ENGINE_FOLLOW_TRIES));
            assert!(!node.task.solution.is_empty());
        }
        assert_eq!(everest.nodes[1].prerequisites, vec!["everest-0"]);
    }

    #[test]
    fn everest_prefers_real_tour_data_and_campaign_set_has_four() {
        let everest_text = "[{'TOURNEY': 'Test Open', 'GAMES': [{'LABELS': [['White', 'A'], ['Black', 'B']], 'XPV': 'FVn^@Osd'}]}]";
        let set = build_campaigns(&CampaignSource {
            mate_texts: vec![],
            ending_texts: vec![],
            tactic_texts: vec![],
            opening_text: String::new(),
            everest_texts: Some(vec![everest_text.into()]),
        });
        assert_eq!(set.everest.nodes.len(), EVEREST_SEGMENTS.len());
        assert!(!set.everest.nodes[0].task.solution.is_empty());

        let set = build_campaigns(&CampaignSource {
            mate_texts: vec![format!("{MATE_FEN},a1a8")],
            ending_texts: vec![format!("[M3]\n{MATE_FEN}|Line|a1a8")],
            tactic_texts: vec![format!("{MATE_FEN}|Tactic|1. Ra8#")],
            opening_text: "1|e2e4 e7e5 g1f3 b8c6".into(),
            everest_texts: None,
        });
        assert_eq!(set.washer.nodes.len() > 0, true);
        assert!(set.washer.nodes.iter().all(|node| !node.task.solution.is_empty()));
        assert!(campaign_list(&set).len() == 4);
        assert!(find_campaign_node(&set, "railway-0").is_some());
        assert!(find_campaign_node(&set, "railway-0").unwrap().0.id == CampaignId::Railway);
        assert!(find_campaign_node(&set, "nope").is_none());
        assert!(campaign_contains_node(&set, "map-0"));

        let railway = build_railway_campaign(
            &[],
            &[],
            &[OpeningLine {
                level: 1,
                moves: vec!["e2e4".into(), "e7e5".into(), "g1f3".into()],
            }],
        );
        let opening = railway
            .nodes
            .iter()
            .find(|node| node.task.kind == CampaignTaskKind::Opening)
            .unwrap();
        assert_ne!(opening.task.fen, FEN_START);
        assert_eq!(opening.task.solution, vec!["g1f3"]);
    }

    #[test]
    fn progress_records_continue_and_wash_queue_compat() {
        let mates = parse_mate_list(&format!("{MATE_FEN},a1a8"), 10);
        let set = build_campaigns(&CampaignSource {
            mate_texts: vec![format!("{MATE_FEN},a1a8")],
            ending_texts: vec![format!("[M3]\n{MATE_FEN}|Line|a1a8")],
            tactic_texts: vec![format!("{MATE_FEN}|Tactic|1. Ra8#")],
            opening_text: "1|e2e4 e7e5 g1f3 b8c6".into(),
            everest_texts: None,
        });
        let map = &set.map;
        let mut progress = CampaignProgress::new();
        assert_eq!(next_campaign_node(map, &progress).unwrap().id, "map-0");
        progress = record_campaign_attempt(&progress, "map-0", false, 2);
        assert_eq!(progress["map-0"].attempts, 1);
        assert!(!progress["map-0"].done);
        progress = record_campaign_attempt(&progress, "map-0", true, 1);
        assert!(progress["map-0"].done);
        assert_eq!(progress["map-0"].best, 80);
        progress = record_campaign_attempt(&progress, "map-0", false, 5);
        assert!(progress["map-0"].done);
        assert_eq!(progress["map-0"].attempts, 3);
        assert_eq!(next_campaign_node(map, &progress).unwrap().id, "map-1");
        assert_eq!(campaign_completion(map, &CampaignProgress::new()), 0);
        let all: CampaignProgress = map
            .nodes
            .iter()
            .map(|node| (node.id.clone(), crate::progress::TaskProgress { done: true, attempts: 1, best: 100 }))
            .collect();
        assert_eq!(campaign_completion(map, &all), 100);
        assert!(is_campaign_complete(map, &all));
        assert!(!is_campaign_complete(map, &CampaignProgress::new()));
        assert_eq!(mates.len(), 1);
        assert!(node_done(&all, "map-0"));
    }
    #[test]
    fn campaign_run_state_and_wash_queue_match_window_flows() {
        let task = CampaignTask {
            id: "map-0".into(),
            kind: CampaignTaskKind::Puzzle,
            fen: MATE_FEN.into(),
            solution: vec!["a1a8".into()],
            label: "Back rank".into(),
            hint: Some("a1a8".into()),
            tolerance_cp: None,
            max_tries: None,
        };
        let mut run = create_campaign_run(&task);
        assert!(campaign_can_user_move(&task, &run));
        assert_eq!(campaign_show_hint(&task, &mut run).as_deref(), Some("a1a8"));
        run.hint = None;
        assert_eq!(
            campaign_play_move(&task, &mut run, "a1a7"),
            CampaignMoveOutcome::Wrong
        );
        assert_eq!(run.message.as_deref(), Some("Campaign.WrongMove"));
        assert_eq!(
            campaign_play_move(&task, &mut run, "a1a8"),
            CampaignMoveOutcome::Solved
        );
        assert!(run.solved);
        assert_eq!(run.message.as_deref(), Some("Campaign.Solved"));
        campaign_retry(&task, &mut run);
        assert!(!run.solved);
        assert_eq!(run.errors, 0);

        let engine_task = CampaignTask {
            id: "everest-0".into(),
            kind: CampaignTaskKind::EngineFollow,
            fen: MATE_FEN.into(),
            solution: vec!["a1a8".into()],
            label: "Base Camp".into(),
            hint: None,
            tolerance_cp: Some(25),
            max_tries: Some(2),
        };
        let mut engine_run = create_campaign_run(&engine_task);
        assert_eq!(
            campaign_engine_follow_move(&engine_task, &mut engine_run, "a1a7", Some(false)),
            CampaignMoveOutcome::Wrong
        );
        assert_eq!(engine_run.tries_left, 1);
        assert_eq!(engine_run.message.as_deref(), Some("Campaign.WrongTry"));
        assert_eq!(
            campaign_engine_follow_move(&engine_task, &mut engine_run, "a1a7", Some(false)),
            CampaignMoveOutcome::Failed
        );
        assert!(engine_run.failed);
        assert_eq!(engine_run.message.as_deref(), Some("Campaign.OutOfTries"));
        campaign_retry(&engine_task, &mut engine_run);
        assert_eq!(
            campaign_engine_follow_move(&engine_task, &mut engine_run, "a1a8", Some(true)),
            CampaignMoveOutcome::Solved
        );

        let item = WashItem {
            node_id: "map-0".into(),
            campaign: "map".into(),
            label: "Norway".into(),
            cycles: 99,
        };
        let mut queue = enqueue_wash(&WashQueue::default(), item.clone());
        queue = enqueue_wash(&queue, item);
        assert_eq!(queue.items.len(), 1);
        assert_eq!(queue.items[0].cycles, 0);
        queue = record_wash_cycle(&queue, "map-0", true);
        assert_eq!(wash_remaining(&queue), 1);
        queue = record_wash_cycle(&queue, "map-0", false);
        assert_eq!(wash_remaining(&queue), 2);
        queue = record_wash_cycle(&queue, "map-0", true);
        queue = record_wash_cycle(&queue, "map-0", true);
        assert!(queue.items.is_empty());
    }

    #[test]
    fn callback_loader_storage_and_next_campaign_helpers() {
        let set = load_campaigns_with(|path| {
            if path.ends_with("list_level_openings.txt") {
                Some("1|e2e4 e7e5 g1f3 b8c6".to_owned())
            } else {
                None
            }
        });
        assert_eq!(campaign_list(&set).len(), 4);
        let mut progress = CampaignProgress::new();
        progress = record_campaign_attempt(&progress, "railway-0", true, 0);
        assert_eq!(
            load_campaign_progress(&save_campaign_progress(&progress)),
            progress
        );
        let washer = build_washer_campaign(
            &[TaskSeed { fen: MATE_FEN.into(), solution: vec!["a1a8".into()], label: None }],
            &[],
            &[],
        );
        let queue = enqueue_wash(
            &WashQueue::default(),
            WashItem {
                node_id: "washer-0".into(),
                campaign: "washer".into(),
                label: "Cycle 1".into(),
                cycles: 0,
            },
        );
        assert_eq!(
            resolve_campaign_start_node(&washer, &CampaignProgress::new(), &queue, None).as_deref(),
            Some("washer-0")
        );
        assert_eq!(load_wash_queue(&save_wash_queue(&queue)), queue);
        let mut done = CampaignProgress::new();
        done = record_campaign_attempt(&done, "washer-0", true, 0);
        assert_eq!(next_campaign_after_node(&washer, &done, "washer-0"), None);
    }

}
