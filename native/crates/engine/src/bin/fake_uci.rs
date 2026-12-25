//! Small scripted UCI engine used by the engine crate's integration tests.
//!
//! Usage: `fake_uci <mode>` (or env `FAKE_UCI_MODE`). Modes:
//! `normal`, `hang_handshake`, `hang_ready`, `crash_on_go`, `garbage`,
//! `flood`, `slow_stop`.

use std::io::{self, BufRead, BufReader, BufWriter, Write};

fn send(out: &mut impl Write, line: &str) {
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn send_identity(out: &mut impl Write) {
    send(out, "id name FakeFish 1.0");
    send(out, "id author Tests");
    send(out, "option name Hash type spin default 16 min 1 max 1024");
    send(out, "option name Marker type string default <empty>");
    send(out, "option name UCI_Chess960 type check default false");
    send(out, "uciok");
}

fn handle_handshake(command: &str, out: &mut impl Write) -> bool {
    match command {
        "uci" => {
            send_identity(out);
            true
        }
        "isready" => {
            send(out, "readyok");
            true
        }
        _ => false,
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args
        .next()
        .or_else(|| std::env::var("FAKE_UCI_MODE").ok())
        .unwrap_or_else(|| String::from("normal"));

    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let stdout = io::stdout();
    let mut out = BufWriter::with_capacity(8 * 1024, stdout.lock());
    let stderr = io::stderr();
    let mut err = BufWriter::with_capacity(8 * 1024, stderr.lock());

    let mut line = String::new();
    let mut marker: Option<String> = None;
    let mut searching = false;

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let command = line.trim_end_matches(['\r', '\n']);

        match mode.as_str() {
            "hang_handshake" => {
                // Never answer `uci`/`isready`; stay alive until killed.
            }
            "hang_ready" => {
                if command == "uci" {
                    send_identity(&mut out);
                } else if command == "quit" {
                    break;
                }
            }
            "garbage" => {
                if command == "uci" {
                    let _ = out.write_all(b"\xff\xfe not valid utf-8\n");
                    let _ = out.flush();
                } else if command == "quit" {
                    break;
                }
            }
            "crash_on_go" => {
                if handle_handshake(command, &mut out) {
                    continue;
                }
                if command == "quit" {
                    break;
                }
                if command.starts_with("go") {
                    if command == "go infinite" {
                        send(&mut out, "info depth 10 score cp 25 pv e2e4");
                    }
                    let _ = out.flush();
                    std::process::exit(3);
                }
            }
            "flood" => {
                if handle_handshake(command, &mut out) {
                    continue;
                }
                if command == "quit" {
                    break;
                }
                if command.starts_with("go") {
                    for index in 0..5000 {
                        let _ = writeln!(err, "flood stderr {index}");
                    }
                    let _ = err.flush();
                    let mut huge = String::with_capacity(9 + 65_536);
                    huge.push_str("info string ");
                    for _ in 0..65_536 {
                        huge.push('x');
                    }
                    let _ = writeln!(out, "{huge}");
                    for index in 0..300 {
                        let _ = writeln!(
                            out,
                            "info depth {} score cp 1 nodes 10 pv e2e4",
                            (index % 30) + 1
                        );
                    }
                    let _ = out.flush();
                    send(&mut out, "bestmove e2e4");
                    searching = true;
                }
            }
            "slow_stop" => {
                if handle_handshake(command, &mut out) {
                    continue;
                }
                if command.starts_with("setoption name Marker value ") {
                    marker = Some(
                        command["setoption name Marker value ".len()..].to_owned(),
                    );
                } else if command.starts_with("go") {
                    let score = marker.as_deref().unwrap_or("25");
                    send(
                        &mut out,
                        &format!("info depth 10 score cp {score} pv e2e4 e7e5"),
                    );
                    searching = true;
                } else if command == "stop" || command == "quit" {
                    // Deliberately ignore stop and quit while busy so the
                    // supervisor must force-kill after its timeout/grace.
                } else if command == "ucinewgame"
                    || command == "debug on"
                    || command == "debug off"
                    || command == "ponderhit"
                {
                    // ignore
                }
            }
            _ => {
                // `normal` (and unknown mode fallback)
                if handle_handshake(command, &mut out) {
                    continue;
                }
                if command == "quit" {
                    break;
                }
                if let Some(rest) = command.strip_prefix("setoption name Marker value ") {
                    marker = Some(rest.to_owned());
                } else if command == "setoption name Marker" {
                    marker = Some(String::new());
                } else if command == "stop" {
                    if searching {
                        // Stale output after stop belongs to the cancelled search.
                        send(&mut out, "info depth 13 multipv 1 score cp 99 pv a2a3");
                        send(&mut out, "bestmove e2e4");
                        searching = false;
                    }
                } else if command == "go infinite" {
                    send(
                        &mut out,
                        "info depth 10 multipv 1 score cp 25 wdl 400 400 200 nodes 100 nps 1000 string ignored",
                    );
                    send(
                        &mut out,
                        &format!(
                            "info depth 12 multipv 1 score cp {} wdl 410 400 190 nodes 200 nps 2000 pv e2e4 e7e5",
                            marker.as_deref().unwrap_or("30")
                        ),
                    );
                    let _ = writeln!(err, "fake engine warning");
                    let _ = err.flush();
                    searching = true;
                } else if command == "go nodes 1" {
                    send(
                        &mut out,
                        "info depth 1 seldepth 1 nodes 1 score cp 5 wdl 500 40 460",
                    );
                    send(&mut out, "bestmove e2e4");
                    searching = false;
                } else if command.starts_with("go") {
                    let score = marker.as_deref().unwrap_or("0");
                    send(
                        &mut out,
                        &format!("info depth 1 score cp {score} pv d2d4"),
                    );
                    send(
                        &mut out,
                        &format!("info depth 2 score cp {score} nodes 10 pv d2d4 d7d5"),
                    );
                    send(&mut out, "bestmove d2d4 ponder d7d5");
                    searching = false;
                } else if command == "ucinewgame"
                    || command == "debug on"
                    || command == "debug off"
                    || command == "ponderhit"
                    || command.starts_with("position ")
                {
                    // Accepted silently.
                }
            }
        }
    }

    let _ = out.flush();
    let _ = err.flush();
}
